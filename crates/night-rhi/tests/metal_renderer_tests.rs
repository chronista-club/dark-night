// Action: mem_1Che9wteBbA793MrGhNT5v
// Spec: docs/spec/02-bunker-metal-renderer.md (REQ-M1-003, REQ-M1-004)

#![cfg(target_os = "macos")]

use std::path::PathBuf;

use night_core::{
    ControlSurfaceState, Lpd8Knob, Lpd8Pad, ResonanceInput, SpaceBlueprint, TimeUs,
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
}
