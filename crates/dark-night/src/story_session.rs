//! `story.kdl` ライブ再生・ホットリロード・LPD8 キャプチャ管理セッション。
//! Action: `mem_1CheeeRvF26yr1QkZQp3TF`

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use night_core::{
    ControlSurfaceState, Lpd8Knob, Lpd8Pad, SpaceBlueprint, StoryPlayer, StoryRecorder, StorySpec,
    TimeUs,
};
use night_script::PatternBank;

use crate::LiveKeyCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn read_file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

pub struct StorySession {
    story_path: Option<PathBuf>,
    capture_out_path: PathBuf,
    story_stamp: Option<FileStamp>,
    player: Option<StoryPlayer>,
    recorder: Option<StoryRecorder>,
    last_error: Option<String>,
    pending_knob_clear: bool,
}

impl StorySession {
    pub fn load_optional(
        story_path: Option<PathBuf>,
        capture_out_path: PathBuf,
        autoplay: bool,
        initial_playhead: TimeUs,
    ) -> Self {
        let mut player = None;
        let mut story_stamp = None;
        let mut last_error = None;

        if let Some(path) = &story_path
            && path.exists()
        {
            story_stamp = read_file_stamp(path);
            match std::fs::read_to_string(path) {
                Ok(raw) => match StorySpec::parse_kdl(&raw) {
                    Ok(spec) => {
                        let mut pl = StoryPlayer::new(spec);
                        if autoplay {
                            pl.play(initial_playhead);
                        }
                        player = Some(pl);
                    }
                    Err(err) => {
                        last_error = Some(err.to_string());
                    }
                },
                Err(err) => {
                    last_error = Some(err.to_string());
                }
            }
        }

        Self {
            story_path,
            capture_out_path,
            story_stamp,
            player,
            recorder: None,
            last_error,
            pending_knob_clear: false,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(StoryPlayer::is_playing)
    }

    pub fn is_recording(&self) -> bool {
        self.recorder.is_some()
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn cycle_position_and_duration(&self, playhead: TimeUs) -> (f64, f64) {
        if let Some(pl) = &self.player {
            let dur = pl.spec().duration_sec.max(1.0);
            let pos = if pl.is_playing() {
                pl.position_sec(playhead)
            } else {
                12.0
            };
            (pos, dur)
        } else {
            (12.0, 32.0)
        }
    }

    pub fn hud_badge(&self, playhead: TimeUs) -> String {
        if let Some(rec) = &self.recorder {
            return format!(" | [REC {:.1}s]", rec.elapsed_sec(playhead));
        }
        if let Some(pl) = &self.player {
            let err_tag = if self.last_error.is_some() {
                "!ERR"
            } else {
                ""
            };
            if pl.is_playing() {
                format!(
                    " | Story:{} {:.1}/{:.0}s{}",
                    pl.spec().name,
                    pl.position_sec(playhead),
                    pl.spec().duration_sec,
                    err_tag
                )
            } else {
                format!(" | Story:{}(pause){}", pl.spec().name, err_tag)
            }
        } else if self.last_error.is_some() {
            " | Story:!ERR".to_string()
        } else {
            String::new()
        }
    }

    pub fn toggle_play(&mut self, playhead: TimeUs) -> bool {
        if self.recorder.is_some() {
            return false;
        }
        let Some(pl) = &mut self.player else {
            return false;
        };
        let now_playing = pl.toggle(playhead);
        if !now_playing {
            self.pending_knob_clear = true;
        }
        now_playing
    }

    pub fn toggle_play_with_surface(
        &mut self,
        playhead: TimeUs,
        surface: &mut ControlSurfaceState,
    ) -> bool {
        let now_playing = self.toggle_play(playhead);
        if self.pending_knob_clear {
            surface.clear_story_knobs();
            self.pending_knob_clear = false;
        }
        now_playing
    }

    pub fn rewind(&mut self, playhead: TimeUs, surface: &mut ControlSurfaceState) {
        if let Some(pl) = &mut self.player {
            pl.rewind(playhead, surface);
        }
        self.pending_knob_clear = false;
    }

    pub fn toggle_capture(
        &mut self,
        playhead: TimeUs,
        active_pattern: &str,
        active_camera: &str,
        surface: &mut ControlSurfaceState,
    ) -> Result<Option<PathBuf>> {
        if let Some(rec) = self.recorder.take() {
            let spec = rec.finish(playhead);
            let kdl_text = spec.to_kdl_string();
            if let Some(parent) = self.capture_out_path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).with_context(|| {
                    format!("failed to create capture dir {}", parent.display())
                })?;
            }
            std::fs::write(&self.capture_out_path, &kdl_text).with_context(|| {
                format!(
                    "failed to write captured story KDL to {}",
                    self.capture_out_path.display()
                )
            })?;
            let saved = self.capture_out_path.clone();
            self.story_stamp = read_file_stamp(&saved);
            self.story_path = Some(saved.clone());
            self.player = Some(StoryPlayer::new(spec));
            self.last_error = None;
            self.pending_knob_clear = false;
            surface.clear_manual_overrides();
            surface.clear_story_knobs();
            Ok(Some(saved))
        } else {
            if let Some(pl) = &mut self.player
                && pl.is_playing()
            {
                pl.pause(playhead);
            }
            surface.clear_story_knobs();
            self.pending_knob_clear = false;
            self.recorder = Some(StoryRecorder::start(
                "captured-session",
                playhead,
                active_pattern,
                active_camera,
            ));
            Ok(None)
        }
    }

    pub fn on_knob(&mut self, knob: Lpd8Knob, val: f64, playhead: TimeUs) {
        if let Some(rec) = &mut self.recorder {
            rec.record_knob(knob, val, playhead);
        }
    }

    pub fn on_pad(&mut self, pad: Lpd8Pad, playhead: TimeUs) {
        if let Some(rec) = &mut self.recorder {
            rec.record_pad(pad, playhead);
        }
    }

    pub fn on_pattern(&mut self, pattern_name: &str, playhead: TimeUs) {
        if let Some(rec) = &mut self.recorder {
            rec.record_pattern(pattern_name, playhead);
        }
    }

    pub fn on_live_key_command(
        &mut self,
        cmd: LiveKeyCommand,
        surface: &ControlSurfaceState,
        playhead: TimeUs,
    ) {
        if self.recorder.is_none() {
            return;
        }
        match cmd {
            LiveKeyCommand::Camera1 => self.on_pad(Lpd8Pad::Camera1, playhead),
            LiveKeyCommand::Camera2 => self.on_pad(Lpd8Pad::Camera2, playhead),
            LiveKeyCommand::Camera3 => self.on_pad(Lpd8Pad::Camera3, playhead),
            LiveKeyCommand::Camera4 => self.on_pad(Lpd8Pad::Camera4, playhead),
            LiveKeyCommand::ToggleBlackout => self.on_pad(Lpd8Pad::Blackout, playhead),
            LiveKeyCommand::TriggerFlash => self.on_pad(Lpd8Pad::Flash, playhead),
            LiveKeyCommand::SendCue => self.on_pad(Lpd8Pad::SendCue, playhead),
            LiveKeyCommand::ReleaseOverrides => self.on_pad(Lpd8Pad::ReleaseOverrides, playhead),
            LiveKeyCommand::MainIntensityUp | LiveKeyCommand::MainIntensityDown => self.on_knob(
                Lpd8Knob::CeilingIntensity,
                surface.knobs[Lpd8Knob::CeilingIntensity as usize].value,
                playhead,
            ),
            LiveKeyCommand::GridDensityUp | LiveKeyCommand::GridDensityDown => self.on_knob(
                Lpd8Knob::GridDensity,
                surface.knobs[Lpd8Knob::GridDensity as usize].value,
                playhead,
            ),
            LiveKeyCommand::AccentMixUp | LiveKeyCommand::AccentMixDown => self.on_knob(
                Lpd8Knob::AccentMix,
                surface.knobs[Lpd8Knob::AccentMix as usize].value,
                playhead,
            ),
            LiveKeyCommand::FloorReflectionUp | LiveKeyCommand::FloorReflectionDown => self
                .on_knob(
                    Lpd8Knob::FloorReflection,
                    surface.knobs[Lpd8Knob::FloorReflection as usize].value,
                    playhead,
                ),
            LiveKeyCommand::ColorTempCooler | LiveKeyCommand::ColorTempWarmer => self.on_knob(
                Lpd8Knob::ColorTemperature,
                surface.knobs[Lpd8Knob::ColorTemperature as usize].value,
                playhead,
            ),
        }
    }

    /// Checks active `story_path` timestamp and hot-reloads modified `.kdl` without halting
    /// playback if an edit contains a temporary syntax error.
    pub fn poll_hot_reload(&mut self) -> bool {
        let Some(path) = &self.story_path else {
            return false;
        };
        let current_stamp = read_file_stamp(path);
        if current_stamp.is_none() || current_stamp == self.story_stamp {
            return false;
        }
        self.story_stamp = current_stamp;

        let raw = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(err) => {
                self.last_error = Some(err.to_string());
                return false;
            }
        };

        match StorySpec::parse_kdl(&raw) {
            Ok(new_spec) => {
                match &mut self.player {
                    Some(pl) => pl.replace_spec_hot(new_spec),
                    None => self.player = Some(StoryPlayer::new(new_spec)),
                }
                self.last_error = None;
                self.pending_knob_clear = true;
                true
            }
            Err(err) => {
                self.last_error = Some(err.to_string());
                false
            }
        }
    }

    /// Advances active `StoryPlayer` at `playhead` (`TimeUs`), applying edge `clip`/`event`
    /// triggers and continuous `curve` values. Returns `true` while Story playback is active
    /// or just cleared stale `story_value`s.
    pub fn tick(
        &mut self,
        playhead: TimeUs,
        blueprint: &SpaceBlueprint,
        surface: &mut ControlSurfaceState,
        pattern_bank: &mut PatternBank,
    ) -> bool {
        self.tick_with_surface_clock(playhead, playhead, blueprint, surface, pattern_bank)
    }

    pub fn tick_with_surface_clock(
        &mut self,
        transport_now: TimeUs,
        surface_playhead: TimeUs,
        blueprint: &SpaceBlueprint,
        surface: &mut ControlSurfaceState,
        pattern_bank: &mut PatternBank,
    ) -> bool {
        let mut touched = false;
        if self.pending_knob_clear {
            surface.clear_story_knobs();
            self.pending_knob_clear = false;
            touched = true;
        }
        let Some(pl) = &mut self.player else {
            return touched;
        };
        if !pl.is_playing() {
            return touched;
        }
        let outcome =
            pl.advance_with_surface_clock(transport_now, surface_playhead, blueprint, surface);
        if let Some(pat_query) = &outcome.pattern_change {
            let _ = pattern_bank.select_by_query(pat_query);
        }
        true
    }
}
