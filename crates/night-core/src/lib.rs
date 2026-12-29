//! `night-core` — DarkNight の純粋データ・計算層（`data` + `calculations`）。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`, `mem_1Che9wteBbA793MrGhNT5v`

pub mod blueprint;
pub mod burst_resonance;
pub mod control_patch;
pub mod demo;
pub mod eval;
pub mod field_resonance;
pub mod locale;
pub mod lpd8_midi;
pub mod minilab_vm;
pub mod rig;
pub mod story;
pub mod surface;
pub mod uniforms;
pub mod vision_sync;

pub use blueprint::{
    AmbientSpec, BlueprintError, CameraRigSpec, GridPaletteSpec, GridSpec, LightSpec, ShaderSpec,
    SpaceBlueprint, SpaceEntity, parse_hex_srgb_to_linear,
};
pub use burst_resonance::{
    AUDIO_CHUNK_HEADER_LEN, BurstSlotUpdate, BurstSlotValue, BurstTempo, BurstTimeline, CUE_SLOT,
    ENERGY_SLOT, MAX_CUE_KIND_BYTES, MAX_VALID_TIME_US, OutboundFeedItem, OutboundSurfaceTracker,
    PRESENCE_SLOT, PULSE_SLOT, TIMELINE_SLOT, TimedResonanceBuffer, is_sane_time_us,
};
pub use control_patch::{
    SpacePatchOutcome, apply_gear_event_to_surface, apply_lpd8_event_to_surface,
    derive_minilab_pad_colors,
};
pub use demo::{
    DEMO_BPM, LiveResonanceSources, ResonanceSource, evaluate_demo_resonance,
    resolve_effective_resonance, resolve_effective_resonance_with_field,
};
pub use eval::{EvaluatedSpaceEntity, EvaluatedSpaceFrame, ResonanceInput, TimeUs, evaluate_space};
pub use field_resonance::{
    ClubFieldTarget, DARK_NIGHT_CUE_LABEL, DEFAULT_FIELD_NAME, FieldLightDirective,
    FieldResonanceBuffer, FieldTargetError, FieldVisionDirective, FieldVisionPlanner,
    ListedFieldEntry, MAX_VALID_STORY_ELAPSED_US, PRESENCE_LIST_METHOD, SOUND_BASS_SLOT,
    SOUND_DRUMS_SLOT, SOUND_GUITAR_SLOT, SOUND_KBD_SLOT, SoundStemKind, SoundStemState,
    SoundStemsSnapshot, VISION_CAMERA_SLOT, VISION_LIGHT_SLOT, apply_vision_directive,
    camera_index_to_vision_rig, parse_and_select_listed_field, parse_vision_directive,
    select_preferred_listed_field, valid_story_elapsed_us, vision_rig_to_camera_index,
};
pub use locale::{
    AppLocale, FieldHudStatus, HudSnapshot, UserPrefs, format_localized_hud_title,
    format_localized_hud_title_with_field,
};
pub use lpd8_midi::{
    Lpd8InputEvent, Lpd8MidiMapper, Rgb8, derive_logical_pad_colors, encode_lpd8_led_sysex,
    encode_lpd8_program_get, swap_pad_rows,
};
pub use minilab_vm::{
    GearControlEvent, MiniLabEncoderMode, MiniLabLedColor, MiniLabVm, encode_minilab_pad_led_sysex,
    encode_minilab_param_get_sysex, pad_control_id, quantize_rgb_to_minilab,
};
pub use rig::{
    BunkerRigGpuBuffer, CEILING_OVERVIEW_CELLS, CEILING_OVERVIEW_COLS, CEILING_OVERVIEW_RGB_BYTES,
    CEILING_OVERVIEW_ROWS, CUSTOM_PARAM_COUNT, MAX_GRID_CELLS, RIG_GPU_BUFFER_BYTES, SceneRigState,
    blend_knob_channel, derive_ceiling_overview_srgb_112,
};
pub use story::{
    StoryClip, StoryCurve, StoryError, StoryEvent, StoryEventKind, StoryPlayer, StoryRecorder,
    StorySpec, StoryStepOutcome,
};
pub use surface::{
    ControlSurfaceState, KnobChannel, Lpd8Knob, Lpd8Pad, pitch_tension_color_bias,
    pitch_tension_scale,
};
pub use uniforms::{BunkerGpuUniforms, derive_bunker_uniforms};
pub use vision_sync::{
    DNVP_AUTH_TAG_BYTES, DNVP_PACKET_BYTES, DNVP_SIGNED_PACKET_BYTES, DnvpPacket, EyeViewPose,
};
