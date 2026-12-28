// Action: mem_1CiDbnCiW33pxJQW5eHnut, mem_1CiTQercLpu5Vex4Qt4WcC
// Spec: docs/spec/13-minilab-gear-vm.md (REQ-MLAB-001)
// lnx-server 専用 MIDI / SysEx クライアント (Arturia MiniLab mkII & AKAI LPD8 mk2 — 物理 CoreMIDI 直読みゼロ・Quiesce 消灯返却)

import CoreMIDI
import Foundation
import LnxClient

@MainActor
public final class DarkNightLnxLink: ObservableObject {
    nonisolated public static let clientID = "dark-night"
    nonisolated public static let displayName = "DarkNight"
    nonisolated public static let minilabGearID = "minilab"
    nonisolated public static let lpd8GearID = "lpd8"
    nonisolated public static let supportedGearIDs: [String] = [minilabGearID, lpd8GearID]

    @Published public private(set) var serverConnected = false
    @Published public private(set) var minilabLeased = false
    @Published public private(set) var lpd8Leased = false

    public var anyGearLeased: Bool { minilabLeased || lpd8Leased }

    public var activeGearBadgeTitle: String {
        switch (minilabLeased, lpd8Leased) {
        case (true, true): return "MiniLab+LPD8"
        case (true, false): return "MiniLab"
        case (false, _): return "LPD8"
        }
    }

    public var onKnobInput: ((Int, Double) -> Void)?
    public var onPadHit: ((Int) -> Void)?
    public var onRawMIDI: ((NightEngineBridge.GearKind, [UInt8]) -> Void)?
    public var onGearAttached: ((String) -> Void)?
    public var onGearDetached: ((String) -> Void)?
    public var onBuildQuiesceFrames: ((String) -> [[UInt8]])?
    public var onLog: ((String) -> Void)?

    private struct ActiveGearBinding {
        let gearID: String
        let leaseToken: String
        let inputs: [String]
        let output: String?
        let midiClient: MIDIClientRef
        let midiPort: MIDIPortRef

        func disposeMIDI() {
            if midiPort != 0 {
                MIDIPortDispose(midiPort)
            }
            if midiClient != 0 {
                MIDIClientDispose(midiClient)
            }
        }
    }

    private var runner: Task<Void, Never>?
    private var liveClient: Client?
    private var bindings: [String: ActiveGearBinding] = [:]
    private var requestedAutoEnable: Set<String> = []
    private var sendQueueTask: Task<Void, Never>?

    public init() {}

    /// `snapshot.owns(gear)` と厳格な `Lnx/<clientID>/<leaseToken>/` プレフィックスを両方満たす仮想ポートのみを抽出する純粋関数。
    nonisolated public static func authorizedPorts(
        in gear: GearView,
        sessionID: String,
        clientID: String = DarkNightLnxLink.clientID
    ) -> (leaseToken: String, inputs: [String], output: String?)? {
        guard !clientID.isEmpty,
              gear.present,
              gear.phase == "active",
              let lease = gear.lease,
              !lease.token.isEmpty,
              lease.sessionID == sessionID
        else {
            return nil
        }
        let prefix = "Lnx/\(clientID)/\(lease.token)/"
        let inputs = gear.nativeInputs.filter { $0.hasPrefix(prefix) }
        let output = gear.nativeOutputs.first(where: { $0.hasPrefix(prefix) })
        return (lease.token, inputs, output)
    }

    public func start() {
        runner?.cancel()
        runner = Task { [weak self] in
            while let self, !Task.isCancelled {
                await self.runSession()
                self.teardownAllBindings()
                self.serverConnected = false
                self.liveClient = nil
                if Task.isCancelled { break }
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }

    public func stop() {
        Task {
            await self.stopAndWait()
        }
    }

    /// アプリ終了時にパッド LED 全消灯フレーム送出と `LnxClient` セッション `close()` を上限時間付きで待機する。
    public func stopAndWait(timeoutMS: Int = 350) async {
        runner?.cancel()
        runner = nil
        sendQueueTask?.cancel()
        sendQueueTask = nil
        let clientToClose = liveClient
        let activeSnapshot = Array(bindings.values)
        teardownAllBindings()
        serverConnected = false
        liveClient = nil

        guard let clientToClose else { return }
        let quiesceFramesByGear: [(ActiveGearBinding, [[UInt8]])] = activeSnapshot.map { binding in
            (binding, onBuildQuiesceFrames?(binding.gearID) ?? [])
        }

        await withTaskGroup(of: Void.self) { group in
            group.addTask {
                for (binding, frames) in quiesceFramesByGear {
                    if let outPort = binding.output {
                        for frame in frames where !frame.isEmpty {
                            _ = try? await clientToClose.sendMIDI(
                                gearID: binding.gearID,
                                leaseToken: binding.leaseToken,
                                portName: outPort,
                                bytes: frame
                            )
                        }
                    }
                }
                await clientToClose.close()
            }
            group.addTask {
                try? await Task.sleep(for: .milliseconds(max(timeoutMS, 50)))
            }
            _ = await group.next()
            group.cancelAll()
        }
    }

    public func sendFrames(gearID: String, frames: [[UInt8]], pacingMS: Int = 0) {
        guard !frames.isEmpty,
              let client = liveClient,
              let binding = bindings[gearID],
              let outPort = binding.output
        else {
            return
        }
        let token = binding.leaseToken
        let prev = sendQueueTask
        sendQueueTask = Task {
            _ = await prev?.value
            for (idx, frame) in frames.enumerated() where !frame.isEmpty {
                if Task.isCancelled { break }
                _ = try? await client.sendMIDI(
                    gearID: gearID,
                    leaseToken: token,
                    portName: outPort,
                    bytes: frame
                )
                if pacingMS > 0, idx + 1 < frames.count {
                    try? await Task.sleep(for: .milliseconds(pacingMS))
                }
            }
        }
    }

    private func runSession() async {
        do {
            let (client, initial) = try await Client.connect(
                clientID: Self.clientID,
                displayName: Self.displayName,
                nativeMIDI: true
            )
            liveClient = client
            serverConnected = true
            requestedAutoEnable.removeAll()
            await applySnapshot(initial, client: client)

            for await event in client.events {
                if Task.isCancelled { break }
                switch event {
                case .state(let snap):
                    await applySnapshot(snap, client: client)
                case .quiesce(let gearID, _, let leaseToken):
                    if Self.supportedGearIDs.contains(gearID) {
                        await releaseGearPolitely(gearID: gearID, leaseToken: leaseToken, client: client)
                    }
                case .input(let gearID, let leaseToken, _, _, let controlID, _, let value):
                    guard gearID == Self.lpd8GearID, bindings[gearID]?.leaseToken == leaseToken else { continue }
                    handleLegacyControlInput(controlID: controlID, value: value)
                }
            }
            await client.close()
        } catch {
            // lnx-server 未起動または再起動中は静かに 5s 再試行
        }
    }

    private func applySnapshot(_ snapshot: Snapshot, client: Client) async {
        let mySession = snapshot.sessionID

        for gearID in Self.supportedGearIDs {
            guard let gear = snapshot.gears.first(where: { $0.gearID == gearID || $0.profileID == gearID }) else {
                detachBinding(for: gearID)
                continue
            }

            if gear.phase == "releasing", let lease = gear.lease, lease.sessionID == mySession {
                await releaseGearPolitely(gearID: gear.gearID, leaseToken: lease.token, client: client)
                continue
            }

            if let auth = Self.authorizedPorts(in: gear, sessionID: mySession) {
                let needsAttach = bindings[gearID]?.leaseToken != auth.leaseToken
                    || bindings[gearID]?.inputs != auth.inputs
                    || bindings[gearID]?.output != auth.output
                if needsAttach {
                    detachBinding(for: gearID)
                    if !auth.inputs.isEmpty,
                       let attached = await attachAuthorizedMIDI(
                           gearID: gearID,
                           leaseToken: auth.leaseToken,
                           inputs: auth.inputs,
                           output: auth.output
                       )
                    {
                        bindings[gearID] = attached
                        syncLeasePublishedFlags()
                        onLog?("lnx: \(gear.name) lease active (\(gearID))")
                        onGearAttached?(gearID)
                    }
                }
                continue
            }

            detachBinding(for: gearID)

            // 物理接続中かつ未割当のときのみ、奪わず (takeover: false) 1 セッション 1 回だけ礼儀正しく要求する
            if gear.present, gear.assignment.clientID == nil, gear.phase == "off", !requestedAutoEnable.contains(gearID) {
                requestedAutoEnable.insert(gearID)
                _ = try? await client.setEnabled(
                    gearID: gear.gearID,
                    enabled: true,
                    expectedRevision: gear.assignment.revision,
                    takeover: false
                )
            }
        }
    }

    private func releaseGearPolitely(gearID: String, leaseToken: String, client: Client) async {
        let existing = bindings.removeValue(forKey: gearID)
        existing?.disposeMIDI()
        syncLeasePublishedFlags()

        if let outPort = existing?.output, let frames = onBuildQuiesceFrames?(gearID) {
            for frame in frames where !frame.isEmpty {
                _ = try? await client.sendMIDI(
                    gearID: gearID,
                    leaseToken: leaseToken,
                    portName: outPort,
                    bytes: frame
                )
            }
        }
        _ = try? await client.quiesced(gearID: gearID, leaseToken: leaseToken)
        onLog?("lnx: released \(gearID) lease politely")
    }

    private func attachAuthorizedMIDI(
        gearID: String,
        leaseToken: String,
        inputs: [String],
        output: String?
    ) async -> ActiveGearBinding? {
        let kind: NightEngineBridge.GearKind = (gearID == Self.minilabGearID) ? .minilab : .lpd8
        var midiClient = MIDIClientRef()
        let cStatus = MIDIClientCreateWithBlock("DarkNight.\(gearID)" as CFString, &midiClient) { _ in }
        guard cStatus == noErr else { return nil }

        var midiPort = MIDIPortRef()
        let pStatus = MIDIInputPortCreateWithBlock(
            midiClient,
            "DarkNightIn.\(gearID)" as CFString,
            &midiPort
        ) { [weak self] pktListPtr, _ in
            var collected: [[UInt8]] = []
            for pkt in pktListPtr.unsafeSequence() {
                let bytes = Array(pkt.bytes())
                if !bytes.isEmpty {
                    collected.append(bytes)
                }
            }
            guard !collected.isEmpty else { return }
            Task { @MainActor [weak self] in
                guard let self, self.bindings[gearID]?.leaseToken == leaseToken else { return }
                for frame in collected {
                    self.onRawMIDI?(kind, frame)
                }
            }
        }
        guard pStatus == noErr else {
            MIDIClientDispose(midiClient)
            return nil
        }

        let allowed = Set(inputs)
        var connectedCount = 0
        for attempt in 0..<8 {
            let count = MIDIGetNumberOfSources()
            for idx in 0..<count {
                let src = MIDIGetSource(idx)
                var cfName: Unmanaged<CFString>?
                MIDIObjectGetStringProperty(src, kMIDIPropertyDisplayName, &cfName)
                let displayName = (cfName?.takeRetainedValue() as String?) ?? ""
                if allowed.contains(displayName) {
                    if MIDIPortConnectSource(midiPort, src, nil) == noErr {
                        connectedCount += 1
                    }
                }
            }
            if connectedCount > 0 || inputs.isEmpty {
                break
            }
            if attempt < 7 {
                try? await Task.sleep(for: .milliseconds(35))
            }
        }

        if !inputs.isEmpty, connectedCount == 0 {
            MIDIPortDispose(midiPort)
            MIDIClientDispose(midiClient)
            return nil
        }

        return ActiveGearBinding(
            gearID: gearID,
            leaseToken: leaseToken,
            inputs: inputs,
            output: output,
            midiClient: midiClient,
            midiPort: midiPort
        )
    }

    private func detachBinding(for gearID: String) {
        if let old = bindings.removeValue(forKey: gearID) {
            old.disposeMIDI()
            syncLeasePublishedFlags()
            onGearDetached?(gearID)
        }
    }

    private func teardownAllBindings() {
        let detachedIDs = Array(bindings.keys)
        for (_, b) in bindings {
            b.disposeMIDI()
        }
        bindings.removeAll()
        syncLeasePublishedFlags()
        for gearID in detachedIDs {
            onGearDetached?(gearID)
        }
    }

    private func syncLeasePublishedFlags() {
        let hasMiniLab = bindings[Self.minilabGearID] != nil
        let hasLpd8 = bindings[Self.lpd8GearID] != nil
        if minilabLeased != hasMiniLab { minilabLeased = hasMiniLab }
        if lpd8Leased != hasLpd8 { lpd8Leased = hasLpd8 }
    }

    private func handleLegacyControlInput(controlID: String, value: Double) {
        let lower = controlID.lowercased()
        if let idx = Self.trailingIndex1Based(lower, prefixes: ["knob.", "knob_", "knob", "k"]) {
            if (1...8).contains(idx) {
                let norm = value > 1.001 ? min(max(value / 127.0, 0.0), 1.0) : min(max(value, 0.0), 1.0)
                onKnobInput?(idx, norm)
            }
        } else if let idx = Self.trailingIndex1Based(lower, prefixes: ["pad.", "pad_", "pad", "p"]) {
            if (1...8).contains(idx), value > 0.0 {
                onPadHit?(idx - 1)
            }
        }
    }

    private static func trailingIndex1Based(_ text: String, prefixes: [String]) -> Int? {
        for p in prefixes where text.hasPrefix(p) {
            let rest = text.dropFirst(p.count)
            if let n = Int(rest) {
                return n
            }
        }
        return nil
    }
}
