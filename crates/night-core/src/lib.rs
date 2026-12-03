//! `night-core` — DarkNight の純粋データ・計算層（`data` + `calculations`）。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`, `mem_1Che9wteBbA793MrGhNT5v`

pub mod blueprint;
pub mod eval;
pub mod surface;
pub mod uniforms;

pub use blueprint::{
    AmbientSpec, BlueprintError, CameraRigSpec, GridPaletteSpec, GridSpec, LightSpec, ShaderSpec,
    SpaceBlueprint, SpaceEntity, parse_hex_srgb_to_linear,
};
pub use eval::{EvaluatedSpaceEntity, EvaluatedSpaceFrame, ResonanceInput, TimeUs, evaluate_space};
pub use surface::{ControlSurfaceState, KnobChannel, Lpd8Knob, Lpd8Pad};
pub use uniforms::{BunkerGpuUniforms, derive_bunker_uniforms};
