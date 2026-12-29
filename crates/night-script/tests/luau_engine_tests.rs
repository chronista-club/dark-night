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

#[test]
fn req_m3c_002_expanded_patterns_drive_custom_shader_fx_and_32s_showcase_story_builds_from_dark() {
    use night_core::{StoryPlayer, StorySpec};

    let bp = bunker_blueprint();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut bank = PatternBank::load_dir(&root.join("patterns")).expect("load patterns");
    assert!(
        bank.len() >= 8,
        "expected >= 8 bundled .luau patterns, got {}",
        bank.len()
    );

    let res = ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(3_000_000),
        energy_rms: 0.5,
        energy_peak: 0.85,
        pulse_bpm: Some(124.0),
        cue_kind: None,
        cue_at_time_us: None,
    };

    for pat_query in [
        "05_ember_awakening",
        "06_cyber_scanlines",
        "07_rain_caustics",
        "08_laser_cathedral",
    ] {
        assert!(
            bank.select_by_query(pat_query),
            "missing pattern {pat_query}"
        );
        let surface = ControlSurfaceState::new();
        let rig = bank.evaluate_frame(&bp, &surface, &res);
        assert!(bank.last_error().is_none());
        if pat_query != "05_ember_awakening" {
            assert!(
                rig.custom_params.iter().any(|&v| v.abs() > 0.01),
                "pattern {pat_query} must drive Slang custom_params"
            );
        }
    }

    let story_raw =
        std::fs::read_to_string(root.join("stories/showcase_32s.kdl")).expect("read showcase_32s");
    let spec = StorySpec::parse_kdl(&story_raw).expect("parse showcase_32s.kdl");
    assert!(
        (spec.duration_sec - 32.0).abs() < 1e-6,
        "showcase_32s must be 32.0s (2x standard 16s)"
    );

    let mut surface = ControlSurfaceState::new();
    let mut player = StoryPlayer::new(spec);
    player.play(TimeUs(0));

    // At t = 0.1s: starts in deep pitch-dark awakening (low MasterDimmer & low CeilingIntensity)
    let out_start = player.advance(TimeUs(100_000), &bp, &mut surface);
    if let Some(p) = &out_start.pattern_change {
        assert!(bank.select_by_query(p));
    }
    let start_dimmer = surface.effective_knob_unit(Lpd8Knob::MasterDimmer);
    let start_main = surface.effective_knob_unit(Lpd8Knob::CeilingIntensity);
    assert!(
        start_dimmer < 0.18 && start_main < 0.15,
        "showcase must start very dark (dimmer={start_dimmer}, main={start_main})"
    );

    // Advance across full arc to climax at t = 24.2s -> blazing full power + Drop Flash!
    for ms in (500..=24_200).step_by(500) {
        let out = player.advance(TimeUs(ms * 1_000), &bp, &mut surface);
        if let Some(p) = &out.pattern_change {
            assert!(bank.select_by_query(p), "unknown pattern '{p}' in showcase");
        }
    }
    let climax_dimmer = surface.effective_knob_unit(Lpd8Knob::MasterDimmer);
    let climax_main = surface.effective_knob_unit(Lpd8Knob::CeilingIntensity);
    assert!(
        climax_dimmer > 0.90 && climax_main > 0.80,
        "showcase climax must reach full brightness (dimmer={climax_dimmer}, main={climax_main})"
    );

    // Long-running live session (t = 600s = 10 minutes): custom_params phases must NOT freeze at 1000.0 clamp!
    assert!(bank.select_by_query("08_laser_cathedral"));
    let fresh = ControlSurfaceState::new();
    let r_600a = bank.evaluate_frame(
        &bp,
        &fresh,
        &ResonanceInput {
            playhead_time_us: TimeUs(600_000_000),
            ..res.clone()
        },
    );
    let r_600b = bank.evaluate_frame(
        &bp,
        &fresh,
        &ResonanceInput {
            playhead_time_us: TimeUs(600_050_000),
            ..res.clone()
        },
    );
    let (_, buf_600a) = r_600a.to_gpu_buffers(&bp, &fresh, &res, 16.0 / 9.0);
    let (_, buf_600b) = r_600b.to_gpu_buffers(&bp, &fresh, &res, 16.0 / 9.0);
    assert!(
        (buf_600a.custom_params[0][2] - buf_600b.custom_params[0][2]).abs() > 1e-3,
        "scanline phase must keep animating past 10 minutes without clamping at 1000.0"
    );

    // Monotonic ripple progression across beat decay (t = 19.37s peak=0.95 -> t = 19.42s peak=0.30)
    assert!(bank.select_by_query("07_rain_caustics"));
    let r_hit = bank.evaluate_frame(
        &bp,
        &fresh,
        &ResonanceInput {
            playhead_time_us: TimeUs(19_370_000),
            energy_peak: 0.95,
            ..res.clone()
        },
    );
    let r_decay = bank.evaluate_frame(
        &bp,
        &fresh,
        &ResonanceInput {
            playhead_time_us: TimeUs(19_420_000),
            energy_peak: 0.30,
            ..res
        },
    );
    let tau = std::f32::consts::TAU;
    let d_phase = (r_decay.custom_params[5] - r_hit.custom_params[5]).rem_euclid(tau);
    assert!(
        d_phase < 1.5,
        "floor ripple phase must not jump wildly or rewind across beat decay (d_phase={d_phase})"
    );
}

#[test]
fn sec_f18_and_f26_luau_sandbox_blocks_require_loadstring_bytecode_symlinks_and_caps_memory() {
    // Action: mem_1CiUUHMrLzdykKhENDyDdy (Audit F-18 & F-26)
    let bp = bunker_blueprint();
    let surface = ControlSurfaceState::new();
    let res = ResonanceInput::default();

    // 1. require, loadstring, and collectgarbage must be scrubbed (nil) inside sandbox
    let probe_globals = r#"
        if require ~= nil then error("require leaked into sandbox") end
        if loadstring ~= nil then error("loadstring leaked into sandbox") end
        if collectgarbage ~= nil then error("collectgarbage leaked into sandbox") end
        function tick(inp, rig)
            rig:set_custom(1, 1.0)
        end
    "#;
    let mut clean_eng = LuauPatternEngine::from_source("probe", probe_globals)
        .expect("sandbox must scrub require/loadstring/collectgarbage before running chunk");
    let mut rig = SceneRigState::from_baseline(&bp, &surface, &res);
    clean_eng
        .evaluate_into(&surface, &res, &mut rig)
        .expect("tick must succeed");

    // 2. Binary bytecode prefix (< 0x09 OR Luau v9..v14 0x09..=0x0E + types_version 1..=3) must be blocked before luau_load
    let fake_luau_bytecode = "\x06\x00\x01function tick(inp, rig) end";
    assert!(
        LuauPatternEngine::from_source("bytecode_v6", fake_luau_bytecode).is_err(),
        "binary Luau v6 bytecode chunk must be rejected"
    );
    for (label, hdr) in [
        ("bytecode_v14", "\x0e\x02AAAA"),
        ("bytecode_v9_tab", "\t\x01AAAA"),
    ] {
        let err = LuauPatternEngine::from_source(label, hdr)
            .err()
            .expect("Luau v9..v14 bytecode header must be rejected");
        assert!(
            err.to_string().contains("binary"),
            "{label} must be blocked by ChunkMode::Text before entering luau_load, got: {err}"
        );
    }
    let tab_indented_text = "\tfunction tick(inp, rig)\n\t\trig:set_custom(1, 0.5)\n\tend\n";
    assert!(
        LuauPatternEngine::from_source("tab_text", tab_indented_text).is_ok(),
        "normal tab-indented Luau source text must remain valid"
    );

    // 3. 32 MiB single-call allocation (< 50,000 instruction polls) must hit 16 MiB memory cap
    let mem_bomb = r#"
        function tick(inp, rig)
            local huge = string.rep("X", 32 * 1024 * 1024)
            rig:set_custom(1, #huge)
        end
    "#;
    let mut bomb_eng = LuauPatternEngine::from_source("mem_bomb", mem_bomb).expect("compile");
    assert!(
        bomb_eng.evaluate_into(&surface, &res, &mut rig).is_err(),
        "32 MiB allocation must be aborted by 16 MiB Luau VM memory cap"
    );

    // 4. Symlinks inside patterns_dir pointing outside must be ignored by PatternBank::load_dir
    #[cfg(unix)]
    {
        let outer = tempfile::tempdir().expect("outer tempdir");
        let secret_luau = outer.path().join("outside.luau");
        std::fs::write(
            &secret_luau,
            "function tick(inp, rig) rig:set_custom(1, 99.0) end",
        )
        .expect("write outside");

        let patterns_dir = tempfile::tempdir().expect("patterns tempdir");
        std::os::unix::fs::symlink(&secret_luau, patterns_dir.path().join("01_link.luau"))
            .expect("create symlink");
        let mut bank = PatternBank::load_dir(patterns_dir.path()).expect("load_dir");
        assert_eq!(
            bank.len(),
            0,
            "PatternBank must not follow symlinks escaping patterns_dir"
        );

        // Also verify hot-reload ignores both newly added symlinks and replacing a regular .luau with a symlink
        let legit_path = patterns_dir.path().join("02_legit.luau");
        std::fs::write(
            &legit_path,
            "function tick(inp, rig) rig:set_custom(1, 7.0) end",
        )
        .expect("write legit");
        assert!(bank.poll_hot_reload());
        std::fs::remove_file(&legit_path).expect("remove legit");
        std::os::unix::fs::symlink(&secret_luau, &legit_path).expect("replace legit with symlink");
        std::os::unix::fs::symlink(&secret_luau, patterns_dir.path().join("03_new_link.luau"))
            .expect("create new symlink");
        assert!(
            !bank.poll_hot_reload(),
            "poll_hot_reload must ignore symlinks"
        );
        let hot_rig = bank.evaluate_frame(&bp, &surface, &res);
        assert!(
            (hot_rig.custom_params[0] - 7.0).abs() < 1e-5,
            "replacing a pattern file with a symlink must never load outside.luau (99.0)"
        );
    }
}
