// Action: mem_1Chei4L2oBseVaK75qKouP
// Spec: docs/spec/07-shader-fx-and-video-export.md (REQ-M3C-003)

use dark_night::video_export::{even_dimension, synthetic_showcase_resonance};
use night_core::TimeUs;

#[test]
fn req_m3c_003_synthetic_resonance_builds_from_quiet_opening_and_even_dimensions_round_safely() {
    assert_eq!(even_dimension(1440), 1440);
    assert_eq!(even_dimension(1441), 1442);
    assert_eq!(even_dimension(1), 2);

    let intro = synthetic_showcase_resonance(TimeUs(200_000), 32.0);
    assert!(
        intro.energy_rms < 0.12,
        "opening dark intro must keep resonance quiet, got {}",
        intro.energy_rms
    );

    // Beat 50 downbeat at ~24.20s (during climax)
    let climax = synthetic_showcase_resonance(TimeUs(24_200_000), 32.0);
    assert!(
        climax.energy_rms > 0.35 && climax.energy_peak > 0.50,
        "climax resonance must drive strong band energy (rms={}, peak={})",
        climax.energy_rms,
        climax.energy_peak
    );
}

#[cfg(target_os = "macos")]
#[test]
fn req_m3c_003_exports_valid_mp4_from_story_via_metal_and_ffmpeg_pipe() {
    use std::path::PathBuf;

    use dark_night::video_export::{VideoExportConfig, export_story_mp4};
    use night_core::ControlSurfaceState;

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().expect("tempdir");
    let out_mp4 = dir.path().join("smoke_showcase.mp4");

    let cfg = VideoExportConfig {
        club_path: root.join("clubs/bunker.kdl"),
        shaders_dir: root.join("shaders"),
        patterns_dir: root.join("patterns"),
        initial_pattern: None,
        story_path: root.join("stories/showcase_32s.kdl"),
        out_mp4: out_mp4.clone(),
        width: 320,
        height: 180,
        fps: 12,
        duration_override_sec: Some(1.0),
        initial_surface: ControlSurfaceState::new(),
    };

    let stats = export_story_mp4(&cfg).expect("export 1s MP4 via Metal + ffmpeg");
    assert_eq!(stats.rendered_frames, 12);
    assert!(out_mp4.exists(), "output MP4 must exist");

    let bytes = std::fs::read(&out_mp4).expect("read MP4 bytes");
    assert!(
        bytes.len() > 512,
        "MP4 file too small: {} bytes",
        bytes.len()
    );
    assert_eq!(
        &bytes[4..8],
        b"ftyp",
        "MP4 header must start with ISO BMFF 'ftyp' atom"
    );
}
