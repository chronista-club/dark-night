// Action: mem_1ChjKXzbsZ1NnAaL8aZgZd, mem_1Chm3m3fva3YZL2Gvz4gGF
// Spec: docs/spec/09-app-store-testflight.md (REQ-MAS-002), docs/spec/10-standalone-demo-and-i18n.md (REQ-W2F-002, REQ-W2F-003)

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use dark_night::bundle_paths::{
    RuntimePathOverrides, bundle_resources_dir_from_exe, resolve_runtime_paths,
};
use dark_night::prefs::{load_user_prefs_or_default, save_user_prefs};
use dark_night::{apply_scroll_sculpt, cursor_to_ceiling_and_accent, next_camera_pad};
use night_core::{AppLocale, ControlSurfaceState, Lpd8Knob, Lpd8Pad, UserPrefs};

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
    assert_eq!(resolved.story, res.join("stories/showcase_32s.kdl"));
    assert!(resolved.is_app_bundle);
    assert_eq!(
        resolved.capture_out,
        sandbox_home.join("Library/Application Support/DarkNight/stories/captured_latest.kdl")
    );
    assert_eq!(
        resolved.preferences_path,
        sandbox_home.join("Library/Application Support/DarkNight/preferences.kdl")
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
    assert!(!cli_paths.is_app_bundle);
    assert_eq!(
        cli_paths.capture_out,
        Path::new("stories/captured_latest.kdl")
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn req_w2f_003_mouse_drag_scroll_camera_cycle_and_prefs_persistence_work_standalone() {
    let tmp = unique_temp_dir("prefs_and_mouse");
    let prefs_file = tmp.join("DarkNight/preferences.kdl");

    // Missing file defaults to English + standalone_demo = true
    assert_eq!(
        load_user_prefs_or_default(&prefs_file),
        UserPrefs {
            locale: AppLocale::En,
            standalone_demo: true,
        }
    );

    // Live switch to Deutsch + standalone_demo = false persists cleanly
    let updated = UserPrefs {
        locale: AppLocale::De,
        standalone_demo: false,
    };
    save_user_prefs(&prefs_file, updated).expect("save user prefs");
    assert_eq!(load_user_prefs_or_default(&prefs_file), updated);

    // Viewport drag maps top-right to bright ceiling + strong accent, bottom-left to dark + subtle
    let (ceil_hi, acc_hi) = cursor_to_ceiling_and_accent(900.0, 100.0, 1000, 1000);
    assert!((ceil_hi - 0.90).abs() < 1e-6);
    assert!((acc_hi - 0.90).abs() < 1e-6);

    let (ceil_lo, acc_lo) = cursor_to_ceiling_and_accent(100.0, 900.0, 1000, 1000);
    assert!((ceil_lo - 0.10).abs() < 1e-6);
    assert!((acc_lo - 0.10).abs() < 1e-6);

    // Zero dimensions / NaN guard
    let (safe_c, safe_a) = cursor_to_ceiling_and_accent(f64::NAN, -50.0, 0, 0);
    assert!(safe_c.is_finite() && (0.0..=1.0).contains(&safe_c));
    assert!(safe_a.is_finite() && (0.0..=1.0).contains(&safe_a));

    // Scroll sculpt nudges GridDensity (dy, default 1.0) and ColorTemperature (dx, default 0.35)
    let mut surface = ControlSurfaceState::new();
    let base_dens = surface.effective_knob_unit(Lpd8Knob::GridDensity);
    let base_temp = surface.effective_knob_unit(Lpd8Knob::ColorTemperature);
    apply_scroll_sculpt(&mut surface, 2.0, -4.0);
    let lowered_dens = surface.effective_knob_unit(Lpd8Knob::GridDensity);
    assert!(lowered_dens < base_dens);
    assert!(surface.effective_knob_unit(Lpd8Knob::ColorTemperature) > base_temp);
    apply_scroll_sculpt(&mut surface, 0.0, 2.0);
    assert!(surface.effective_knob_unit(Lpd8Knob::GridDensity) > lowered_dens);

    // Right-click camera cycle wraps 0 -> 1 -> 2 -> 3 -> 0
    assert_eq!(next_camera_pad(0, 4), Lpd8Pad::Camera2);
    assert_eq!(next_camera_pad(1, 4), Lpd8Pad::Camera3);
    assert_eq!(next_camera_pad(2, 4), Lpd8Pad::Camera4);
    assert_eq!(next_camera_pad(3, 4), Lpd8Pad::Camera1);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn vp_repo_manifest_declares_darknight_name_and_tracked_composited_icon() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();
    let manifest_path = repo_root.join(".vp.kdl");
    let raw = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    let doc = club_kdl::Document::parse(&raw).expect(".vp.kdl must be valid KDL v2");
    let root = doc.as_node();

    let name = root
        .child("name")
        .and_then(|n| n.arg(0))
        .and_then(|v| v.as_string())
        .expect(".vp.kdl must define `name`");
    assert_eq!(name, "DarkNight");

    let icon_rel = root
        .child("icon")
        .and_then(|n| n.arg(0))
        .and_then(|v| v.as_string())
        .expect(".vp.kdl must define `icon`");
    assert_eq!(icon_rel, "assets/app-icon.png");

    let icon_path = repo_root.join(icon_rel);
    let file = std::fs::File::open(&icon_path)
        .unwrap_or_else(|e| panic!("missing repo icon {}: {e}", icon_path.display()));
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder.read_info().expect("valid PNG header");
    let info = reader.info();
    assert_eq!(info.width, info.height, "repo icon must be square");
    assert!(
        (128..=4096).contains(&info.width),
        "repo icon size {} must fit VP raster bounds",
        info.width
    );
    assert_eq!(info.color_type, png::ColorType::Rgba);

    let buf_size = reader.output_buffer_size();
    let mut pixels = vec![0u8; buf_size];
    let out = reader.next_frame(&mut pixels).expect("decode PNG pixels");
    // Center pixel must be opaque (composited full icon, not transparent foreground-only layer)
    let cx = (out.width as usize) / 2;
    let cy = (out.height as usize) / 2;
    let center_alpha = pixels[(cy * (out.width as usize) + cx) * 4 + 3];
    assert_eq!(
        center_alpha, 255,
        "center pixel must be opaque composited icon"
    );
}

#[test]
fn vp_repo_manifest_declares_club_field_chains_and_field_ctl_dispatches_safely() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();

    let raw = std::fs::read_to_string(repo_root.join(".vp.kdl")).expect("read .vp.kdl");
    let doc = club_kdl::Document::parse(&raw).expect(".vp.kdl must parse as KDL v2");
    let chains: Vec<String> = doc
        .as_node()
        .children_named("chain")
        .filter_map(|n| n.arg(0).and_then(|v| v.as_string()).map(str::to_string))
        .collect();

    let expected = [
        ("scripts/chains/field-up.luau", "field:up"),
        ("scripts/chains/field-ps.luau", "field:ps"),
        ("scripts/chains/field-down.luau", "field:down"),
        ("scripts/chains/field-remove.luau", "field:remove"),
    ];
    for (rel_path, chain_id) in expected {
        assert!(
            chains.iter().any(|c| c == rel_path),
            ".vp.kdl missing chain {rel_path:?} (found {chains:?})"
        );
        let luau_src = std::fs::read_to_string(repo_root.join(rel_path))
            .unwrap_or_else(|e| panic!("missing {rel_path}: {e}"));
        assert!(
            luau_src.contains(&format!("id = \"{chain_id}\"")),
            "{rel_path} must declare id = \"{chain_id}\""
        );
        assert!(
            luau_src.contains("slot = \"club-field\""),
            "{rel_path} must declare slot = \"club-field\""
        );
    }

    let ctl_script = repo_root.join("scripts/chains/field-ctl.sh");
    assert!(ctl_script.is_file(), "missing scripts/chains/field-ctl.sh");

    let tmp = tempfile::tempdir().expect("tempdir");
    let mock_bin = tmp.path().join("mock-field");
    let log_calls = tmp.path().join("calls.log");
    std::fs::write(
        &mock_bin,
        format!(
            "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >> '{}'\n",
            log_calls.display()
        ),
    )
    .expect("write mock-field");
    std::fs::set_permissions(&mock_bin, std::fs::Permissions::from_mode(0o755))
        .expect("chmod mock-field");

    for (sub, expected_arg) in [
        ("up", "up -d"),
        ("ps", "ps"),
        ("down", "down"),
        ("remove", "remove"),
    ] {
        let status = Command::new("bash")
            .arg(&ctl_script)
            .arg(sub)
            .env("CLUB_FIELD_SERVICE_HOME", tmp.path())
            .env("CLUB_FIELD_BIN", &mock_bin)
            .status()
            .expect("invoke field-ctl.sh");
        assert!(status.success(), "field-ctl.sh {sub} failed");
        let logged = std::fs::read_to_string(&log_calls).expect("read calls.log");
        assert!(
            logged.lines().last() == Some(expected_arg),
            "expected {expected_arg:?}, got {logged:?}"
        );
    }

    // Fallback cleanup when staged binary does not exist (isolated fake SERVICE_HOME & label)
    let fake_home = tmp.path().join("fake-home");
    let agents_dir = fake_home.join("Library/LaunchAgents");
    let logs_dir = fake_home.join("Library/Logs");
    let share_dir = fake_home.join(".local/share/club-field");
    std::fs::create_dir_all(&agents_dir).unwrap();
    std::fs::create_dir_all(&logs_dir).unwrap();
    std::fs::create_dir_all(&share_dir).unwrap();
    let label = "club.chronista.field.dark-night-unit-test";
    let plist = agents_dir.join(format!("{label}.plist"));
    let log_file = logs_dir.join("club-field.log");
    std::fs::write(&plist, "plist").unwrap();
    std::fs::write(&log_file, "log").unwrap();

    let rm_status = Command::new("bash")
        .arg(&ctl_script)
        .arg("remove")
        .env("CLUB_FIELD_SERVICE_HOME", &fake_home)
        .env("CLUB_FIELD_BIN", fake_home.join("missing-bin"))
        .env("CLUB_FIELD_SERVICE_LABEL", label)
        .status()
        .expect("invoke field-ctl.sh remove fallback");
    assert!(rm_status.success());
    assert!(!plist.exists());
    assert!(!log_file.exists());
    assert!(!share_dir.exists());

    let bad_status = Command::new("bash")
        .arg(&ctl_script)
        .arg("unknown-subcommand")
        .env("CLUB_FIELD_SERVICE_HOME", &fake_home)
        .status()
        .expect("invoke field-ctl.sh invalid");
    assert_eq!(bad_status.code(), Some(2));
}

#[test]
fn req_mas_004_testflight_scripts_and_field_synthesizer_identity_contracts_hold() {
    use std::process::Command;

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();

    // 1. visionOS Rust build script must propagate nightly via RUSTUP_TOOLCHAIN env on BOTH
    // simulator and device `-Z build-std` invocations (not `cargo +nightly`).
    let vision_script = std::fs::read_to_string(repo_root.join("scripts/build-visionos-rust.sh"))
        .expect("read scripts/build-visionos-rust.sh");
    assert_eq!(
        vision_script
            .matches("RUSTUP_TOOLCHAIN=nightly cargo build")
            .count(),
        2,
        "build-visionos-rust.sh must set RUSTUP_TOOLCHAIN=nightly cargo build for both sim and device"
    );
    assert!(
        !vision_script.contains("cargo +nightly"),
        "build-visionos-rust.sh must not rely on `cargo +nightly` arg stripped by mbx"
    );

    // 2. macOS MAS/TestFlight script must reject conflicting (--mas | --testflight) +
    // (--reinstall | --install | --run | --dist) flags upfront (exit 2) regardless of arg order,
    // and guard CLI_BINARY build/copy/signing exclusively under non-MAS branches.
    let build_app_path = repo_root.join("scripts/build-app.sh");
    for mas_flag in ["--mas", "--testflight"] {
        for conflict in ["--reinstall", "--install", "--run", "--dist"] {
            for args in [[mas_flag, conflict], [conflict, mas_flag]] {
                let out = Command::new("bash")
                    .arg(&build_app_path)
                    .args(args)
                    .output()
                    .expect("invoke build-app.sh conflict check");
                assert_eq!(
                    out.status.code(),
                    Some(2),
                    "build-app.sh {:?} must fail fast with exit 2",
                    args
                );
            }
        }
    }
    let unknown_out = Command::new("bash")
        .arg(&build_app_path)
        .arg("--unknown-flag")
        .output()
        .expect("invoke build-app.sh unknown flag");
    assert_eq!(unknown_out.status.code(), Some(2));

    let build_app_src = std::fs::read_to_string(&build_app_path).expect("read build-app.sh");
    assert!(
        build_app_src.contains(
            "if [ \"$MAS\" = \"1\" ]; then\n    MACOSX_DEPLOYMENT_TARGET=15.0 CARGO_TARGET_DIR=\"${TARGET_DIR}\" cargo build --release -p night-ffi\nelse\n    MACOSX_DEPLOYMENT_TARGET=15.0 CARGO_TARGET_DIR=\"${TARGET_DIR}\" cargo build --release -p night-ffi -p dark-night"
        ),
        "MAS=1 build must compile only night-ffi while non-MAS compiles night-ffi and dark-night CLI"
    );
    assert!(
        build_app_src.contains(
            "if [ \"$MAS\" != \"1\" ]; then\n    cp \"${CLI_BINARY}\" \"${CONTENTS}/MacOS/dark-night-cli\"\n    chmod +x \"${CONTENTS}/MacOS/dark-night-cli\"\nfi"
        ),
        "dark-night-cli bundle copy must be guarded strictly by `if [ \"$MAS\" != \"1\" ]; then`"
    );
    assert_eq!(
        build_app_src
            .matches("${CONTENTS}/MacOS/dark-night-cli")
            .count(),
        4,
        "dark-night-cli must only appear in non-MAS copy/chmod + Developer-ID/ad-hoc codesign paths"
    );
    assert!(
        !build_app_src
            .contains("--sign \"${MAS_APP_IDENTITY}\" \"${CONTENTS}/MacOS/dark-night-cli\""),
        "MAS/TestFlight bundle must not MAS-sign unused auxiliary dark-night-cli executable"
    );
    assert_eq!(
        build_app_src
            .matches("${ENT_ARGS[@]+\"${ENT_ARGS[@]}\"}")
            .count(),
        6,
        "build-app.sh must expand ENT_ARGS safely under macOS /bin/bash 3.2 `set -u`"
    );

    // 3. Canonical identity ("Field Synthesizer — Spatial Performance Instrument"), single-article EN prose,
    // zero fixed band-size wording in general definitions, and visionOS Info.plist / project.yml sync.
    for rel in [
        "README.md",
        "AGENTS.md",
        "crates/dark-night/Cargo.toml",
        "docs/spec/01-dark-night.md",
        "docs/spec/04-floor-burst-resonance.md",
        "docs/spec/12-shin-main-window-and-stages.md",
    ] {
        let text = std::fs::read_to_string(repo_root.join(rel)).expect(rel);
        assert!(
            text.contains("Field Synthesizer — Spatial Performance Instrument"),
            "{rel} must declare canonical nameplate `Field Synthesizer — Spatial Performance Instrument`"
        );
        assert!(
            !text.contains("Field Synthesizer / Spatial Performance Instrument"),
            "{rel} must not use slash-separated nameplate variant"
        );
        assert!(
            !text.contains("5人目のバンドメンバー"),
            "{rel} must not hardcode 4-piece band size ('5人目のバンドメンバー') in general definition"
        );
    }
    let readme = std::fs::read_to_string(repo_root.join("README.md")).expect("README.md");
    assert!(
        readme.contains(
            "DarkNight is a field synthesizer and spatial performance instrument for playing light, shadow, and architecture live."
        ),
        "README.md must carry the canonical single-article English 1st sentence"
    );

    let vision_yml = std::fs::read_to_string(repo_root.join("visionos/project.yml"))
        .expect("visionos/project.yml");
    let vision_plist =
        std::fs::read_to_string(repo_root.join("visionos/DarkNightVision/Info.plist"))
            .expect("visionos/DarkNightVision/Info.plist");
    let expected_vision_net_desc = "DarkNight receives authenticated spatial performance sync packets from DarkNight on your Mac.";
    assert!(
        vision_yml.contains(expected_vision_net_desc)
            && vision_plist.contains(expected_vision_net_desc),
        "visionos/project.yml and visionos/DarkNightVision/Info.plist must share identical NSLocalNetworkUsageDescription"
    );
}
