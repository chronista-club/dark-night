// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-003)
// club-field ([::1]:7879 / ~hq) への ConnectedSlave 双方向 SSOT 同期リンク
// - 単一直列送出キュー + in-flight バリアで Slave.setBytes 起床レースと順序逆転を完全排除
// - 33ms 連続ノブコアレスは未送出状態の tracker を進めず、操作停止後の末尾最終値を確実に送出

import Foundation
import UnisonClient

@MainActor
public final class DarkNightFieldLink: ObservableObject {
    private enum OutboundRequest {
        case vision(OutboundSlotPayload)
        case cue(PlannedCuePayload)
    }

    @Published public private(set) var connected = false
    @Published public private(set) var fieldInfo: ClubFieldInfo?
    @Published public private(set) var remoteSlots: [String: SlotState] = [:]
    @Published public private(set) var config: ClubFieldConfig

    private var liveCueReceivedInSession = false

    public var ssot: FieldSSOTSnapshot {
        FieldSSOTSnapshot.extract(from: remoteSlots, hasLiveCue: liveCueReceivedInSession)
    }

    public var onConnectionChanged: (() -> Void)?
    public var onSoundOrPulseChanged: ((FieldSSOTSnapshot) -> Void)?
    public var onExternalCue: ((FieldCueEvent) -> Void)?
    public var onExternalCameraDirective: ((String) -> Void)?
    public var onExternalLightDirective: ((FieldVisionLight) -> VisionOutboundState)?
    public var currentVisionStateProvider: (() -> (state: VisionOutboundState, cameraOverridden: Bool, lightOverridden: Bool))?
    public var onLog: ((String) -> Void)?

    private var runner: Task<Void, Never>?
    private var activeSlave: Slave?
    private var tracker = DarkNightFieldSyncTracker()
    private var loggedUnreachable = false

    private var pendingVisionFlushTask: Task<Void, Never>?
    private var outboundQueue: [OutboundRequest] = []
    private var outboundDrainTask: Task<Void, Never>?

    public init(config: ClubFieldConfig = ClubFieldConfig.resolve()) {
        self.config = config
    }

    public func start() {
        guard config.enabled else {
            onLog?("field: disabled (DARK_NIGHT_FIELD=0 / --no-field)")
            return
        }
        runner?.cancel()
        runner = Task { [weak self] in
            while let self, !Task.isCancelled {
                await self.runSession()
                self.cancelOutboundTasks()
                self.activeSlave = nil
                self.connected = false
                self.fieldInfo = nil
                self.remoteSlots = [:]
                self.liveCueReceivedInSession = false
                self.onConnectionChanged?()
                self.onSoundOrPulseChanged?(.empty)
                if Task.isCancelled { break }
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }

    public func switchTarget(_ newTarget: ClubFieldTarget) {
        guard config.pinnedTarget != newTarget || config.target != newTarget else { return }
        config = ClubFieldConfig(
            enabled: true,
            address: config.address,
            target: newTarget,
            joinToken: config.joinToken
        )
        loggedUnreachable = false
        Task { [weak self] in
            await self?.stop()
            self?.start()
        }
    }

    public func switchToAutoDiscover() {
        guard !config.isAutoDiscover else { return }
        config = ClubFieldConfig(
            enabled: true,
            address: config.address,
            pinnedTarget: nil,
            fallbackTarget: config.target,
            joinToken: config.joinToken
        )
        loggedUnreachable = false
        Task { [weak self] in
            await self?.stop()
            self?.start()
        }
    }

    public func stop() async {
        cancelOutboundTasks()
        let task = runner
        runner?.cancel()
        runner = nil
        activeSlave = nil
        await task?.value
        connected = false
        fieldInfo = nil
        remoteSlots = [:]
        liveCueReceivedInSession = false
    }

    private func cancelOutboundTasks() {
        pendingVisionFlushTask?.cancel()
        pendingVisionFlushTask = nil
        outboundDrainTask?.cancel()
        outboundDrainTask = nil
        outboundQueue.removeAll()
    }

    /// ローカルで空間状態が変化した際に呼び出す。
    /// - 離散変化 (`vision.camera` / `blackout` / `released` / 初回) は即時送出キューへ積む。
    /// - 連続ノブ変化 (`vision.light`) は 33ms タイマー満了時に初めてコミット・送出し、末尾の最終値を絶対に取りこぼさない。
    public func publishVisionStateChanged() {
        guard config.enabled, connected, activeSlave != nil,
              let current = currentVisionStateProvider?().state
        else { return }

        let immediateItems = tracker.planImmediateVisionDiff(current: current)
        for item in immediateItems {
            enqueueOutbound(.vision(item))
        }

        if tracker.hasUncommittedContinuousLightDiff(current: current), pendingVisionFlushTask == nil {
            pendingVisionFlushTask = Task { @MainActor [weak self] in
                try? await Task.sleep(for: .milliseconds(33))
                guard let self, !Task.isCancelled else { return }
                self.pendingVisionFlushTask = nil
                self.flushTrailingContinuousLightDiff()
            }
        }
    }

    private func flushTrailingContinuousLightDiff() {
        guard config.enabled, connected, activeSlave != nil,
              let latest = currentVisionStateProvider?().state
        else { return }
        if let item = tracker.planContinuousLightDiff(current: latest) {
            enqueueOutbound(.vision(item))
        }
    }

    public func sendCue(_ kind: String) {
        guard config.enabled, connected, activeSlave != nil else { return }
        let planned = tracker.planCue(kind: kind, remoteSeq: ssot.cue?.seq)
        enqueueOutbound(.cue(planned))
    }

    private func enqueueOutbound(_ req: OutboundRequest) {
        outboundQueue.append(req)
        guard outboundDrainTask == nil else { return }
        outboundDrainTask = Task { @MainActor [weak self] in
            guard let self else { return }
            while !Task.isCancelled, !self.outboundQueue.isEmpty {
                guard let slave = self.activeSlave else {
                    self.outboundQueue.removeAll()
                    break
                }
                let next = self.outboundQueue.removeFirst()
                switch next {
                case .vision(let item):
                    self.tracker.beginOutboundVisionSet()
                    let confirmed = try? await Self.timeout(seconds: 2.0) {
                        try await slave.setBytes(item.slot, item.json)
                    }
                    if let confirmed {
                        self.storeRemoteSlotIfNewer(slot: confirmed.slot, rev: confirmed.rev, payload: confirmed.payload)
                    }
                    let accepted = self.tracker.completeOutboundVisionSet(
                        confirmedSlot: confirmed?.slot,
                        confirmedRev: confirmed?.rev
                    )
                    self.applyAcceptedExternalVisionKeys(accepted)

                case .cue(let planned):
                    if let confirmed = try? await Self.timeout(seconds: 2.0, {
                        try await slave.setBytes(planned.slot, planned.json)
                    }) {
                        self.storeRemoteSlotIfNewer(slot: confirmed.slot, rev: confirmed.rev, payload: confirmed.payload)
                        self.onLog?("field: Cue #\(planned.seq) sent to \(self.config.target.canonical)")
                    }
                }
            }
            self.outboundDrainTask = nil
        }
    }

    private func storeRemoteSlotIfNewer(slot: String, rev: UInt64, payload: Data) {
        if let cur = remoteSlots[slot], cur.rev > rev {
            return
        }
        remoteSlots[slot] = SlotState(rev: rev, payload: payload)
    }

    private func applyAcceptedExternalVisionKeys(_ keys: [IncomingVisionKey]) {
        guard !keys.isEmpty else { return }
        let latest = ssot
        for key in keys {
            // より新しい rev が既に来ていれば最新 rev 側で一度だけ適用する
            guard remoteSlots[key.slot]?.rev == key.rev else { continue }
            if key.slot == FieldSSOTSnapshot.visionCameraSlot, let cam = latest.camera {
                onExternalCameraDirective?(cam.rig)
                tracker.absorbExternalCamera(rig: cam.rig, rev: key.rev)
            } else if key.slot == FieldSSOTSnapshot.visionLightSlot,
                      let light = latest.light,
                      let applied = onExternalLightDirective?(light)
            {
                tracker.absorbExternalLight(appliedState: applied, rev: key.rev)
            }
        }
    }

    private func runSession() async {
        var connection: Connection?
        var connectedSlave: ConnectedSlave?
        var watchTask: Task<Void, Never>?

        do {
            let conn = try await Self.timeout(seconds: 5.0) { [address = config.address] in
                try await UnisonClient.connect(to: address.unison, trust: .skipVerify)
            }
            connection = conn

            let (joinedTarget, info, joined) = try await Self.timeout(seconds: 5.0) { [pinned = config.pinnedTarget, token = config.joinToken] in
                try await ClubFieldProtocol.join(connection: conn, pinnedTarget: pinned, joinToken: token)
            }
            connectedSlave = joined

            let slave = joined.slave
            let initialSnapshot = await slave.snapshot()
            liveCueReceivedInSession = false
            let projected = FieldSSOTSnapshot.extract(from: initialSnapshot.slots, hasLiveCue: false)

            // Snapshot の古い .cue は seq ベースライン記録のみにとどめ、入場直後に誤発火させず Demo:124BPM も潰さない
            var lastCueRev = initialSnapshot.slots[FieldSSOTSnapshot.cueSlot]?.rev ?? 0
            tracker.resetForNewSession(initialCueSeq: projected.cue?.seq ?? 0)
            if let camRev = initialSnapshot.slots[FieldSSOTSnapshot.visionCameraSlot]?.rev {
                tracker.recordSnapshotVisionRev(slot: FieldSSOTSnapshot.visionCameraSlot, rev: camRev)
            }
            if let lightRev = initialSnapshot.slots[FieldSSOTSnapshot.visionLightSlot]?.rev {
                tracker.recordSnapshotVisionRev(slot: FieldSSOTSnapshot.visionLightSlot, rev: lightRev)
            }

            if config.target != joinedTarget {
                config = ClubFieldConfig(
                    enabled: config.enabled,
                    address: config.address,
                    pinnedTarget: config.pinnedTarget,
                    fallbackTarget: joinedTarget,
                    joinToken: config.joinToken
                )
            }
            activeSlave = slave
            fieldInfo = info
            remoteSlots = initialSnapshot.slots
            connected = true
            loggedUnreachable = false
            onConnectionChanged?()
            onLog?("field: joined \(config.target.canonical) @ \(config.address.canonical) (life=\(info.life))")

            if let provider = currentVisionStateProvider {
                let localInfo = provider()
                if !localInfo.cameraOverridden, let extCam = projected.camera {
                    onExternalCameraDirective?(extCam.rig)
                    tracker.absorbExternalCamera(rig: extCam.rig, rev: extCam.rev)
                }
                if !localInfo.lightOverridden, let extLight = projected.light,
                   let applied = onExternalLightDirective?(extLight)
                {
                    tracker.absorbExternalLight(appliedState: applied, rev: extLight.rev)
                }

                let initItems = tracker.planVisionDiff(current: provider().state)
                for item in initItems {
                    enqueueOutbound(.vision(item))
                }
            }

            onSoundOrPulseChanged?(ssot)

            let watcher = Task { @MainActor [weak self] in
                while !Task.isCancelled, let updates = await slave.changed() {
                    guard let self else { break }
                    var soundChanged = false
                    for u in updates {
                        self.storeRemoteSlotIfNewer(slot: u.slot, rev: u.rev, payload: u.payload)

                        if u.slot == FieldSSOTSnapshot.visionCameraSlot || u.slot == FieldSSOTSnapshot.visionLightSlot {
                            switch self.tracker.evaluateOrDeferIncomingVision(slot: u.slot, rev: u.rev) {
                            case .reject, .deferred:
                                continue
                            case .accept:
                                self.applyAcceptedExternalVisionKeys([IncomingVisionKey(slot: u.slot, rev: u.rev)])
                            }
                        } else if u.slot == FieldSSOTSnapshot.cueSlot {
                            if u.rev > lastCueRev {
                                lastCueRev = u.rev
                                if let cue = self.ssot.cue {
                                    self.tracker.observeCueSeq(cue.seq)
                                    if cue.label != FieldCueEvent.darkNightLabel {
                                        self.liveCueReceivedInSession = true
                                        self.onExternalCue?(cue)
                                        soundChanged = true
                                    }
                                }
                            }
                        } else {
                            soundChanged = true
                        }
                    }
                    if soundChanged {
                        self.onSoundOrPulseChanged?(self.ssot)
                    }
                }
            }
            watchTask = watcher

            while !Task.isCancelled {
                if await slave.isClosed {
                    throw SyncError.closed
                }
                try await Task.sleep(for: .milliseconds(250))
            }
        } catch is CancellationError {
            // 正常停止
        } catch {
            if connected {
                onLog?("field: disconnected — retrying in 5s (\(error))")
            } else if !loggedUnreachable {
                let targetDesc = config.pinnedTarget?.canonical ?? "auto(presence.List)"
                onLog?("field: waiting for \(targetDesc) @ \(config.address.canonical) (quiet 5s retry)")
                loggedUnreachable = true
            }
        }

        watchTask?.cancel()
        cancelOutboundTasks()
        if let connectedSlave {
            await connectedSlave.leave()
        }
        if let connection {
            await connection.disconnect()
        }
    }

    private static func timeout<T: Sendable>(
        seconds: Double,
        _ operation: @escaping @Sendable () async throws -> T
    ) async throws -> T {
        try await withThrowingTaskGroup(of: T.self) { group in
            group.addTask { try await operation() }
            group.addTask {
                try await Task.sleep(for: .seconds(seconds))
                throw UnisonError.timeout
            }
            guard let first = try await group.next() else { throw UnisonError.timeout }
            group.cancelAll()
            return first
        }
    }
}
