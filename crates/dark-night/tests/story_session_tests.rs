// Action: mem_1CheeeRvF26yr1QkZQp3TF
// Spec: docs/spec/06-story-and-capture.md (REQ-M3B-001, REQ-M3B-002, REQ-M3B-003)

use std::path::PathBuf;
use std::time::Duration;

use dark_night::LiveKeyCommand;
use dark_night::story_session::StorySession;
use night_core::{ControlSurfaceState, Lpd8Knob, Lpd8Pad, SpaceBlueprint, TimeUs};
use night_script::PatternBank;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn req_m3b_003_story_session_plays_hot_reloads_and_captures_live_performance_to_kdl() {
    let root = repo_root();
    let raw_kdl = std::fs::read_to_string(root.join("clubs/bunker.kdl")).expect("read bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(&raw_kdl).expect("parse bunker.kdl");
    let mut bank = PatternBank::load_dir(&root.join("patterns")).expect("load patterns");
    let mut surface = ControlSurfaceState::new();

    let dir = tempfile::tempdir().expect("tempdir");
    let story_file = dir.path().join("live_story.kdl");
    let capture_out = dir.path().join("captured_latest.kdl");
    std::fs::write(
        &story_file,
        r#"
        story "test-show" loop=#true duration=8.0 {
            clip at=0.0 pattern="02_tunnel_chase" camera="low-grid"
            curve knob=1 start=0.0 end=4.0 from=0.20 to=0.80
        }
        "#,
    )
    .expect("write initial story.kdl");

    let mut session = StorySession::load_optional(
        Some(story_file.clone()),
        capture_out.clone(),
        true,
        TimeUs(0),
    );
    assert!(session.is_playing());

    // Tick at t = 0.0s -> switches PatternBank to `02_tunnel_chase` and camera to `low-grid` (index 1)
    let changed = session.tick(TimeUs(0), &bp, &mut surface, &mut bank);
    assert!(changed);
    assert!(bank.active_name().contains("tunnel_chase"));
    assert_eq!(surface.active_camera_index, 1);

    // Hot-reload `story.kdl` while playing (syntax error keeps running, valid edit updates!)
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&story_file, "story broken {{{").expect("write broken kdl");
    assert!(!session.poll_hot_reload());
    assert!(session.last_error().is_some());
    assert!(session.is_playing());

    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(
        &story_file,
        r#"
        story "test-show-v2" loop=#true duration=8.0 {
            clip at=0.0 pattern="02_tunnel_chase" camera="low-grid"
            clip at=2.0 pattern="03_radial_ripple" camera="silhouette"
        }
        "#,
    )
    .expect("write v2 story.kdl");
    assert!(session.poll_hot_reload());
    assert!(session.last_error().is_none());

    let _ = session.tick(TimeUs(2_100_000), &bp, &mut surface, &mut bank);
    assert!(bank.active_name().contains("radial_ripple"));
    assert_eq!(surface.active_camera_index, 2);

    // Toggle Live Capture ON (`G` key) -> pauses Story, records live LPD8 + key actions -> Toggle OFF saves & loads!
    let saved_on_start = session
        .toggle_capture(
            TimeUs(3_000_000),
            bank.active_name(),
            "silhouette",
            &mut surface,
        )
        .expect("start capture");
    assert!(saved_on_start.is_none());
    assert!(session.is_recording());
    assert!(!session.is_playing());

    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.25);
    session.on_knob(Lpd8Knob::CeilingIntensity, 0.25, TimeUs(3_100_000));
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.85);
    session.on_knob(Lpd8Knob::CeilingIntensity, 0.85, TimeUs(3_400_000));
    surface.turn_knob(Lpd8Knob::MasterDimmer, 0.40);
    session.on_knob(Lpd8Knob::MasterDimmer, 0.40, TimeUs(3_200_000));
    surface.turn_knob(Lpd8Knob::MasterDimmer, 0.90);
    session.on_knob(Lpd8Knob::MasterDimmer, 0.90, TimeUs(3_450_000));
    dark_night::apply_live_key_command(&mut surface, LiveKeyCommand::Camera4, TimeUs(3_500_000));
    session.on_live_key_command(LiveKeyCommand::Camera4, &surface, TimeUs(3_500_000));
    surface.hit_pad(Lpd8Pad::Flash, TimeUs(3_600_000));
    session.on_pad(Lpd8Pad::Flash, TimeUs(3_600_000));

    let saved_path = session
        .toggle_capture(
            TimeUs(5_000_000),
            bank.active_name(),
            "closeup",
            &mut surface,
        )
        .expect("stop capture and write kdl")
        .expect("saved path");
    assert_eq!(saved_path, capture_out);
    assert!(capture_out.exists());
    assert!(
        !surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden
            && !surface.knobs[Lpd8Knob::MasterDimmer as usize].overridden,
        "stopping capture must clear manual overrides across all 8 knobs so [P] replays curves"
    );

    // Hit Play (`P` key) WITHOUT manually pressing P8 first — captured curves & pads must replay,
    // AND surface_playhead can be in a shifted floor-burst TimeUs domain without jumping Story!
    surface.hit_pad(Lpd8Pad::Camera1, TimeUs(5_000_000));
    assert!(session.toggle_play(TimeUs(6_000_000)));
    let _ = session.tick_with_surface_clock(
        TimeUs(6_000_000),
        TimeUs(900_000_000),
        &bp,
        &mut surface,
        &mut bank,
    );
    let _ = session.tick_with_surface_clock(
        TimeUs(6_250_000),
        TimeUs(900_250_000),
        &bp,
        &mut surface,
        &mut bank,
    );
    let mid_k1 = surface.effective_knob_unit(Lpd8Knob::CeilingIntensity);
    assert!(
        mid_k1 > 0.40 && mid_k1 < 0.70,
        "captured K1 sweep must drive effective_knob_unit at t=0.25s without manual P8, got {mid_k1}"
    );
    let _ = session.tick_with_surface_clock(
        TimeUs(6_650_000),
        TimeUs(900_650_000),
        &bp,
        &mut surface,
        &mut bank,
    );
    assert_eq!(
        surface.active_camera_index, 3,
        "captured Camera4 cut replayed"
    );
    assert_eq!(
        surface.last_flash_at,
        Some(TimeUs(900_650_000)),
        "Flash pad timestamp must use surface_playhead (floor-burst domain)"
    );
}
