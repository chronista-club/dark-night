// Action: mem_1CheeeRvF26yr1QkZQp3TF
// Spec: docs/spec/06-story-and-capture.md (REQ-M3B-001, REQ-M3B-002, REQ-M3B-003)

use std::path::PathBuf;

use night_core::{
    ControlSurfaceState, Lpd8Knob, Lpd8Pad, SpaceBlueprint, StoryPlayer, StoryRecorder, StorySpec,
    TimeUs, blend_knob_channel, derive_logical_pad_colors,
};

fn bunker_blueprint() -> SpaceBlueprint {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl");
    let raw = std::fs::read_to_string(p).expect("read bunker.kdl");
    SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl")
}

#[test]
fn req_m3b_001_parses_bundled_story_and_fires_edges_cleanly_across_loop_wrap() {
    let bp = bunker_blueprint();
    let story_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stories/bunker_session.kdl");
    let raw = std::fs::read_to_string(story_path).expect("read bunker_session.kdl");
    let spec = StorySpec::parse_kdl(&raw).expect("parse bunker_session.kdl");
    assert_eq!(spec.name, "bunker-session");
    assert!(spec.loop_enabled);
    assert!((spec.duration_sec - 16.0).abs() < 1e-6);

    let mut surface = ControlSurfaceState::new();
    let mut player = StoryPlayer::new(spec);
    player.play(TimeUs(0));

    // Frame 0 (t = 0.0s): fires Scene 1 (`01_bunker_breathe` + `wide`) exactly once
    let step0 = player.advance(TimeUs(0), &bp, &mut surface);
    assert_eq!(step0.pattern_change.as_deref(), Some("01_bunker_breathe"));
    assert_eq!(surface.active_camera_index, 0);

    // Frame 1 (t = 0.1s): does NOT re-fire Scene 1 clip, so manual camera switch stays respected!
    surface.hit_pad(Lpd8Pad::Camera4, TimeUs(50_000));
    let step1 = player.advance(TimeUs(100_000), &bp, &mut surface);
    assert!(step1.pattern_change.is_none());
    assert_eq!(
        surface.active_camera_index, 3,
        "manual camera cut between Story clips must hold"
    );

    // Advance across t = 4.0s -> switches to `02_tunnel_chase` + `low-grid` (camera index 1)
    let step_4s = player.advance(TimeUs(4_100_000), &bp, &mut surface);
    assert_eq!(step_4s.pattern_change.as_deref(), Some("02_tunnel_chase"));
    assert_eq!(surface.active_camera_index, 1);

    // Advance to t = 7.85s -> pre-drop blackout engaged!
    let _ = player.advance(TimeUs(7_850_000), &bp, &mut surface);
    assert!(
        surface.blackout,
        "at=7.80s blackout event must toggle blackout ON"
    );

    // Advance across 8.0s -> blackout toggled back OFF, flash triggered, cue='drop', pattern='03_radial_ripple'
    let step_8s = player.advance(TimeUs(8_050_000), &bp, &mut surface);
    assert!(
        !surface.blackout,
        "at=8.00s second blackout event must toggle blackout OFF"
    );
    assert_eq!(surface.last_flash_at, Some(TimeUs(8_050_000)));
    assert_eq!(step_8s.emitted_cue.as_deref(), Some("drop"));
    assert_eq!(step_8s.pattern_change.as_deref(), Some("03_radial_ripple"));

    // Advance across 12.0s -> 15.9s -> wrap across 16.0s to 16.2s (loop pos = 0.2s):
    // Scene 4 (`12.0s`) and Scene 1 (`0.0s` on wrap) must each fire cleanly!
    let step_15_9 = player.advance(TimeUs(15_900_000), &bp, &mut surface);
    assert_eq!(
        step_15_9.pattern_change.as_deref(),
        Some("04_spectrum_matrix")
    );
    let step_wrap = player.advance(TimeUs(16_200_000), &bp, &mut surface);
    assert_eq!(
        step_wrap.pattern_change.as_deref(),
        Some("01_bunker_breathe"),
        "loop wrap-around across 16.0s -> 0.2s must fire at=0.0 clip"
    );
}

#[test]
fn req_m3b_002_story_curves_preserve_non_overridden_led_and_blend_with_lpd8_partial_override() {
    let bp = bunker_blueprint();
    let kdl = r#"
        story "curve-test" loop=#true duration=8.0 {
            curve knob=1 start=0.0 end=4.0 from=0.20 to=0.80
        }
    "#;
    let spec = StorySpec::parse_kdl(kdl).expect("parse curve-test");
    let mut surface = ControlSurfaceState::new();
    let mut player = StoryPlayer::new(spec);
    player.play(TimeUs(0));

    // At t = 2.0s (halfway): Story curve sets K1 story_value = 0.50 WITHOUT marking overridden!
    let _ = player.advance(TimeUs(2_000_000), &bp, &mut surface);
    assert!(
        !surface.knobs[0].overridden,
        "Story curve must NEVER set manual overridden flag"
    );
    let leds = derive_logical_pad_colors(&surface);
    assert_eq!(
        leds[7].r, 0,
        "P8 ReleaseOverrides amber LED must stay OFF during pure Story playback"
    );

    // blend_knob_channel maps Story curve 0.50 -> [0.0, 10.0] = 5.0 (over Luau auto 1.0)
    let val_story = blend_knob_channel(
        &surface,
        Lpd8Knob::CeilingIntensity,
        1.0,
        0.0,
        10.0,
        TimeUs(2_000_000),
    );
    assert!((val_story - 5.0).abs() < 1e-5, "got {val_story}");

    // Performer twists physical LPD8 K1 to 1.0 -> manual override wins immediately (10.0) & lights P8 LED!
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 1.0);
    let _ = player.advance(TimeUs(2_500_000), &bp, &mut surface);
    assert!(surface.knobs[0].overridden);
    assert!(derive_logical_pad_colors(&surface)[7].r > 200);
    let val_manual = blend_knob_channel(
        &surface,
        Lpd8Knob::CeilingIntensity,
        1.0,
        0.0,
        10.0,
        TimeUs(2_500_000),
    );
    assert!((val_manual - 10.0).abs() < 1e-5);

    // Performer hits P8 (ReleaseOverrides) at t = 3.0s (where Story curve is 0.65 -> 6.5):
    // At t = 3.0s it starts smoothly at 10.0 (no step-jump!) and converges back onto the Story curve!
    surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(3_000_000));
    let _ = player.advance(TimeUs(3_000_000), &bp, &mut surface);
    let at_rel = blend_knob_channel(
        &surface,
        Lpd8Knob::CeilingIntensity,
        1.0,
        0.0,
        10.0,
        TimeUs(3_000_000),
    );
    assert!((at_rel - 10.0).abs() < 1e-4);

    let _ = player.advance(TimeUs(3_300_000), &bp, &mut surface);
    let mid_rel = blend_knob_channel(
        &surface,
        Lpd8Knob::CeilingIntensity,
        1.0,
        0.0,
        10.0,
        TimeUs(3_300_000),
    );
    assert!(
        mid_rel < 9.5 && mid_rel > 7.0,
        "smoothly converging to Story curve, got {mid_rel}"
    );
}

#[test]
fn req_m3b_003_live_recorder_coalesces_knobs_and_roundtrips_through_kdl() {
    let bp = bunker_blueprint();
    let mut rec = StoryRecorder::start(
        "live-take",
        TimeUs(1_000_000),
        "02_tunnel_chase",
        "low-grid",
    );

    // Dense 10ms MIDI CC sweep on K1 from 0.2 -> 0.8 over 500ms + pad events + pattern change
    for step in 0..=50 {
        let t = TimeUs(1_000_000 + step * 10_000);
        let v = 0.20 + (step as f64 / 50.0) * 0.60;
        rec.record_knob(Lpd8Knob::CeilingIntensity, v, t);
    }
    rec.record_pad(Lpd8Pad::Flash, TimeUs(2_000_000));
    rec.record_pattern("03_radial_ripple", TimeUs(2_500_000));
    rec.record_pad(Lpd8Pad::Camera3, TimeUs(2_500_000));

    let finished = rec.finish(TimeUs(4_000_000));
    let kdl_text = finished.to_kdl_string();
    // 51 raw CC ticks must be coalesced into <= 12 curve segments!
    assert!(
        finished.curves.len() <= 12 && !finished.curves.is_empty(),
        "expected coalesced curves, got {}",
        finished.curves.len()
    );

    let reparsed = StorySpec::parse_kdl(&kdl_text).expect("reparse recorded KDL");
    assert_eq!(reparsed.name, "live-take");
    assert!((reparsed.duration_sec - 3.0).abs() < 1e-3);

    // Replay the reparsed KDL and verify pattern, flash, camera, and K1 trajectory!
    let mut replay_surface = ControlSurfaceState::new();
    let mut player = StoryPlayer::new(reparsed);
    player.play(TimeUs(0));

    let s0 = player.advance(TimeUs(0), &bp, &mut replay_surface);
    assert_eq!(s0.pattern_change.as_deref(), Some("02_tunnel_chase"));
    assert_eq!(replay_surface.active_camera_index, 1); // low-grid

    let _ = player.advance(TimeUs(250_000), &bp, &mut replay_surface);
    let mid_k1 = replay_surface.knobs[0]
        .story_value
        .expect("replayed K1 curve");
    assert!(
        (mid_k1 - 0.50).abs() < 0.08,
        "expected ~0.50 at 250ms, got {mid_k1}"
    );

    let _ = player.advance(TimeUs(1_050_000), &bp, &mut replay_surface);
    assert_eq!(replay_surface.last_flash_at, Some(TimeUs(1_050_000)));

    let s_pat = player.advance(TimeUs(1_550_000), &bp, &mut replay_surface);
    assert_eq!(s_pat.pattern_change.as_deref(), Some("03_radial_ripple"));
    assert_eq!(replay_surface.active_camera_index, 2); // Camera3
}

#[test]
fn req_m3b_001_handles_knob_events_after_curves_end_of_loop_events_and_hot_duration_edits() {
    let bp = bunker_blueprint();
    let kdl = r#"
        story "edge-cases" loop=#true duration=4.0 {
            curve knob=1 start=0.0 end=2.0 from=0.20 to=0.80
            event at=3.0 knob=1 value=0.10
            event at=4.0 pad="flash"
        }
    "#;
    let spec = StorySpec::parse_kdl(kdl).expect("parse edge-cases");
    let mut surface = ControlSurfaceState::new();
    let mut player = StoryPlayer::new(spec);
    player.play(TimeUs(0));

    // t = 2.5s: curve ended at 0.80
    let _ = player.advance(TimeUs(2_500_000), &bp, &mut surface);
    assert!((surface.knobs[0].story_value.unwrap() - 0.80).abs() < 1e-5);

    // t = 3.2s: `event at=3.0 knob=1 value=0.10` must override earlier finished curve!
    let _ = player.advance(TimeUs(3_200_000), &bp, &mut surface);
    assert!(
        (surface.knobs[0].story_value.unwrap() - 0.10).abs() < 1e-5,
        "knob event after curve must not be clobbered by earlier curve.to_val"
    );

    // Wrap across t = 4.0s -> 4.2s: `event at=4.0 pad="flash"` must fire on loop wrap!
    let _ = player.advance(TimeUs(4_200_000), &bp, &mut surface);
    assert_eq!(
        surface.last_flash_at,
        Some(TimeUs(4_200_000)),
        "event at exact duration must fire on loop=#true wrap"
    );

    // Advance to t = 5.0s (cycle = 1, pos = 1.0s), then hot-reload a spec with longer duration (16.0s)
    // and NO curve on K1, plus a blackout at 0.5s that is already in the past for t = 5.0s:
    let _ = player.advance(TimeUs(5_000_000), &bp, &mut surface);
    assert!(surface.knobs[0].story_value.is_some());

    let hot_kdl = r#"
        story "edge-cases-hot" loop=#true duration=16.0 {
            event at=0.5 pad="blackout"
        }
    "#;
    player.replace_spec_hot(StorySpec::parse_kdl(hot_kdl).expect("parse hot_kdl"));
    let _ = player.advance(TimeUs(5_100_000), &bp, &mut surface);
    assert!(
        !surface.blackout,
        "increasing duration on hot-reload must not burst-refire past [0, pos] events"
    );
    assert!(
        surface.knobs[0].story_value.is_none(),
        "removed curves must clear stale story_value on direct StoryPlayer::replace_spec_hot"
    );
}
