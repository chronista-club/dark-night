// Action: mem_1Che9wteBbA793MrGhNT5v, mem_1ChjKXzbsZ1NnAaL8aZgZd
// Spec: docs/spec/02-bunker-metal-renderer.md (REQ-M1-003), docs/spec/09-app-store-testflight.md (REQ-MAS-001)

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use night_rhi::{ShaderTarget, compile_slang_file, load_or_compile_msl};

fn shaders_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shaders")
}

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("dark_night_{label}_{}_{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn req_m1_003_compiles_bunker_scene_and_hdr_post_slang_to_metal_msl() {
    let scene_msl =
        compile_slang_file(&shaders_dir().join("bunker_scene.slang"), ShaderTarget::Msl)
            .expect("compile bunker_scene.slang to MSL");
    assert!(
        scene_msl.contains("vertex") && scene_msl.contains("fragment"),
        "generated MSL must contain both vertex and fragment entry points"
    );
    assert!(
        scene_msl.contains("fsMainStereo") && scene_msl.contains("[[depth("),
        "generated MSL must include visionOS stereo fragment entry with hardware depth output"
    );

    let post_msl = compile_slang_file(&shaders_dir().join("hdr_post.slang"), ShaderTarget::Msl)
        .expect("compile hdr_post.slang to MSL");
    assert!(
        post_msl.contains("vertex") && post_msl.contains("fragment"),
        "generated post-process MSL must contain both vertex and fragment entry points"
    );
}

#[test]
fn req_mas_001_loads_precompiled_msl_without_slang_source_and_recompiles_when_slang_is_newer() {
    let tmp = unique_temp_dir("precompiled_msl");
    let slang_path = tmp.join("bunker_scene.slang");
    let msl_path = tmp.join("bunker_scene.msl");

    let sentinel_msl = "// precompiled inside .app bundle\n#include <metal_stdlib>\n";
    std::fs::write(&msl_path, sentinel_msl).expect("write precompiled msl");

    // 1. Standalone .msl in .app bundle (no .slang file present -> zero slangc subprocess)
    let loaded = load_or_compile_msl(&slang_path).expect("load precompiled msl without .slang");
    assert_eq!(loaded, sentinel_msl);

    // 2. When .slang is written AFTER .msl (newer mtime), live edit recompiles via slangc
    std::thread::sleep(Duration::from_millis(20));
    let real_slang = std::fs::read_to_string(shaders_dir().join("bunker_scene.slang"))
        .expect("read real bunker_scene.slang");
    std::fs::write(&slang_path, real_slang).expect("write newer .slang");

    let recompiled = load_or_compile_msl(&slang_path).expect("recompile newer .slang");
    assert!(
        recompiled.contains("fsMain") && !recompiled.starts_with("// precompiled inside"),
        "newer .slang must trigger fresh slangc compilation"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[cfg(target_os = "macos")]
#[test]
fn req_mas_001_metal_renderer_initializes_from_msl_only_bundle_directory() {
    let tmp = unique_temp_dir("msl_only_renderer");
    let scene_msl =
        compile_slang_file(&shaders_dir().join("bunker_scene.slang"), ShaderTarget::Msl)
            .expect("precompile scene msl");
    let post_msl = compile_slang_file(&shaders_dir().join("hdr_post.slang"), ShaderTarget::Msl)
        .expect("precompile post msl");

    std::fs::write(tmp.join("bunker_scene.msl"), scene_msl).expect("write scene.msl");
    std::fs::write(tmp.join("hdr_post.msl"), post_msl).expect("write post.msl");

    // Pass canonical .slang paths even though only .msl files exist in the bundle dir
    let mut renderer = night_rhi::metal::MetalBunkerRenderer::new(
        &tmp.join("bunker_scene.slang"),
        &tmp.join("hdr_post.slang"),
    )
    .expect("MetalBunkerRenderer must initialize from .msl-only directory");

    let uniforms = [0u8; 256];
    let frame = renderer
        .render_rgba8_frame(64, 36, &uniforms, 0.4)
        .expect("render offscreen frame from precompiled MSL");
    assert_eq!(frame.len(), 64 * 36 * 4);

    let _ = std::fs::remove_dir_all(&tmp);
}
