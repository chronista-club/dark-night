// Action: mem_1Che9wteBbA793MrGhNT5v
// Spec: docs/spec/02-bunker-metal-renderer.md (REQ-M1-003, REQ-M1-004)

#![cfg(target_os = "macos")]

use std::path::PathBuf;

use night_core::{
    ControlSurfaceState, Lpd8Knob, Lpd8Pad, ResonanceInput, SceneRigState, SpaceBlueprint, TimeUs,
    derive_bunker_uniforms,
};
use night_rhi::metal::MetalBunkerRenderer;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn region_mean_luma(rgba: &[u8], width: u32, y_range: std::ops::Range<u32>) -> f64 {
    let mut sum = 0.0;
    let mut count = 0usize;
    for y in y_range {
        for x in (width / 5)..(width * 4 / 5) {
            let idx = ((y * width + x) * 4) as usize;
            let r = f64::from(rgba[idx]);
            let g = f64::from(rgba[idx + 1]);
            let b = f64::from(rgba[idx + 2]);
            sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
            count += 1;
        }
    }
    sum / (count.max(1) as f64)
}

#[test]
fn req_m1_004_renders_bunker_on_native_metal_gpu_with_floor_reflection_and_blackout() {
    let root = repo_root();
    let raw_kdl = std::fs::read_to_string(root.join("clubs/bunker.kdl")).expect("read bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(&raw_kdl).expect("parse bunker.kdl");

    let mut renderer = MetalBunkerRenderer::new(
        &root.join("shaders/bunker_scene.slang"),
        &root.join("shaders/hdr_post.slang"),
    )
    .expect("create MetalBunkerRenderer");
    assert!(!renderer.device_name().is_empty());

    let (w, h) = (320, 180);
    let aspect = (w as f32) / (h as f32);

    // 1. Default lit bunker: both overhead ceiling grid (top) and wet floor reflection (bottom) are lit
    let mut surface = ControlSurfaceState::new();
    let lit_u = derive_bunker_uniforms(&bp, &surface, &ResonanceInput::default(), aspect);
    let lit_pixels = renderer
        .render_rgba8_frame(w, h, lit_u.as_bytes(), 0.45)
        .expect("render lit bunker frame");
    assert_eq!(lit_pixels.len(), (w * h * 4) as usize);

    let ceiling_luma = region_mean_luma(&lit_pixels, w, 8..60);
    let floor_refl_luma = region_mean_luma(&lit_pixels, w, 120..172);
    assert!(
        ceiling_luma > 25.0,
        "overhead HDR ceiling grid must illuminate top region (got luma={ceiling_luma})"
    );
    assert!(
        floor_refl_luma > 4.0,
        "ceiling grid must visibly reflect onto wet concrete floor (got luma={floor_refl_luma})"
    );

    // 2. Pulling floor reflection down reduces floor brightness
    surface.turn_knob(Lpd8Knob::FloorReflection, 0.0);
    let dry_u = derive_bunker_uniforms(&bp, &surface, &ResonanceInput::default(), aspect);
    let dry_pixels = renderer
        .render_rgba8_frame(w, h, dry_u.as_bytes(), 0.45)
        .expect("render dry floor frame");
    let dry_floor_luma = region_mean_luma(&dry_pixels, w, 120..172);
    assert!(
        floor_refl_luma > dry_floor_luma * 1.15,
        "high FloorReflection ({floor_refl_luma}) must be brighter on floor than zero ({dry_floor_luma})"
    );

    // 3. Blackout pad plunges entire space into darkness
    surface.hit_pad(Lpd8Pad::Blackout, TimeUs(1_000_000));
    let dark_u = derive_bunker_uniforms(&bp, &surface, &ResonanceInput::default(), aspect);
    let dark_pixels = renderer
        .render_rgba8_frame(w, h, dark_u.as_bytes(), 0.45)
        .expect("render blackout frame");
    let blackout_luma = region_mean_luma(&dark_pixels, w, 0..h);
    assert!(
        blackout_luma < 1.0,
        "blackout must drop entire frame to near-zero luma (got {blackout_luma})"
    );

    // 4. REQ-M3A-001: Per-cell SceneRigState matrix illuminates both overhead ceiling AND wet floor reflection!
    let fresh_surface = ControlSurfaceState::new();
    let res = ResonanceInput::default();
    let mut all_off_rig = SceneRigState::from_baseline(&bp, &fresh_surface, &res);
    all_off_rig.set_cell_mode(1.0);
    all_off_rig.clear_cells([0.0, 0.0, 0.0], 1.0);
    let (u_off, rig_off) = all_off_rig.to_gpu_buffers(&bp, &fresh_surface, &res, aspect);
    let off_pixels = renderer
        .render_rgba8_frame_with_rig(w, h, u_off.as_bytes(), rig_off.as_bytes(), 0.45)
        .expect("render all-off cell matrix");

    let mut pattern_rig = all_off_rig.clone();
    for r in 4..10 {
        for c in 1..7 {
            pattern_rig.set_cell(r, c, [0.4, 5.5, 7.5], 1.0);
        }
    }
    let (u_pat, rig_pat) = pattern_rig.to_gpu_buffers(&bp, &fresh_surface, &res, aspect);
    let pat_pixels = renderer
        .render_rgba8_frame_with_rig(w, h, u_pat.as_bytes(), rig_pat.as_bytes(), 0.45)
        .expect("render lit cell matrix");

    let off_ceil = region_mean_luma(&off_pixels, w, 8..60);
    let pat_ceil = region_mean_luma(&pat_pixels, w, 8..60);
    let off_floor = region_mean_luma(&off_pixels, w, 120..172);
    let pat_floor = region_mean_luma(&pat_pixels, w, 120..172);

    assert!(
        pat_ceil > off_ceil + 25.0,
        "cell matrix must light overhead ceiling panels (off={off_ceil}, pat={pat_ceil})"
    );
    assert!(
        pat_floor > off_floor + 3.0,
        "cell matrix pattern must reflect onto wet concrete floor (off={off_floor}, pat={pat_floor})"
    );

    // 5. REQ-M3C-001: Slang customParams (scanline louvers + laser curtain + slit boost) visibly modulate GPU output!
    let mut fx_rig = pattern_rig.clone();
    fx_rig.set_custom_param(0, 1.0); // scanline louver intensity
    fx_rig.set_custom_param(1, 12.0); // scanline frequency
    fx_rig.set_custom_param(2, 1.57); // scanline phase
    fx_rig.set_custom_param(6, 0.95); // volumetric laser curtain intensity
    fx_rig.set_custom_param(8, 2.5); // horizon slit expansion boost
    let (u_fx, rig_fx) = fx_rig.to_gpu_buffers(&bp, &fresh_surface, &res, aspect);
    let mut fx_pixels = Vec::new();
    renderer
        .render_rgba8_frame_with_rig_into(
            w,
            h,
            u_fx.as_bytes(),
            rig_fx.as_bytes(),
            0.45,
            &mut fx_pixels,
        )
        .expect("render customParams FX frame into reusable buffer");
    assert_eq!(fx_pixels.len(), pat_pixels.len());
    let mean_abs_diff: f64 = pat_pixels
        .iter()
        .zip(&fx_pixels)
        .map(|(&a, &b)| (f64::from(a) - f64::from(b)).abs())
        .sum::<f64>()
        / (pat_pixels.len() as f64);
    assert!(
        mean_abs_diff > 1.5,
        "customParams FX must visibly modulate Slang scene rendering (mean_abs_diff={mean_abs_diff})"
    );

    // Oversized texture dimensions (> 16384) must return Err cleanly instead of ObjC abort
    assert!(
        renderer
            .render_rgba8_frame(20_000, 180, u_pat.as_bytes(), 0.45)
            .is_err(),
        "oversized Metal texture dimension must return Err cleanly"
    );
}
