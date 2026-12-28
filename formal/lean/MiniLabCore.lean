-- Action: mem_1CiTQercLpu5Vex4Qt4WcC
-- Spec: docs/spec/13-minilab-gear-vm.md (REQ-MLAB-002)
-- Arturia MiniLab mkII Gear VM の純粋構造モデル（ゼロ公理・構成的証明）。
-- 1. Pad LED SysEx フレーム (F0 00 20 6B 7F 42 02 00 10 7n cc F7) の MIDI 1.0 7-bit 境界安全性と単射性 (+ 反例定理)
-- 2. 論理 RGB -> MiniLab 離散 8 色パレット量子化の全射性・暗転閾値
-- 3. Relative #1 (64基準) エンコーダ復号の反対称性・クランプ境界保証 (+ 誤実装ジャンプ反例定理)

namespace MiniLabCore

/-- Arturia MiniLab mkII パッド LED の離散 8 色パレット -/
inductive MiniLabLedColor where
  | off
  | red
  | green
  | yellow
  | blue
  | magenta
  | cyan
  | white
  deriving DecidableEq, Repr

/-- 実機 Working Memory `param = 0x10` が受理する色コード -/
def MiniLabLedColor.toByte : MiniLabLedColor → Nat
  | .off     => 0x00
  | .red     => 0x01
  | .green   => 0x04
  | .yellow  => 0x05
  | .blue    => 0x10
  | .magenta => 0x11
  | .cyan    => 0x14
  | .white   => 0x7F

theorem colorByte_lt_128 (c : MiniLabLedColor) : c.toByte < 128 := by
  cases c <;> decide

#print axioms colorByte_lt_128

theorem colorByte_injective (c1 c2 : MiniLabLedColor)
    (h : c1.toByte = c2.toByte) : c1 = c2 := by
  cases c1 <;> cases c2 <;> first
    | rfl
    | (exfalso; revert h; decide)

#print axioms colorByte_injective

/-- パッド番号 `0..15` (Bank 1 = `0..7`, Bank 2 = `8..15`) から SysEx control ID `0x70..0x7F` への写像 -/
def padControlId (padIdx : Fin 16) : Nat :=
  0x70 + padIdx.val

theorem padControlId_in_7bit_range (padIdx : Fin 16) :
    0x70 ≤ padControlId padIdx ∧ padControlId padIdx ≤ 0x7F ∧ padControlId padIdx < 128 := by
  refine ⟨Nat.le_add_right 0x70 padIdx.val, ?_, ?_⟩
  · exact Nat.add_le_add_left (Nat.le_of_lt_succ padIdx.isLt) 0x70
  · exact Nat.add_lt_add_left padIdx.isLt 0x70

#print axioms padControlId_in_7bit_range

theorem zeroAdd : ∀ (n : Nat), 0 + n = n
  | 0     => rfl
  | n + 1 => congrArg Nat.succ (zeroAdd n)

#print axioms zeroAdd

theorem succAdd : ∀ (k n : Nat), (k + 1) + n = (k + n) + 1
  | _, 0     => rfl
  | k, n + 1 => congrArg Nat.succ (succAdd k n)

#print axioms succAdd

theorem addLeftCancel : ∀ (k a b : Nat), k + a = k + b → a = b
  | 0,     a, b, h => Eq.trans (Eq.symm (zeroAdd a)) (Eq.trans h (zeroAdd b))
  | k + 1, a, b, h =>
      have hSucc : (k + a) + 1 = (k + b) + 1 :=
        Eq.trans (Eq.symm (succAdd k a)) (Eq.trans h (succAdd k b))
      addLeftCancel k a b (Nat.succ.inj hSucc)

#print axioms addLeftCancel

theorem padControlId_injective (p1 p2 : Fin 16)
    (h : padControlId p1 = padControlId p2) : p1 = p2 :=
  Fin.eq_of_val_eq (addLeftCancel 0x70 p1.val p2.val h)

#print axioms padControlId_injective

/-- MIDI 1.0 SysEx フレーム正当性述語: 先頭 `0xF0`、末尾 `0xF7`、内部データバイトすべて `< 128` -/
def AllDataBytes7Bit : List Nat → Prop
  | []      => True
  | b :: bs => b < 128 ∧ AllDataBytes7Bit bs

def ValidMidiSysex : List Nat → Prop
  | [] => False
  | head :: tail =>
      head = 0xF0 ∧
      match tail.reverse with
      | [] => False
      | last :: revPayload => last = 0xF7 ∧ AllDataBytes7Bit revPayload

/-- 正規の Arturia MiniLab mkII Pad LED SysEx エンコーダ (12 bytes) -/
def encodePadLedSysex (padIdx : Fin 16) (color : MiniLabLedColor) : List Nat :=
  [0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x10, padControlId padIdx, color.toByte, 0xF7]

theorem encodePadLedSysex_length (padIdx : Fin 16) (color : MiniLabLedColor) :
    (encodePadLedSysex padIdx color).length = 12 := by
  rfl

#print axioms encodePadLedSysex_length

theorem encodePadLedSysex_valid_midi_sysex (padIdx : Fin 16) (color : MiniLabLedColor) :
    ValidMidiSysex (encodePadLedSysex padIdx color) := by
  have hPad : padControlId padIdx < 128 := (padControlId_in_7bit_range padIdx).2.2
  have hCol : color.toByte < 128 := colorByte_lt_128 color
  exact ⟨
    rfl,
    rfl,
    hCol,
    hPad,
    by decide,
    by decide,
    by decide,
    by decide,
    by decide,
    by decide,
    by decide,
    by decide,
    trivial
  ⟩

#print axioms encodePadLedSysex_valid_midi_sysex

private def listNthOrZero : List Nat → Nat → Nat
  | [],      _     => 0
  | x :: _,  0     => x
  | _ :: xs, n + 1 => listNthOrZero xs n

theorem encodePadLedSysex_injective (p1 p2 : Fin 16) (c1 c2 : MiniLabLedColor)
    (h : encodePadLedSysex p1 c1 = encodePadLedSysex p2 c2) :
    p1 = p2 ∧ c1 = c2 := by
  have hPad : padControlId p1 = padControlId p2 :=
    congrArg (fun xs => listNthOrZero xs 9) h
  have hCol : c1.toByte = c2.toByte :=
    congrArg (fun xs => listNthOrZero xs 10) h
  exact ⟨padControlId_injective p1 p2 hPad, colorByte_injective c1 c2 hCol⟩

#print axioms encodePadLedSysex_injective

/-- 誤実装モデル: 8-bit 輝度値 (0..255) を量子化せずそのまま SysEx ペイロードへ流す実装 -/
def naiveRawBytePadSysex (padIdx : Fin 16) (rawByte : Nat) : List Nat :=
  [0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x10, padControlId padIdx, rawByte, 0xF7]

/-- 反例定理 (Negative Theorem): 量子化を省略すると `rawByte = 255` で MIDI 1.0 7-bit SysEx 規約が破綻する -/
theorem naiveRawBytePadSysex_violates_7bit (padIdx : Fin 16) :
    ¬ ValidMidiSysex (naiveRawBytePadSysex padIdx 255) := by
  intro hValid
  have hlt : 255 < 128 := hValid.2.2.1
  exact absurd hlt (by decide)

#print axioms naiveRawBytePadSysex_violates_7bit

/-- 論理 8-bit RGB (`crates/night-core/src/minilab_vm.rs::quantize_rgb_to_minilab` と完全同一の整数判定式) -/
def max3 (a b c : Nat) : Nat :=
  Nat.max a (Nat.max b c)

def quantizeRgbToMiniLab (r g b : Nat) : MiniLabLedColor :=
  let peak := max3 r g b
  match decide (peak < 24) with
  | true => .off
  | false =>
      let rOn := decide (r * 5 ≥ peak * 3)
      let gOn := decide (g * 5 ≥ peak * 3)
      let bOn := decide (b * 5 ≥ peak * 3)
      match rOn, gOn, bOn with
      | false, false, false => .off
      | true,  false, false => .red
      | false, true,  false => .green
      | true,  true,  false => .yellow
      | false, false, true  => .blue
      | true,  false, true  => .magenta
      | false, true,  true  => .cyan
      | true,  true,  true  => .white

theorem quantize_dark_below_floor_is_off (r g b : Nat) (h : max3 r g b < 24) :
    quantizeRgbToMiniLab r g b = .off := by
  unfold quantizeRgbToMiniLab
  dsimp only []
  cases hDec : decide (max3 r g b < 24) with
  | true => rfl
  | false => exact absurd h (of_decide_eq_false hDec)

#print axioms quantize_dark_below_floor_is_off

/-- DarkNight の実際のパッド意味色が意図どおりの物理 8 色へ写像されることと、8 色パレット全射性の構成的証明 -/
theorem quantize_surjective (target : MiniLabLedColor) :
    ∃ r g b : Nat, r ≤ 255 ∧ g ≤ 255 ∧ b ≤ 255 ∧ quantizeRgbToMiniLab r g b = target := by
  cases target with
  | off     => exact ⟨0, 0, 0, by decide, by decide, by decide, rfl⟩
  | red     => exact ⟨255, 36, 64, by decide, by decide, by decide, rfl⟩
  | green   => exact ⟨20, 220, 80, by decide, by decide, by decide, rfl⟩
  | yellow  => exact ⟨255, 159, 46, by decide, by decide, by decide, rfl⟩
  | blue    => exact ⟨16, 30, 56, by decide, by decide, by decide, rfl⟩
  | magenta => exact ⟨220, 40, 220, by decide, by decide, by decide, rfl⟩
  | cyan    => exact ⟨10, 96, 120, by decide, by decide, by decide, rfl⟩
  | white   => exact ⟨235, 245, 255, by decide, by decide, by decide, rfl⟩

#print axioms quantize_surjective

/-- Relative #1 (64 基準: 61..63 = -3..-1, 64 = 0, 65..67 = +1..+3) デコーダ -/
def decodeRelative1 (ccByte : Fin 128) : Int :=
  Int.ofNat ccByte.val - 64

theorem decodeRelative1_center_is_zero :
    decodeRelative1 ⟨64, by decide⟩ = 0 := by
  rfl

#print axioms decodeRelative1_center_is_zero

theorem decodeRelative1_cw_ccw_ticks :
    decodeRelative1 ⟨65, by decide⟩ = 1 ∧
    decodeRelative1 ⟨63, by decide⟩ = -1 ∧
    decodeRelative1 ⟨67, by decide⟩ = 3 ∧
    decodeRelative1 ⟨61, by decide⟩ = -3 := by
  decide

#print axioms decodeRelative1_cw_ccw_ticks

/-- 整数スケール `[0, maxVal]` に対するクランプ付き相対積分 -/
def applyRelativeStep (current maxVal : Nat) (delta : Int) : Nat :=
  let sum := Int.ofNat current + delta
  match decide (sum ≤ 0) with
  | true => 0
  | false =>
      let n := Int.toNat sum
      match decide (maxVal < n) with
      | true => maxVal
      | false => n

theorem applyRelativeStep_bounded (current maxVal : Nat) (delta : Int) :
    applyRelativeStep current maxVal delta ≤ maxVal := by
  unfold applyRelativeStep
  dsimp only []
  cases h1 : decide (Int.ofNat current + delta ≤ 0) with
  | true => exact Nat.zero_le maxVal
  | false =>
      dsimp only []
      cases h2 : decide (maxVal < Int.toNat (Int.ofNat current + delta)) with
      | true => exact Nat.le_refl maxVal
      | false => exact Nat.not_lt.mp (of_decide_eq_false h2)

#print axioms applyRelativeStep_bounded

/-- 反例定理 (Negative Theorem): Relative #1 の 1 tick CCW (`63`) を Absolute 値と誤認すると `96 -> 63` (差 33) の不連続値飛びが起きる -/
theorem naiveAbsoluteMisread_causes_large_jump :
    let initial := 96
    let relOneTickCcw : Fin 128 := ⟨63, by decide⟩
    let correctNext := applyRelativeStep initial 127 (decodeRelative1 relOneTickCcw)
    let naiveNext := relOneTickCcw.val
    initial - correctNext = 1 ∧ initial - naiveNext = 33 := by
  decide

#print axioms naiveAbsoluteMisread_causes_large_jump

end MiniLabCore
