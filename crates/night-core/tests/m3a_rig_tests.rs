// Action: mem_1ChebH2D32xdtGPfSmxYMm
// Spec: docs/spec/05-luau-script-patterns.md (REQ-M3A-001)

use std::path::PathBuf;

use night_core::{
    BunkerRigGpuBuffer, ControlSurfaceState, Lpd8Knob, Lpd8Pad, MAX_GRID_CELLS, ResonanceInput,
    SceneRigState, SpaceBlueprint, TimeUs, blend_knob_channel,
};

fn bunker_blueprint() -> SpaceBlueprint {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl");
    let raw = std::fs::read_to_string(p).expect("read bunker.kdl");
    SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl")
}

#[test]
fn req_m3a_001_scene_rig_builds_sanitized_2816_byte_gpu_buffer_and_blends_manual_knobs() {
    assert_eq!(std::mem::size_of::<BunkerRigGpuBuffer>(), 2816);
    assert_eq!(MAX_GRID_CELLS, 168);

    let bp = bunker_blueprint();
    let mut surface = ControlSurfaceState::new();
    let res = ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(1_000_000),
        energy_rms: 0.5,
        energy_peak: 0.8,
        ..Default::default()
    };

    let mut rig = SceneRigState::from_baseline(&bp, &surface, &res);
    assert_eq!(rig.grid_rows, 14);
    assert_eq!(rig.grid_cols, 8);

    // Paint cell (row=2, col=3) bright cyan and corrupt another with NaN/Inf to verify sanitization
    rig.set_cell_mode(1.0);
    rig.set_cell(2, 3, [0.2, 4.5, 6.0], 1.0);
    rig.set_cell(0, 0, [f32::NAN, f32::INFINITY, -5.0], f32::NAN);
    rig.set_monolith_offset([0.0, 0.75, -0.5]);
    rig.set_custom_param(0, 3.25);
    rig.set_custom_param(1, f32::NEG_INFINITY);

    let (u, rig_buf) = rig.to_gpu_buffers(&bp, &surface, &res, 16.0 / 9.0);
    assert!(u.as_f32_slice().iter().all(|v| v.is_finite()));
    assert!(rig_buf.as_f32_slice().iter().all(|v| v.is_finite()));

    let idx = 2 * 8 + 3;
    assert!((rig_buf.grid_cells[idx][2] - 6.0).abs() < 1e-5);
    assert!((rig_buf.grid_cells[idx][3] - 1.0).abs() < 1e-5);
    assert!((rig_buf.rig_meta[1] - 0.75).abs() < 1e-5);
    assert!((rig_buf.custom_params[0][0] - 3.25).abs() < 1e-5);

    // Verify blend_knob_channel: un-overridden uses script auto, overridden uses knob, P8 smoothly returns!
    assert!(
        (blend_knob_channel(
            &surface,
            Lpd8Knob::CeilingIntensity,
            2.5,
            0.0,
            10.0,
            TimeUs(1_000_000)
        ) - 2.5)
            .abs()
            < 1e-6
    );
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.8);
    assert!(
        (blend_knob_channel(
            &surface,
            Lpd8Knob::CeilingIntensity,
            2.5,
            0.0,
            10.0,
            TimeUs(1_000_000)
        ) - 8.0)
            .abs()
            < 1e-6
    );
    surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(2_000_000));
    let at_release = blend_knob_channel(
        &surface,
        Lpd8Knob::CeilingIntensity,
        2.5,
        0.0,
        10.0,
        TimeUs(2_000_000),
    );
    let mid_release = blend_knob_channel(
        &surface,
        Lpd8Knob::CeilingIntensity,
        2.5,
        0.0,
        10.0,
        TimeUs(2_300_000),
    );
    assert!((at_release - 8.0).abs() < 1e-4);
    assert!(mid_release < 8.0 && mid_release > 2.5);

    // P6 (Flash) must visibly boost even a 100% script-driven `cell_mode = 1.0` matrix (and stay 0.0 in Blackout!)
    let mut matrix_rig = SceneRigState::from_baseline(&bp, &surface, &res);
    matrix_rig.set_cell_mode(1.0);
    matrix_rig.clear_cells([0.1, 0.2, 0.3], 1.0);
    matrix_rig.main_hdr_scale = Some(2.0);
    let (u_before_flash, rig_before_flash) =
        matrix_rig.to_gpu_buffers(&bp, &surface, &res, 16.0 / 9.0);

    surface.hit_pad(Lpd8Pad::Flash, TimeUs(1_000_000));
    let (u_flashed, rig_flashed) = matrix_rig.to_gpu_buffers(&bp, &surface, &res, 16.0 / 9.0);
    assert!(
        rig_flashed.grid_cells[0][0] > rig_before_flash.grid_cells[0][0] + 1.5,
        "P6 Flash must boost cell matrix HDR emission"
    );
    assert!(
        u_flashed.light_controls[0] > u_before_flash.light_controls[0] + 1.0,
        "P6 Flash must boost overridden main_hdr_scale"
    );

    surface.hit_pad(Lpd8Pad::Blackout, TimeUs(1_000_000));
    let (u_blackout, rig_blackout) = matrix_rig.to_gpu_buffers(&bp, &surface, &res, 16.0 / 9.0);
    assert_eq!(u_blackout.light_controls[0], 0.0);
    assert_eq!(rig_blackout.grid_cells[0][0], 0.0);
}
