//! `night-core` — DarkNight の純粋データ・計算層（`data` + `calculations`）。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`

pub mod blueprint;
pub mod eval;
pub mod surface;

pub use blueprint::{
    AmbientSpec, BlueprintError, CameraRigSpec, GridSpec, LightSpec, ShaderSpec, SpaceBlueprint,
    SpaceEntity,
};
pub use eval::{EvaluatedSpaceEntity, EvaluatedSpaceFrame, ResonanceInput, TimeUs, evaluate_space};
pub use surface::{ControlSurfaceState, KnobChannel, Lpd8Knob, Lpd8Pad};
