// Action: mem_1Che9wteBbA793MrGhNT5v
// Spec: docs/spec/02-bunker-metal-renderer.md (REQ-M1-003)

use std::path::PathBuf;

use night_rhi::{ShaderTarget, compile_slang_file};

fn shaders_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shaders")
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
