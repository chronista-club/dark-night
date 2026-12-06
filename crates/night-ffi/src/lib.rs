//! `night-ffi` — Apple Vision Pro (`visionOS`) 向け C ABI 空間エンジンブリッジ。
//! Action: `mem_1ChfL19xRwj9Jhkr6B8XEs`, `mem_1Chm3m3fva3YZL2Gvz4gGF`

use std::slice;

use night_core::{
    BunkerGpuUniforms, BunkerRigGpuBuffer, ControlSurfaceState, DnvpPacket, EyeViewPose, Lpd8Knob,
    Lpd8Pad, RIG_GPU_BUFFER_BYTES, ResonanceInput, SpaceBlueprint, StoryPlayer, StorySpec, TimeUs,
    resolve_effective_resonance,
};
use night_script::PatternBank;

const BUNKER_KDL: &str = include_str!("../../../clubs/bunker.kdl");
const SHOWCASE_32S_KDL: &str = include_str!("../../../stories/showcase_32s.kdl");

const BUNDLED_PATTERNS: &[(&str, &str)] = &[
    (
        "01_bunker_breathe",
        include_str!("../../../patterns/01_bunker_breathe.luau"),
    ),
    (
        "02_tunnel_chase",
        include_str!("../../../patterns/02_tunnel_chase.luau"),
    ),
    (
        "03_radial_ripple",
        include_str!("../../../patterns/03_radial_ripple.luau"),
    ),
    (
        "04_spectrum_matrix",
        include_str!("../../../patterns/04_spectrum_matrix.luau"),
    ),
    (
        "05_ember_awakening",
        include_str!("../../../patterns/05_ember_awakening.luau"),
    ),
    (
        "06_cyber_scanlines",
        include_str!("../../../patterns/06_cyber_scanlines.luau"),
    ),
    (
        "07_rain_caustics",
        include_str!("../../../patterns/07_rain_caustics.luau"),
    ),
    (
        "08_laser_cathedral",
        include_str!("../../../patterns/08_laser_cathedral.luau"),
    ),
];

const REMOTE_LIVE_TIMEOUT_SEC: f64 = 2.5;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NightEyeViewC {
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub tangents: [f32; 4],
    pub depth_proj: [f32; 2],
}

pub struct NightVisionEngine {
    blueprint: SpaceBlueprint,
    surface: ControlSurfaceState,
    pattern_bank: PatternBank,
    story_player: StoryPlayer,
    demo_enabled: bool,
    exposure_scale: f32,
    last_cue: Option<(String, TimeUs)>,
    last_remote_at_sec: Option<f64>,
    last_remote_seq: Option<u64>,
    was_remote_live: bool,
    last_flash_seq: u8,
    last_cue_seq: u8,
    remote_resonance: ResonanceInput,
    cached_uniforms: BunkerGpuUniforms,
    cached_rig: BunkerRigGpuBuffer,
}

fn sec_to_time_us(sec: f64) -> TimeUs {
    if !sec.is_finite() || sec <= 0.0 {
        return TimeUs(0);
    }
    let us = (sec * 1_000_000.0).min((i64::MAX / 2) as f64) as i64;
    TimeUs(us)
}

fn knob_from_1based(idx: i32) -> Option<Lpd8Knob> {
    match idx {
        1 => Some(Lpd8Knob::CeilingIntensity),
        2 => Some(Lpd8Knob::GridDensity),
        3 => Some(Lpd8Knob::AccentMix),
        4 => Some(Lpd8Knob::FloorReflection),
        5 => Some(Lpd8Knob::ColorTemperature),
        6 => Some(Lpd8Knob::CameraOrbit),
        7 => Some(Lpd8Knob::ResonanceBlend),
        8 => Some(Lpd8Knob::MasterDimmer),
        _ => None,
    }
}

fn apply_exposure_scale(
    u: &mut BunkerGpuUniforms,
    rig: &mut BunkerRigGpuBuffer,
    exposure_scale: f32,
) {
    let s = if exposure_scale.is_finite() {
        exposure_scale.clamp(0.05, 2.5)
    } else {
        1.0
    };
    if (s - 1.0).abs() < 1e-5 {
        return;
    }
    u.light_controls[0] = (u.light_controls[0] * s).clamp(0.0, 48.0);
    u.light_controls[1] = (u.light_controls[1] * s).clamp(0.0, 48.0);
    u.surface_controls[3] = (u.surface_controls[3] * s).clamp(0.0, 32.0);
    rig.rig_meta[2] = (rig.rig_meta[2] * s).clamp(0.0, 24.0);
    for cell in &mut rig.grid_cells {
        cell[0] = (cell[0] * s).clamp(0.0, 48.0);
        cell[1] = (cell[1] * s).clamp(0.0, 48.0);
        cell[2] = (cell[2] * s).clamp(0.0, 48.0);
    }
}

impl NightVisionEngine {
    fn new(autoplay: bool) -> Self {
        let blueprint =
            SpaceBlueprint::parse_kdl(BUNKER_KDL).expect("embedded bunker.kdl must be valid");
        let story_spec = StorySpec::parse_kdl(SHOWCASE_32S_KDL)
            .expect("embedded showcase_32s.kdl must be valid");
        let mut story_player = StoryPlayer::new(story_spec);
        if autoplay {
            story_player.play(TimeUs(0));
        }
        let surface = ControlSurfaceState::new();
        let mut pattern_bank = PatternBank::from_named_sources(BUNDLED_PATTERNS);
        let res = ResonanceInput::default();
        let rig = pattern_bank.evaluate_frame(&blueprint, &surface, &res);
        let (cached_uniforms, cached_rig) = rig.to_gpu_buffers(&blueprint, &surface, &res, 1.0);

        Self {
            blueprint,
            surface,
            pattern_bank,
            story_player,
            demo_enabled: true,
            exposure_scale: 0.78,
            last_cue: None,
            last_remote_at_sec: None,
            last_remote_seq: None,
            was_remote_live: false,
            last_flash_seq: 0,
            last_cue_seq: 0,
            remote_resonance: ResonanceInput::default(),
            cached_uniforms,
            cached_rig,
        }
    }

    fn is_remote_live_at(&self, now_sec: f64) -> bool {
        self.last_remote_at_sec
            .is_some_and(|t| now_sec.is_finite() && (now_sec - t) <= REMOTE_LIVE_TIMEOUT_SEC)
    }

    fn advance_frame(&mut self, now_sec: f64) {
        let now_us = sec_to_time_us(now_sec);
        let remote_active = self.is_remote_live_at(now_sec);

        let res = if remote_active {
            self.was_remote_live = true;
            let mut r = self.remote_resonance.clone();
            r.playhead_time_us = now_us;
            r
        } else {
            if self.was_remote_live {
                self.was_remote_live = false;
                self.last_remote_seq = None;
                self.surface.clear_manual_overrides();
                self.surface.blackout = false;
            }
            if self.story_player.is_playing() {
                let outcome = self
                    .story_player
                    .advance(now_us, &self.blueprint, &mut self.surface);
                if let Some(pat_q) = &outcome.pattern_change {
                    let _ = self.pattern_bank.select_by_query(pat_q);
                }
                if let Some(cue) = outcome.emitted_cue {
                    self.last_cue = Some((cue, now_us));
                }
            }
            let pos = if self.story_player.is_playing() {
                self.story_player.position_sec(now_us)
            } else {
                12.0
            };
            let mut r = resolve_effective_resonance(
                false,
                false,
                self.demo_enabled,
                &self.remote_resonance,
                now_us,
                pos,
                self.story_player.spec().duration_sec,
            );
            if let Some((ref kind, at)) = self.last_cue {
                r.cue_kind = Some(kind.clone());
                r.cue_at_time_us = Some(at);
            }
            r
        };

        let rig = self
            .pattern_bank
            .evaluate_frame(&self.blueprint, &self.surface, &res);
        let (mut u, mut rig_buf) = rig.to_gpu_buffers(&self.blueprint, &self.surface, &res, 1.0);
        apply_exposure_scale(&mut u, &mut rig_buf, self.exposure_scale);
        self.cached_uniforms = u;
        self.cached_rig = rig_buf;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn night_engine_new(autoplay: bool) -> *mut NightVisionEngine {
    Box::into_raw(Box::new(NightVisionEngine::new(autoplay)))
}

/// # Safety
/// `engine` must be either null or a valid pointer returned by `night_engine_new` that has not yet been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_free(engine: *mut NightVisionEngine) {
    if !engine.is_null() {
        unsafe {
            drop(Box::from_raw(engine));
        }
    }
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_pattern_count(engine: *const NightVisionEngine) -> i32 {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    eng.pattern_bank.len() as i32
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_active_pattern_index(
    engine: *const NightVisionEngine,
) -> i32 {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return -1;
    };
    eng.pattern_bank
        .active_index()
        .map(|i| i as i32)
        .unwrap_or(-1)
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_select_pattern(
    engine: *mut NightVisionEngine,
    pattern_index: i32,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    if pattern_index < 0 {
        let _ = eng.pattern_bank.select_index(None);
    } else {
        let _ = eng.pattern_bank.select_index(Some(pattern_index as usize));
    }
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_story_playing(
    engine: *mut NightVisionEngine,
    playing: bool,
    now_sec: f64,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let now_us = sec_to_time_us(now_sec);
    if playing {
        eng.last_remote_at_sec = None;
        eng.last_remote_seq = None;
        eng.was_remote_live = false;
        eng.surface.clear_manual_overrides();
        eng.surface.blackout = false;
        eng.story_player.play(now_us);
    } else {
        eng.story_player.pause(now_us);
        eng.surface.clear_story_knobs();
    }
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_is_story_playing(engine: *const NightVisionEngine) -> bool {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return false;
    };
    eng.story_player.is_playing()
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_story_position_sec(
    engine: *const NightVisionEngine,
    now_sec: f64,
) -> f32 {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return 0.0;
    };
    eng.story_player.position_sec(sec_to_time_us(now_sec)) as f32
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_story_duration_sec(engine: *const NightVisionEngine) -> f32 {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return 32.0;
    };
    eng.story_player.spec().duration_sec as f32
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_rewind_story(engine: *mut NightVisionEngine, now_sec: f64) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    eng.surface.clear_manual_overrides();
    eng.surface.blackout = false;
    eng.story_player
        .rewind(sec_to_time_us(now_sec), &mut eng.surface);
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_exposure_scale(
    engine: *mut NightVisionEngine,
    scale: f32,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    if scale.is_finite() {
        eng.exposure_scale = scale.clamp(0.05, 2.5);
    }
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_is_demo_enabled(engine: *const NightVisionEngine) -> bool {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return false;
    };
    eng.demo_enabled
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_demo_enabled(
    engine: *mut NightVisionEngine,
    enabled: bool,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    eng.demo_enabled = enabled;
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_knob(
    engine: *mut NightVisionEngine,
    knob_index_1based: i32,
    normalized: f32,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let Some(knob) = knob_from_1based(knob_index_1based) else {
        return;
    };
    if normalized.is_finite() {
        eng.surface
            .turn_knob(knob, f64::from(normalized).clamp(0.0, 1.0));
    }
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_effective_knob(
    engine: *const NightVisionEngine,
    knob_index_1based: i32,
) -> f32 {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return 0.0;
    };
    let Some(knob) = knob_from_1based(knob_index_1based) else {
        return 0.0;
    };
    eng.surface.effective_knob_unit(knob) as f32
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_trigger_flash(engine: *mut NightVisionEngine, now_sec: f64) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    eng.surface.hit_pad(Lpd8Pad::Flash, sec_to_time_us(now_sec));
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_release_overrides(
    engine: *mut NightVisionEngine,
    now_sec: f64,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    eng.surface
        .hit_pad(Lpd8Pad::ReleaseOverrides, sec_to_time_us(now_sec));
}

/// # Safety
/// `engine` must be valid, and `bytes` must reference `len` readable bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_ingest_dnvp(
    engine: *mut NightVisionEngine,
    bytes: *const u8,
    len: usize,
    now_sec: f64,
) -> bool {
    if engine.is_null() || bytes.is_null() || len < night_core::DNVP_PACKET_BYTES {
        return false;
    }
    let eng = unsafe { &mut *engine };
    let raw = unsafe { slice::from_raw_parts(bytes, len) };
    let Some(pkt) = DnvpPacket::from_bytes(raw) else {
        return false;
    };
    let was_live = eng.is_remote_live_at(now_sec);
    if was_live
        && let Some(prev_seq) = eng.last_remote_seq
        && pkt.seq < prev_seq
        && !(pkt.seq <= 32 && prev_seq > 64)
        && prev_seq - pkt.seq < 256
    {
        return false;
    }
    eng.last_remote_seq = Some(pkt.seq);
    eng.last_remote_at_sec = Some(if now_sec.is_finite() { now_sec } else { 0.0 });
    let now_us = sec_to_time_us(now_sec);
    if eng.story_player.is_playing() {
        eng.story_player.pause(now_us);
    }
    let (res, pat_idx) = pkt.apply_to_receiver(
        &mut eng.surface,
        now_us,
        &mut eng.last_flash_seq,
        &mut eng.last_cue_seq,
    );
    eng.remote_resonance = res;
    if let Some(ref kind) = eng.remote_resonance.cue_kind {
        eng.last_cue = Some((kind.clone(), now_us));
    }
    let _ = eng.pattern_bank.select_index(pat_idx.map(usize::from));
    true
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_is_remote_live(
    engine: *const NightVisionEngine,
    now_sec: f64,
) -> bool {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return false;
    };
    eng.is_remote_live_at(now_sec)
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_advance_frame(engine: *mut NightVisionEngine, now_sec: f64) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    eng.advance_frame(now_sec);
}

/// # Safety
/// `engine` and `eye` must be valid non-null pointers; `out_uniforms_256` must point to >= 256 writable bytes,
/// and `out_rig_2816` must point to >= 2816 writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_fill_eye_buffers(
    engine: *const NightVisionEngine,
    eye: *const NightEyeViewC,
    out_uniforms_256: *mut u8,
    out_rig_2816: *mut u8,
) -> bool {
    if engine.is_null() || eye.is_null() || out_uniforms_256.is_null() || out_rig_2816.is_null() {
        return false;
    }
    let eng = unsafe { &*engine };
    let eye_c = unsafe { &*eye };

    let mut u = eng.cached_uniforms;
    let mut rig = eng.cached_rig;
    let pose = EyeViewPose {
        position: eye_c.position,
        right: eye_c.right,
        up: eye_c.up,
        forward: eye_c.forward,
        tangents: eye_c.tangents,
        depth_proj: eye_c.depth_proj,
    };
    pose.apply_to_buffers(&mut u, &mut rig);

    unsafe {
        std::ptr::copy_nonoverlapping(u.as_bytes().as_ptr(), out_uniforms_256, 256);
        std::ptr::copy_nonoverlapping(rig.as_bytes().as_ptr(), out_rig_2816, RIG_GPU_BUFFER_BYTES);
    }
    true
}
