//! Arturia MiniLab mkII の純粋仮想マシン（クッション①: Gear VM — I/O ゼロ）。
//! Action: `mem_1CiTQercLpu5Vex4Qt4WcC`
//! Spec & Design: `docs/spec/13-minilab-gear-vm.md`, `docs/design/13-minilab-gear-vm.md`
//! Formal Proofs: `formal/lean/MiniLabCore.lean`, `formal/quint/minilab_vm.qnt`

use serde::{Deserialize, Serialize};

use crate::lpd8_midi::Rgb8;

const ARTURIA_SYSEX_HDR: [u8; 6] = [0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42];
const SYSEX_EOX: u8 = 0xF7;
const CMD_PARAM_GET: u8 = 0x01;
const CMD_PARAM_SET: u8 = 0x02;
const CMD_MEMORY_RECALL: u8 = 0x05;
const WORKING_MEMORY_SLOT: u8 = 0x00;

const PARAM_MODE: u8 = 0x01;
const PARAM_CHANNEL: u8 = 0x02;
const PARAM_NUMBER: u8 = 0x03;
const PARAM_OPTION: u8 = 0x06;
const PARAM_PAD_LED: u8 = 0x10;

const PAD_CTRL_BASE: u8 = 0x70;
const MAX_SYSEX_BUF: usize = 128;

/// 実機 FW `2.1.1` Working Memory プローブで確定した Encoders 1..16 の control ID
const ENCODER_CTRL_IDS: [u8; 16] = [
    0x30, 0x01, 0x02, 0x09, 0x0B, 0x0C, 0x0D, 0x0E, // Top row: Encoders 1..8
    0x33, 0x03, 0x04, 0x0A, 0x05, 0x06, 0x07, 0x08, // Bottom row: Encoders 9..16
];

const DEFAULT_ENCODER_CCS: [u8; 16] = [
    112, 74, 71, 76, 77, 93, 73, 75, // Top row: Encoders 1..8
    114, 18, 19, 16, 17, 91, 79, 72, // Bottom row: Encoders 9..16
];

const CTRL_ENC1_PUSH: u8 = 0x31;
const CTRL_ENC1_SHIFT: u8 = 0x32;
const CTRL_ENC9_PUSH: u8 = 0x34;
const CTRL_ENC9_SHIFT: u8 = 0x35;
const DEFAULT_ENC1_PUSH_CC: u8 = 113;
const DEFAULT_ENC1_SHIFT_CC: u8 = 7;
const DEFAULT_ENC9_PUSH_CC: u8 = 115;
const DEFAULT_ENC9_SHIFT_CC: u8 = 116;

const CTRL_MOD_STRIP: u8 = 0x40;
const DEFAULT_MOD_CC: u8 = 1;

/// 機種非依存の正規化コントロールイベント（将来 `lnx-gear` へそのまま昇格可能な純粋データ表現）。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GearControlEvent {
    KnobAbsolute { index: u8, normalized: f64 },
    EncoderDelta { index: u8, ticks: i16 },
    EncoderPush { index: u8, pressed: bool },
    PadPress { index: u8, velocity: u8 },
    PadRelease { index: u8 },
    KeyOn { channel: u8, note: u8, velocity: u8 },
    KeyOff { channel: u8, note: u8 },
    PitchBend { bipolar: f64 },
    ModStrip { normalized: f64 },
}

/// Arturia MiniLab mkII パッド LED の離散 8 色パレット（`formal/lean/MiniLabCore.lean` 対応）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MiniLabLedColor {
    Off,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
}

impl MiniLabLedColor {
    pub const fn to_sysex_byte(self) -> u8 {
        match self {
            Self::Off => 0x00,
            Self::Red => 0x01,
            Self::Green => 0x04,
            Self::Yellow => 0x05,
            Self::Blue => 0x10,
            Self::Magenta => 0x11,
            Self::Cyan => 0x14,
            Self::White => 0x7F,
        }
    }
}

/// 論理 `Rgb8` を MiniLab mkII の離散 8 色へ無浮動小数点で量子化する（`MiniLabCore.lean::quantizeRgbToMiniLab` と同一式）。
pub const fn quantize_rgb_to_minilab(rgb: Rgb8) -> MiniLabLedColor {
    let gb = if rgb.g >= rgb.b { rgb.g } else { rgb.b };
    let peak = (if rgb.r >= gb { rgb.r } else { gb }) as u16;
    if peak < 24 {
        return MiniLabLedColor::Off;
    }
    let r_on = (rgb.r as u16) * 5 >= peak * 3;
    let g_on = (rgb.g as u16) * 5 >= peak * 3;
    let b_on = (rgb.b as u16) * 5 >= peak * 3;
    match (r_on, g_on, b_on) {
        (false, false, false) => MiniLabLedColor::Off,
        (true, false, false) => MiniLabLedColor::Red,
        (false, true, false) => MiniLabLedColor::Green,
        (true, true, false) => MiniLabLedColor::Yellow,
        (false, false, true) => MiniLabLedColor::Blue,
        (true, false, true) => MiniLabLedColor::Magenta,
        (false, true, true) => MiniLabLedColor::Cyan,
        (true, true, true) => MiniLabLedColor::White,
    }
}

/// パッド番号 `0..15` (`0..8` = Bank 1, `8..16` = Bank 2) から Arturia SysEx control ID (`0x70..=0x7F`) への写像。
pub const fn pad_control_id(pad_index: u8) -> Option<u8> {
    if pad_index >= 16 {
        None
    } else {
        Some(PAD_CTRL_BASE + pad_index)
    }
}

/// パッド `0..15` (`0..8` = Bank 1, `8..16` = Bank 2) の 12-byte Arturia LED SysEx を生成する。
pub const fn encode_minilab_pad_led_sysex(
    pad_index: u8,
    color: MiniLabLedColor,
) -> Option<[u8; 12]> {
    let Some(ctrl) = pad_control_id(pad_index) else {
        return None;
    };
    Some([
        0xF0,
        0x00,
        0x20,
        0x6B,
        0x7F,
        0x42,
        CMD_PARAM_SET,
        WORKING_MEMORY_SLOT,
        PARAM_PAD_LED,
        ctrl,
        color.to_sysex_byte(),
        SYSEX_EOX,
    ])
}

/// Working Memory (`0x00`) の単一パラメータ読み取り SysEx (`cmd = 0x01`, 11 bytes)。
pub const fn encode_minilab_param_get_sysex(param: u8, ctrl: u8) -> [u8; 11] {
    [
        0xF0,
        0x00,
        0x20,
        0x6B,
        0x7F,
        0x42,
        CMD_PARAM_GET,
        WORKING_MEMORY_SLOT,
        param & 0x7F,
        ctrl & 0x7F,
        SYSEX_EOX,
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiniLabEncoderMode {
    Absolute,
    /// 64 基準 (`61..63 = -3..-1`, `64 = 0`, `65..67 = +1..+3`)
    Relative1,
    /// 7-bit 2 の補数 (`1..63 = +1..+63`, `65..127 = -63..-1`)
    Relative2,
    /// 16 基準 (`13..15 = -3..-1`, `16 = 0`, `17..19 = +1..+3`)
    Relative3,
}

impl MiniLabEncoderMode {
    const fn from_option_byte(opt: u8) -> Self {
        match opt {
            0x01 => Self::Relative1,
            0x02 => Self::Relative2,
            0x03 => Self::Relative3,
            _ => Self::Absolute,
        }
    }

    pub const fn decode_relative_ticks(self, val7: u8) -> Option<i16> {
        let v = (val7 & 0x7F) as i16;
        match self {
            Self::Absolute => None,
            Self::Relative1 => Some(v - 64),
            Self::Relative2 => {
                if v == 0 || v == 64 {
                    Some(0)
                } else if v < 64 {
                    Some(v)
                } else {
                    Some(v - 128)
                }
            }
            Self::Relative3 => Some(v - 16),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PadSlotConfig {
    mode: u8,
    /// `Some(0..15)` = 固定 MIDI チャンネル、`None` = Keyboard 追従 (`0x41`)
    fixed_channel: Option<u8>,
    number: u8,
}

/// Arturia MiniLab mkII の入力正規化・Working Memory 学習・16 パッド差分 LED 状態機械。
#[derive(Clone, Debug)]
pub struct MiniLabVm {
    encoder_ccs: [u8; 16],
    encoder_modes: [MiniLabEncoderMode; 16],
    /// `(ctrl_id, target_knob_index, cc, mode)`: Shift + Enc 1 (`0x32` -> MasterDimmer `7`), Shift + Enc 9 (`0x35` -> ResonanceBlend `6`)
    shift_encoders: [(u8, u8, u8, MiniLabEncoderMode); 2],
    push_ccs: [(u8, u8); 2],
    push_pressed: [bool; 2],
    mod_cc: u8,
    pads: [PadSlotConfig; 16],
    pad_cc_pressed: [bool; 16],
    /// `(channel, note)` ごとの発音中フラグ（16 ch × 128 notes）
    active_notes: [[bool; 128]; 16],
    /// 非ゼロの `PitchBend` が実機から入力中のとき `true`（`Quiesce` / `reset_session` / `CMD_MEMORY_RECALL` 時に `0.0` 復帰を排出）
    pitch_bend_active: bool,
    led_shadow: [Option<MiniLabLedColor>; 16],
    reprobe_needed: bool,
    sysex_buf: Vec<u8>,
    sysex_active: bool,
}

impl Default for MiniLabVm {
    fn default() -> Self {
        Self::new()
    }
}

impl MiniLabVm {
    pub fn new() -> Self {
        let mut encoder_modes = [MiniLabEncoderMode::Absolute; 16];
        // 実機 FW 2.1.1 Factory Memory 8 既定: Enc 1 (0x30) と Enc 9 (0x33) は Relative #1
        encoder_modes[0] = MiniLabEncoderMode::Relative1;
        encoder_modes[8] = MiniLabEncoderMode::Relative1;

        let pads = std::array::from_fn(|i| {
            if i < 8 {
                PadSlotConfig {
                    mode: 0x09,             // MIDI Note
                    fixed_channel: Some(9), // MIDI Channel 10
                    number: 36 + i as u8,
                }
            } else {
                PadSlotConfig {
                    mode: 0x08,          // Switched CC
                    fixed_channel: None, // Keyboard ch (0x41)
                    number: 22 + (i - 8) as u8,
                }
            }
        });

        Self {
            encoder_ccs: DEFAULT_ENCODER_CCS,
            encoder_modes,
            shift_encoders: [
                (
                    CTRL_ENC1_SHIFT,
                    7,
                    DEFAULT_ENC1_SHIFT_CC,
                    MiniLabEncoderMode::Absolute,
                ),
                (
                    CTRL_ENC9_SHIFT,
                    6,
                    DEFAULT_ENC9_SHIFT_CC,
                    MiniLabEncoderMode::Absolute,
                ),
            ],
            push_ccs: [(0, DEFAULT_ENC1_PUSH_CC), (8, DEFAULT_ENC9_PUSH_CC)],
            push_pressed: [false; 2],
            mod_cc: DEFAULT_MOD_CC,
            pads,
            pad_cc_pressed: [false; 16],
            active_notes: [[false; 128]; 16],
            pitch_bend_active: false,
            led_shadow: [None; 16],
            reprobe_needed: false,
            sysex_buf: Vec::with_capacity(32),
            sysex_active: false,
        }
    }

    /// リース接続時およびメモリリコール後に送る非破壊 Working Memory GET バースト（Flash 書き込みゼロ）。
    pub fn build_working_memory_probe_sysex(&self) -> Vec<[u8; 11]> {
        let mut out = Vec::with_capacity(16 * 2 + 2 * 2 + 3 + 16 * 3);
        for &ctrl in &ENCODER_CTRL_IDS {
            out.push(encode_minilab_param_get_sysex(PARAM_NUMBER, ctrl));
            out.push(encode_minilab_param_get_sysex(PARAM_OPTION, ctrl));
        }
        for &(ctrl, _, _, _) in &self.shift_encoders {
            out.push(encode_minilab_param_get_sysex(PARAM_NUMBER, ctrl));
            out.push(encode_minilab_param_get_sysex(PARAM_OPTION, ctrl));
        }
        out.push(encode_minilab_param_get_sysex(PARAM_NUMBER, CTRL_ENC1_PUSH));
        out.push(encode_minilab_param_get_sysex(PARAM_NUMBER, CTRL_ENC9_PUSH));
        out.push(encode_minilab_param_get_sysex(PARAM_NUMBER, CTRL_MOD_STRIP));
        for i in 0..16u8 {
            let ctrl = PAD_CTRL_BASE + i;
            out.push(encode_minilab_param_get_sysex(PARAM_MODE, ctrl));
            out.push(encode_minilab_param_get_sysex(PARAM_CHANNEL, ctrl));
            out.push(encode_minilab_param_get_sysex(PARAM_NUMBER, ctrl));
        }
        out
    }

    /// 新規リース接続・`Quiesce` 非経由の切断復帰時に、保持ノート解放イベントを排出したうえで全ラッチ・SysEx バッファ・マッピングを初期状態へリセットする。
    pub fn reset_session(&mut self) -> Vec<GearControlEvent> {
        let mut events = Vec::new();
        self.drain_active_notes(&mut events);
        *self = Self::new();
        events
    }

    pub fn invalidate_led_shadow(&mut self) {
        self.led_shadow = [None; 16];
    }

    pub fn take_reprobe_needed(&mut self) -> bool {
        std::mem::replace(&mut self.reprobe_needed, false)
    }

    /// 16 パッド（Bank 1 `0..8`, Bank 2 `8..16`）の論理 RGB から差分 LED SysEx フレームのみを生成する。
    pub fn sync_pad_leds(&mut self, desired_rgb: &[Rgb8; 16]) -> Vec<[u8; 12]> {
        let mut frames = Vec::new();
        for (idx, &rgb) in desired_rgb.iter().enumerate() {
            let color = quantize_rgb_to_minilab(rgb);
            if self.led_shadow[idx] != Some(color) {
                self.led_shadow[idx] = Some(color);
                if let Some(frame) = encode_minilab_pad_led_sysex(idx as u8, color) {
                    frames.push(frame);
                }
            }
        }
        frames
    }

    /// `lnx` `Quiesce` / 切断時に全 16 パッド消灯フレームと残存発音ノートの `KeyOff` を排出する。
    pub fn quiesce(&mut self) -> (Vec<GearControlEvent>, Vec<[u8; 12]>) {
        let mut events = Vec::new();
        self.drain_active_notes(&mut events);
        self.push_pressed = [false; 2];
        self.pad_cc_pressed = [false; 16];
        self.invalidate_led_shadow();

        let mut off_frames = Vec::with_capacity(16);
        for pad_idx in 0..16u8 {
            if let Some(frame) = encode_minilab_pad_led_sysex(pad_idx, MiniLabLedColor::Off) {
                off_frames.push(frame);
            }
        }
        (events, off_frames)
    }

    /// 全 16 MIDI チャンネルを横断し、いずれかのチャンネルで保持中（`KeyOn` 未解放）のノート `0..127` を 128-bit ビットマップ（16B）で返す。
    pub fn active_notes_bitmap(&self) -> [u8; 16] {
        let mut bitmap = [0u8; 16];
        for note in 0..128usize {
            if self.active_notes.iter().any(|ch_notes| ch_notes[note]) {
                bitmap[note / 8] |= 1u8 << (note % 8);
            }
        }
        bitmap
    }

    fn drain_active_notes(&mut self, out: &mut Vec<GearControlEvent>) {
        for (ch, notes) in self.active_notes.iter_mut().enumerate() {
            for (note, active) in notes.iter_mut().enumerate() {
                if *active {
                    *active = false;
                    out.push(GearControlEvent::KeyOff {
                        channel: ch as u8,
                        note: note as u8,
                    });
                }
            }
        }
        if std::mem::replace(&mut self.pitch_bend_active, false) {
            out.push(GearControlEvent::PitchBend { bipolar: 0.0 });
        }
    }

    fn handle_sysex_frame(&mut self, frame: &[u8], events: &mut Vec<GearControlEvent>) {
        if frame.len() < 8
            || frame[0..6] != ARTURIA_SYSEX_HDR
            || *frame.last().unwrap() != SYSEX_EOX
        {
            return;
        }
        let cmd = frame[6];
        if cmd == CMD_MEMORY_RECALL {
            // 本体 Shift + Pad 1..8 によるメモリリコール: 残存ノート解放 + LED shadow 無効化 + 再プローブ要求
            self.drain_active_notes(events);
            self.push_pressed = [false; 2];
            self.pad_cc_pressed = [false; 16];
            self.invalidate_led_shadow();
            self.reprobe_needed = true;
            return;
        }

        if cmd == CMD_PARAM_SET && frame.len() == 12 && frame[7] == WORKING_MEMORY_SLOT {
            let param = frame[8] & 0x7F;
            let ctrl = frame[9] & 0x7F;
            let val = frame[10] & 0x7F;

            if let Some(enc_idx) = ENCODER_CTRL_IDS.iter().position(|&c| c == ctrl) {
                match param {
                    PARAM_NUMBER => self.encoder_ccs[enc_idx] = val,
                    PARAM_OPTION => {
                        self.encoder_modes[enc_idx] = MiniLabEncoderMode::from_option_byte(val)
                    }
                    _ => {}
                }
            } else if let Some(slot) = self
                .shift_encoders
                .iter_mut()
                .find(|(c, _, _, _)| *c == ctrl)
            {
                match param {
                    PARAM_NUMBER => slot.2 = val,
                    PARAM_OPTION => slot.3 = MiniLabEncoderMode::from_option_byte(val),
                    _ => {}
                }
            } else if ctrl == CTRL_ENC1_PUSH && param == PARAM_NUMBER {
                self.push_ccs[0].1 = val;
            } else if ctrl == CTRL_ENC9_PUSH && param == PARAM_NUMBER {
                self.push_ccs[1].1 = val;
            } else if ctrl == CTRL_MOD_STRIP && param == PARAM_NUMBER {
                self.mod_cc = val;
            } else if (PAD_CTRL_BASE..PAD_CTRL_BASE + 16).contains(&ctrl) {
                let pad_idx = (ctrl - PAD_CTRL_BASE) as usize;
                match param {
                    PARAM_MODE => self.pads[pad_idx].mode = val,
                    PARAM_CHANNEL => {
                        self.pads[pad_idx].fixed_channel = (val < 16).then_some(val);
                    }
                    PARAM_NUMBER => self.pads[pad_idx].number = val,
                    _ => {}
                }
            }
        }
    }

    fn resolve_note_pad(&self, channel: u8, note: u8) -> Option<u8> {
        for (idx, p) in self.pads.iter().enumerate() {
            // Note モード (0x09): 固定チャンネル一致時のみ Pad と判定（ch 10 パッドと ch 1 鍵盤を厳密分離）
            if p.mode == 0x09 && p.number == note {
                let ch_matches = match p.fixed_channel {
                    Some(fc) => fc == channel,
                    None => false,
                };
                if ch_matches {
                    return Some(idx as u8);
                }
            }
        }
        None
    }

    fn decode_note_on(&mut self, channel: u8, note: u8, vel: u8, out: &mut Vec<GearControlEvent>) {
        if let Some(pad_idx) = self.resolve_note_pad(channel, note) {
            if vel > 0 {
                out.push(GearControlEvent::PadPress {
                    index: pad_idx,
                    velocity: vel,
                });
            } else {
                out.push(GearControlEvent::PadRelease { index: pad_idx });
            }
            return;
        }

        let ch_idx = (channel & 0x0F) as usize;
        let note_idx = (note & 0x7F) as usize;
        if vel > 0 {
            self.active_notes[ch_idx][note_idx] = true;
            out.push(GearControlEvent::KeyOn {
                channel: channel & 0x0F,
                note,
                velocity: vel,
            });
        } else {
            self.active_notes[ch_idx][note_idx] = false;
            out.push(GearControlEvent::KeyOff {
                channel: channel & 0x0F,
                note,
            });
        }
    }

    fn decode_note_off(&mut self, channel: u8, note: u8, out: &mut Vec<GearControlEvent>) {
        if let Some(pad_idx) = self.resolve_note_pad(channel, note) {
            out.push(GearControlEvent::PadRelease { index: pad_idx });
            return;
        }
        let ch_idx = (channel & 0x0F) as usize;
        let note_idx = (note & 0x7F) as usize;
        self.active_notes[ch_idx][note_idx] = false;
        out.push(GearControlEvent::KeyOff {
            channel: channel & 0x0F,
            note,
        });
    }

    fn decode_cc(&mut self, channel: u8, cc: u8, val: u8, out: &mut Vec<GearControlEvent>) {
        // 1. Mod touch strip (CC 1)
        if cc == self.mod_cc {
            out.push(GearControlEvent::ModStrip {
                normalized: f64::from(val) / 127.0,
            });
            return;
        }

        // 2. Push clicks (Enc 1 = CC 113, Enc 9 = CC 115)
        for (slot_idx, &(enc_index, push_cc)) in self.push_ccs.iter().enumerate() {
            if cc == push_cc {
                let pressed = val >= 64;
                if self.push_pressed[slot_idx] != pressed {
                    self.push_pressed[slot_idx] = pressed;
                    out.push(GearControlEvent::EncoderPush {
                        index: enc_index,
                        pressed,
                    });
                }
                return;
            }
        }

        // 3. Switched CC Pads (Bank 2 Pads 9..16: CC 22..29 by default)
        for (pad_idx, p) in self.pads.iter().enumerate() {
            if p.mode == 0x08 && p.number == cc {
                if let Some(fc) = p.fixed_channel
                    && fc != channel
                {
                    continue;
                }
                let pressed = val >= 64;
                if self.pad_cc_pressed[pad_idx] != pressed {
                    self.pad_cc_pressed[pad_idx] = pressed;
                    if pressed {
                        out.push(GearControlEvent::PadPress {
                            index: pad_idx as u8,
                            velocity: val.max(1),
                        });
                    } else {
                        out.push(GearControlEvent::PadRelease {
                            index: pad_idx as u8,
                        });
                    }
                }
                return;
            }
        }

        // 3b. Shift + Enc 1 (CC 7 -> MasterDimmer idx 7) / Shift + Enc 9 (CC 116 -> ResonanceBlend idx 6)
        for &(_, target_idx, shift_cc, mode) in &self.shift_encoders {
            if cc == shift_cc {
                if let Some(ticks) = mode.decode_relative_ticks(val) {
                    if ticks != 0 {
                        out.push(GearControlEvent::EncoderDelta {
                            index: target_idx,
                            ticks,
                        });
                    }
                } else {
                    out.push(GearControlEvent::KnobAbsolute {
                        index: target_idx,
                        normalized: f64::from(val) / 127.0,
                    });
                }
                return;
            }
        }

        // 4. Encoders 1..16 (Relative #1/#2/#3 vs Absolute)
        if let Some(enc_idx) = self.encoder_ccs.iter().position(|&c| c == cc) {
            let mode = self.encoder_modes[enc_idx];
            if let Some(ticks) = mode.decode_relative_ticks(val) {
                if ticks != 0 {
                    out.push(GearControlEvent::EncoderDelta {
                        index: enc_idx as u8,
                        ticks,
                    });
                }
            } else {
                out.push(GearControlEvent::KnobAbsolute {
                    index: enc_idx as u8,
                    normalized: f64::from(val) / 127.0,
                });
            }
        }
    }

    /// 任意の MIDI 1.0 パケット（複数メッセージ連結・SysEx 分割・リアルタイムバイト混入対応）を解釈する。
    pub fn decode_packet(&mut self, bytes: &[u8]) -> Vec<GearControlEvent> {
        let mut events = Vec::new();
        let mut idx = 0usize;

        while idx < bytes.len() {
            let b = bytes[idx];
            if b >= 0xF8 {
                // MIDI 1.0 real-time 1-byte message
                idx += 1;
                continue;
            }

            if self.sysex_active {
                if b == SYSEX_EOX {
                    self.sysex_buf.push(SYSEX_EOX);
                    let frame = std::mem::take(&mut self.sysex_buf);
                    self.sysex_active = false;
                    self.handle_sysex_frame(&frame, &mut events);
                    idx += 1;
                    continue;
                } else if b >= 0x80 {
                    self.sysex_buf.clear();
                    self.sysex_active = false;
                } else {
                    if self.sysex_buf.len() < MAX_SYSEX_BUF {
                        self.sysex_buf.push(b);
                    } else {
                        self.sysex_buf.clear();
                        self.sysex_active = false;
                    }
                    idx += 1;
                    continue;
                }
            }

            if b == 0xF0 {
                self.sysex_buf.clear();
                self.sysex_buf.push(0xF0);
                self.sysex_active = true;
                idx += 1;
                continue;
            }

            let high = b & 0xF0;
            let ch = b & 0x0F;
            match high {
                0x80 => {
                    if idx + 2 >= bytes.len() {
                        break;
                    }
                    let note = bytes[idx + 1] & 0x7F;
                    self.decode_note_off(ch, note, &mut events);
                    idx += 3;
                }
                0x90 => {
                    if idx + 2 >= bytes.len() {
                        break;
                    }
                    let note = bytes[idx + 1] & 0x7F;
                    let vel = bytes[idx + 2] & 0x7F;
                    self.decode_note_on(ch, note, vel, &mut events);
                    idx += 3;
                }
                0xB0 => {
                    if idx + 2 >= bytes.len() {
                        break;
                    }
                    let cc = bytes[idx + 1] & 0x7F;
                    let val = bytes[idx + 2] & 0x7F;
                    self.decode_cc(ch, cc, val, &mut events);
                    idx += 3;
                }
                0xE0 => {
                    if idx + 2 >= bytes.len() {
                        break;
                    }
                    let lsb = (bytes[idx + 1] & 0x7F) as i32;
                    let msb = (bytes[idx + 2] & 0x7F) as i32;
                    let raw14 = (msb << 7) | lsb;
                    let bipolar = if raw14 >= 8192 {
                        (raw14 - 8192) as f64 / 8191.0
                    } else {
                        (raw14 - 8192) as f64 / 8192.0
                    };
                    let clamped = bipolar.clamp(-1.0, 1.0);
                    self.pitch_bend_active = clamped.abs() > 1e-6;
                    events.push(GearControlEvent::PitchBend { bipolar: clamped });
                    idx += 3;
                }
                0xA0 => {
                    idx = (idx + 3).min(bytes.len());
                }
                0xC0 | 0xD0 => {
                    idx = (idx + 2).min(bytes.len());
                }
                _ => {
                    idx += 1;
                }
            }
        }

        events
    }
}
