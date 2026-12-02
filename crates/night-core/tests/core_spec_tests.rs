// Action: mem_1ChcmjBajKJAQLnnTaUdYB
// Spec: docs/spec/01-dark-night.md (REQ-DN-001, REQ-DN-002, REQ-DN-003)

use std::path::PathBuf;

use night_core::{
    BlueprintError, ControlSurfaceState, Lpd8Knob, Lpd8Pad, ResonanceInput, SpaceBlueprint, TimeUs,
    evaluate_space,
};

fn bunker_kdl_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl")
}

#[test]
fn req_dn_001_parses_origin_bunker_kdl_with_hdr_grid_and_slang_modules() {
    let raw = std::fs::read_to_string(bunker_kdl_path()).expect("read clubs/bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl");

    assert_eq!(bp.name, "dark-night-bunker");
    assert_eq!(bp.owner, "chronista");
    assert_eq!(bp.ambient.color, "#020305");
    assert!((bp.ambient.fog_density - 0.035).abs() < 1e-6);
    assert!((bp.ambient.fog_anisotropy - 0.72).abs() < 1e-6);

    let cam_ids: Vec<&str> = bp.cameras.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(cam_ids, vec!["wide", "low-grid", "silhouette", "closeup"]);

    let ceiling = bp
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .expect("ceiling-light-grid entity");
    let grid = ceiling.grid.as_ref().expect("ceiling grid spec");
    assert_eq!(grid.rows, 12);
    assert_eq!(grid.cols, 8);
    assert_eq!(
        ceiling.shader.slang_path.as_deref(),
        Some("shaders/ceiling_grid.slang")
    );
    assert!((ceiling.shader.hdr_nits - 1200.0).abs() < 1e-6);
    assert_eq!(ceiling.bind_slot.as_deref(), Some("ceiling"));
}

#[test]
fn req_dn_001_rejects_missing_club_root_and_tolerates_minimal_blueprint() {
    let err = SpaceBlueprint::parse_kdl("entity \"orphan\" {}").unwrap_err();
    assert_eq!(err, BlueprintError::MissingClubRoot);

    let minimal = SpaceBlueprint::parse_kdl("club \"minimal\" {}").expect("minimal club");
    assert_eq!(minimal.name, "minimal");
    assert!(!minimal.cameras.is_empty(), "fallback camera is provided");
}

#[test]
fn req_dn_002_lpd8_8x8_surface_clamps_knobs_switches_cameras_and_releases_overrides() {
    let mut surface = ControlSurfaceState::new();
    assert!(!surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden);
    assert_eq!(surface.active_camera_index, 0);

    // Turning knob clamps out-of-range / NaN safely and marks ManualOverride
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 1.45);
    assert!((surface.knobs[Lpd8Knob::CeilingIntensity as usize].value - 1.0).abs() < 1e-6);
    assert!(surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden);

    surface.turn_knob(Lpd8Knob::FogDensity, f64::NAN);
    assert!(
        surface.knobs[Lpd8Knob::FogDensity as usize]
            .value
            .is_finite()
    );

    // Pads P1..P4 switch cameras, P5 toggles blackout, P6 triggers flash, P8 releases overrides
    surface.hit_pad(Lpd8Pad::Camera3, TimeUs(1_000_000));
    assert_eq!(surface.active_camera_index, 2);

    surface.hit_pad(Lpd8Pad::Blackout, TimeUs(1_200_000));
    assert!(surface.blackout);
    surface.hit_pad(Lpd8Pad::Blackout, TimeUs(1_400_000));
    assert!(!surface.blackout);

    surface.hit_pad(Lpd8Pad::Flash, TimeUs(2_000_000));
    assert_eq!(surface.last_flash_at, Some(TimeUs(2_000_000)));

    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(2_100_000));
    assert_eq!(surface.emitted_cue_count, 1);

    // K7 (ResonanceBlend) & K8 (MasterDimmer) must NOT be reset by P8 ReleaseOverrides
    surface.turn_knob(Lpd8Knob::ResonanceBlend, 0.30);
    surface.turn_knob(Lpd8Knob::MasterDimmer, 0.40);

    surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(2_500_000));
    assert!(!surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden);
    assert!(
        (surface.knobs[Lpd8Knob::ResonanceBlend as usize].value - 0.30).abs() < 1e-6,
        "K7 ResonanceBlend must be preserved on ReleaseOverrides"
    );
    assert!(
        (surface.knobs[Lpd8Knob::MasterDimmer as usize].value - 0.40).abs() < 1e-6,
        "K8 MasterDimmer must be preserved on ReleaseOverrides"
    );
}

#[test]
fn req_dn_003_smoothly_returns_from_manual_override_and_guards_extreme_inputs() {
    let raw = std::fs::read_to_string(bunker_kdl_path()).expect("read clubs/bunker.kdl");
    let mut bp = SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl");
    let mut surface = ControlSurfaceState::new();

    // Manually pull ceiling down to 0.0, then release at t = 2.0s
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.0);
    surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(2_000_000));

    let at_release = evaluate_space(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(2_000_000),
            energy_rms: 0.6,
            energy_peak: 0.8,
            ..Default::default()
        },
    );
    let mid_recovery = evaluate_space(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(2_250_000),
            energy_rms: 0.6,
            energy_peak: 0.8,
            ..Default::default()
        },
    );
    let settled = evaluate_space(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(5_000_000),
            energy_rms: 0.6,
            energy_peak: 0.8,
            ..Default::default()
        },
    );

    let nits_t0 = at_release
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .unwrap()
        .hdr_nits;
    let nits_mid = mid_recovery
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .unwrap()
        .hdr_nits;
    let nits_end = settled
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .unwrap()
        .hdr_nits;

    assert!(
        nits_t0 < 1.0,
        "at exact release timestamp t0, output must start continuously from manual value (got {nits_t0})"
    );
    assert!(
        nits_t0 < nits_mid && nits_mid < nits_end,
        "output must smoothly interpolate back to passive resonance: t0={nits_t0}, mid={nits_mid}, end={nits_end}"
    );

    // Extreme finite BPM (f64::MAX), empty cameras vec, and corrupted pub fields must never panic or emit NaN
    bp.cameras.clear();
    surface.knobs[Lpd8Knob::MasterDimmer as usize].value = f64::NAN;
    let safe_frame = evaluate_space(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(10_000_000),
            energy_rms: 0.5,
            energy_peak: 0.5,
            pulse_bpm: Some(f64::MAX),
            cue_kind: None,
            cue_at_time_us: None,
        },
    );
    assert!(safe_frame.camera_pos.iter().all(|c| c.is_finite()));
    assert!(safe_frame.fog_density.is_finite());
    assert!(safe_frame.color_temperature_kelvin.is_finite());
    assert!(safe_frame.entities.iter().all(|e| {
        e.hdr_nits.is_finite() && e.light_intensity.is_finite() && e.active_grid_ratio.is_finite()
    }));
}

#[test]
fn req_dn_003_timeus_never_overflows_on_extreme_i64_bounds() {
    let delta = TimeUs(i64::MAX).delta_sec_from(TimeUs(i64::MIN));
    assert!(delta.is_finite() && delta > 0.0);
}

#[test]
fn req_dn_003_evaluates_passive_resonance_manual_override_blackout_and_nan_safety() {
    let raw = std::fs::read_to_string(bunker_kdl_path()).expect("read clubs/bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl");
    let mut surface = ControlSurfaceState::new();

    // 1. Passive resonance in Free-Time (pulse_bpm = None) boosts ceiling HDR nits with energy
    let quiet = evaluate_space(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(1_000_000),
            energy_rms: 0.0,
            energy_peak: 0.0,
            pulse_bpm: None,
            cue_kind: None,
            cue_at_time_us: None,
        },
    );
    let energetic = evaluate_space(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(1_000_000),
            energy_rms: 0.85,
            energy_peak: 0.95,
            pulse_bpm: None,
            cue_kind: Some("drop".to_string()),
            cue_at_time_us: Some(TimeUs(950_000)),
        },
    );

    let quiet_ceiling = quiet
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .unwrap();
    let energetic_ceiling = energetic
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .unwrap();
    assert!(energetic_ceiling.hdr_nits > quiet_ceiling.hdr_nits);

    // 2. Manual override takes explicit control, and Blackout drops output near darkness
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.25);
    surface.hit_pad(Lpd8Pad::Camera2, TimeUs(1_500_000));
    let manual = evaluate_space(
        &bp,
        &surface,
        &ResonanceInput {
            playhead_time_us: TimeUs(1_500_000),
            energy_rms: f64::NAN,
            energy_peak: f64::INFINITY,
            ..Default::default()
        },
    );
    assert_eq!(manual.active_camera_id, "low-grid");
    assert!(manual.entities.iter().all(|e| e.hdr_nits.is_finite()));

    surface.hit_pad(Lpd8Pad::Blackout, TimeUs(1_600_000));
    let dark = evaluate_space(&bp, &surface, &ResonanceInput::default());
    let dark_ceiling = dark
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .unwrap();
    assert!(dark_ceiling.hdr_nits < 5.0);
}
