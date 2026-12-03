//! 決定論的 Metal オフスクリーン描画 → `ffmpeg` H.264 MP4 動画書き出しパイプライン。
//! Action: `mem_1Chei4L2oBseVaK75qKouP`

use std::path::PathBuf;

use night_core::{ControlSurfaceState, ResonanceInput, TimeUs};

#[derive(Clone, Debug)]
pub struct VideoExportConfig {
    pub club_path: PathBuf,
    pub shaders_dir: PathBuf,
    pub patterns_dir: PathBuf,
    pub initial_pattern: Option<String>,
    pub story_path: PathBuf,
    pub out_mp4: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_override_sec: Option<f64>,
    pub initial_surface: ControlSurfaceState,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoExportStats {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f64,
    pub rendered_frames: u64,
}

/// Ensures H.264 `yuv420p` compatibility by rounding odd dimensions up to the next even integer.
pub fn even_dimension(dim: u32) -> u32 {
    let clamped = dim.clamp(2, 7680);
    if clamped.is_multiple_of(2) {
        clamped
    } else {
        clamped + 1
    }
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if (edge1 - edge0).abs() < 1e-9 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Generates a deterministic `124 BPM` musical resonance envelope that stays hushed during
/// dark openings, builds through the middle sections, peaks at the drop, and tapers at the end.
pub fn synthetic_showcase_resonance(playhead: TimeUs, duration_sec: f64) -> ResonanceInput {
    let t = (playhead.0 as f64 / 1_000_000.0).max(0.0);
    let dur = if duration_sec.is_finite() && duration_sec > 1.0 {
        duration_sec
    } else {
        32.0
    };
    let norm = (t / dur).clamp(0.0, 1.0);

    let wake_env = smoothstep(0.03, 0.22, norm);
    let climax_boost = 0.38 * smoothstep(0.72, 0.77, norm);
    let outro_taper = 1.0 - 0.84 * smoothstep(0.90, 0.99, norm);
    let env = (wake_env + climax_boost) * outro_taper;

    let bpm = 124.0_f64;
    let beat_pos = (t * (bpm / 60.0)).fract();
    let kick = (-beat_pos * 5.2).exp();
    let groove = 0.5 + 0.5 * (t * std::f64::consts::TAU * (bpm / 120.0)).sin();

    let energy_rms = (0.025 + (0.28 + 0.22 * groove + 0.20 * kick) * env).clamp(0.0, 1.0);
    let energy_peak = (0.04 + (0.42 + 0.56 * kick) * env).clamp(0.0, 1.0);

    ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: playhead,
        energy_rms,
        energy_peak,
        pulse_bpm: Some(bpm),
        cue_kind: None,
        cue_at_time_us: None,
    }
}

#[cfg(target_os = "macos")]
pub fn export_story_mp4(cfg: &VideoExportConfig) -> anyhow::Result<VideoExportStats> {
    use std::io::{BufWriter, Read, Write};
    use std::process::{Command, Stdio};

    use anyhow::{Context, bail};
    use night_core::{SpaceBlueprint, StoryPlayer, StorySpec};
    use night_rhi::metal::MetalBunkerRenderer;
    use night_script::PatternBank;

    let club_raw = std::fs::read_to_string(&cfg.club_path)
        .with_context(|| format!("failed to read club blueprint: {}", cfg.club_path.display()))?;
    let blueprint =
        SpaceBlueprint::parse_kdl(&club_raw).context("failed to parse club blueprint")?;

    let story_raw = std::fs::read_to_string(&cfg.story_path)
        .with_context(|| format!("failed to read story KDL: {}", cfg.story_path.display()))?;
    let story_spec =
        StorySpec::parse_kdl(&story_raw).context("failed to parse story KDL for video export")?;

    let mut bank = PatternBank::load_dir(&cfg.patterns_dir).with_context(|| {
        format!(
            "failed to load patterns from {}",
            cfg.patterns_dir.display()
        )
    })?;
    if let Some(q) = &cfg.initial_pattern {
        let _ = bank.select_by_query(q);
    }

    let mut renderer = MetalBunkerRenderer::new(
        &cfg.shaders_dir.join("bunker_scene.slang"),
        &cfg.shaders_dir.join("hdr_post.slang"),
    )
    .context("failed to initialize MetalBunkerRenderer for video export")?;

    let width = even_dimension(cfg.width);
    let height = even_dimension(cfg.height);
    let fps = cfg.fps.clamp(1, 120);
    let duration_sec = cfg
        .duration_override_sec
        .filter(|&d| d.is_finite() && d >= 0.1)
        .unwrap_or(story_spec.duration_sec)
        .clamp(0.1, 600.0);
    let total_frames = ((duration_sec * f64::from(fps)).round() as u64).max(1);
    let aspect = (width as f32) / (height as f32);

    if let Some(parent) = cfg.out_mp4.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create output directory {}", parent.display()))?;
    }

    let ffmpeg_bin = std::env::var("FFMPEG").unwrap_or_else(|_| "ffmpeg".to_string());
    let size_arg = format!("{width}x{height}");
    let fps_arg = fps.to_string();

    let mut child = Command::new(&ffmpeg_bin)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &size_arg,
            "-r",
            &fps_arg,
            "-i",
            "-",
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "17",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(&cfg.out_mp4)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| {
            format!("failed to spawn '{ffmpeg_bin}' — ensure ffmpeg is installed on PATH")
        })?;

    let stdin = child.stdin.take().context("failed to open ffmpeg stdin")?;
    let stderr_pipe = child
        .stderr
        .take()
        .context("failed to open ffmpeg stderr")?;
    let stderr_reader = std::thread::spawn(move || {
        let mut buf = String::new();
        let mut reader = stderr_pipe.take(65_536);
        let _ = reader.read_to_string(&mut buf);
        buf
    });
    let mut writer = BufWriter::with_capacity((width as usize) * (height as usize) * 4, stdin);

    let mut surface = cfg.initial_surface.clone();
    let mut player = StoryPlayer::new(story_spec);
    player.play(TimeUs(0));

    let mut last_cue: Option<(String, TimeUs)> = None;
    let mut frame_rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
    let mut write_err: Option<std::io::Error> = None;
    let mut render_err: Option<anyhow::Error> = None;

    for frame_idx in 0..total_frames {
        let playhead = TimeUs((((frame_idx as f64) * 1_000_000.0) / f64::from(fps)).round() as i64);
        let outcome = player.advance(playhead, &blueprint, &mut surface);
        if let Some(pat_query) = &outcome.pattern_change {
            let _ = bank.select_by_query(pat_query);
        }
        if let Some(cue) = outcome.emitted_cue {
            last_cue = Some((cue, playhead));
        }

        let mut res = synthetic_showcase_resonance(playhead, duration_sec);
        if let Some((ref kind, at)) = last_cue {
            res.cue_kind = Some(kind.clone());
            res.cue_at_time_us = Some(at);
        }

        let rig = bank.evaluate_frame(&blueprint, &surface, &res);
        let (u, rig_buf) = rig.to_gpu_buffers(&blueprint, &surface, &res, aspect);
        if let Err(err) = renderer
            .render_rgba8_frame_with_rig_into(
                width,
                height,
                u.as_bytes(),
                rig_buf.as_bytes(),
                0.48,
                &mut frame_rgba,
            )
            .with_context(|| format!("Metal frame render failed at frame {frame_idx}"))
        {
            render_err = Some(err);
            break;
        }

        if let Err(err) = writer.write_all(&frame_rgba) {
            write_err = Some(err);
            break;
        }
    }

    if let Some(err) = render_err {
        drop(writer);
        let _ = child.kill();
        let _ = child.wait();
        let _ = stderr_reader.join();
        return Err(err);
    }

    let flush_err = writer.flush().err();
    drop(writer);

    let status = child.wait().context("failed waiting for ffmpeg process")?;
    let stderr_msg = stderr_reader.join().unwrap_or_default();
    if !status.success() || write_err.is_some() || flush_err.is_some() {
        bail!(
            "ffmpeg video encode failed (status={status}): {}",
            stderr_msg.trim()
        );
    }

    Ok(VideoExportStats {
        width,
        height,
        fps,
        duration_sec,
        rendered_frames: total_frames,
    })
}
