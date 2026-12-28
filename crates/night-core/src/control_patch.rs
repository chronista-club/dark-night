//! 機種非依存の空間コントロールパッチ（クッション②: Space Control Patch）。
//! Action: `mem_1CiTQercLpu5Vex4Qt4WcC`
//! Spec & Design: `docs/spec/13-minilab-gear-vm.md`, `docs/design/13-minilab-gear-vm.md`

use serde::{Deserialize, Serialize};

use crate::TimeUs;
use crate::lpd8_midi::{Lpd8InputEvent, Rgb8, derive_logical_pad_colors};
use crate::minilab_vm::GearControlEvent;
use crate::surface::{ControlSurfaceState, DEFAULT_KNOB_VALUES, Lpd8Knob, Lpd8Pad};

const CORE_KNOBS: [Lpd8Knob; 8] = [
    Lpd8Knob::CeilingIntensity,
    Lpd8Knob::GridDensity,
    Lpd8Knob::AccentMix,
    Lpd8Knob::FloorReflection,
    Lpd8Knob::ColorTemperature,
    Lpd8Knob::CameraOrbit,
    Lpd8Knob::ResonanceBlend,
    Lpd8Knob::MasterDimmer,
];

const BANK1_PADS: [Lpd8Pad; 8] = [
    Lpd8Pad::Camera1,
    Lpd8Pad::Camera2,
    Lpd8Pad::Camera3,
    Lpd8Pad::Camera4,
    Lpd8Pad::Blackout,
    Lpd8Pad::Flash,
    Lpd8Pad::SendCue,
    Lpd8Pad::ReleaseOverrides,
];

const COARSE_REL_STEP_PER_TICK: f64 = 0.015;
const FINE_REL_STEP_PER_TICK: f64 = 0.005;

/// `ControlSurfaceState` への適用結果と上位エンジン（`PatternBank` / `FieldLink`）への指示。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpacePatchOutcome {
    NoOp,
    SurfaceChanged,
    CueTriggered,
    SelectPattern(usize),
    StepPattern(i32),
}

/// 正規化された `GearControlEvent` を `ControlSurfaceState` へ適用する。
pub fn apply_gear_event_to_surface(
    surface: &mut ControlSurfaceState,
    event: GearControlEvent,
    at: TimeUs,
) -> SpacePatchOutcome {
    match event {
        GearControlEvent::KnobAbsolute { index, normalized } => {
            if (index as usize) < 8 {
                surface.turn_knob(CORE_KNOBS[index as usize], normalized);
                SpacePatchOutcome::SurfaceChanged
            } else if (index as usize) < 16 {
                surface.turn_knob(CORE_KNOBS[(index as usize) - 8], normalized);
                SpacePatchOutcome::SurfaceChanged
            } else {
                SpacePatchOutcome::NoOp
            }
        }
        GearControlEvent::EncoderDelta { index, ticks } => {
            if ticks == 0 {
                return SpacePatchOutcome::NoOp;
            }
            if (index as usize) < 8 {
                surface.nudge_knob(
                    CORE_KNOBS[index as usize],
                    f64::from(ticks) * COARSE_REL_STEP_PER_TICK,
                );
                SpacePatchOutcome::SurfaceChanged
            } else if (index as usize) < 16 {
                surface.nudge_knob(
                    CORE_KNOBS[(index as usize) - 8],
                    f64::from(ticks) * FINE_REL_STEP_PER_TICK,
                );
                SpacePatchOutcome::SurfaceChanged
            } else {
                SpacePatchOutcome::NoOp
            }
        }
        GearControlEvent::EncoderPush { index, pressed } => {
            if !pressed {
                return SpacePatchOutcome::NoOp;
            }
            match index {
                0 => {
                    surface.blackout = false;
                    surface.hit_pad(Lpd8Pad::ReleaseOverrides, at);
                    SpacePatchOutcome::SurfaceChanged
                }
                8 => SpacePatchOutcome::StepPattern(1),
                _ => SpacePatchOutcome::NoOp,
            }
        }
        GearControlEvent::PadPress { index, velocity } => {
            if velocity == 0 {
                return SpacePatchOutcome::NoOp;
            }
            if (index as usize) < 8 {
                let pad = BANK1_PADS[index as usize];
                if pad == Lpd8Pad::ReleaseOverrides {
                    surface.blackout = false;
                }
                surface.hit_pad(pad, at);
                if pad == Lpd8Pad::SendCue {
                    SpacePatchOutcome::CueTriggered
                } else {
                    SpacePatchOutcome::SurfaceChanged
                }
            } else if (index as usize) < 16 {
                SpacePatchOutcome::SelectPattern((index as usize) - 8)
            } else {
                SpacePatchOutcome::NoOp
            }
        }
        GearControlEvent::PadRelease { .. } | GearControlEvent::KeyOff { .. } => {
            SpacePatchOutcome::NoOp
        }
        GearControlEvent::ModStrip { normalized } => {
            surface.turn_knob(Lpd8Knob::FloorReflection, normalized);
            SpacePatchOutcome::SurfaceChanged
        }
        GearControlEvent::PitchBend { bipolar } => {
            let base_orbit = DEFAULT_KNOB_VALUES[Lpd8Knob::CameraOrbit as usize];
            let bent_orbit = (base_orbit + bipolar * 0.50).clamp(0.0, 1.0);
            surface.turn_knob(Lpd8Knob::CameraOrbit, bent_orbit);
            if bipolar.abs() > 0.88 {
                surface.hit_pad(Lpd8Pad::Flash, at);
            }
            SpacePatchOutcome::SurfaceChanged
        }
        GearControlEvent::KeyOn { note, velocity, .. } => {
            if velocity == 0 {
                return SpacePatchOutcome::NoOp;
            }
            // 25鍵の演奏で空間フラッシュ + 音高クラスとベロシティに応じたアクセント混色をリアルタイム変調
            surface.hit_pad(Lpd8Pad::Flash, at);
            let pitch_class = f64::from(note % 12) / 11.0;
            let vel_norm = f64::from(velocity.min(127)) / 127.0;
            let accent = (pitch_class * 0.65 + vel_norm * 0.35).clamp(0.0, 1.0);
            surface.turn_knob(Lpd8Knob::AccentMix, accent);
            SpacePatchOutcome::SurfaceChanged
        }
    }
}

/// 既存の AKAI LPD8 mk2 イベントも同じ `SpacePatchOutcome` 契約に合流させる後方互換ブリッジ。
pub fn apply_lpd8_event_to_surface(
    surface: &mut ControlSurfaceState,
    event: Lpd8InputEvent,
    at: TimeUs,
) -> SpacePatchOutcome {
    match event {
        Lpd8InputEvent::Knob { knob, normalized } => {
            surface.turn_knob(knob, normalized);
            SpacePatchOutcome::SurfaceChanged
        }
        Lpd8InputEvent::Pad(pad) => {
            if pad == Lpd8Pad::ReleaseOverrides {
                surface.blackout = false;
            }
            surface.hit_pad(pad, at);
            if pad == Lpd8Pad::SendCue {
                SpacePatchOutcome::CueTriggered
            } else {
                SpacePatchOutcome::SurfaceChanged
            }
        }
    }
}

/// MiniLab mkII の全 16 パッド（Bank 1 `0..8`: カメラ・演出、Bank 2 `8..16`: Luau パターン `0..8`）の論理 RGB を導出する。
pub fn derive_minilab_pad_colors(
    surface: &ControlSurfaceState,
    active_pattern_index: Option<usize>,
    pattern_count: usize,
) -> [Rgb8; 16] {
    let mut out = [Rgb8::OFF; 16];
    let bank1 = derive_logical_pad_colors(surface);
    out[0..8].copy_from_slice(&bank1);

    let max_pats = pattern_count.min(8);
    for slot in 0..max_pats {
        out[8 + slot] = if active_pattern_index == Some(slot) {
            if surface.blackout {
                Rgb8::new(220, 40, 220) // Magenta when pattern selected under blackout
            } else {
                Rgb8::new(20, 220, 80) // Crisp emerald green for active Luau pattern
            }
        } else {
            Rgb8::new(16, 30, 56) // Standby steel blue
        };
    }
    out
}
