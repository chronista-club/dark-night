//! `night-ffi` — Apple Vision Pro (`visionOS`) 向け C ABI 空間エンジンブリッジ。
//! Action: `mem_1ChfL19xRwj9Jhkr6B8XEs`, `mem_1Chm3m3fva3YZL2Gvz4gGF`

use std::slice;

use night_core::{
    BunkerGpuUniforms, BunkerRigGpuBuffer, CEILING_OVERVIEW_RGB_BYTES, ControlSurfaceState,
    DNVP_PACKET_BYTES, DNVP_SIGNED_PACKET_BYTES, DnvpPacket, EyeViewPose, FieldLightDirective,
    FieldVisionDirective, GearControlEvent, Lpd8InputEvent, Lpd8Knob, Lpd8MidiMapper, Lpd8Pad,
    MAX_CUE_KIND_BYTES, MiniLabVm, RIG_GPU_BUFFER_BYTES, ResonanceInput, SceneRigState,
    SpaceBlueprint, SpacePatchOutcome, StoryPlayer, StorySpec, TimeUs, apply_gear_event_to_surface,
    apply_lpd8_event_to_surface, apply_vision_directive, derive_ceiling_overview_srgb_112,
    derive_logical_pad_colors, derive_minilab_pad_colors, encode_lpd8_led_sysex,
    resolve_effective_resonance, valid_story_elapsed_us,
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

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NightMiniLabTelemetryC {
    pub pitch_bend: f32,
    pub mod_wheel: f32,
    pub last_pad_bank: u8,
    pub last_active_pad: i8,
    pub bank_event_seq: u16,
    pub active_notes_bitmap: [u8; 16],
}

impl Default for NightMiniLabTelemetryC {
    fn default() -> Self {
        Self {
            pitch_bend: 0.0,
            mod_wheel: 0.35,
            last_pad_bank: 0,
            last_active_pad: -1,
            bank_event_seq: 0,
            active_notes_bitmap: [0u8; 16],
        }
    }
}

pub struct NightVisionEngine {
    blueprint: SpaceBlueprint,
    surface: ControlSurfaceState,
    pattern_bank: PatternBank,
    story_player: StoryPlayer,
    minilab_vm: MiniLabVm,
    minilab_telemetry: NightMiniLabTelemetryC,
    virtual_notes_bitmap: [u8; 16],
    lpd8_mapper: Lpd8MidiMapper,
    demo_enabled: bool,
    exposure_scale: f32,
    last_cue: Option<(String, TimeUs)>,
    dnvp_secret: Option<Vec<u8>>,
    last_remote_at_sec: Option<f64>,
    last_remote_seq: Option<u64>,
    was_remote_live: bool,
    last_flash_seq: u8,
    last_cue_seq: u8,
    remote_resonance: ResonanceInput,
    field_active: bool,
    field_energy_rms: f64,
    field_energy_peak: f64,
    field_bpm: Option<f64>,
    field_playing: bool,
    field_time_origin_us: Option<TimeUs>,
    field_cue: Option<(String, TimeUs)>,
    cached_resonance: ResonanceInput,
    cached_rig_state: SceneRigState,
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
    fn new_with_options(autoplay: bool, demo_enabled: bool, exposure_scale: f32) -> Self {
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
            minilab_vm: MiniLabVm::new(),
            minilab_telemetry: NightMiniLabTelemetryC::default(),
            virtual_notes_bitmap: [0u8; 16],
            lpd8_mapper: Lpd8MidiMapper::new(),
            demo_enabled,
            exposure_scale,
            last_cue: None,
            dnvp_secret: None,
            last_remote_at_sec: None,
            last_remote_seq: None,
            was_remote_live: false,
            last_flash_seq: 0,
            last_cue_seq: 0,
            remote_resonance: ResonanceInput::default(),
            field_active: false,
            field_energy_rms: 0.0,
            field_energy_peak: 0.0,
            field_bpm: None,
            field_playing: false,
            field_time_origin_us: None,
            field_cue: None,
            cached_resonance: res,
            cached_rig_state: rig,
            cached_uniforms,
            cached_rig,
        }
    }

    fn new(autoplay: bool) -> Self {
        Self::new_with_options(autoplay, true, 0.78)
    }

    fn sync_active_notes_telemetry(&mut self) {
        let hw = self.minilab_vm.active_notes_bitmap();
        let mut combined = [0u8; 16];
        for i in 0..16 {
            combined[i] = hw[i] | self.virtual_notes_bitmap[i];
        }
        self.minilab_telemetry.active_notes_bitmap = combined;
    }

    fn is_remote_live_at(&self, now_sec: f64) -> bool {
        self.last_remote_at_sec
            .is_some_and(|t| now_sec.is_finite() && (now_sec - t) <= REMOTE_LIVE_TIMEOUT_SEC)
    }

    fn latest_cue(&self) -> Option<(String, TimeUs)> {
        match (&self.field_cue, &self.last_cue) {
            (Some(fc), Some(sc)) => {
                if fc.1 >= sc.1 {
                    Some(fc.clone())
                } else {
                    Some(sc.clone())
                }
            }
            (Some(fc), None) => Some(fc.clone()),
            (None, Some(sc)) => Some(sc.clone()),
            (None, None) => None,
        }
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
                if self.dnvp_secret.is_none() {
                    self.last_remote_seq = None;
                }
                self.surface.clear_manual_overrides();
                self.minilab_telemetry.pitch_bend = 0.0;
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

            let mut r = if self.field_active {
                ResonanceInput {
                    time_origin_us: self.field_time_origin_us.unwrap_or(TimeUs(0)),
                    playhead_time_us: now_us,
                    energy_rms: self.field_energy_rms,
                    energy_peak: self.field_energy_peak,
                    pulse_bpm: self.field_bpm,
                    cue_kind: None,
                    cue_at_time_us: None,
                }
            } else {
                let pos = if self.story_player.is_playing() {
                    self.story_player.position_sec(now_us)
                } else {
                    12.0
                };
                resolve_effective_resonance(
                    false,
                    false,
                    self.demo_enabled,
                    &self.remote_resonance,
                    now_us,
                    pos,
                    self.story_player.spec().duration_sec,
                )
            };
            if let Some((kind, at)) = self.latest_cue() {
                r.cue_kind = Some(kind);
                r.cue_at_time_us = Some(at);
            }
            r
        };

        let rig = self
            .pattern_bank
            .evaluate_frame(&self.blueprint, &self.surface, &res);
        let (mut u, mut rig_buf) = rig.to_gpu_buffers(&self.blueprint, &self.surface, &res, 1.0);
        apply_exposure_scale(&mut u, &mut rig_buf, self.exposure_scale);
        self.cached_resonance = res;
        self.cached_rig_state = rig;
        self.cached_uniforms = u;
        self.cached_rig = rig_buf;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn night_engine_new(autoplay: bool) -> *mut NightVisionEngine {
    Box::into_raw(Box::new(NightVisionEngine::new(autoplay)))
}

/// Creates a macOS main-window engine in static standby (`autoplay = false`, `demo_enabled = false`, `exposure_scale = 1.0`).
#[unsafe(no_mangle)]
pub extern "C" fn night_engine_new_standby() -> *mut NightVisionEngine {
    Box::into_raw(Box::new(NightVisionEngine::new_with_options(
        false, false, 1.0,
    )))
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
        if eng.dnvp_secret.is_none() {
            eng.last_remote_seq = None;
        }
        eng.was_remote_live = false;
        eng.surface.clear_manual_overrides();
        eng.minilab_telemetry.pitch_bend = 0.0;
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
    eng.minilab_telemetry.pitch_bend = 0.0;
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

/// Configures or clears the shared HMAC-SHA256 pairing secret for `DNVP v2` (88-byte) sync.
/// Passing `secret_len == 0` clears the secret (reverting to unauthenticated 72B v1 for local unit tests).
///
/// # Safety
/// `engine` must be null or a valid mutable pointer; when `secret_len > 0`, `secret_bytes` must reference `secret_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_dnvp_secret(
    engine: *mut NightVisionEngine,
    secret_bytes: *const u8,
    secret_len: usize,
) -> bool {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return false;
    };
    if secret_len == 0 {
        if eng.dnvp_secret.is_some() {
            eng.last_remote_seq = None;
        }
        eng.dnvp_secret = None;
        return true;
    }
    if secret_bytes.is_null() || secret_len > 256 {
        return false;
    }
    let raw = unsafe { slice::from_raw_parts(secret_bytes, secret_len) };
    if eng.dnvp_secret.as_deref() != Some(raw) {
        eng.dnvp_secret = Some(raw.to_vec());
        eng.last_remote_seq = None;
    }
    true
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
    if engine.is_null() || bytes.is_null() || len < DNVP_PACKET_BYTES {
        return false;
    }
    let eng = unsafe { &mut *engine };
    let raw = unsafe { slice::from_raw_parts(bytes, len) };
    let is_authenticated_v2 = eng.dnvp_secret.is_some();
    let pkt = if let Some(secret) = eng.dnvp_secret.as_deref() {
        let Some(verified) = DnvpPacket::from_signed_bytes(raw, secret) else {
            return false;
        };
        verified
    } else {
        let Some(parsed) = DnvpPacket::from_bytes(raw) else {
            return false;
        };
        parsed
    };
    if is_authenticated_v2 {
        // Under authenticated DNVP v2, enforce strict monotonic sequence numbers across the entire
        // pairing-key lifetime (including across >2.5s idle gaps) so captured signed packets cannot be replayed.
        if let Some(prev_seq) = eng.last_remote_seq
            && pkt.seq <= prev_seq
        {
            return false;
        }
    } else {
        let was_live = eng.is_remote_live_at(now_sec);
        if was_live
            && let Some(prev_seq) = eng.last_remote_seq
            && pkt.seq <= prev_seq
            && !(pkt.seq <= 32 && prev_seq > 64)
            && prev_seq - pkt.seq < 256
        {
            return false;
        }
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

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_camera_count(engine: *const NightVisionEngine) -> i32 {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    eng.blueprint.cameras.len() as i32
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_active_camera_index(engine: *const NightVisionEngine) -> i32 {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    eng.surface.active_camera_index as i32
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_active_camera(
    engine: *mut NightVisionEngine,
    camera_index: i32,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    if eng.blueprint.cameras.is_empty() {
        return;
    }
    let clamped = camera_index
        .max(0)
        .min((eng.blueprint.cameras.len() - 1) as i32) as usize;
    eng.surface.active_camera_index = clamped;
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_is_blackout(engine: *const NightVisionEngine) -> bool {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return false;
    };
    eng.surface.blackout
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_blackout(engine: *mut NightVisionEngine, blackout: bool) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    eng.surface.blackout = blackout;
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_is_knob_overridden(
    engine: *const NightVisionEngine,
    knob_index_1based: i32,
) -> bool {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return false;
    };
    let Some(knob) = knob_from_1based(knob_index_1based) else {
        return false;
    };
    let ch = &eng.surface.knobs[knob as usize];
    ch.overridden || ch.story_value.is_some()
}

/// # Safety
/// `engine` must be null or a valid pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_has_lighting_override(
    engine: *const NightVisionEngine,
) -> bool {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return false;
    };
    let has_mod = |k: Lpd8Knob| {
        let ch = &eng.surface.knobs[k as usize];
        ch.overridden || ch.story_value.is_some()
    };
    eng.surface.blackout
        || has_mod(Lpd8Knob::CeilingIntensity)
        || has_mod(Lpd8Knob::GridDensity)
        || has_mod(Lpd8Knob::AccentMix)
        || has_mod(Lpd8Knob::FloorReflection)
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_set_field_resonance(
    engine: *mut NightVisionEngine,
    active: bool,
    rms: f64,
    peak: f64,
    bpm: f64,
    has_bpm: bool,
    playing: bool,
    story_beat: f64,
    has_story_beat: bool,
    now_sec: f64,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    eng.field_active = active;
    eng.field_energy_rms = if rms.is_finite() {
        rms.clamp(0.0, 1.0)
    } else {
        0.0
    };
    eng.field_energy_peak = if peak.is_finite() {
        peak.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let valid_bpm = if has_bpm && bpm.is_finite() && (1.0..=1_000.0).contains(&bpm) {
        Some(bpm)
    } else {
        None
    };
    let was_playing = eng.field_playing;
    let prev_bpm = eng.field_bpm;
    eng.field_bpm = valid_bpm;
    eng.field_playing = playing;

    let now_us = sec_to_time_us(now_sec);
    let valid_elapsed_us = if has_story_beat {
        valid_bpm.and_then(|b| valid_story_elapsed_us(b, story_beat))
    } else {
        None
    };
    if active
        && playing
        && let (Some(elapsed_us), Some(b)) = (valid_elapsed_us, valid_bpm)
    {
        let implied = TimeUs(now_us.0.saturating_sub(elapsed_us));
        let bpm_changed = match prev_bpm {
            Some(pb) => (pb - b).abs() > 0.01,
            None => true,
        };
        let drift_exceeded = eng
            .field_time_origin_us
            .is_none_or(|cur| cur.0.abs_diff(implied.0) > 25_000);
        if !was_playing || bpm_changed || drift_exceeded {
            eng.field_time_origin_us = Some(implied);
        }
    } else if !playing || !active || (has_story_beat && valid_elapsed_us.is_none()) {
        eng.field_time_origin_us = None;
    }
}

/// # Safety
/// `engine` must be null or a valid mutable pointer; when `kind_len > 0`, `kind_utf8` must point to `kind_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_trigger_field_cue(
    engine: *mut NightVisionEngine,
    kind_utf8: *const u8,
    kind_len: usize,
    now_sec: f64,
) {
    if engine.is_null() || (kind_len > 0 && kind_utf8.is_null()) {
        return;
    }
    let eng = unsafe { &mut *engine };
    let bytes = if kind_len == 0 {
        &[][..]
    } else {
        unsafe { slice::from_raw_parts(kind_utf8, kind_len) }
    };
    let Ok(raw) = std::str::from_utf8(bytes) else {
        return;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_CUE_KIND_BYTES {
        return;
    }
    eng.field_cue = Some((trimmed.to_string(), sec_to_time_us(now_sec)));
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_apply_vision_light(
    engine: *mut NightVisionEngine,
    ceiling: f64,
    has_ceiling: bool,
    floor: f64,
    has_floor: bool,
    density: f64,
    has_density: bool,
    accent_mix: f64,
    has_accent_mix: bool,
    blackout: bool,
    released: bool,
    now_sec: f64,
) -> bool {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return false;
    };
    let directive = FieldVisionDirective::Light(FieldLightDirective {
        ceiling: has_ceiling.then_some(ceiling).filter(|v| v.is_finite()),
        floor: has_floor.then_some(floor).filter(|v| v.is_finite()),
        density: has_density.then_some(density).filter(|v| v.is_finite()),
        accent_mix: has_accent_mix
            .then_some(accent_mix)
            .filter(|v| v.is_finite()),
        blackout,
        released,
    });
    apply_vision_directive(
        &mut eng.surface,
        &eng.blueprint,
        &directive,
        sec_to_time_us(now_sec),
    )
}

/// # Safety
/// `engine`, `out_uniforms_256` (>= 256 writable bytes), and `out_rig_2816` (>= 2816 writable bytes) must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_fill_camera_buffers(
    engine: *const NightVisionEngine,
    aspect: f32,
    out_uniforms_256: *mut u8,
    out_rig_2816: *mut u8,
) -> bool {
    if engine.is_null() || out_uniforms_256.is_null() || out_rig_2816.is_null() {
        return false;
    }
    let eng = unsafe { &*engine };
    let safe_aspect = if aspect.is_finite() && aspect > 0.01 {
        aspect
    } else {
        16.0 / 9.0
    };
    let (mut u, mut rig) = eng.cached_rig_state.to_gpu_buffers(
        &eng.blueprint,
        &eng.surface,
        &eng.cached_resonance,
        safe_aspect,
    );
    apply_exposure_scale(&mut u, &mut rig, eng.exposure_scale);

    unsafe {
        std::ptr::copy_nonoverlapping(u.as_bytes().as_ptr(), out_uniforms_256, 256);
        std::ptr::copy_nonoverlapping(rig.as_bytes().as_ptr(), out_rig_2816, RIG_GPU_BUFFER_BYTES);
    }
    true
}

/// # Safety
/// `engine` and `out_rgb_24` (>= 24 writable bytes) must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_fill_pad_leds(
    engine: *const NightVisionEngine,
    out_rgb_24: *mut u8,
) -> bool {
    if engine.is_null() || out_rgb_24.is_null() {
        return false;
    }
    let eng = unsafe { &*engine };
    let mut flat = [0u8; 24];
    for (i, rgb) in eng.cached_rig_state.pad_leds.iter().enumerate() {
        flat[i * 3] = rgb.r;
        flat[i * 3 + 1] = rgb.g;
        flat[i * 3 + 2] = rgb.b;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(flat.as_ptr(), out_rgb_24, 24);
    }
    true
}

/// # Safety
/// `engine` and `out_dnvp` (>= `out_cap` writable bytes) must be valid non-null pointers.
/// Returns `88` (`DNVP_SIGNED_PACKET_BYTES`) when a DNVP pairing secret is set, `72` (`DNVP_PACKET_BYTES`) otherwise, or `0` if `out_cap` is too small.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_encode_dnvp(
    engine: *const NightVisionEngine,
    seq: u64,
    flash_seq: u8,
    out_dnvp: *mut u8,
    out_cap: usize,
) -> usize {
    if engine.is_null() || out_dnvp.is_null() {
        return 0;
    }
    let eng = unsafe { &*engine };
    let pat_idx = eng.pattern_bank.active_index().map(|i| i.min(254) as u8);
    let pkt =
        DnvpPacket::from_live_state(&eng.surface, &eng.cached_resonance, pat_idx, seq, flash_seq);
    if let Some(secret) = eng.dnvp_secret.as_deref() {
        if out_cap < DNVP_SIGNED_PACKET_BYTES {
            return 0;
        }
        let Some(signed) = pkt.to_signed_bytes(secret) else {
            return 0;
        };
        unsafe {
            std::ptr::copy_nonoverlapping(signed.as_ptr(), out_dnvp, DNVP_SIGNED_PACKET_BYTES);
        }
        DNVP_SIGNED_PACKET_BYTES
    } else {
        if out_cap < DNVP_PACKET_BYTES {
            return 0;
        }
        let bytes = pkt.to_bytes();
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_dnvp, DNVP_PACKET_BYTES);
        }
        DNVP_PACKET_BYTES
    }
}

pub const NIGHT_GEAR_OUTCOME_SURFACE_CHANGED: u32 = 1 << 0;
pub const NIGHT_GEAR_OUTCOME_CUE_TRIGGERED: u32 = 1 << 1;
pub const NIGHT_GEAR_OUTCOME_PATTERN_CHANGED: u32 = 1 << 2;
pub const NIGHT_GEAR_OUTCOME_CAMERA_SELECTED: u32 = 1 << 3;
pub const NIGHT_GEAR_OUTCOME_REPROBE_MINILAB: u32 = 1 << 4;
pub const NIGHT_GEAR_OUTCOME_TRANSIENT_ENVELOPE: u32 = 1 << 5;

unsafe fn pack_length_prefixed_frames<const N: usize>(
    frames: &[[u8; N]],
    out_bytes: *mut u8,
    out_cap: usize,
) -> usize {
    if out_bytes.is_null() || frames.is_empty() {
        return 0;
    }
    let total = frames.len().saturating_mul(1 + N);
    if total > out_cap {
        return 0;
    }
    let mut cursor = 0usize;
    for frame in frames {
        unsafe {
            *out_bytes.add(cursor) = N as u8;
            std::ptr::copy_nonoverlapping(frame.as_ptr(), out_bytes.add(cursor + 1), N);
        }
        cursor += 1 + N;
    }
    cursor
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_minilab_reset_session(engine: *mut NightVisionEngine) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    for ev in eng.minilab_vm.reset_session() {
        let _ = apply_gear_event_to_surface(&mut eng.surface, ev, TimeUs(0));
    }
    eng.surface.set_pitch_bend(0.0);
    eng.virtual_notes_bitmap = [0u8; 16];
    eng.minilab_telemetry.pitch_bend = 0.0;
    eng.minilab_telemetry.last_active_pad = -1;
    eng.sync_active_notes_telemetry();
}

/// # Safety
/// `engine` and `out_bytes` (`>= out_cap` writable bytes) must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_minilab_write_probe_burst(
    engine: *const NightVisionEngine,
    out_bytes: *mut u8,
    out_cap: usize,
) -> usize {
    let Some(eng) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    let frames = eng.minilab_vm.build_working_memory_probe_sysex();
    unsafe { pack_length_prefixed_frames(&frames, out_bytes, out_cap) }
}

/// # Safety
/// `engine` and `out_bytes` (`>= out_cap` writable bytes) must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_minilab_pull_led_sysex(
    engine: *mut NightVisionEngine,
    out_bytes: *mut u8,
    out_cap: usize,
) -> usize {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return 0;
    };
    let desired = derive_minilab_pad_colors(
        &eng.surface,
        eng.pattern_bank.active_index(),
        eng.pattern_bank.len(),
    );
    let frames = eng.minilab_vm.sync_pad_leds(&desired);
    unsafe { pack_length_prefixed_frames(&frames, out_bytes, out_cap) }
}

/// # Safety
/// `engine` and `out_bytes` (`>= out_cap` writable bytes) must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_minilab_quiesce(
    engine: *mut NightVisionEngine,
    out_bytes: *mut u8,
    out_cap: usize,
) -> usize {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return 0;
    };
    let (events, off_frames) = eng.minilab_vm.quiesce();
    for ev in events {
        let _ = apply_gear_event_to_surface(&mut eng.surface, ev, TimeUs(0));
    }
    eng.surface.set_pitch_bend(0.0);
    eng.virtual_notes_bitmap = [0u8; 16];
    eng.minilab_telemetry.pitch_bend = 0.0;
    eng.minilab_telemetry.last_active_pad = -1;
    eng.sync_active_notes_telemetry();
    unsafe { pack_length_prefixed_frames(&off_frames, out_bytes, out_cap) }
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_minilab_set_virtual_key(
    engine: *mut NightVisionEngine,
    note: u8,
    velocity: u8,
    pressed: bool,
    now_sec: f64,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let safe_note = (note & 0x7F) as usize;
    if pressed && velocity > 0 {
        eng.virtual_notes_bitmap[safe_note / 8] |= 1u8 << (safe_note % 8);
        eng.sync_active_notes_telemetry();
        let _ = apply_gear_event_to_surface(
            &mut eng.surface,
            GearControlEvent::KeyOn {
                channel: 0,
                note: safe_note as u8,
                velocity: (velocity & 0x7F).max(1),
            },
            sec_to_time_us(now_sec),
        );
    } else {
        eng.virtual_notes_bitmap[safe_note / 8] &= !(1u8 << (safe_note % 8));
        eng.sync_active_notes_telemetry();
    }
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_minilab_set_virtual_pitch(
    engine: *mut NightVisionEngine,
    bipolar: f32,
    now_sec: f64,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let clamped = if bipolar.is_finite() {
        f64::from(bipolar).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    eng.minilab_telemetry.pitch_bend = clamped as f32;
    let _ = apply_gear_event_to_surface(
        &mut eng.surface,
        GearControlEvent::PitchBend { bipolar: clamped },
        sec_to_time_us(now_sec),
    );
}

/// # Safety
/// `engine` must be null or a valid mutable pointer to `NightVisionEngine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_minilab_set_virtual_mod(
    engine: *mut NightVisionEngine,
    normalized: f32,
    now_sec: f64,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let clamped = if normalized.is_finite() {
        f64::from(normalized).clamp(0.0, 1.0)
    } else {
        0.0
    };
    eng.minilab_telemetry.mod_wheel = clamped as f32;
    let _ = apply_gear_event_to_surface(
        &mut eng.surface,
        GearControlEvent::ModStrip {
            normalized: clamped,
        },
        sec_to_time_us(now_sec),
    );
}

/// # Safety
/// `engine` and `out_56` (`>= 56` writable bytes) must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_lpd8_build_led_sysex(
    engine: *const NightVisionEngine,
    out_56: *mut u8,
) -> bool {
    if engine.is_null() || out_56.is_null() {
        return false;
    }
    let eng = unsafe { &*engine };
    let logical = derive_logical_pad_colors(&eng.surface);
    let sysex = encode_lpd8_led_sysex(&logical);
    unsafe {
        std::ptr::copy_nonoverlapping(sysex.as_ptr(), out_56, 56);
    }
    true
}

fn apply_patch_outcome(
    eng: &mut NightVisionEngine,
    outcome: SpacePatchOutcome,
    now_us: TimeUs,
) -> u32 {
    match outcome {
        SpacePatchOutcome::NoOp => 0,
        SpacePatchOutcome::SurfaceChanged => NIGHT_GEAR_OUTCOME_SURFACE_CHANGED,
        SpacePatchOutcome::CueTriggered => {
            eng.last_cue = Some(("drop".to_string(), now_us));
            NIGHT_GEAR_OUTCOME_SURFACE_CHANGED
                | NIGHT_GEAR_OUTCOME_CUE_TRIGGERED
                | NIGHT_GEAR_OUTCOME_TRANSIENT_ENVELOPE
        }
        SpacePatchOutcome::SelectPattern(idx) => {
            if idx < eng.pattern_bank.len() {
                let _ = eng.pattern_bank.select_index(Some(idx));
                NIGHT_GEAR_OUTCOME_PATTERN_CHANGED
            } else {
                0
            }
        }
        SpacePatchOutcome::StepPattern(delta) => {
            let count = eng.pattern_bank.len() as i32;
            if count > 0 {
                let cur = eng
                    .pattern_bank
                    .active_index()
                    .map(|i| i as i32)
                    .unwrap_or(0);
                let next = (cur + delta).rem_euclid(count) as usize;
                let _ = eng.pattern_bank.select_index(Some(next));
                NIGHT_GEAR_OUTCOME_PATTERN_CHANGED
            } else {
                0
            }
        }
    }
}

/// # Safety
/// `engine` must be valid, and `bytes` must reference `len` readable bytes when `len > 0`.
/// `gear_kind`: `0` = AKAI LPD8 mk2, `1` = Arturia MiniLab mkII.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_ingest_gear_midi(
    engine: *mut NightVisionEngine,
    gear_kind: i32,
    bytes: *const u8,
    len: usize,
    now_sec: f64,
) -> u32 {
    if engine.is_null() || len == 0 || bytes.is_null() {
        return 0;
    }
    let eng = unsafe { &mut *engine };
    let raw = unsafe { slice::from_raw_parts(bytes, len) };
    let now_us = sec_to_time_us(now_sec);
    let mut mask = 0u32;

    match gear_kind {
        1 => {
            let events = eng.minilab_vm.decode_packet(raw);
            for ev in events {
                match ev {
                    GearControlEvent::PadPress { index, velocity } if velocity > 0 => {
                        if index <= 3 {
                            mask |= NIGHT_GEAR_OUTCOME_CAMERA_SELECTED;
                        }
                        if matches!(index, 5..=7) {
                            // Pad 6 (Flash), Pad 7 (SendCue), Pad 8 (ReleaseOverrides) have time-decay envelopes
                            mask |= NIGHT_GEAR_OUTCOME_TRANSIENT_ENVELOPE;
                        }
                        if index < 16 {
                            eng.minilab_telemetry.last_pad_bank = if index >= 8 { 1 } else { 0 };
                            eng.minilab_telemetry.last_active_pad = index as i8;
                            eng.minilab_telemetry.bank_event_seq =
                                eng.minilab_telemetry.bank_event_seq.wrapping_add(1);
                        }
                    }
                    GearControlEvent::EncoderPush {
                        index: 0,
                        pressed: true,
                    } => {
                        mask |= NIGHT_GEAR_OUTCOME_TRANSIENT_ENVELOPE;
                    }
                    GearControlEvent::KeyOn { velocity, .. } if velocity > 0 => {
                        mask |= NIGHT_GEAR_OUTCOME_TRANSIENT_ENVELOPE;
                    }
                    GearControlEvent::PadRelease { index } => {
                        if eng.minilab_telemetry.last_active_pad == (index as i8) {
                            eng.minilab_telemetry.last_active_pad = -1;
                        }
                    }
                    GearControlEvent::PitchBend { bipolar } => {
                        eng.minilab_telemetry.pitch_bend = bipolar.clamp(-1.0, 1.0) as f32;
                    }
                    GearControlEvent::ModStrip { normalized } => {
                        eng.minilab_telemetry.mod_wheel = normalized.clamp(0.0, 1.0) as f32;
                    }
                    _ => {}
                }
                let out = apply_gear_event_to_surface(&mut eng.surface, ev, now_us);
                mask |= apply_patch_outcome(eng, out, now_us);
            }
            if eng.minilab_vm.take_reprobe_needed() {
                mask |= NIGHT_GEAR_OUTCOME_REPROBE_MINILAB;
            }
            eng.sync_active_notes_telemetry();
        }
        0 => {
            let events = eng.lpd8_mapper.decode_packet(raw);
            for ev in events {
                if matches!(
                    ev,
                    Lpd8InputEvent::Pad(
                        Lpd8Pad::Camera1 | Lpd8Pad::Camera2 | Lpd8Pad::Camera3 | Lpd8Pad::Camera4
                    )
                ) {
                    mask |= NIGHT_GEAR_OUTCOME_CAMERA_SELECTED;
                }
                if matches!(
                    ev,
                    Lpd8InputEvent::Pad(
                        Lpd8Pad::Flash | Lpd8Pad::SendCue | Lpd8Pad::ReleaseOverrides
                    )
                ) {
                    mask |= NIGHT_GEAR_OUTCOME_TRANSIENT_ENVELOPE;
                }
                let out = apply_lpd8_event_to_surface(&mut eng.surface, ev, now_us);
                mask |= apply_patch_outcome(eng, out, now_us);
            }
        }
        _ => {}
    }

    mask
}

/// # Safety
/// `engine` and `out_telemetry` must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_fill_minilab_telemetry(
    engine: *const NightVisionEngine,
    out_telemetry: *mut NightMiniLabTelemetryC,
) -> bool {
    if engine.is_null() || out_telemetry.is_null() {
        return false;
    }
    let eng = unsafe { &*engine };
    let mut snap = eng.minilab_telemetry;
    // Pitch の実効値は常に単一の正本 (surface.pitch_bend) から導出し、Story リセットや Memory Recall との乖離を根絶する
    snap.pitch_bend = if eng.surface.pitch_bend.is_finite() {
        eng.surface.pitch_bend.clamp(-1.0, 1.0) as f32
    } else {
        0.0
    };
    unsafe {
        *out_telemetry = snap;
    }
    true
}

/// # Safety
/// `engine` and `out_rgb_336` (`>= 336` writable bytes) must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn night_engine_fill_ceiling_overview_rgb(
    engine: *const NightVisionEngine,
    out_rgb_336: *mut u8,
) -> bool {
    if engine.is_null() || out_rgb_336.is_null() {
        return false;
    }
    let eng = unsafe { &*engine };
    let rgb = derive_ceiling_overview_srgb_112(
        &eng.blueprint,
        &eng.surface,
        &eng.cached_rig_state,
        &eng.cached_resonance,
    );
    unsafe {
        std::ptr::copy_nonoverlapping(rgb.as_ptr(), out_rgb_336, CEILING_OVERVIEW_RGB_BYTES);
    }
    true
}
