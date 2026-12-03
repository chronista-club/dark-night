//! AKAI LPD8 mk2 の純粋 MIDI デコーダ & 8 パッド フル RGB LED SysEx エンコーダ。
//! Action: `mem_1CheEjktMSxYknKkXdCde6`

use serde::{Deserialize, Serialize};

use crate::surface::{ControlSurfaceState, Lpd8Knob, Lpd8Pad};

const MK2_SYSEX_HDR: [u8; 4] = [0xF0, 0x47, 0x7F, 0x4C];
const SYSEX_EOX: u8 = 0xF7;
const CMD_PROGRAM_SET: u8 = 0x01;
const CMD_PROGRAM_GET: u8 = 0x03;
const CMD_PAD_LED: [u8; 3] = [0x06, 0x00, 0x30];
const PROGRAM_FRAME_LEN: usize = 173;
const PROGRAM_PAYLOAD_LEN: usize = 165;

const ALL_KNOBS: [Lpd8Knob; 8] = [
    Lpd8Knob::CeilingIntensity,
    Lpd8Knob::GridDensity,
    Lpd8Knob::AccentMix,
    Lpd8Knob::FloorReflection,
    Lpd8Knob::ColorTemperature,
    Lpd8Knob::CameraOrbit,
    Lpd8Knob::ResonanceBlend,
    Lpd8Knob::MasterDimmer,
];

const ALL_PADS: [Lpd8Pad; 8] = [
    Lpd8Pad::Camera1,
    Lpd8Pad::Camera2,
    Lpd8Pad::Camera3,
    Lpd8Pad::Camera4,
    Lpd8Pad::Blackout,
    Lpd8Pad::Flash,
    Lpd8Pad::SendCue,
    Lpd8Pad::ReleaseOverrides,
];

const DEFAULT_KNOB_CCS: [[u8; 8]; 4] = [
    [79, 80, 81, 82, 83, 84, 85, 86],
    [87, 88, 89, 90, 91, 92, 93, 94],
    [102, 103, 104, 105, 106, 107, 108, 109],
    [110, 111, 112, 113, 114, 115, 116, 117],
];

const FACTORY_KNOB_CCS: [u8; 8] = [70, 71, 72, 73, 74, 75, 76, 77];

const DEFAULT_PAD_NOTES: [[u8; 8]; 4] = [
    [44, 45, 46, 47, 40, 41, 42, 43],
    [52, 53, 54, 55, 48, 49, 50, 51],
    [60, 61, 62, 63, 56, 57, 58, 59],
    [68, 69, 70, 71, 64, 65, 66, 67],
];

const FACTORY_BOTTOM_NOTES: [u8; 4] = [36, 37, 38, 39];

const DEFAULT_PAD_CCS: [[u8; 8]; 4] = [
    [12, 13, 14, 15, 16, 17, 18, 19],
    [20, 21, 22, 23, 24, 25, 26, 27],
    [33, 34, 35, 36, 37, 38, 39, 40],
    [41, 42, 43, 44, 45, 46, 47, 48],
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const OFF: Self = Self { r: 0, g: 0, b: 0 };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lpd8InputEvent {
    Knob { knob: Lpd8Knob, normalized: f64 },
    Pad(Lpd8Pad),
}

const MAX_SYSEX_BUF: usize = 256;

#[derive(Clone, Debug)]
pub struct Lpd8MidiMapper {
    knob_ccs: [[u8; 8]; 4],
    pad_notes: [[u8; 8]; 4],
    pad_ccs: [[u8; 8]; 4],
    cc_pad_gate: [bool; 128],
    sysex_buf: Vec<u8>,
    sysex_active: bool,
}

impl Default for Lpd8MidiMapper {
    fn default() -> Self {
        Self::new()
    }
}

impl Lpd8MidiMapper {
    pub fn new() -> Self {
        Self {
            knob_ccs: DEFAULT_KNOB_CCS,
            pad_notes: DEFAULT_PAD_NOTES,
            pad_ccs: DEFAULT_PAD_CCS,
            cc_pad_gate: [false; 128],
            sysex_buf: Vec::with_capacity(PROGRAM_FRAME_LEN),
            sysex_active: false,
        }
    }

    fn resolve_knob(&self, cc: u8) -> Option<Lpd8Knob> {
        for bank in &self.knob_ccs {
            if let Some(pos) = bank.iter().position(|&c| c == cc) {
                return Some(ALL_KNOBS[pos]);
            }
        }
        FACTORY_KNOB_CCS
            .iter()
            .position(|&c| c == cc)
            .map(|pos| ALL_KNOBS[pos])
    }

    fn resolve_pad_note(&self, note: u8) -> Option<Lpd8Pad> {
        for bank in &self.pad_notes {
            if let Some(pos) = bank.iter().position(|&n| n == note) {
                return Some(ALL_PADS[pos]);
            }
        }
        FACTORY_BOTTOM_NOTES
            .iter()
            .position(|&n| n == note)
            .map(|pos| ALL_PADS[pos + 4])
    }

    fn resolve_pad_cc(&self, cc: u8) -> Option<Lpd8Pad> {
        for bank in &self.pad_ccs {
            if let Some(pos) = bank.iter().position(|&c| c == cc) {
                return Some(ALL_PADS[pos]);
            }
        }
        None
    }

    fn try_learn_program_sysex(&mut self, frame: &[u8]) {
        if frame.len() != PROGRAM_FRAME_LEN
            || frame[0..4] != MK2_SYSEX_HDR
            || (frame[4] != CMD_PROGRAM_GET && frame[4] != CMD_PROGRAM_SET)
            || frame[5] != 0x01
            || frame[6] != 0x29
            || frame[PROGRAM_FRAME_LEN - 1] != SYSEX_EOX
        {
            return;
        }
        let payload = &frame[7..(7 + PROGRAM_PAYLOAD_LEN)];
        let prog_num = payload[0];
        if !(1..=4).contains(&prog_num) {
            return;
        }
        let bank_idx = (prog_num - 1) as usize;
        for i in 0..8 {
            let pad_base = 5 + i * 16;
            self.pad_notes[bank_idx][i] = payload[pad_base] & 0x7F;
            self.pad_ccs[bank_idx][i] = payload[pad_base + 1] & 0x7F;

            let knob_base = 133 + i * 4;
            self.knob_ccs[bank_idx][i] = payload[knob_base] & 0x7F;
        }
    }

    pub fn decode_packet(&mut self, bytes: &[u8]) -> Vec<Lpd8InputEvent> {
        let mut events = Vec::new();
        let mut idx = 0usize;

        while idx < bytes.len() {
            let status = bytes[idx];
            if status >= 0xF8 {
                // Real-time 1-byte message (allowed even inside SysEx per MIDI 1.0)
                idx += 1;
                continue;
            }

            if self.sysex_active {
                if status == SYSEX_EOX {
                    self.sysex_buf.push(SYSEX_EOX);
                    let frame = std::mem::take(&mut self.sysex_buf);
                    self.sysex_active = false;
                    self.try_learn_program_sysex(&frame);
                    idx += 1;
                    continue;
                } else if status >= 0x80 {
                    // Non-realtime status aborts incomplete SysEx; reprocess `status`
                    self.sysex_buf.clear();
                    self.sysex_active = false;
                } else {
                    if self.sysex_buf.len() < MAX_SYSEX_BUF {
                        self.sysex_buf.push(status);
                    } else {
                        self.sysex_buf.clear();
                        self.sysex_active = false;
                    }
                    idx += 1;
                    continue;
                }
            }

            if status == 0xF0 {
                self.sysex_buf.clear();
                self.sysex_buf.push(0xF0);
                self.sysex_active = true;
                idx += 1;
                continue;
            }

            let high = status & 0xF0;
            match high {
                0x80 => {
                    // Note Off (3 bytes)
                    idx = (idx + 3).min(bytes.len());
                }
                0x90 => {
                    if idx + 2 >= bytes.len() {
                        break;
                    }
                    let note = bytes[idx + 1] & 0x7F;
                    let vel = bytes[idx + 2] & 0x7F;
                    if vel > 0
                        && let Some(pad) = self.resolve_pad_note(note)
                    {
                        events.push(Lpd8InputEvent::Pad(pad));
                    }
                    idx += 3;
                }
                0xB0 => {
                    if idx + 2 >= bytes.len() {
                        break;
                    }
                    let cc = bytes[idx + 1] & 0x7F;
                    let val = bytes[idx + 2] & 0x7F;
                    if let Some(knob) = self.resolve_knob(cc) {
                        events.push(Lpd8InputEvent::Knob {
                            knob,
                            normalized: f64::from(val) / 127.0,
                        });
                    } else if let Some(pad) = self.resolve_pad_cc(cc) {
                        let pressed = val >= 64;
                        let was_pressed = self.cc_pad_gate[cc as usize];
                        self.cc_pad_gate[cc as usize] = pressed;
                        if pressed && !was_pressed {
                            events.push(Lpd8InputEvent::Pad(pad));
                        }
                    }
                    idx += 3;
                }
                0xA0 | 0xE0 => {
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

/// 論理席（上段 `0..4` が先）と LPD8 mk2 実機 LED セル順（下段 `4..8` が先）を入れ替える involution。
pub fn swap_pad_rows<T: Copy>(items: &[T; 8]) -> [T; 8] {
    [
        items[4], items[5], items[6], items[7], items[0], items[1], items[2], items[3],
    ]
}

pub fn derive_logical_pad_colors(surface: &ControlSurfaceState) -> [Rgb8; 8] {
    let mut colors = [Rgb8::OFF; 8];
    let cam_idx = surface.active_camera_index.min(3);

    // Top row (logical 0..4): Camera cuts 1..4
    for (i, slot) in colors.iter_mut().enumerate().take(4) {
        *slot = if i == cam_idx {
            if surface.blackout {
                Rgb8::new(90, 20, 30)
            } else {
                Rgb8::new(235, 245, 255) // Crisp bunker ice-white for active camera
            }
        } else {
            Rgb8::new(16, 30, 56) // Dim steel blue standby
        };
    }

    // Bottom row (logical 4..8): P5 Blackout, P6 Flash, P7 Cue, P8 ReleaseOverrides
    colors[4] = if surface.blackout {
        Rgb8::new(255, 36, 64) // Vivid crimson when Blackout engaged
    } else {
        Rgb8::new(42, 10, 16)
    };
    colors[5] = Rgb8::new(64, 72, 90); // Flash trigger standby
    colors[6] = Rgb8::new(10, 96, 120); // Cue trigger cyan

    let any_scene_override = surface.knobs.iter().take(6).any(|k| k.overridden);
    colors[7] = if any_scene_override {
        Rgb8::new(255, 159, 46) // Warm amber when manual overrides can be released
    } else {
        Rgb8::new(0, 0, 0)
    };

    colors
}

fn pack7(v: u8) -> [u8; 2] {
    [v >> 7, v & 0x7F]
}

pub fn encode_lpd8_led_sysex(logical_colors: &[Rgb8; 8]) -> [u8; 56] {
    let hw_cells = swap_pad_rows(logical_colors);
    let mut out = [0u8; 56];
    out[0..4].copy_from_slice(&MK2_SYSEX_HDR);
    out[4..7].copy_from_slice(&CMD_PAD_LED);
    let mut offset = 7usize;
    for c in &hw_cells {
        let r = pack7(c.r);
        let g = pack7(c.g);
        let b = pack7(c.b);
        out[offset..offset + 2].copy_from_slice(&r);
        out[offset + 2..offset + 4].copy_from_slice(&g);
        out[offset + 4..offset + 6].copy_from_slice(&b);
        offset += 6;
    }
    out[55] = SYSEX_EOX;
    out
}

pub fn encode_lpd8_program_get(program_1_to_4: u8) -> Option<[u8; 9]> {
    if !(1..=4).contains(&program_1_to_4) {
        return None;
    }
    Some([
        0xF0,
        0x47,
        0x7F,
        0x4C,
        CMD_PROGRAM_GET,
        0x00,
        0x01,
        program_1_to_4,
        SYSEX_EOX,
    ])
}
