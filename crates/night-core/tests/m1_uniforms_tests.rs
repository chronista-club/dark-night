// Action: mem_1Che9wteBbA793MrGhNT5v
// Spec: docs/spec/02-bunker-metal-renderer.md (REQ-M1-001, REQ-M1-002)

use std::path::PathBuf;

use night_core::{
    BunkerGpuUniforms, ControlSurfaceState, Lpd8Knob, Lpd8Pad, ResonanceInput, SpaceBlueprint,
    TimeUs, derive_bunker_uniforms, parse_hex_srgb_to_linear,
};

fn bunker_kdl_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl")
}

#[test]
fn req_m1_001_parses_five_color_grid_palette_and_srgb_to_linear_conversion() {
    let white = parse_hex_srgb_to_linear("#ffffff").expect("parse white");
    assert!((white[0] - 1.0).abs() < 1e-5);
    let mid = parse_hex_srgb_to_linear("#808080").expect("parse mid gray");
    assert!(
        mid[0] > 0.20 && mid[0] < 0.23,
        "sRGB 0.502 linearizes near ~0.216, got {}",
        mid[0]
    );
    assert!(parse_hex_srgb_to_linear("not-a-color").is_none());

    let raw = std::fs::read_to_string(bunker_kdl_path()).expect("read bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl");
    let ceiling = bp
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid")
        .expect("ceiling entity");
    let grid = ceiling.grid.as_ref().expect("grid spec");

    assert_eq!(grid.palette.seed, 42);
    assert!((grid.palette.accent_ratio - 0.10).abs() < 1e-5);
    // Main color 0 (#f4f7ff) is brighter blue-white than main color 1 (#b8d2ff)
    assert!(grid.palette.main_colors[0][0] > grid.palette.main_colors[1][0]);
    // Accent 0 (#ff9f2e) is warm amber (R > B), Accent 1 (#2ee6ff) is cyan (B > R), Accent 2 (#ff3b5c) is crimson (R > G)
    assert!(grid.palette.accent_colors[0][0] > grid.palette.accent_colors[0][2]);
    assert!(grid.palette.accent_colors[1][2] > grid.palette.accent_colors[1][0]);
    assert!(grid.palette.accent_colors[2][0] > grid.palette.accent_colors[2][1]);
}

#[test]
fn req_m1_002_derives_256_byte_gpu_uniforms_with_independent_main_and_accent_knobs() {
    assert_eq!(std::mem::size_of::<BunkerGpuUniforms>(), 256);

    let raw = std::fs::read_to_string(bunker_kdl_path()).expect("read bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl");
    let mut surface = ControlSurfaceState::new();

    // Pull main grid down to darkness (K1 = 0.02) while boosting accents (K3 = 0.95) and floor reflection (K4 = 0.90)
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.02);
    surface.turn_knob(Lpd8Knob::AccentMix, 0.95);
    surface.turn_knob(Lpd8Knob::FloorReflection, 0.90);
    surface.nudge_knob(Lpd8Knob::GridDensity, -0.25);

    let u = derive_bunker_uniforms(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(1_000_000),
            energy_rms: 0.4,
            energy_peak: 0.6,
            ..Default::default()
        },
        16.0 / 9.0,
    );

    assert!(u.as_f32_slice().iter().all(|v| v.is_finite()));
    let main_hdr = u.light_controls[0];
    let accent_hdr = u.light_controls[1];
    let grid_density = u.light_controls[2];
    let accent_ratio = u.light_controls[3];
    let floor_refl = u.surface_controls[0];

    assert!(
        accent_hdr > main_hdr * 5.0,
        "accents stay vividly lit ({accent_hdr}) even when main grid is dimmed ({main_hdr})"
    );
    assert!((grid_density - 0.75).abs() < 1e-4);
    assert!(accent_ratio > 0.10);
    assert!(floor_refl > 0.5);

    // Blackout zeroes master_dimmer
    surface.hit_pad(Lpd8Pad::Blackout, TimeUs(1_200_000));
    let dark_u = derive_bunker_uniforms(&bp, &surface, &ResonanceInput::default(), 16.0 / 9.0);
    assert_eq!(dark_u.tint_and_dimmer[3], 0.0);
}

#[test]
fn req_m1_002_smoothly_releases_k3_accent_and_k4_floor_and_sanitizes_corrupted_palette() {
    let raw = std::fs::read_to_string(bunker_kdl_path()).expect("read bunker.kdl");
    let mut bp = SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl");
    let mut surface = ControlSurfaceState::new();

    // Pull K3 AccentMix to 0.0 and K4 FloorReflection to 1.0, then release at t = 2.0s
    surface.turn_knob(Lpd8Knob::AccentMix, 0.0);
    surface.turn_knob(Lpd8Knob::FloorReflection, 1.0);
    surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(2_000_000));

    let u_t0 = derive_bunker_uniforms(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(2_000_000),
            ..Default::default()
        },
        16.0 / 9.0,
    );
    let u_mid = derive_bunker_uniforms(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(2_250_000),
            ..Default::default()
        },
        16.0 / 9.0,
    );
    let u_settled = derive_bunker_uniforms(
        &bp,
        &surface,
        &ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: TimeUs(5_000_000),
            ..Default::default()
        },
        16.0 / 9.0,
    );

    assert!(
        u_t0.light_controls[1] < 0.01 && u_t0.light_controls[3] < 0.005,
        "at exact release t0, K3 accent HDR ({}) and ratio ({}) must not step-jump",
        u_t0.light_controls[1],
        u_t0.light_controls[3]
    );
    assert!(
        u_t0.light_controls[1] < u_mid.light_controls[1]
            && u_mid.light_controls[1] < u_settled.light_controls[1],
        "K3 accent HDR must smoothly interpolate back after ReleaseOverrides"
    );
    assert!(
        u_t0.surface_controls[0] > u_mid.surface_controls[0]
            && u_mid.surface_controls[0] > u_settled.surface_controls[0],
        "K4 floor reflectivity must smoothly interpolate from 1.0 down to default"
    );

    // K7 ResonanceBlend = 0.0 must suppress passive energy boost in uniforms
    surface.turn_knob(Lpd8Knob::ResonanceBlend, 0.0);
    let u_muted_res = derive_bunker_uniforms(
        &bp,
        &surface,
        &ResonanceInput {
            playhead_time_us: TimeUs(6_000_000),
            energy_rms: 1.0,
            energy_peak: 1.0,
            ..Default::default()
        },
        16.0 / 9.0,
    );
    surface.turn_knob(Lpd8Knob::ResonanceBlend, 1.0);
    let u_full_res = derive_bunker_uniforms(
        &bp,
        &surface,
        &ResonanceInput {
            playhead_time_us: TimeUs(6_000_000),
            energy_rms: 1.0,
            energy_peak: 1.0,
            ..Default::default()
        },
        16.0 / 9.0,
    );
    assert!(u_full_res.light_controls[1] > u_muted_res.light_controls[1]);

    // Corrupted public f32 fields in GridPaletteSpec must never leak NaN/Inf into GPU uniforms
    if let Some(ceiling) = bp
        .entities
        .iter_mut()
        .find(|e| e.id == "ceiling-light-grid")
        && let Some(grid) = ceiling.grid.as_mut()
    {
        grid.palette.accent_ratio = f32::NAN;
        grid.palette.main_colors[0] = [f32::NAN, f32::INFINITY, -1.0];
        grid.palette.accent_colors[2] = [f32::NEG_INFINITY, f32::NAN, 2.0];
    }
    let u_corrupted = derive_bunker_uniforms(&bp, &surface, &ResonanceInput::default(), 16.0 / 9.0);
    assert!(
        u_corrupted.as_f32_slice().iter().all(|v| v.is_finite()),
        "corrupted GridPaletteSpec must be sanitized before reaching GPU uniforms"
    );
}
