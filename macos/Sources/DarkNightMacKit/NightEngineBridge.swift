// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-004)
// Rust night-ffi (libnight_ffi.a) の安全な Swift ブリッジ

import CNightFFI
import Foundation

public struct CameraGpuBuffers: Equatable, Sendable {
    public let uniforms: [UInt8]
    public let rig: [UInt8]
}

public struct SpatialKnobDescriptor: Identifiable, Equatable, Sendable {
    public let index1Based: Int
    public let key: String
    public var id: Int { index1Based }

    public func localizedTitle(in language: AppLanguage) -> String {
        switch index1Based {
        case 1: return language.text("Ceiling Intensity", "天井グリッド輝度", "Deckenintensität")
        case 2: return language.text("Grid Density", "グリッド点灯密度", "Rasterdichte")
        case 3: return language.text("Accent Mix", "アクセント混色", "Akzent-Mix")
        case 4: return language.text("Floor Reflection", "床面反射・霧", "Bodenreflexion")
        case 5: return language.text("Color Temp", "色温度 (Kelvin)", "Farbtemperatur")
        case 6: return language.text("Camera Orbit", "カメラ周回", "Kamera-Orbit")
        case 7: return language.text("Resonance Gain", "共鳴ブレンド", "Resonanz-Gain")
        case 8: return language.text("Master Dimmer", "マスターディマー", "Master-Dimmer")
        default: return "K\(index1Based)"
        }
    }

    public static let all: [SpatialKnobDescriptor] = [
        .init(index1Based: 1, key: "ceiling"),
        .init(index1Based: 2, key: "density"),
        .init(index1Based: 3, key: "accent"),
        .init(index1Based: 4, key: "floor"),
        .init(index1Based: 5, key: "kelvin"),
        .init(index1Based: 6, key: "orbit"),
        .init(index1Based: 7, key: "resonance"),
        .init(index1Based: 8, key: "dimmer"),
    ]
}

public final class NightEngineBridge {
    public static let cameraRigs: [String] = ["wide", "crowd", "stage", "orbit"]
    public static let bundledPatterns: [String] = [
        "01_bunker_breathe",
        "02_tunnel_chase",
        "03_radial_ripple",
        "04_spectrum_matrix",
        "05_ember_awakening",
        "06_cyber_scanlines",
        "07_rain_caustics",
        "08_laser_cathedral",
    ]

    private let ptr: OpaquePointer

    public init() {
        guard let raw = night_engine_new_standby() else {
            fatalError("night_engine_new_standby returned null")
        }
        self.ptr = raw
    }

    deinit {
        night_engine_free(ptr)
    }

    public var patternCount: Int {
        Int(night_engine_pattern_count(ptr))
    }

    /// `-1` は Origin Bypass、`0..<8` は同梱 Luau パターン
    public var activePatternIndex: Int {
        Int(night_engine_active_pattern_index(ptr))
    }

    public var activePatternTitle: String {
        let idx = activePatternIndex
        if idx >= 0 && idx < Self.bundledPatterns.count {
            return Self.bundledPatterns[idx]
        }
        return "origin_bypass"
    }

    public func selectPattern(_ index: Int?) {
        night_engine_select_pattern(ptr, Int32(index ?? -1))
    }

    public var cameraCount: Int {
        Int(night_engine_camera_count(ptr))
    }

    public var activeCameraIndex: Int {
        Int(night_engine_active_camera_index(ptr))
    }

    public var activeCameraRig: String {
        let idx = min(max(activeCameraIndex, 0), Self.cameraRigs.count - 1)
        return Self.cameraRigs[idx]
    }

    public func setActiveCameraIndex(_ index: Int) {
        night_engine_set_active_camera(ptr, Int32(index))
    }

    @discardableResult
    public func setCameraRig(_ rig: String) -> Bool {
        let trimmed = rig.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let mapped: Int? = switch trimmed {
        case "wide": 0
        case "crowd", "low-grid": 1
        case "stage", "silhouette": 2
        case "orbit", "closeup": 3
        default: nil
        }
        guard let idx = mapped else { return false }
        setActiveCameraIndex(idx)
        return true
    }

    public var isBlackout: Bool {
        night_engine_is_blackout(ptr)
    }

    public func setBlackout(_ blackout: Bool) {
        night_engine_set_blackout(ptr, blackout)
    }

    public var isStoryPlaying: Bool {
        night_engine_is_story_playing(ptr)
    }

    public func setStoryPlaying(_ playing: Bool, nowSec: Double) {
        night_engine_set_story_playing(ptr, playing, nowSec)
    }

    public func rewindStory(nowSec: Double) {
        night_engine_rewind_story(ptr, nowSec)
    }

    public func storyPositionSec(nowSec: Double) -> Double {
        Double(night_engine_story_position_sec(ptr, nowSec))
    }

    public var storyDurationSec: Double {
        Double(night_engine_story_duration_sec(ptr))
    }

    public var isDemoEnabled: Bool {
        night_engine_is_demo_enabled(ptr)
    }

    public func setDemoEnabled(_ enabled: Bool) {
        night_engine_set_demo_enabled(ptr, enabled)
    }

    public func setKnob(_ index1Based: Int, normalized: Double) {
        night_engine_set_knob(ptr, Int32(index1Based), Float(min(max(normalized, 0.0), 1.0)))
    }

    public func effectiveKnob(_ index1Based: Int) -> Double {
        Double(night_engine_effective_knob(ptr, Int32(index1Based)))
    }

    public func isKnobOverridden(_ index1Based: Int) -> Bool {
        night_engine_is_knob_overridden(ptr, Int32(index1Based))
    }

    public var hasLightingOverride: Bool {
        night_engine_has_lighting_override(ptr)
    }

    public func triggerFlash(nowSec: Double) {
        night_engine_trigger_flash(ptr, nowSec)
    }

    public func releaseOverrides(nowSec: Double) {
        night_engine_set_blackout(ptr, false)
        night_engine_release_overrides(ptr, nowSec)
    }

    public func setFieldResonance(snapshot: FieldSSOTSnapshot, connected: Bool, nowSec: Double) {
        let active = connected && snapshot.hasMusicalSignal
        let pulse = snapshot.pulse
        night_engine_set_field_resonance(
            ptr,
            active,
            snapshot.synthesizedEnergyRMS,
            snapshot.synthesizedEnergyPeak,
            pulse?.bpm ?? 0.0,
            pulse?.bpm != nil,
            pulse?.playing ?? false,
            pulse?.storyBeat ?? 0.0,
            pulse?.storyBeat != nil,
            nowSec
        )
    }

    public func triggerFieldCue(kind: String, nowSec: Double) {
        let bytes = Array(kind.utf8)
        bytes.withUnsafeBufferPointer { buf in
            night_engine_trigger_field_cue(ptr, buf.baseAddress, buf.count, nowSec)
        }
    }

    @discardableResult
    public func applyVisionLight(_ light: FieldVisionLight, nowSec: Double) -> Bool {
        night_engine_apply_vision_light(
            ptr,
            light.ceiling ?? 0.0,
            light.ceiling != nil,
            light.floor ?? 0.0,
            light.floor != nil,
            light.density ?? 0.0,
            light.density != nil,
            light.accentMix ?? 0.0,
            light.accentMix != nil,
            light.blackout,
            light.released,
            nowSec
        )
    }

    public func outboundVisionState() -> VisionOutboundState {
        let k1 = effectiveKnob(1)
        let k2 = effectiveKnob(2)
        let k3 = effectiveKnob(3)
        let k4 = effectiveKnob(4)
        let dimmer = isBlackout ? 0.0 : effectiveKnob(8)
        let pb = miniLabTelemetry().pitchBendBipolar
        let pitchActive = pb.isFinite && abs(pb) > 1e-4
        let tension = MiniLabConsoleState.pitchTensionScale(pb)
        let ceiling = (k1 * 4.5 + 0.25) * dimmer * tension
        let floor = k4 * dimmer
        return VisionOutboundState(
            cameraRig: activeCameraRig,
            ceiling: ceiling,
            floor: floor,
            density: k2,
            accentMix: k3,
            blackout: isBlackout,
            released: !hasLightingOverride && !pitchActive
        )
    }

    public func advanceFrame(nowSec: Double) {
        night_engine_advance_frame(ptr, nowSec)
    }

    public func fillCameraBuffers(aspect: Float) -> CameraGpuBuffers? {
        var uniforms = [UInt8](repeating: 0, count: 256)
        var rig = [UInt8](repeating: 0, count: 2816)
        let ok = uniforms.withUnsafeMutableBufferPointer { uPtr in
            rig.withUnsafeMutableBufferPointer { rPtr in
                night_engine_fill_camera_buffers(ptr, aspect, uPtr.baseAddress, rPtr.baseAddress)
            }
        }
        guard ok else { return nil }
        return CameraGpuBuffers(uniforms: uniforms, rig: rig)
    }

    public func padLEDBytes() -> [UInt8] {
        var rgb = [UInt8](repeating: 0, count: 24)
        _ = rgb.withUnsafeMutableBufferPointer { ptr in
            night_engine_fill_pad_leds(self.ptr, ptr.baseAddress)
        }
        return rgb
    }

    public static let dnvpPacketBytes = 72
    public static let dnvpSignedPacketBytes = 88

    @discardableResult
    public func setDnvpSecret(_ token: String) -> Bool {
        let trimmed = token.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            return night_engine_set_dnvp_secret(self.ptr, nil, 0)
        }
        let utf8 = Array(trimmed.utf8)
        return utf8.withUnsafeBufferPointer { buf in
            night_engine_set_dnvp_secret(self.ptr, buf.baseAddress, buf.count)
        }
    }

    public func encodeDNVP(seq: UInt64, flashSeq: UInt8) -> Data? {
        var buf = [UInt8](repeating: 0, count: Self.dnvpSignedPacketBytes)
        let written = buf.withUnsafeMutableBufferPointer { ptr in
            night_engine_encode_dnvp(self.ptr, seq, flashSeq, ptr.baseAddress, ptr.count)
        }
        guard written == Self.dnvpPacketBytes || written == Self.dnvpSignedPacketBytes else {
            return nil
        }
        return Data(buf.prefix(written))
    }

    public func ingestDNVP(_ data: Data, nowSec: Double) -> Bool {
        data.withUnsafeBytes { raw in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return false }
            return night_engine_ingest_dnvp(self.ptr, base, data.count, nowSec)
        }
    }

    // MARK: - Gear VM FFI (Arturia MiniLab mkII & AKAI LPD8 mk2)

    public enum GearKind: Int32, Sendable {
        case lpd8 = 0
        case minilab = 1
    }

    public struct GearIngestOutcome: Equatable, Sendable {
        public let rawMask: UInt32
        public var surfaceChanged: Bool { (rawMask & (1 << 0)) != 0 }
        public var cueTriggered: Bool { (rawMask & (1 << 1)) != 0 }
        public var patternChanged: Bool { (rawMask & (1 << 2)) != 0 }
        public var cameraSelected: Bool { (rawMask & (1 << 3)) != 0 }
        public var reprobeMiniLab: Bool { (rawMask & (1 << 4)) != 0 }
        public var transientEnvelopeStarted: Bool { (rawMask & (1 << 5)) != 0 }
    }

    public func resetMiniLabSession() {
        night_engine_minilab_reset_session(ptr)
    }

    public func setVirtualKey(note: UInt8, velocity: UInt8, pressed: Bool, nowSec: Double) {
        night_engine_minilab_set_virtual_key(ptr, note & 0x7F, velocity & 0x7F, pressed, nowSec)
    }

    public func setVirtualPitchBend(_ bipolar: Double, nowSec: Double) {
        let clamped = Float(min(max(bipolar, -1.0), 1.0))
        night_engine_minilab_set_virtual_pitch(ptr, clamped, nowSec)
    }

    public func setVirtualModStrip(_ normalized: Double, nowSec: Double) {
        let clamped = Float(min(max(normalized, 0.0), 1.0))
        night_engine_minilab_set_virtual_mod(ptr, clamped, nowSec)
    }

    public func miniLabProbeBurst() -> [[UInt8]] {
        var buf = [UInt8](repeating: 0, count: 2048)
        let written = buf.withUnsafeMutableBufferPointer { bPtr in
            night_engine_minilab_write_probe_burst(ptr, bPtr.baseAddress, bPtr.count)
        }
        return Self.unpackLengthPrefixedFrames(buf, written: written)
    }

    public func pullMiniLabLEDSysEx() -> [[UInt8]] {
        var buf = [UInt8](repeating: 0, count: 512)
        let written = buf.withUnsafeMutableBufferPointer { bPtr in
            night_engine_minilab_pull_led_sysex(ptr, bPtr.baseAddress, bPtr.count)
        }
        return Self.unpackLengthPrefixedFrames(buf, written: written)
    }

    public func quiesceMiniLabSysEx() -> [[UInt8]] {
        var buf = [UInt8](repeating: 0, count: 512)
        let written = buf.withUnsafeMutableBufferPointer { bPtr in
            night_engine_minilab_quiesce(ptr, bPtr.baseAddress, bPtr.count)
        }
        return Self.unpackLengthPrefixedFrames(buf, written: written)
    }

    public func buildLpd8LEDSysEx() -> [UInt8]? {
        var buf = [UInt8](repeating: 0, count: 56)
        let ok = buf.withUnsafeMutableBufferPointer { bPtr in
            night_engine_lpd8_build_led_sysex(ptr, bPtr.baseAddress)
        }
        return ok ? buf : nil
    }

    public func ingestGearMIDI(gearKind: GearKind, bytes: [UInt8], nowSec: Double) -> GearIngestOutcome {
        guard !bytes.isEmpty else { return GearIngestOutcome(rawMask: 0) }
        let mask = bytes.withUnsafeBufferPointer { bPtr in
            night_engine_ingest_gear_midi(ptr, gearKind.rawValue, bPtr.baseAddress, bPtr.count, nowSec)
        }
        return GearIngestOutcome(rawMask: mask)
    }

    public func miniLabTelemetry() -> MiniLabTelemetrySnapshot {
        var raw = NightMiniLabTelemetryC()
        guard night_engine_fill_minilab_telemetry(ptr, &raw) else {
            return MiniLabTelemetrySnapshot()
        }
        var held: Set<UInt8> = []
        withUnsafeBytes(of: raw.active_notes_bitmap) { bitmap in
            for byteIdx in 0..<min(bitmap.count, 16) {
                let b = bitmap[byteIdx]
                guard b != 0 else { continue }
                for bit in 0..<8 where (b & (1 << bit)) != 0 {
                    held.insert(UInt8(byteIdx * 8 + bit))
                }
            }
        }
        return MiniLabTelemetrySnapshot(
            pitchBendBipolar: Double(raw.pitch_bend),
            modStripUnit: Double(raw.mod_wheel),
            lastPadBank: Int(raw.last_pad_bank),
            lastActivePad: Int(raw.last_active_pad),
            bankEventSeq: raw.bank_event_seq,
            heldMidiNotes: held
        )
    }

    public static let ceilingOverviewCellCount = 112
    public static let ceilingOverviewByteCount = 336

    public func ceilingOverviewRGB112() -> [UInt8] {
        var rgb = [UInt8](repeating: 0, count: Self.ceilingOverviewByteCount)
        _ = rgb.withUnsafeMutableBufferPointer { bPtr in
            night_engine_fill_ceiling_overview_rgb(ptr, bPtr.baseAddress)
        }
        return rgb
    }

    private static func unpackLengthPrefixedFrames(_ buf: [UInt8], written: Int) -> [[UInt8]] {
        guard written > 0, written <= buf.count else { return [] }
        var out: [[UInt8]] = []
        var cursor = 0
        while cursor < written {
            let frameLen = Int(buf[cursor])
            cursor += 1
            guard frameLen > 0, cursor + frameLen <= written else { break }
            out.append(Array(buf[cursor..<(cursor + frameLen)]))
            cursor += frameLen
        }
        return out
    }
}
