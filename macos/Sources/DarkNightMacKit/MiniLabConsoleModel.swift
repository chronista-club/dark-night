// Action: mem_1CiTW5x8kkWUp2iakRwvLG
// Spec: docs/spec/13-minilab-gear-vm.md (REQ-MLAB-004)
// Arturia MiniLab mkII (Black Edition) downEdge コンソールの純粋状態機械・25鍵ジオメトリ・テレメトリ投影

import Foundation

public struct MiniLabTelemetrySnapshot: Equatable, Sendable {
    public var pitchBendBipolar: Double
    public var modStripUnit: Double
    public var lastPadBank: Int
    public var lastActivePad: Int
    public var bankEventSeq: UInt16
    public var heldMidiNotes: Set<UInt8>

    public init(
        pitchBendBipolar: Double = 0.0,
        modStripUnit: Double = 0.35,
        lastPadBank: Int = 0,
        lastActivePad: Int = -1,
        bankEventSeq: UInt16 = 0,
        heldMidiNotes: Set<UInt8> = []
    ) {
        self.pitchBendBipolar = pitchBendBipolar
        self.modStripUnit = modStripUnit
        self.lastPadBank = lastPadBank
        self.lastActivePad = lastActivePad
        self.bankEventSeq = bankEventSeq
        self.heldMidiNotes = heldMidiNotes
    }
}

public struct MiniLabConsoleState: Equatable, Sendable {
    public static let keyCount: Int = 25
    public static let whiteKeyCount: Int = 15
    public static let defaultBaseC3: Int = 48

    public var dockExpanded: Bool
    public var keybedExpanded: Bool
    public var fieldPreviewExpanded: Bool
    public var padBank2Active: Bool
    public var shiftHeld: Bool
    public var octaveOffset: Int
    public var pitchBendBipolar: Double
    public var modStripUnit: Double
    public var lastActivePad: Int
    public var heldMidiNotes: Set<UInt8>
    private var observedBankEventSeq: UInt16

    public init(
        dockExpanded: Bool = true,
        keybedExpanded: Bool = true,
        fieldPreviewExpanded: Bool = true,
        padBank2Active: Bool = false,
        shiftHeld: Bool = false,
        octaveOffset: Int = 0,
        pitchBendBipolar: Double = 0.0,
        modStripUnit: Double = 0.35,
        lastActivePad: Int = -1,
        heldMidiNotes: Set<UInt8> = []
    ) {
        self.dockExpanded = dockExpanded
        self.keybedExpanded = keybedExpanded
        self.fieldPreviewExpanded = fieldPreviewExpanded
        self.padBank2Active = padBank2Active
        self.shiftHeld = shiftHeld
        self.octaveOffset = min(max(octaveOffset, -2), 2)
        self.pitchBendBipolar = min(max(pitchBendBipolar, -1.0), 1.0)
        self.modStripUnit = min(max(modStripUnit, 0.0), 1.0)
        self.lastActivePad = lastActivePad
        self.heldMidiNotes = heldMidiNotes
        self.observedBankEventSeq = 0
    }

    public var baseMidiNote: UInt8 {
        let raw = Self.defaultBaseC3 + octaveOffset * 12
        return UInt8(min(max(raw, 0), 103))
    }

    public mutating func stepOctave(_ delta: Int) {
        octaveOffset = min(max(octaveOffset + delta, -2), 2)
    }

    public mutating func togglePadBank() {
        padBank2Active.toggle()
    }

    public mutating func toggleShift() {
        shiftHeld.toggle()
    }

    public mutating func toggleKeybed() {
        keybedExpanded.toggle()
    }

    public mutating func toggleFieldPreview() {
        fieldPreviewExpanded.toggle()
    }

    public mutating func toggleDock() {
        dockExpanded.toggle()
    }

    /// Rust `night_core::pitch_tension_scale` と同一の光量テンション倍率 (`-1.0 -> 0.14x`, `0.0 -> 1.0x`, `+1.0 -> 2.35x`)。
    public static func pitchTensionScale(_ pitchBendBipolar: Double) -> Double {
        guard pitchBendBipolar.isFinite else { return 1.0 }
        let b = min(max(pitchBendBipolar, -1.0), 1.0)
        if b >= 0.0 {
            return 1.0 + 1.35 * b
        } else {
            return max(1.0 + 0.86 * b, 0.14)
        }
    }

    public mutating func applyEngineTelemetry(_ telemetry: MiniLabTelemetrySnapshot) {
        let newlyPressed = telemetry.heldMidiNotes.subtracting(heldMidiNotes)
        pitchBendBipolar = min(max(telemetry.pitchBendBipolar, -1.0), 1.0)
        modStripUnit = min(max(telemetry.modStripUnit, 0.0), 1.0)
        lastActivePad = telemetry.lastActivePad
        heldMidiNotes = telemetry.heldMidiNotes
        if telemetry.bankEventSeq != observedBankEventSeq {
            observedBankEventSeq = telemetry.bankEventSeq
            padBank2Active = (telemetry.lastPadBank == 1)
        }
        // 実機側の Oct - / Oct + 操作後に現在の 25鍵表示窓 [base, base+24] 外のノートが押された場合、そのノートが収まるオクターブ (-2..+2) へ自動追従する
        if let targetNote = newlyPressed.sorted().first {
            let low = Int(baseMidiNote)
            let high = low + (Self.keyCount - 1)
            let n = Int(targetNote)
            if n < low {
                let delta = Int(floor(Double(n - Self.defaultBaseC3) / 12.0))
                octaveOffset = min(max(delta, -2), 2)
            } else if n > high {
                let delta = Int(ceil(Double(n - (Self.defaultBaseC3 + Self.keyCount - 1)) / 12.0))
                octaveOffset = min(max(delta, -2), 2)
            }
        }
    }

    public static func isBlackKey(offsetIn25: Int) -> Bool {
        let semitone = ((offsetIn25 % 12) + 12) % 12
        return semitone == 1 || semitone == 3 || semitone == 6 || semitone == 8 || semitone == 10
    }

    /// 0..<25 内の黒鍵が左側から何番目の白鍵境界（`0..<14` の間）に乗るかを返す。白鍵なら `nil`。
    public static func blackKeyLeftWhiteIndex(offsetIn25: Int) -> Int? {
        guard isBlackKey(offsetIn25: offsetIn25) else { return nil }
        var whitesBefore = 0
        for i in 0..<offsetIn25 where !isBlackKey(offsetIn25: i) {
            whitesBefore += 1
        }
        return max(whitesBefore - 1, 0)
    }

    public static func midiNoteName(_ note: UInt8) -> String {
        let names = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
        let semitone = Int(note) % 12
        let octave = Int(note) / 12 - 1
        return "\(names[semitone])\(octave)"
    }
}
