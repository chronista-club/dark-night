// Action: mem_1ChjKXzbsZ1NnAaL8aZgZd
// Spec: docs/spec/09-app-store-testflight.md (REQ-MAS-002)

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use dark_night::bundle_paths::{
    RuntimePathOverrides, bundle_resources_dir_from_exe, resolve_runtime_paths,
};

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
fn req_mas_002_detects_macos_app_bundle_resources_directory_only_when_present() {
    let tmp = unique_temp_dir("bundle_detect");
    let app_root = tmp.join("DarkNight.app").join("Contents");
    let macos_dir = app_root.join("MacOS");
    let resources_dir = app_root.join("Resources");
    std::fs::create_dir_all(&macos_dir).expect("mkdir MacOS");
    let exe = macos_dir.join("dark-night");

    // Without Resources directory, should return None
    assert_eq!(bundle_resources_dir_from_exe(&exe), None);

    // Once Contents/Resources exists, returns Some(Resources)
    std::fs::create_dir_all(&resources_dir).expect("mkdir Resources");
    assert_eq!(bundle_resources_dir_from_exe(&exe), Some(resources_dir));

    // Plain cargo target/release/dark-night binary returns None
    let cli_exe = tmp.join("target").join("release").join("dark-night");
    assert_eq!(bundle_resources_dir_from_exe(&cli_exe), None);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn req_mas_002_resolves_bundled_resources_and_sandbox_writable_capture_out() {
    let tmp = unique_temp_dir("bundle_paths");
    let app_contents = tmp.join("DarkNight.app").join("Contents");
    let exe = app_contents.join("MacOS").join("dark-night");
    let res = app_contents.join("Resources");
    std::fs::create_dir_all(app_contents.join("MacOS")).expect("mkdir MacOS");
    std::fs::create_dir_all(&res).expect("mkdir Resources");

    let sandbox_home = tmp
        .join("Users")
        .join("mako")
        .join("Library")
        .join("Containers")
        .join("tech.anycreative.darknight")
        .join("Data");

    // 1. Inside .app bundle with no CLI overrides -> Resources/* + Sandbox Application Support capture
    let resolved = resolve_runtime_paths(
        Some(&exe),
        Some(&sandbox_home),
        &RuntimePathOverrides::default(),
    );
    assert_eq!(resolved.club, res.join("clubs/bunker.kdl"));
    assert_eq!(resolved.shaders_dir, res.join("shaders"));
    assert_eq!(resolved.patterns_dir, res.join("patterns"));
    assert_eq!(resolved.story, res.join("stories/bunker_session.kdl"));
    assert_eq!(
        resolved.capture_out,
        sandbox_home.join("Library/Application Support/DarkNight/stories/captured_latest.kdl")
    );

    // 2. Explicit CLI flags always win even inside .app bundle
    let custom = resolve_runtime_paths(
        Some(&exe),
        Some(&sandbox_home),
        &RuntimePathOverrides {
            club: Some(PathBuf::from("/custom/arena.kdl")),
            shaders_dir: None,
            patterns_dir: None,
            story: None,
            capture_out: Some(PathBuf::from("/custom/out.kdl")),
        },
    );
    assert_eq!(custom.club, Path::new("/custom/arena.kdl"));
    assert_eq!(custom.shaders_dir, res.join("shaders"));
    assert_eq!(custom.capture_out, Path::new("/custom/out.kdl"));

    // 3. Plain CLI binary outside .app -> workspace-relative defaults preserved
    let cli_exe = tmp.join("target/debug/dark-night");
    let cli_paths = resolve_runtime_paths(
        Some(&cli_exe),
        Some(&sandbox_home),
        &RuntimePathOverrides::default(),
    );
    assert_eq!(cli_paths.club, Path::new("clubs/bunker.kdl"));
    assert_eq!(cli_paths.shaders_dir, Path::new("shaders"));
    assert_eq!(cli_paths.patterns_dir, Path::new("patterns"));
    assert_eq!(cli_paths.story, Path::new("stories/bunker_session.kdl"));
    assert_eq!(
        cli_paths.capture_out,
        Path::new("stories/captured_latest.kdl")
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
