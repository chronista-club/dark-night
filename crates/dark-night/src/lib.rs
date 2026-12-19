//! `dark-night` — 空間演奏楽器アプリケーション配線層。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`, `mem_1Che9wteBbA793MrGhNT5v`

pub mod bundle_paths;
pub mod burst_bridge;
pub mod field_bridge;
pub mod lnx_bridge;
pub mod prefs;
pub mod story_session;
pub mod video_export;

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use night_core::{
    ControlSurfaceState, EvaluatedSpaceFrame, Lpd8Knob, Lpd8Pad, ResonanceInput, SpaceBlueprint,
    TimeUs, evaluate_space,
};
use night_graph::{CompiledGraph, build_default_bunker_graph};
use night_script::PatternBank;

#[derive(Clone, Debug)]
pub struct BootInspection {
    pub blueprint: SpaceBlueprint,
    pub initial_frame: EvaluatedSpaceFrame,
    pub compiled_graph: CompiledGraph,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternKeyCommand {
    Next,
    Prev,
    Bypass,
}

pub fn apply_pattern_key_command(bank: &mut PatternBank, cmd: PatternKeyCommand) {
    match cmd {
        PatternKeyCommand::Next => bank.next_pattern(),
        PatternKeyCommand::Prev => bank.prev_pattern(),
        PatternKeyCommand::Bypass => bank.set_bypass(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveKeyCommand {
    Camera1,
    Camera2,
    Camera3,
    Camera4,
    ToggleBlackout,
    TriggerFlash,
    SendCue,
    ReleaseOverrides,
    MainIntensityUp,
    MainIntensityDown,
    GridDensityUp,
    GridDensityDown,
    AccentMixUp,
    AccentMixDown,
    FloorReflectionUp,
    FloorReflectionDown,
    ColorTempCooler,
    ColorTempWarmer,
}

const KNOB_STEP: f64 = 0.08;

pub fn apply_live_key_command(surface: &mut ControlSurfaceState, cmd: LiveKeyCommand, now: TimeUs) {
    match cmd {
        LiveKeyCommand::Camera1 => surface.hit_pad(Lpd8Pad::Camera1, now),
        LiveKeyCommand::Camera2 => surface.hit_pad(Lpd8Pad::Camera2, now),
        LiveKeyCommand::Camera3 => surface.hit_pad(Lpd8Pad::Camera3, now),
        LiveKeyCommand::Camera4 => surface.hit_pad(Lpd8Pad::Camera4, now),
        LiveKeyCommand::ToggleBlackout => surface.hit_pad(Lpd8Pad::Blackout, now),
        LiveKeyCommand::TriggerFlash => surface.hit_pad(Lpd8Pad::Flash, now),
        LiveKeyCommand::SendCue => surface.hit_pad(Lpd8Pad::SendCue, now),
        LiveKeyCommand::ReleaseOverrides => surface.hit_pad(Lpd8Pad::ReleaseOverrides, now),
        LiveKeyCommand::MainIntensityUp => {
            surface.nudge_knob(Lpd8Knob::CeilingIntensity, KNOB_STEP)
        }
        LiveKeyCommand::MainIntensityDown => {
            surface.nudge_knob(Lpd8Knob::CeilingIntensity, -KNOB_STEP)
        }
        LiveKeyCommand::GridDensityUp => surface.nudge_knob(Lpd8Knob::GridDensity, KNOB_STEP),
        LiveKeyCommand::GridDensityDown => surface.nudge_knob(Lpd8Knob::GridDensity, -KNOB_STEP),
        LiveKeyCommand::AccentMixUp => surface.nudge_knob(Lpd8Knob::AccentMix, KNOB_STEP),
        LiveKeyCommand::AccentMixDown => surface.nudge_knob(Lpd8Knob::AccentMix, -KNOB_STEP),
        LiveKeyCommand::FloorReflectionUp => {
            surface.nudge_knob(Lpd8Knob::FloorReflection, KNOB_STEP)
        }
        LiveKeyCommand::FloorReflectionDown => {
            surface.nudge_knob(Lpd8Knob::FloorReflection, -KNOB_STEP)
        }
        LiveKeyCommand::ColorTempCooler => {
            surface.nudge_knob(Lpd8Knob::ColorTemperature, KNOB_STEP)
        }
        LiveKeyCommand::ColorTempWarmer => {
            surface.nudge_knob(Lpd8Knob::ColorTemperature, -KNOB_STEP)
        }
    }
}

/// Maps viewport cursor coordinates `(x, y)` during a left-button drag to
/// `(ceiling_intensity, accent_mix)` in `[0.0, 1.0]` (top = bright, right = high accent).
pub fn cursor_to_ceiling_and_accent(x: f64, y: f64, width: u32, height: u32) -> (f64, f64) {
    let w = f64::from(width.max(1));
    let h = f64::from(height.max(1));
    let accent = if x.is_finite() {
        (x / w).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let ceiling = if y.is_finite() {
        (1.0 - (y / h)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    (ceiling, accent)
}

/// Nudges `GridDensity` (vertical scroll `dy`) and `ColorTemperature` (horizontal scroll `dx`).
pub fn apply_scroll_sculpt(surface: &mut ControlSurfaceState, dx: f64, dy: f64) {
    const SCROLL_GAIN: f64 = 0.025;
    if dy.is_finite() && dy.abs() > 1e-6 {
        surface.nudge_knob(Lpd8Knob::GridDensity, (dy * SCROLL_GAIN).clamp(-0.20, 0.20));
    }
    if dx.is_finite() && dx.abs() > 1e-6 {
        surface.nudge_knob(
            Lpd8Knob::ColorTemperature,
            (dx * SCROLL_GAIN).clamp(-0.20, 0.20),
        );
    }
}

/// Cycles camera selection `Camera1 -> Camera2 -> Camera3 -> Camera4 -> Camera1` on right-click.
pub fn next_camera_pad(active_camera_index: usize, camera_count: usize) -> Lpd8Pad {
    let count = camera_count.clamp(1, 4);
    match (active_camera_index + 1) % count {
        1 => Lpd8Pad::Camera2,
        2 => Lpd8Pad::Camera3,
        3 => Lpd8Pad::Camera4,
        _ => Lpd8Pad::Camera1,
    }
}

pub fn save_rgba8_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .context("image dimensions overflow")?;
    ensure!(
        rgba.len() == expected,
        "RGBA buffer length mismatch: expected {expected}, got {}",
        rgba.len()
    );
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create parent dir {}", parent.display()))?;
    }
    let file =
        File::create(path).with_context(|| format!("failed to create PNG {}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .context("failed to write PNG header")?;
    writer
        .write_image_data(rgba)
        .context("failed to write PNG pixel data")?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn render_bunker_png(
    club_path: &Path,
    shaders_dir: &Path,
    out_png: &Path,
    width: u32,
    height: u32,
    surface: &ControlSurfaceState,
    resonance: &ResonanceInput,
) -> Result<()> {
    use night_core::derive_bunker_uniforms;
    use night_rhi::metal::MetalBunkerRenderer;

    let raw = std::fs::read_to_string(club_path)
        .with_context(|| format!("failed to read club blueprint: {}", club_path.display()))?;
    let blueprint = SpaceBlueprint::parse_kdl(&raw).context("failed to parse club blueprint")?;
    let mut renderer = MetalBunkerRenderer::new(
        &shaders_dir.join("bunker_scene.slang"),
        &shaders_dir.join("hdr_post.slang"),
    )
    .context("failed to initialize MetalBunkerRenderer")?;

    let w = width.max(1);
    let h = height.max(1);
    let uniforms = derive_bunker_uniforms(&blueprint, surface, resonance, (w as f32) / (h as f32));
    let rgba = renderer
        .render_rgba8_frame(w, h, uniforms.as_bytes(), 0.48)
        .context("GPU offscreen bunker render failed")?;
    save_rgba8_png(out_png, w, h, &rgba)
}

#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
pub fn render_bunker_png_with_bank(
    club_path: &Path,
    shaders_dir: &Path,
    out_png: &Path,
    width: u32,
    height: u32,
    surface: &ControlSurfaceState,
    resonance: &ResonanceInput,
    bank: &mut PatternBank,
) -> Result<()> {
    use night_rhi::metal::MetalBunkerRenderer;

    let raw = std::fs::read_to_string(club_path)
        .with_context(|| format!("failed to read club blueprint: {}", club_path.display()))?;
    let blueprint = SpaceBlueprint::parse_kdl(&raw).context("failed to parse club blueprint")?;
    let mut renderer = MetalBunkerRenderer::new(
        &shaders_dir.join("bunker_scene.slang"),
        &shaders_dir.join("hdr_post.slang"),
    )
    .context("failed to initialize MetalBunkerRenderer")?;

    let w = width.max(1);
    let h = height.max(1);
    let rig = bank.evaluate_frame(&blueprint, surface, resonance);
    let (uniforms, rig_buf) =
        rig.to_gpu_buffers(&blueprint, surface, resonance, (w as f32) / (h as f32));
    let rgba = renderer
        .render_rgba8_frame_with_rig(w, h, uniforms.as_bytes(), rig_buf.as_bytes(), 0.48)
        .context("GPU offscreen bunker pattern render failed")?;
    save_rgba8_png(out_png, w, h, &rgba)
}

pub fn inspect_bunker_path(path: &Path) -> Result<BootInspection> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read club blueprint: {}", path.display()))?;
    let blueprint = SpaceBlueprint::parse_kdl(&raw).context("failed to parse club blueprint")?;
    let surface = ControlSurfaceState::new();
    let initial_frame = evaluate_space(&blueprint, &surface, &ResonanceInput::default());
    let compiled_graph = build_default_bunker_graph()
        .compile()
        .context("failed to compile default bunker render graph")?;

    Ok(BootInspection {
        blueprint,
        initial_frame,
        compiled_graph,
    })
}
