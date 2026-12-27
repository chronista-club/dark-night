// Action: mem_1ChcmjBajKJAQLnnTaUdYB, mem_1Che9wteBbA793MrGhNT5v
// Medium/Large integration tests: night-core + night-graph + night-rhi + PNG dump

use std::path::PathBuf;

use dark_night::{LiveKeyCommand, apply_live_key_command, inspect_bunker_path};
use night_core::{ControlSurfaceState, Lpd8Knob, ResonanceInput, TimeUs};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn boots_bunker_blueprint_and_compiles_initial_frame_and_render_graph() {
    let bunker_path = repo_root().join("clubs/bunker.kdl");
    let inspection = inspect_bunker_path(&bunker_path).expect("inspect bunker.kdl");

    assert_eq!(inspection.blueprint.name, "dark-night-bunker");
    assert_eq!(inspection.initial_frame.active_camera_id, "wide");
    assert_eq!(inspection.compiled_graph.execution_order.len(), 4);
}

#[test]
fn req_m1_005_live_key_commands_control_ceiling_main_accent_and_floor_reflection() {
    let mut surface = ControlSurfaceState::new();
    let initial_accent = surface.knobs[Lpd8Knob::AccentMix as usize].value;
    apply_live_key_command(&mut surface, LiveKeyCommand::Camera2, TimeUs(100_000));
    apply_live_key_command(&mut surface, LiveKeyCommand::AccentMixUp, TimeUs(200_000));
    apply_live_key_command(
        &mut surface,
        LiveKeyCommand::MainIntensityDown,
        TimeUs(300_000),
    );

    assert_eq!(surface.active_camera_index, 1);
    assert!(surface.knobs[Lpd8Knob::AccentMix as usize].value > initial_accent);
    assert!(surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden);
}

#[cfg(target_os = "macos")]
#[test]
fn req_m1_004_dumps_valid_png_frame_from_metal_gpu() {
    let root = repo_root();
    let out_png =
        std::env::temp_dir().join(format!("dark-night-m1-test-{}.png", std::process::id()));
    let _ = std::fs::remove_file(&out_png);

    let surface = ControlSurfaceState::new();
    dark_night::render_bunker_png(
        &root.join("clubs/bunker.kdl"),
        &root.join("shaders"),
        &out_png,
        240,
        135,
        &surface,
        &ResonanceInput::default(),
    )
    .expect("render and save bunker PNG");

    let bytes = std::fs::read(&out_png).expect("read generated PNG");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let _ = std::fs::remove_file(&out_png);
}

#[cfg(target_os = "macos")]
#[test]
fn req_m3a_003_renders_luau_pattern_to_png_and_switches_live_pattern_commands() {
    let root = repo_root();
    let mut bank =
        night_script::PatternBank::load_dir(&root.join("patterns")).expect("load patterns");
    dark_night::apply_pattern_key_command(&mut bank, dark_night::PatternKeyCommand::Next);
    assert!(bank.active_name().contains("tunnel_chase"));

    let out_png =
        std::env::temp_dir().join(format!("dark-night-m3a-pat-{}.png", std::process::id()));
    let _ = std::fs::remove_file(&out_png);

    let surface = ControlSurfaceState::new();
    let res = ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(1_200_000),
        energy_rms: 0.5,
        energy_peak: 0.8,
        ..Default::default()
    };
    dark_night::render_bunker_png_with_bank(
        &root.join("clubs/bunker.kdl"),
        &root.join("shaders"),
        &out_png,
        240,
        135,
        &surface,
        &res,
        &mut bank,
    )
    .expect("render pattern PNG");

    let bytes = std::fs::read(&out_png).expect("read pattern PNG");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let _ = std::fs::remove_file(&out_png);

    dark_night::apply_pattern_key_command(&mut bank, dark_night::PatternKeyCommand::Bypass);
    assert_eq!(bank.active_name(), "off");
}

/// REQ-FLD-001: `--field` / `--field-addr` / `--no-field` を CLI が受け付け、不正なアドレスは拒否する。
#[test]
fn req_fld_001_cli_accepts_field_flags_and_rejects_malformed_target() {
    let exe = env!("CARGO_BIN_EXE_dark-night");
    let club = repo_root().join("clubs/bunker.kdl");
    let ok = std::process::Command::new(exe)
        .args(["--check", "--club"])
        .arg(&club)
        .args([
            "--field",
            "@anycreative~anycreative-hq",
            "--field-addr",
            "[::1]:7879",
            "--field-token",
            "eyJhbGciOiJFZERTQSJ9.test.sig",
            "--no-field",
        ])
        .output()
        .expect("run dark-night --check");
    assert!(
        ok.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&ok.stderr)
    );

    let bad_room_hash = std::process::Command::new(exe)
        .args(["--check", "--club"])
        .arg(&club)
        .args(["--field", "#hq"])
        .output()
        .expect("run dark-night --check");
    assert!(!bad_room_hash.status.success(), "`#hq` must be rejected");
    assert!(
        String::from_utf8_lossy(&bad_room_hash.stderr).contains("Room"),
        "stderr must guide user that # is Room symbol: {}",
        String::from_utf8_lossy(&bad_room_hash.stderr)
    );

    let bad = std::process::Command::new(exe)
        .args(["--check", "--club"])
        .arg(&club)
        .args(["--field", "@local"])
        .output()
        .expect("run dark-night --check");
    assert!(!bad.status.success(), "`@local` must be rejected");
    assert!(String::from_utf8_lossy(&bad.stderr).contains("--field"));
}
