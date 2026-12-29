// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md
// シン・Main Window のアプリ状態管理 (静止起動・club-field Principal 双方向同期・LPD8 / Vision Pro 連携)

import AppKit
import Darwin
import Foundation
import LnxClient
import SwiftUI

@MainActor
public final class DarkNightAppState: ObservableObject {
    @Published public var shell = StageShellState()
    @Published public var language: AppLanguage {
        didSet {
            UserDefaults.standard.set(language.rawValue, forKey: "darknight.language")
        }
    }
    @Published public var selectedComposeNode: ComposeNodeID = .ceilingGrid

    @Published public private(set) var knobValues: [Double] = Array(repeating: 0.5, count: 8)
    @Published public private(set) var knobOverridden: [Bool] = Array(repeating: false, count: 8)
    @Published public private(set) var activeCameraIndex: Int = 0
    @Published public private(set) var activeCameraRig: String = "wide"
    @Published public private(set) var activePatternIndex: Int = 0
    @Published public private(set) var activePatternTitle: String = "01_bunker_breathe"
    @Published public private(set) var isBlackout: Bool = false
    @Published public private(set) var hasLightingOverride: Bool = false
    @Published public private(set) var isStoryPlaying: Bool = false
    @Published public private(set) var isDemoEnabled: Bool = false
    @Published public private(set) var padLEDColors: [Color] = Array(repeating: .gray, count: 8)
    @Published public var miniLabConsole = MiniLabConsoleState()
    @Published public private(set) var ceilingOverviewRGB: [UInt8] = Array(
        repeating: 0,
        count: NightEngineBridge.ceilingOverviewByteCount
    )

    @Published public var visionProStreamingEnabled: Bool = false {
        didSet {
            appendLog("vision-pro: DNVP UDP stream \(visionProStreamingEnabled ? "ON (\(visionProTargetHost):\(visionProTargetPort))" : "OFF")")
        }
    }
    @Published public var visionProTargetHost: String = "127.0.0.1"
    @Published public var visionProTargetPort: UInt16 = 7889
    @Published public var visionProSyncToken: String = "" {
        didSet {
            let trimmed = visionProSyncToken.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty && !engine.setDnvpSecret(trimmed) {
                _ = engine.setDnvpSecret("")
                appendLog("vision-pro: pairing token rejected (> 256 bytes); live UDP send paused")
            } else if trimmed.isEmpty {
                _ = engine.setDnvpSecret("")
            }
        }
    }
    @Published public private(set) var lastCapturedStillURL: URL?
    @Published public private(set) var logs: [String] = []
    /// オンデマンド 3D Field 投影ペイン用の軽量フレーム世代カウンタ（`@Published` にしないことで静止時の SwiftUI 再評価を防ぐ）。
    public private(set) var renderRevision: UInt64 = 1

    public let engine = NightEngineBridge()
    public let fieldLink: DarkNightFieldLink
    public let lnxLink = DarkNightLnxLink()
    public lazy var metalRenderer: BunkerMetalRenderer? = BunkerMetalRenderer()

    public static weak var activeInstanceForTermination: DarkNightAppState?

    private let bootDate = Date()
    private var cameraManuallySelected = false
    private var lastPadLEDBytes: [UInt8] = []
    private var lastSentLpd8LedSysex: [UInt8]?
    private var transientOverviewUntilSec: Double = -1.0
    private var didCompleteShutdown = false
    private var dnvpSeq: UInt64 = UInt64(max(0, Date().timeIntervalSince1970) * 1_000_000) << 12
    private var flashSeq: UInt8 = 0
    private var udpSocketFD: Int32 = -1

    public init(fieldConfig: ClubFieldConfig = ClubFieldConfig.resolve()) {
        if let savedLang = UserDefaults.standard.string(forKey: "darknight.language"),
           let parsed = AppLanguage(rawValue: savedLang)
        {
            self.language = parsed
        } else {
            self.language = .en
        }
        self.fieldLink = DarkNightFieldLink(config: fieldConfig)

        // CLI で明示指定された場合のみ --demo / --autoplay / --play を反映（通常起動は完全静止）
        let args = CommandLine.arguments
        if args.contains("--demo") {
            engine.setDemoEnabled(true)
        }
        if args.contains("--autoplay") {
            engine.setStoryPlaying(true, nowSec: 0)
        }
        if args.contains("--play") {
            shell.selectStage(.play, openLeftPeek: false)
        }
        if let envToken = ProcessInfo.processInfo.environment["DARK_NIGHT_VISION_TOKEN"]?
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !envToken.isEmpty
        {
            self.visionProSyncToken = envToken
            _ = engine.setDnvpSecret(envToken)
        }

        syncPublishedEngineState()
        wireFieldLinkCallbacks()
        wireLnxCallbacks()
    }

    deinit {
        if udpSocketFD >= 0 {
            close(udpSocketFD)
        }
    }

    public func start() {
        Self.activeInstanceForTermination = self
        didCompleteShutdown = false
        let modeDesc = fieldLink.config.pinnedTarget?.canonical ?? "auto(presence.List)"
        appendLog("boot: DarkNight ready in static Compose standby (field \(modeDesc))")
        fieldLink.start()
        lnxLink.start()
    }

    public func stop() {
        Task {
            await self.stopAndWait()
        }
    }

    /// `NSApplicationDelegate.applicationShouldTerminate` から呼ばれ、全パッド LED 消灯と `lnx` / `field` 切断完了まで待機する。
    public func stopAndWait() async {
        guard !didCompleteShutdown else { return }
        didCompleteShutdown = true
        if Self.activeInstanceForTermination === self {
            Self.activeInstanceForTermination = nil
        }
        async let lnxDone: Void = lnxLink.stopAndWait(timeoutMS: 350)
        async let fieldDone: Void = fieldLink.stop()
        _ = await (lnxDone, fieldDone)
    }

    public func elapsedSec() -> Double {
        Date().timeIntervalSince(bootDate)
    }

    public var edrMaxHeadroom: Double {
        Double(NSScreen.main?.maximumPotentialExtendedDynamicRangeColorComponentValue ?? 1.0)
    }

    // MARK: - Lnx Callbacks

    private func wireLnxCallbacks() {
        lnxLink.onLog = { [weak self] msg in
            self?.appendLog(msg)
        }
        lnxLink.onGearAttached = { [weak self] gearID in
            guard let self else { return }
            if gearID == DarkNightLnxLink.minilabGearID {
                self.engine.resetMiniLabSession()
                self.syncPublishedEngineState(flushHardwareLeds: false)
                let leds = self.engine.pullMiniLabLEDSysEx()
                let probes = self.engine.miniLabProbeBurst()
                self.lnxLink.sendFrames(gearID: gearID, frames: leds + probes, pacingMS: 8)
            } else if gearID == DarkNightLnxLink.lpd8GearID {
                self.lastSentLpd8LedSysex = nil
                self.syncHardwareGearLEDs()
            }
            self.objectWillChange.send()
        }
        lnxLink.onGearDetached = { [weak self] gearID in
            guard let self else { return }
            if gearID == DarkNightLnxLink.minilabGearID {
                self.engine.resetMiniLabSession()
                self.syncPublishedEngineState(flushHardwareLeds: false)
                self.fieldLink.publishVisionStateChanged()
            }
            self.objectWillChange.send()
        }
        lnxLink.onBuildQuiesceFrames = { [weak self] gearID in
            guard let self else { return [] }
            if gearID == DarkNightLnxLink.minilabGearID {
                let frames = self.engine.quiesceMiniLabSysEx()
                self.syncPublishedEngineState(flushHardwareLeds: false)
                self.fieldLink.publishVisionStateChanged()
                return frames
            } else if gearID == DarkNightLnxLink.lpd8GearID {
                var off = [UInt8](repeating: 0, count: 56)
                off[0] = 0xF0; off[1] = 0x47; off[2] = 0x7F; off[3] = 0x4C
                off[4] = 0x06; off[5] = 0x00; off[6] = 0x30; off[55] = 0xF7
                return [off]
            }
            return []
        }
        lnxLink.onRawMIDI = { [weak self] gearKind, bytes in
            guard let self else { return }
            self.processGearMIDIPacket(gearKind: gearKind, bytes: bytes)
        }
        lnxLink.onKnobInput = { [weak self] knob1Based, norm in
            self?.setKnob(knob1Based, value: norm)
        }
        lnxLink.onPadHit = { [weak self] pad0Based in
            guard let self else { return }
            switch pad0Based {
            case 0...3: self.selectCameraIndex(pad0Based)
            case 4: self.toggleBlackout()
            case 5: self.triggerFlash()
            case 6: self.sendCue("drop")
            case 7: self.releaseOverrides()
            default: break
            }
        }
    }

    // MARK: - Field Callbacks

    private func wireFieldLinkCallbacks() {
        fieldLink.onLog = { [weak self] msg in
            self?.appendLog(msg)
        }
        fieldLink.onConnectionChanged = { [weak self] in
            self?.objectWillChange.send()
        }
        fieldLink.currentVisionStateProvider = { [weak self] in
            guard let self else {
                return (
                    VisionOutboundState(
                        cameraRig: "wide",
                        ceiling: 3.625,
                        floor: 0.64,
                        density: 1.0,
                        accentMix: 0.35,
                        blackout: false,
                        released: true
                    ),
                    false,
                    false
                )
            }
            return (
                self.engine.outboundVisionState(),
                self.cameraManuallySelected,
                self.engine.hasLightingOverride
            )
        }
        fieldLink.onSoundOrPulseChanged = { [weak self] snapshot in
            guard let self else { return }
            let now = self.elapsedSec()
            self.engine.setFieldResonance(
                snapshot: snapshot,
                connected: self.fieldLink.connected,
                nowSec: now
            )
            if self.shell.workspaceStage == .compose {
                self.engine.advanceFrame(nowSec: now)
                self.ceilingOverviewRGB = self.engine.ceilingOverviewRGB112()
                self.renderRevision &+= 1
            }
            self.objectWillChange.send()
        }
        fieldLink.onExternalCue = { [weak self] cue in
            guard let self else { return }
            let now = self.elapsedSec()
            self.armTransientOverviewWindow(nowSec: now)
            self.engine.triggerFieldCue(kind: cue.kind, nowSec: now)
            if self.shell.workspaceStage == .compose {
                self.engine.advanceFrame(nowSec: now)
                self.ceilingOverviewRGB = self.engine.ceilingOverviewRGB112()
                self.renderRevision &+= 1
            }
            self.appendLog("field: received Cue #\(cue.seq) '\(cue.kind)' from \(cue.label ?? "peer")")
            self.objectWillChange.send()
        }
        fieldLink.onExternalCameraDirective = { [weak self] rig in
            guard let self else { return }
            if self.engine.setCameraRig(rig) {
                self.syncPublishedEngineState()
                self.appendLog("field: followed external vision.camera -> '\(rig)'")
            }
        }
        fieldLink.onExternalLightDirective = { [weak self] light in
            guard let self else {
                return VisionOutboundState(
                    cameraRig: "wide",
                    ceiling: 3.625,
                    floor: 0.64,
                    density: 1.0,
                    accentMix: 0.35,
                    blackout: false,
                    released: true
                )
            }
            let now = self.elapsedSec()
            if light.released {
                self.armTransientOverviewWindow(nowSec: now)
            }
            _ = self.engine.applyVisionLight(light, nowSec: now)
            self.syncPublishedEngineState()
            self.appendLog("field: followed external vision.light (blackout=\(light.blackout), released=\(light.released))")
            return self.engine.outboundVisionState()
        }
    }

    // MARK: - Spatial Instrument Controls

    public func setKnob(_ index1Based: Int, value: Double) {
        let clamped = min(max(value, 0.0), 1.0)
        engine.setKnob(index1Based, normalized: clamped)
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
    }

    public func selectCameraIndex(_ index: Int) {
        cameraManuallySelected = true
        engine.setActiveCameraIndex(index)
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
    }

    public func selectCameraRig(_ rig: String) {
        cameraManuallySelected = true
        if engine.setCameraRig(rig) {
            syncPublishedEngineState()
            fieldLink.publishVisionStateChanged()
        }
    }

    public func cycleNextCamera() {
        let next = (activeCameraIndex + 1) % max(engine.cameraCount, 1)
        selectCameraIndex(next)
    }

    public func selectPattern(_ index: Int?) {
        engine.selectPattern(index)
        syncPublishedEngineState()
    }

    public func stepPattern(delta: Int) {
        let count = engine.patternCount
        guard count > 0 else { return }
        let cur = activePatternIndex < 0 ? 0 : activePatternIndex
        let next = (cur + delta + count) % count
        selectPattern(next)
    }

    public func toggleBlackout() {
        engine.setBlackout(!engine.isBlackout)
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
    }

    public func triggerFlash() {
        flashSeq &+= 1
        let now = elapsedSec()
        armTransientOverviewWindow(nowSec: now)
        engine.triggerFlash(nowSec: now)
        syncPublishedEngineState()
    }

    public func releaseOverrides() {
        let now = elapsedSec()
        armTransientOverviewWindow(nowSec: now)
        engine.releaseOverrides(nowSec: now)
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
    }

    public func sendCue(_ kind: String) {
        let now = elapsedSec()
        armTransientOverviewWindow(nowSec: now)
        engine.triggerFieldCue(kind: kind, nowSec: now)
        syncPublishedEngineState()
        fieldLink.sendCue(kind)
    }

    public func toggleDemo() {
        engine.setDemoEnabled(!engine.isDemoEnabled)
        syncPublishedEngineState()
        appendLog("demo: standalone 124 BPM test pulse \(isDemoEnabled ? "ON" : "OFF")")
    }

    public func toggleStory() {
        engine.setStoryPlaying(!engine.isStoryPlaying, nowSec: elapsedSec())
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
        appendLog("story: showcase_32s \(isStoryPlaying ? "playing" : "paused")")
    }

    public func rewindStory() {
        engine.rewindStory(nowSec: elapsedSec())
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
        appendLog("story: rewound to 0.0s")
    }

    public func captureStillPNG() {
        guard let renderer = metalRenderer else {
            appendLog("produce: Metal renderer unavailable")
            return
        }
        let now = elapsedSec()
        engine.setFieldResonance(snapshot: fieldLink.ssot, connected: fieldLink.connected, nowSec: now)
        engine.advanceFrame(nowSec: now)
        guard let buffers = engine.fillCameraBuffers(aspect: 16.0 / 9.0) else { return }

        let baseDir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime]
        let stamp = formatter.string(from: Date()).replacingOccurrences(of: ":", with: "-")
        let outURL = baseDir
            .appendingPathComponent("DarkNight/Captures", isDirectory: true)
            .appendingPathComponent("darknight-\(stamp).png")

        do {
            try renderer.capturePNG(to: outURL, width: 1920, height: 1080, buffers: buffers)
            lastCapturedStillURL = outURL
            appendLog("produce: saved 1920x1080 PNG -> \(outURL.path)")
        } catch {
            appendLog("produce: PNG capture error (\(error.localizedDescription))")
        }
    }

    public func stepAndSampleBuffers(aspect: Float) -> CameraGpuBuffers? {
        let now = elapsedSec()
        engine.setFieldResonance(snapshot: fieldLink.ssot, connected: fieldLink.connected, nowSec: now)
        engine.advanceFrame(nowSec: now)
        syncPublishedEngineState(advanceComposeFrame: false)
        if visionProStreamingEnabled {
            emitDNVP()
        }
        return engine.fillCameraBuffers(aspect: aspect)
    }

    /// `Compose` ステージ表示中の空間俯瞰時間進行（Flash / Cue / ReleaseOverrides 0.35s 減衰・動的共鳴・Demo / Story 進行）。
    public func tickComposeOverview(atSec: Double? = nil) {
        let now = atSec ?? elapsedSec()
        engine.setFieldResonance(snapshot: fieldLink.ssot, connected: fieldLink.connected, nowSec: now)
        engine.advanceFrame(nowSec: now)
        syncPublishedEngineState(advanceComposeFrame: false)
    }

    /// `Compose` ステージ上でアニメーション進行が必要な状態（Story / Demo / Field 音楽信号 / Flash・Cue・Release 減衰中）かを返す。
    public func isComposeMotionActive(nowSec: Double? = nil) -> Bool {
        let now = nowSec ?? elapsedSec()
        let hasLiveFieldMusic = fieldLink.connected && fieldLink.ssot.hasMusicalSignal
        let hasVisibleMotion = isDemoEnabled || hasLiveFieldMusic || now <= transientOverviewUntilSec
        return isStoryPlaying || (!isBlackout && hasVisibleMotion)
    }

    /// 20Hz タイマー用エントリ: 静止待機中（Story OFF・Demo OFF・Field 音楽信号なし・Flash/Cue/Release 減衰完了後）は
    /// FFI 呼び出しも `@Published` 更新も一切行わず、ウィンドウ再評価を 0 回に保つ。
    public func tickComposeOverviewIfActive(nowSec: Double? = nil) {
        let now = nowSec ?? elapsedSec()
        guard isComposeMotionActive(nowSec: now) else {
            return
        }
        tickComposeOverview(atSec: now)
    }

    private func armTransientOverviewWindow(nowSec: Double, durationSec: Double = 2.5) {
        transientOverviewUntilSec = max(transientOverviewUntilSec, nowSec + durationSec)
    }

    public func makeComposeFlowInput() -> ComposeFlowInput {
        ComposeFlowInput(
            ceilingPct: Int((knobValues[0] * 100.0).rounded()),
            densityPct: Int((knobValues[1] * 100.0).rounded()),
            accentPct: Int((knobValues[2] * 100.0).rounded()),
            floorPct: Int((knobValues[3] * 100.0).rounded()),
            patternTitle: activePatternTitle,
            cameraRig: activeCameraRig,
            blackout: isBlackout,
            released: !hasLightingOverride,
            fieldTarget: fieldLink.config.target.canonical,
            fieldScope: fieldLink.config.target.scope,
            fieldConnected: fieldLink.connected,
            ssot: fieldLink.ssot,
            selectedNode: selectedComposeNode
        )
    }

    private func syncPublishedEngineState(flushHardwareLeds: Bool = true, advanceComposeFrame: Bool = true) {
        let stageHasMetalLoop = (shell.workspaceStage == .play || shell.workspaceStage == .edit)
        if advanceComposeFrame, !stageHasMetalLoop {
            let now = elapsedSec()
            engine.setFieldResonance(snapshot: fieldLink.ssot, connected: fieldLink.connected, nowSec: now)
            engine.advanceFrame(nowSec: now)
        }

        var nextVals = [Double](repeating: 0, count: 8)
        var nextOver = [Bool](repeating: false, count: 8)
        for i in 0..<8 {
            nextVals[i] = engine.effectiveKnob(i + 1)
            nextOver[i] = engine.isKnobOverridden(i + 1)
        }
        if knobValues != nextVals { knobValues = nextVals }
        if knobOverridden != nextOver { knobOverridden = nextOver }

        let camIdx = engine.activeCameraIndex
        let camRig = engine.activeCameraRig
        if activeCameraIndex != camIdx { activeCameraIndex = camIdx }
        if activeCameraRig != camRig { activeCameraRig = camRig }

        let patIdx = engine.activePatternIndex
        let patTitle = engine.activePatternTitle
        if activePatternIndex != patIdx { activePatternIndex = patIdx }
        if activePatternTitle != patTitle { activePatternTitle = patTitle }

        let bo = engine.isBlackout
        if isBlackout != bo { isBlackout = bo }
        let lo = engine.hasLightingOverride
        if hasLightingOverride != lo { hasLightingOverride = lo }
        let sp = engine.isStoryPlaying
        if isStoryPlaying != sp { isStoryPlaying = sp }
        let dm = engine.isDemoEnabled
        if isDemoEnabled != dm { isDemoEnabled = dm }

        let ledBytes = engine.padLEDBytes()
        if ledBytes != lastPadLEDBytes {
            lastPadLEDBytes = ledBytes
            var colors: [Color] = []
            colors.reserveCapacity(8)
            for p in 0..<8 {
                let r = Double(ledBytes[p * 3]) / 255.0
                let g = Double(ledBytes[p * 3 + 1]) / 255.0
                let b = Double(ledBytes[p * 3 + 2]) / 255.0
                colors.append(Color(red: r, green: g, blue: b))
            }
            padLEDColors = colors
        }

        let nextOverview = engine.ceilingOverviewRGB112()
        if ceilingOverviewRGB != nextOverview {
            ceilingOverviewRGB = nextOverview
        }
        renderRevision &+= 1
        syncMiniLabConsoleTelemetry()
        if flushHardwareLeds {
            syncHardwareGearLEDs()
        }
    }

    private func syncMiniLabConsoleTelemetry() {
        var next = miniLabConsole
        next.applyEngineTelemetry(engine.miniLabTelemetry())
        if miniLabConsole != next {
            miniLabConsole = next
        }
    }

    // MARK: - Arturia MiniLab mkII Virtual & Hardware Unified Controls

    public func processGearMIDIPacket(gearKind: NightEngineBridge.GearKind, bytes: [UInt8]) {
        let now = elapsedSec()
        let outcome = engine.ingestGearMIDI(
            gearKind: gearKind,
            bytes: bytes,
            nowSec: now
        )
        if outcome.cameraSelected {
            cameraManuallySelected = true
        }
        if outcome.transientEnvelopeStarted || outcome.cueTriggered {
            // KeyOn Flash / Pad Flash / ReleaseOverrides / Cue の時間減衰がある操作のみ Compose 減衰窓を開く
            armTransientOverviewWindow(nowSec: now)
        }
        if outcome.surfaceChanged || outcome.patternChanged {
            syncPublishedEngineState(flushHardwareLeds: !outcome.reprobeMiniLab)
            if outcome.surfaceChanged {
                fieldLink.publishVisionStateChanged()
            }
        } else {
            // KeyOff や微小なテレメトリ変化もコンソール表示へ反映
            syncMiniLabConsoleTelemetry()
        }
        if outcome.cueTriggered {
            fieldLink.sendCue("drop")
        }
        if outcome.reprobeMiniLab {
            let leds = engine.pullMiniLabLEDSysEx()
            let probes = engine.miniLabProbeBurst()
            lnxLink.sendFrames(
                gearID: DarkNightLnxLink.minilabGearID,
                frames: leds + probes,
                pacingMS: 8
            )
        }
    }

    public func pressVirtualMiniLabKey(_ midiNote: UInt8, velocity: UInt8 = 108) {
        // 仮想操作は物理 MIDI パーサー (MiniLabVm.decode_packet) を経由せず、正規化イベント層 (Cushion ②) へ直接合流させる
        let now = elapsedSec()
        armTransientOverviewWindow(nowSec: now)
        engine.setVirtualKey(note: midiNote, velocity: max(velocity & 0x7F, 1), pressed: true, nowSec: now)
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
    }

    public func releaseVirtualMiniLabKey(_ midiNote: UInt8) {
        engine.setVirtualKey(note: midiNote, velocity: 0, pressed: false, nowSec: elapsedSec())
        syncMiniLabConsoleTelemetry()
    }

    public func setVirtualPitchBend(_ bipolar: Double) {
        let now = elapsedSec()
        let clamped = min(max(bipolar, -1.0), 1.0)
        engine.setVirtualPitchBend(clamped, nowSec: now)
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
    }

    public func setVirtualModStrip(_ unit: Double) {
        engine.setVirtualModStrip(unit, nowSec: elapsedSec())
        syncPublishedEngineState()
        fieldLink.publishVisionStateChanged()
    }

    public func nudgeMiniLabEncoder(index0Based: Int, deltaTicks: Int) {
        guard deltaTicks != 0, (0..<16).contains(index0Based) else { return }
        let targetKnob1Based: Int
        let stepPerTick: Double
        if index0Based < 8 {
            if miniLabConsole.shiftHeld, index0Based == 0 {
                targetKnob1Based = 8
            } else {
                targetKnob1Based = index0Based + 1
            }
            stepPerTick = 0.015
        } else {
            if miniLabConsole.shiftHeld, index0Based == 8 {
                targetKnob1Based = 7
                stepPerTick = 0.015
            } else {
                targetKnob1Based = (index0Based - 8) + 1
                stepPerTick = 0.005
            }
        }
        let current = engine.effectiveKnob(targetKnob1Based)
        setKnob(targetKnob1Based, value: current + Double(deltaTicks) * stepPerTick)
    }

    public func triggerMiniLabEncoderPush(index0Based: Int) {
        switch index0Based {
        case 0: releaseOverrides()
        case 8: stepPattern(delta: 1)
        default: break
        }
    }

    public func triggerMiniLabPad(slot0To7: Int) {
        guard (0..<8).contains(slot0To7) else { return }
        if miniLabConsole.padBank2Active {
            selectPattern(slot0To7)
        } else {
            switch slot0To7 {
            case 0...3: selectCameraIndex(slot0To7)
            case 4: toggleBlackout()
            case 5: triggerFlash()
            case 6: sendCue("drop")
            case 7: releaseOverrides()
            default: break
            }
        }
    }

    private func syncHardwareGearLEDs() {
        if lnxLink.minilabLeased {
            let diff = engine.pullMiniLabLEDSysEx()
            if !diff.isEmpty {
                lnxLink.sendFrames(gearID: DarkNightLnxLink.minilabGearID, frames: diff)
            }
        }
        if lnxLink.lpd8Leased, let sysex = engine.buildLpd8LEDSysEx(), sysex != lastSentLpd8LedSysex {
            lastSentLpd8LedSysex = sysex
            lnxLink.sendFrames(gearID: DarkNightLnxLink.lpd8GearID, frames: [sysex])
        }
    }

    private func emitDNVP() {
        let trimmedToken = visionProSyncToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (16...256).contains(trimmedToken.utf8.count) else { return }
        dnvpSeq &+= 1
        guard let packet = engine.encodeDNVP(seq: dnvpSeq, flashSeq: flashSeq) else { return }
        if udpSocketFD < 0 {
            udpSocketFD = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
        }
        guard udpSocketFD >= 0 else { return }
        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = visionProTargetPort.bigEndian
        _ = visionProTargetHost.withCString { inet_pton(AF_INET, $0, &addr.sin_addr) }
        packet.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            withUnsafePointer(to: &addr) { ptr in
                ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                    _ = sendto(udpSocketFD, base, packet.count, 0, sa, socklen_t(MemoryLayout<sockaddr_in>.size))
                }
            }
        }
    }

    public func appendLog(_ line: String) {
        let df = DateFormatter()
        df.dateFormat = "HH:mm:ss"
        let entry = "[\(df.string(from: Date()))] \(line)"
        logs.append(entry)
        if logs.count > 200 {
            logs.removeFirst(logs.count - 200)
        }
    }
}
