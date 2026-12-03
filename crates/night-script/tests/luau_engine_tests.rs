// Action: mem_1ChebH2D32xdtGPfSmxYMm
// Spec: docs/spec/05-luau-script-patterns.md (REQ-M3A-002, REQ-M3A-003)

use std::path::PathBuf;
use std::time::{Duration, Instant};

use night_core::{
    ControlSurfaceState, Lpd8Knob, Lpd8Pad, ResonanceInput, Rgb8, SceneRigState, SpaceBlueprint,
    TimeUs,
};
use night_script::{LuauPatternEngine, PatternBank};

fn bunker_blueprint() -> SpaceBlueprint {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl");
    let raw = std::fs::read_to_string(p).expect("read bunker.kdl");
    SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl")
}

#[test]
fn req_m3a_002_executes_luau_tick_and_enforces_infinite_loop_sandbox() {
    let bp = bunker_blueprint();
    let surface = ControlSurfaceState::new();
    let res = ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(1_500_000),
        energy_rms: 0.6,
        energy_peak: 0.9,
        pulse_bpm: Some(128.0),
        cue_kind: Some("drop".to_string()),
        cue_at_time_us: Some(TimeUs(1_400_000)),
    };

    let src = r#"
        function tick(inp, rig)
            rig:set_cell_mode(1.0)
            local v = inp:blend_knob(1, 4.0 + inp.energy_rms, 0.0, 10.0)
            rig:set_cell(1, 1, v, 2.0, 3.0, 1.0)
            rig:set_monolith_offset(0.0, 0.35, -0.25)
            rig:set_custom(1, inp.bpm)
            rig:set_pad_led(7, 10, 200, 255)
        end
    "#;
    let mut engine = LuauPatternEngine::from_source("custom", src).expect("compile luau");
    let mut rig = SceneRigState::from_baseline(&bp, &surface, &res);
    engine
        .evaluate_into(&surface, &res, &mut rig)
        .expect("run tick");

    assert!((rig.cell_mode_mix - 1.0).abs() < 1e-5);
    assert!((rig.cells[0][0] - 4.6).abs() < 1e-4);
    assert!((rig.monolith_offset[1] - 0.35).abs() < 1e-5);
    assert!((rig.custom_params[0] - 128.0).abs() < 1e-4);
    assert_eq!(rig.pad_leds[6], Rgb8::new(10, 200, 255));

    // Infinite loop inside `tick` MUST be aborted rapidly by instruction sandbox (<50ms) without hanging!
    let runaway_src = r#"
        function tick(inp, rig)
            while true do end
        end
    "#;
    let mut runaway = LuauPatternEngine::from_source("runaway", runaway_src).expect("compile");
    let started = Instant::now();
    let err = runaway.evaluate_into(&surface, &res, &mut rig);
    assert!(err.is_err(), "infinite loop must be interrupted");
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "sandbox interrupt took too long: {:?}",
        started.elapsed()
    );
}

#[test]
fn req_m3a_002_hot_reloads_edited_luau_and_keeps_last_good_script_on_syntax_error() {
    let bp = bunker_blueprint();
    let surface = ControlSurfaceState::new();
    let res = ResonanceInput::default();

    let dir = tempfile::tempdir().expect("tempdir");
    let file_path = dir.path().join("01_live.luau");
    std::fs::write(
        &file_path,
        r#"
        function tick(inp, rig)
            rig:set_cell_mode(1.0)
            rig:set_cell(1, 1, 1.5, 0.0, 0.0, 1.0)
        end
        "#,
    )
    .expect("write v1");

    let mut bank = PatternBank::load_dir(dir.path()).expect("load bank");
    assert_eq!(bank.len(), 1);
    let rig_v1 = bank.evaluate_frame(&bp, &surface, &res);
    assert!((rig_v1.cells[0][0] - 1.5).abs() < 1e-4);

    // Wait briefly so filesystem mtime advances, then overwrite with v2!
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(
        &file_path,
        r#"
        function tick(inp, rig)
            rig:set_cell_mode(1.0)
            rig:set_cell(1, 1, 6.25, 0.0, 0.0, 1.0)
        end
        "#,
    )
    .expect("write v2");
    assert!(bank.poll_hot_reload());
    assert!(bank.last_error().is_none());
    let rig_v2 = bank.evaluate_frame(&bp, &surface, &res);
    assert!((rig_v2.cells[0][0] - 6.25).abs() < 1e-4);

    // Save broken syntax while editing -> last_error is populated AND v2 stays active without dropping a frame!
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&file_path, "function tick(inp, rig  --- broken syntax!!")
        .expect("write broken");
    let _ = bank.poll_hot_reload();
    assert!(bank.last_error().is_some(), "syntax error must be reported");
    let rig_still_v2 = bank.evaluate_frame(&bp, &surface, &res);
    assert!(
        (rig_still_v2.cells[0][0] - 6.25).abs() < 1e-4,
        "previous valid compiled pattern must continue running uninterrupted"
    );
}

#[test]
fn req_m3a_003_loads_all_bundled_patterns_cycles_selection_and_honors_lpd8_partial_override() {
    let bp = bunker_blueprint();
    let patterns_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../patterns");
    let mut bank = PatternBank::load_dir(&patterns_dir).expect("load bundled patterns/");
    assert!(bank.len() >= 4, "expected >= 4 bundled patterns");

    let mut surface = ControlSurfaceState::new();
    let res = ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(2_000_000),
        energy_rms: 0.45,
        energy_peak: 0.75,
        pulse_bpm: Some(124.0),
        cue_kind: Some("drop".to_string()),
        cue_at_time_us: Some(TimeUs(1_850_000)),
    };

    // Every bundled pattern must execute cleanly with zero NaN/Inf and zero errors
    for _ in 0..bank.len() {
        let rig = bank.evaluate_frame(&bp, &surface, &res);
        assert!(
            bank.last_error().is_none(),
            "bundled pattern '{}' errored: {:?}",
            bank.active_name(),
            bank.last_error()
        );
        let (u, rig_buf) = rig.to_gpu_buffers(&bp, &surface, &res, 16.0 / 9.0);
        assert!(u.as_f32_slice().iter().all(|v| v.is_finite()));
        assert!(rig_buf.as_f32_slice().iter().all(|v| v.is_finite()));
        bank.next_pattern();
    }

    // Select tunnel_chase and verify Partial Override via LPD8 K1 + smooth P8 release
    assert!(bank.select_by_query("tunnel_chase"));
    let auto_rig = bank.evaluate_frame(&bp, &surface, &res);
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.02); // manually pull K1 almost dark
    let overridden_rig = bank.evaluate_frame(&bp, &surface, &res);
    assert!(
        overridden_rig.cells[0][2] < auto_rig.cells[0][2] * 0.3,
        "turning LPD8 K1 overrides running Luau pattern brightness"
    );

    surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(2_000_000));
    let released_settled = bank.evaluate_frame(
        &bp,
        &surface,
        &ResonanceInput {
            playhead_time_us: TimeUs(5_000_000),
            ..res
        },
    );
    assert!(released_settled.cells[0][2] > overridden_rig.cells[0][2] * 2.0);
}
