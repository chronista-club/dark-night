//! AKAI LPD8 mk2 (`8 Pads × 8 Knobs`) 1:1 対応の演奏卓ステート。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`

use serde::{Deserialize, Serialize};

use crate::TimeUs;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(usize)]
pub enum Lpd8Knob {
    CeilingIntensity = 0,
    GridDensity = 1,
    AccentMix = 2,
    FloorReflection = 3,
    ColorTemperature = 4,
    CameraOrbit = 5,
    ResonanceBlend = 6,
    MasterDimmer = 7,
}

#[allow(non_upper_case_globals)]
impl Lpd8Knob {
    pub const SilhouetteBacklight: Self = Self::AccentMix;
    pub const FogDensity: Self = Self::FloorReflection;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(usize)]
pub enum Lpd8Pad {
    Camera1 = 0,
    Camera2 = 1,
    Camera3 = 2,
    Camera4 = 3,
    Blackout = 4,
    Flash = 5,
    SendCue = 6,
    ReleaseOverrides = 7,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnobChannel {
    pub value: f64,
    pub overridden: bool,
    pub released_from: Option<(f64, TimeUs)>,
    #[serde(default)]
    pub story_value: Option<f64>,
}

impl KnobChannel {
    const fn initial(value: f64) -> Self {
        Self {
            value,
            overridden: false,
            released_from: None,
            story_value: None,
        }
    }
}

pub(crate) const DEFAULT_KNOB_VALUES: [f64; 8] = [
    0.75, // K1: CeilingIntensity
    1.00, // K2: GridDensity
    0.70, // K3: AccentMix (legacy alias: SilhouetteBacklight)
    0.35, // K4: FloorReflection (legacy alias: FogDensity)
    0.35, // K5: ColorTemperature
    0.25, // K6: CameraOrbit
    0.70, // K7: ResonanceBlend (Master sensitivity — preserved across ReleaseOverrides)
    1.00, // K8: MasterDimmer (Master output — preserved across ReleaseOverrides)
];

const DEFAULT_KNOBS: [KnobChannel; 8] = [
    KnobChannel::initial(DEFAULT_KNOB_VALUES[0]),
    KnobChannel::initial(DEFAULT_KNOB_VALUES[1]),
    KnobChannel::initial(DEFAULT_KNOB_VALUES[2]),
    KnobChannel::initial(DEFAULT_KNOB_VALUES[3]),
    KnobChannel::initial(DEFAULT_KNOB_VALUES[4]),
    KnobChannel::initial(DEFAULT_KNOB_VALUES[5]),
    KnobChannel::initial(DEFAULT_KNOB_VALUES[6]),
    KnobChannel::initial(DEFAULT_KNOB_VALUES[7]),
];

/// K1..=K6 scene modulation knobs subject to `P8 (ReleaseOverrides)`.
const SCENE_OVERRIDE_KNOB_COUNT: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlSurfaceState {
    pub knobs: [KnobChannel; 8],
    pub active_camera_index: usize,
    pub blackout: bool,
    pub last_flash_at: Option<TimeUs>,
    pub emitted_cue_count: u64,
    #[serde(default)]
    pub pitch_bend: f64,
}

/// `Pitch` タッチストリップ (`-1.0..=1.0`, 中央 `0.0`) によるモメンタリ光量テンション倍率。
/// 上方向 (`+`) で最大 `2.35×` のブラインダー増光スウェル、下方向 (`-`) で最小 `0.14×` のダッキング減光を返す。
pub fn pitch_tension_scale(pitch_bend: f64) -> f64 {
    let b = if pitch_bend.is_finite() {
        pitch_bend.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    if b >= 0.0 {
        1.0 + 1.35 * b
    } else {
        (1.0 + 0.86 * b).max(0.14)
    }
}

/// `Pitch` タッチストリップ (`-1.0..=1.0`, 中央 `0.0`) による色温度テンション・バイアス (`[R, G, B]`)。
/// 上方向 (`+`) でクールホワイト〜氷青、下方向 (`-`) で深いウォームアンバーへ滑らかにシフトする。
pub fn pitch_tension_color_bias(pitch_bend: f64) -> [f32; 3] {
    let b = if pitch_bend.is_finite() {
        pitch_bend.clamp(-1.0, 1.0) as f32
    } else {
        0.0
    };
    if b >= 0.0 {
        [1.0 - 0.16 * b, 1.0 + 0.04 * b, 1.0 + 0.34 * b]
    } else {
        let d = -b;
        [1.0 + 0.36 * d, 1.0 - 0.12 * d, 1.0 - 0.52 * d]
    }
}

impl Default for ControlSurfaceState {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlSurfaceState {
    pub fn new() -> Self {
        Self {
            knobs: DEFAULT_KNOBS,
            active_camera_index: 0,
            blackout: false,
            last_flash_at: None,
            emitted_cue_count: 0,
            pitch_bend: 0.0,
        }
    }

    /// どのノブの `overridden` フラグも汚さずに、バネ復帰 `Pitch` ストリップの一時ベンド量 (`-1.0..=1.0`) を反映する。
    pub fn set_pitch_bend(&mut self, raw_bipolar: f64) {
        self.pitch_bend = if raw_bipolar.is_finite() {
            raw_bipolar.clamp(-1.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn turn_knob(&mut self, knob: Lpd8Knob, raw_value: f64) {
        let idx = knob as usize;
        let fallback = if self.knobs[idx].value.is_finite() {
            self.knobs[idx].value.clamp(0.0, 1.0)
        } else {
            DEFAULT_KNOB_VALUES[idx]
        };
        let sanitized = if raw_value.is_finite() {
            raw_value.clamp(0.0, 1.0)
        } else {
            fallback
        };
        let prev_story = self.knobs[idx].story_value;
        self.knobs[idx] = KnobChannel {
            value: sanitized,
            overridden: true,
            released_from: None,
            story_value: prev_story,
        };
    }

    /// Sets non-overriding Story automation value (`0.0..=1.0`) without lighting `P8` override LED
    /// or clobbering active manual LPD8 overrides.
    pub fn set_story_knob(&mut self, knob: Lpd8Knob, raw_value: f64) {
        if !raw_value.is_finite() {
            return;
        }
        let idx = knob as usize;
        self.knobs[idx].story_value = Some(raw_value.clamp(0.0, 1.0));
    }

    pub fn clear_story_knobs(&mut self) {
        for ch in &mut self.knobs {
            ch.story_value = None;
        }
    }

    /// Resets manual `overridden` and `released_from` flags across all 8 knob channels
    /// (used when finishing a Live Capture so replaying the captured Story is not masked).
    pub fn clear_manual_overrides(&mut self) {
        self.pitch_bend = 0.0;
        for (idx, ch) in self.knobs.iter_mut().enumerate() {
            if ch.overridden || ch.released_from.is_some() {
                ch.overridden = false;
                ch.released_from = None;
                ch.value = DEFAULT_KNOB_VALUES[idx];
            }
        }
    }

    pub fn effective_knob_unit(&self, knob: Lpd8Knob) -> f64 {
        let idx = knob as usize;
        let ch = &self.knobs[idx];
        let raw = if ch.overridden {
            ch.value
        } else if let Some(sv) = ch.story_value {
            sv
        } else {
            ch.value
        };
        if raw.is_finite() {
            raw.clamp(0.0, 1.0)
        } else {
            DEFAULT_KNOB_VALUES[idx]
        }
    }

    pub fn nudge_knob(&mut self, knob: Lpd8Knob, delta: f64) {
        let current = self.effective_knob_unit(knob);
        let step = if delta.is_finite() { delta } else { 0.0 };
        self.turn_knob(knob, (current + step).clamp(0.0, 1.0));
    }

    pub fn hit_pad(&mut self, pad: Lpd8Pad, at: TimeUs) {
        match pad {
            Lpd8Pad::Camera1 => self.active_camera_index = 0,
            Lpd8Pad::Camera2 => self.active_camera_index = 1,
            Lpd8Pad::Camera3 => self.active_camera_index = 2,
            Lpd8Pad::Camera4 => self.active_camera_index = 3,
            Lpd8Pad::Blackout => self.blackout = !self.blackout,
            Lpd8Pad::Flash => self.last_flash_at = Some(at),
            Lpd8Pad::SendCue => self.emitted_cue_count = self.emitted_cue_count.saturating_add(1),
            Lpd8Pad::ReleaseOverrides => {
                for (idx, ch) in self
                    .knobs
                    .iter_mut()
                    .enumerate()
                    .take(SCENE_OVERRIDE_KNOB_COUNT)
                {
                    let def_val = DEFAULT_KNOB_VALUES[idx];
                    if ch.overridden {
                        let from_val = if ch.value.is_finite() {
                            ch.value.clamp(0.0, 1.0)
                        } else {
                            def_val
                        };
                        ch.released_from = Some((from_val, at));
                    }
                    ch.overridden = false;
                    ch.value = def_val;
                }
            }
        }
    }
}
