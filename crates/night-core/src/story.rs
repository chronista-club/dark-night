//! `story.kdl` パターン配列シーケンサー・エッジ発火 `StoryPlayer`・LPD8 `StoryRecorder`。
//! Action: `mem_1CheeeRvF26yr1QkZQp3TF`

use std::fmt::Write as _;

use club_kdl::{Document, Node, Value};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::blueprint::SpaceBlueprint;
use crate::eval::TimeUs;
use crate::surface::{ControlSurfaceState, Lpd8Knob, Lpd8Pad};

const ALL_KNOBS: [Lpd8Knob; 8] = [
    Lpd8Knob::CeilingIntensity,
    Lpd8Knob::GridDensity,
    Lpd8Knob::AccentMix,
    Lpd8Knob::FloorReflection,
    Lpd8Knob::ColorTemperature,
    Lpd8Knob::CameraOrbit,
    Lpd8Knob::ResonanceBlend,
    Lpd8Knob::MasterDimmer,
];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StoryError {
    #[error("story KDL parse error: {0}")]
    KdlParse(String),
    #[error("missing root 'story' node")]
    MissingStoryRoot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryClip {
    pub at_sec: f64,
    pub pattern: Option<String>,
    pub camera: Option<String>,
    pub cue: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryCurve {
    pub knob: Lpd8Knob,
    pub start_sec: f64,
    pub end_sec: f64,
    pub from_val: f64,
    pub to_val: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StoryEventKind {
    Pad(Lpd8Pad),
    Knob { knob: Lpd8Knob, value: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryEvent {
    pub at_sec: f64,
    pub kind: StoryEventKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StorySpec {
    pub name: String,
    pub loop_enabled: bool,
    pub duration_sec: f64,
    pub clips: Vec<StoryClip>,
    pub curves: Vec<StoryCurve>,
    pub events: Vec<StoryEvent>,
}

fn val_f64(v: &Value<'_>) -> Option<f64> {
    v.as_float()
        .or_else(|| v.as_integer().map(|i| i as f64))
        .filter(|x| x.is_finite())
}

fn prop_f64(node: &Node<'_>, key: &str) -> Option<f64> {
    node.prop(key).and_then(val_f64)
}

fn prop_str(node: &Node<'_>, key: &str) -> Option<String> {
    node.prop(key).and_then(|v| v.as_string()).map(String::from)
}

fn knob_from_1based(idx: i128) -> Option<Lpd8Knob> {
    if (1..=8).contains(&idx) {
        Some(ALL_KNOBS[(idx - 1) as usize])
    } else {
        None
    }
}

fn pad_from_name(name: &str) -> Option<Lpd8Pad> {
    match name.trim().to_ascii_lowercase().as_str() {
        "camera1" | "cam1" | "p1" => Some(Lpd8Pad::Camera1),
        "camera2" | "cam2" | "p2" => Some(Lpd8Pad::Camera2),
        "camera3" | "cam3" | "p3" => Some(Lpd8Pad::Camera3),
        "camera4" | "cam4" | "p4" => Some(Lpd8Pad::Camera4),
        "blackout" | "p5" => Some(Lpd8Pad::Blackout),
        "flash" | "p6" => Some(Lpd8Pad::Flash),
        "cue" | "send-cue" | "send_cue" | "p7" => Some(Lpd8Pad::SendCue),
        "release" | "release-overrides" | "release_overrides" | "p8" => {
            Some(Lpd8Pad::ReleaseOverrides)
        }
        _ => None,
    }
}

fn pad_to_kdl_name(pad: Lpd8Pad) -> &'static str {
    match pad {
        Lpd8Pad::Camera1 => "camera1",
        Lpd8Pad::Camera2 => "camera2",
        Lpd8Pad::Camera3 => "camera3",
        Lpd8Pad::Camera4 => "camera4",
        Lpd8Pad::Blackout => "blackout",
        Lpd8Pad::Flash => "flash",
        Lpd8Pad::SendCue => "cue",
        Lpd8Pad::ReleaseOverrides => "release",
    }
}

fn escape_kdl_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl StorySpec {
    pub fn parse_kdl(src: &str) -> Result<Self, StoryError> {
        let doc = Document::parse(src).map_err(|e| StoryError::KdlParse(e.to_string()))?;
        let root = doc
            .as_node()
            .child("story")
            .ok_or(StoryError::MissingStoryRoot)?;

        let name = root
            .arg(0)
            .and_then(|v| v.as_string())
            .unwrap_or("unnamed-story")
            .to_string();
        let loop_enabled = root.prop("loop").and_then(|v| v.as_bool()).unwrap_or(true);
        let explicit_duration = prop_f64(root, "duration").filter(|&d| d > 0.05);

        let mut clips = Vec::new();
        let mut curves = Vec::new();
        let mut events = Vec::new();
        let mut max_time = 0.5_f64;

        for clip_node in root.children_named("clip") {
            let at_sec = prop_f64(clip_node, "at").unwrap_or(0.0).max(0.0);
            max_time = max_time.max(at_sec + 0.5);
            clips.push(StoryClip {
                at_sec,
                pattern: prop_str(clip_node, "pattern"),
                camera: prop_str(clip_node, "camera"),
                cue: prop_str(clip_node, "cue"),
            });
        }

        for curve_node in root.children_named("curve") {
            let Some(knob_idx) = curve_node.prop("knob").and_then(|v| v.as_integer()) else {
                continue;
            };
            let Some(knob) = knob_from_1based(knob_idx) else {
                continue;
            };
            let start_sec = prop_f64(curve_node, "start").unwrap_or(0.0).max(0.0);
            let end_sec = prop_f64(curve_node, "end")
                .unwrap_or(start_sec)
                .max(start_sec);
            let from_val = prop_f64(curve_node, "from").unwrap_or(0.5).clamp(0.0, 1.0);
            let to_val = prop_f64(curve_node, "to")
                .unwrap_or(from_val)
                .clamp(0.0, 1.0);
            max_time = max_time.max(end_sec);
            curves.push(StoryCurve {
                knob,
                start_sec,
                end_sec,
                from_val,
                to_val,
            });
        }

        for ev_node in root.children_named("event") {
            let at_sec = prop_f64(ev_node, "at").unwrap_or(0.0).max(0.0);
            max_time = max_time.max(at_sec + 0.1);
            if let Some(pad_str) = prop_str(ev_node, "pad") {
                if let Some(pad) = pad_from_name(&pad_str) {
                    events.push(StoryEvent {
                        at_sec,
                        kind: StoryEventKind::Pad(pad),
                    });
                }
            } else if let Some(knob_idx) = ev_node.prop("knob").and_then(|v| v.as_integer())
                && let Some(knob) = knob_from_1based(knob_idx)
                && let Some(val) = prop_f64(ev_node, "value")
            {
                events.push(StoryEvent {
                    at_sec,
                    kind: StoryEventKind::Knob {
                        knob,
                        value: val.clamp(0.0, 1.0),
                    },
                });
            }
        }

        clips.sort_by(|a, b| a.at_sec.total_cmp(&b.at_sec));
        curves.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        events.sort_by(|a, b| a.at_sec.total_cmp(&b.at_sec));

        let duration_sec = explicit_duration.unwrap_or(max_time).clamp(0.5, 86_400.0);

        Ok(Self {
            name,
            loop_enabled,
            duration_sec,
            clips,
            curves,
            events,
        })
    }

    pub fn to_kdl_string(&self) -> String {
        let mut out = String::new();
        let loop_tok = if self.loop_enabled { "#true" } else { "#false" };
        let _ = writeln!(
            out,
            "story {} loop={} duration={:.3} {{",
            escape_kdl_str(&self.name),
            loop_tok,
            self.duration_sec
        );

        for clip in &self.clips {
            let _ = write!(out, "    clip at={:.3}", clip.at_sec);
            if let Some(pat) = &clip.pattern {
                let _ = write!(out, " pattern={}", escape_kdl_str(pat));
            }
            if let Some(cam) = &clip.camera {
                let _ = write!(out, " camera={}", escape_kdl_str(cam));
            }
            if let Some(cue) = &clip.cue {
                let _ = write!(out, " cue={}", escape_kdl_str(cue));
            }
            let _ = writeln!(out);
        }

        for curve in &self.curves {
            let _ = writeln!(
                out,
                "    curve knob={} start={:.3} end={:.3} from={:.4} to={:.4}",
                (curve.knob as usize) + 1,
                curve.start_sec,
                curve.end_sec,
                curve.from_val,
                curve.to_val
            );
        }

        for ev in &self.events {
            match ev.kind {
                StoryEventKind::Pad(pad) => {
                    let _ = writeln!(
                        out,
                        "    event at={:.3} pad={}",
                        ev.at_sec,
                        escape_kdl_str(pad_to_kdl_name(pad))
                    );
                }
                StoryEventKind::Knob { knob, value } => {
                    let _ = writeln!(
                        out,
                        "    event at={:.3} knob={} value={:.4}",
                        ev.at_sec,
                        (knob as usize) + 1,
                        value
                    );
                }
            }
        }

        out.push_str("}\n");
        out
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoryStepOutcome {
    pub pattern_change: Option<String>,
    pub emitted_cue: Option<String>,
}

#[derive(Clone, Debug)]
pub struct StoryPlayer {
    spec: StorySpec,
    playing: bool,
    anchor_time_us: TimeUs,
    paused_elapsed_sec: f64,
    last_cycle: Option<u64>,
    last_pos_sec: f64,
    resync_cursor_on_next_advance: bool,
}

fn resolve_camera_pad(blueprint: &SpaceBlueprint, camera_ref: &str) -> Option<Lpd8Pad> {
    let trimmed = camera_ref.trim();
    match trimmed {
        "1" => return Some(Lpd8Pad::Camera1),
        "2" => return Some(Lpd8Pad::Camera2),
        "3" => return Some(Lpd8Pad::Camera3),
        "4" => return Some(Lpd8Pad::Camera4),
        _ => {}
    }
    let pos = blueprint
        .cameras
        .iter()
        .position(|c| c.id.eq_ignore_ascii_case(trimmed))?;
    match pos {
        0 => Some(Lpd8Pad::Camera1),
        1 => Some(Lpd8Pad::Camera2),
        2 => Some(Lpd8Pad::Camera3),
        3 => Some(Lpd8Pad::Camera4),
        _ => None,
    }
}

struct FireWindow {
    start_sec: f64,
    end_sec: f64,
    inclusive_start: bool,
}

impl StoryPlayer {
    pub fn new(spec: StorySpec) -> Self {
        Self {
            spec,
            playing: false,
            anchor_time_us: TimeUs(0),
            paused_elapsed_sec: 0.0,
            last_cycle: None,
            last_pos_sec: 0.0,
            resync_cursor_on_next_advance: false,
        }
    }

    pub fn spec(&self) -> &StorySpec {
        &self.spec
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn position_sec(&self, now: TimeUs) -> f64 {
        let total = if self.playing {
            self.paused_elapsed_sec + now.delta_sec_from(self.anchor_time_us).max(0.0)
        } else {
            self.paused_elapsed_sec
        };
        let dur = self.spec.duration_sec.max(0.5);
        if self.spec.loop_enabled {
            total.rem_euclid(dur)
        } else {
            total.min(dur)
        }
    }

    pub fn play(&mut self, now: TimeUs) {
        if !self.playing {
            self.anchor_time_us = now;
            self.playing = true;
        }
    }

    pub fn pause(&mut self, now: TimeUs) {
        if self.playing {
            self.paused_elapsed_sec += now.delta_sec_from(self.anchor_time_us).max(0.0);
            self.playing = false;
        }
    }

    pub fn toggle(&mut self, now: TimeUs) -> bool {
        if self.playing {
            self.pause(now);
        } else {
            if !self.spec.loop_enabled && self.paused_elapsed_sec >= self.spec.duration_sec {
                self.paused_elapsed_sec = 0.0;
                self.last_cycle = None;
                self.last_pos_sec = 0.0;
                self.resync_cursor_on_next_advance = false;
            }
            self.play(now);
        }
        self.playing
    }

    pub fn rewind(&mut self, now: TimeUs, surface: &mut ControlSurfaceState) {
        self.anchor_time_us = now;
        self.paused_elapsed_sec = 0.0;
        self.last_cycle = None;
        self.last_pos_sec = 0.0;
        self.resync_cursor_on_next_advance = false;
        surface.clear_story_knobs();
    }

    pub fn replace_spec_hot(&mut self, new_spec: StorySpec) {
        if self.last_cycle.is_some()
            && ((new_spec.duration_sec - self.spec.duration_sec).abs() > 1e-6
                || new_spec.loop_enabled != self.spec.loop_enabled)
        {
            self.resync_cursor_on_next_advance = true;
        }
        self.spec = new_spec;
    }

    fn fire_window(
        spec: &StorySpec,
        win: FireWindow,
        now: TimeUs,
        blueprint: &SpaceBlueprint,
        surface: &mut ControlSurfaceState,
        outcome: &mut StoryStepOutcome,
    ) {
        let in_win = |t: f64| -> bool {
            if win.inclusive_start {
                t >= win.start_sec && t <= win.end_sec
            } else {
                t > win.start_sec && t <= win.end_sec
            }
        };

        for ev in &spec.events {
            if in_win(ev.at_sec) {
                match ev.kind {
                    StoryEventKind::Pad(pad) => {
                        surface.hit_pad(pad, now);
                        if pad == Lpd8Pad::SendCue {
                            outcome.emitted_cue = Some("drop".to_string());
                        }
                    }
                    StoryEventKind::Knob { knob, value } => {
                        surface.set_story_knob(knob, value);
                    }
                }
            }
        }

        for clip in &spec.clips {
            if in_win(clip.at_sec) {
                if let Some(pat) = &clip.pattern {
                    outcome.pattern_change = Some(pat.clone());
                }
                if let Some(cam) = &clip.camera
                    && let Some(pad) = resolve_camera_pad(blueprint, cam)
                {
                    surface.hit_pad(pad, now);
                }
                if let Some(cue) = &clip.cue {
                    surface.hit_pad(Lpd8Pad::SendCue, now);
                    outcome.emitted_cue = Some(cue.clone());
                }
            }
        }
    }

    fn apply_curves_at(&self, pos_sec: f64, surface: &mut ControlSurfaceState) {
        for knob in ALL_KNOBS {
            let mut best: Option<(f64, f64)> = None;

            for curve in &self.spec.curves {
                if curve.knob != knob || pos_sec < curve.start_sec {
                    continue;
                }
                let (eff_t, val) = if pos_sec <= curve.end_sec {
                    let span = curve.end_sec - curve.start_sec;
                    let t = if span > 1e-6 {
                        ((pos_sec - curve.start_sec) / span).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    (
                        pos_sec,
                        curve.from_val + (curve.to_val - curve.from_val) * t,
                    )
                } else {
                    (curve.end_sec, curve.to_val)
                };
                if best.is_none_or(|(bt, _)| eff_t >= bt) {
                    best = Some((eff_t, val));
                }
            }

            for ev in &self.spec.events {
                if let StoryEventKind::Knob { knob: k, value } = ev.kind
                    && k == knob
                    && ev.at_sec <= pos_sec
                    && best.is_none_or(|(bt, _)| ev.at_sec >= bt)
                {
                    best = Some((ev.at_sec, value));
                }
            }

            surface.knobs[knob as usize].story_value =
                best.and_then(|(_, v)| v.is_finite().then(|| v.clamp(0.0, 1.0)));
        }
    }

    pub fn advance(
        &mut self,
        now: TimeUs,
        blueprint: &SpaceBlueprint,
        surface: &mut ControlSurfaceState,
    ) -> StoryStepOutcome {
        self.advance_with_surface_clock(now, now, blueprint, surface)
    }

    pub fn advance_with_surface_clock(
        &mut self,
        transport_now: TimeUs,
        surface_playhead: TimeUs,
        blueprint: &SpaceBlueprint,
        surface: &mut ControlSurfaceState,
    ) -> StoryStepOutcome {
        let mut outcome = StoryStepOutcome::default();
        if !self.playing {
            return outcome;
        }

        let raw_dt = transport_now.delta_sec_from(self.anchor_time_us);
        let total = self.paused_elapsed_sec
            + if raw_dt.is_finite() {
                raw_dt.max(0.0)
            } else {
                0.0
            };
        let dur = self.spec.duration_sec.max(0.5);

        if !self.spec.loop_enabled && total >= dur {
            if self.resync_cursor_on_next_advance {
                self.resync_cursor_on_next_advance = false;
            } else {
                let prev_pos = self.last_pos_sec;
                let incl = self.last_cycle.is_none();
                Self::fire_window(
                    &self.spec,
                    FireWindow {
                        start_sec: prev_pos,
                        end_sec: dur,
                        inclusive_start: incl,
                    },
                    surface_playhead,
                    blueprint,
                    surface,
                    &mut outcome,
                );
            }
            self.apply_curves_at(dur, surface);
            self.paused_elapsed_sec = dur;
            self.playing = false;
            self.last_cycle = Some(0);
            self.last_pos_sec = dur;
            return outcome;
        }

        let cycle = (total / dur).floor() as u64;
        let rem = total.rem_euclid(dur);
        let pos = if rem >= dur { 0.0 } else { rem };

        if self.resync_cursor_on_next_advance {
            self.resync_cursor_on_next_advance = false;
            self.apply_curves_at(pos, surface);
            self.last_cycle = Some(cycle);
            self.last_pos_sec = pos;
            return outcome;
        }

        match self.last_cycle {
            None => {
                surface.clear_story_knobs();
                Self::fire_window(
                    &self.spec,
                    FireWindow {
                        start_sec: 0.0,
                        end_sec: pos,
                        inclusive_start: true,
                    },
                    surface_playhead,
                    blueprint,
                    surface,
                    &mut outcome,
                );
            }
            Some(prev_cycle) if cycle == prev_cycle => {
                if pos >= self.last_pos_sec {
                    Self::fire_window(
                        &self.spec,
                        FireWindow {
                            start_sec: self.last_pos_sec,
                            end_sec: pos,
                            inclusive_start: false,
                        },
                        surface_playhead,
                        blueprint,
                        surface,
                        &mut outcome,
                    );
                }
            }
            Some(prev_cycle) if cycle == prev_cycle + 1 => {
                // Finish tail of previous loop `(last_pos, dur]` then wrap cleanly into `[0.0, pos]` (`pos < dur`)
                Self::fire_window(
                    &self.spec,
                    FireWindow {
                        start_sec: self.last_pos_sec,
                        end_sec: dur,
                        inclusive_start: false,
                    },
                    surface_playhead,
                    blueprint,
                    surface,
                    &mut outcome,
                );
                surface.clear_story_knobs();
                Self::fire_window(
                    &self.spec,
                    FireWindow {
                        start_sec: 0.0,
                        end_sec: pos,
                        inclusive_start: true,
                    },
                    surface_playhead,
                    blueprint,
                    surface,
                    &mut outcome,
                );
            }
            Some(_) => {
                surface.clear_story_knobs();
                Self::fire_window(
                    &self.spec,
                    FireWindow {
                        start_sec: 0.0,
                        end_sec: pos,
                        inclusive_start: true,
                    },
                    surface_playhead,
                    blueprint,
                    surface,
                    &mut outcome,
                );
            }
        }

        self.apply_curves_at(pos, surface);
        self.last_cycle = Some(cycle);
        self.last_pos_sec = pos;
        outcome
    }
}

const REC_MIN_SEGMENT_DT_SEC: f64 = 0.05;
const REC_MIN_VALUE_DELTA: f64 = 0.004;

#[derive(Clone, Copy, Debug)]
struct KnobSample {
    at_sec: f64,
    value: f64,
}

#[derive(Clone, Debug)]
pub struct StoryRecorder {
    name: String,
    origin_us: TimeUs,
    clips: Vec<StoryClip>,
    events: Vec<StoryEvent>,
    knob_anchors: [Option<KnobSample>; 8],
    knob_pending: [Option<KnobSample>; 8],
    curves: Vec<StoryCurve>,
}

impl StoryRecorder {
    pub fn start(
        name: impl Into<String>,
        origin_us: TimeUs,
        initial_pattern: &str,
        initial_camera: &str,
    ) -> Self {
        let clips = vec![StoryClip {
            at_sec: 0.0,
            pattern: Some(initial_pattern.to_string()),
            camera: Some(initial_camera.to_string()),
            cue: None,
        }];
        Self {
            name: name.into(),
            origin_us,
            clips,
            events: Vec::new(),
            knob_anchors: [None; 8],
            knob_pending: [None; 8],
            curves: Vec::new(),
        }
    }

    pub fn elapsed_sec(&self, now: TimeUs) -> f64 {
        let d = now.delta_sec_from(self.origin_us);
        if d.is_finite() { d.max(0.0) } else { 0.0 }
    }

    pub fn record_knob(&mut self, knob: Lpd8Knob, raw_value: f64, at_us: TimeUs) {
        if !raw_value.is_finite() {
            return;
        }
        let val = raw_value.clamp(0.0, 1.0);
        let t = self.elapsed_sec(at_us);
        let idx = knob as usize;

        match self.knob_anchors[idx] {
            None => {
                self.knob_anchors[idx] = Some(KnobSample {
                    at_sec: t,
                    value: val,
                });
            }
            Some(anchor) => {
                let dt = t - anchor.at_sec;
                let dv = (val - anchor.value).abs();
                if dt >= REC_MIN_SEGMENT_DT_SEC && dv >= REC_MIN_VALUE_DELTA {
                    self.curves.push(StoryCurve {
                        knob,
                        start_sec: anchor.at_sec,
                        end_sec: t,
                        from_val: anchor.value,
                        to_val: val,
                    });
                    self.knob_anchors[idx] = Some(KnobSample {
                        at_sec: t,
                        value: val,
                    });
                    self.knob_pending[idx] = None;
                } else {
                    self.knob_pending[idx] = Some(KnobSample {
                        at_sec: t,
                        value: val,
                    });
                }
            }
        }
    }

    pub fn record_pad(&mut self, pad: Lpd8Pad, at_us: TimeUs) {
        let t = self.elapsed_sec(at_us);
        self.events.push(StoryEvent {
            at_sec: t,
            kind: StoryEventKind::Pad(pad),
        });
    }

    pub fn record_pattern(&mut self, pattern_name: &str, at_us: TimeUs) {
        let t = self.elapsed_sec(at_us);
        self.clips.push(StoryClip {
            at_sec: t,
            pattern: Some(pattern_name.to_string()),
            camera: None,
            cue: None,
        });
    }

    pub fn finish(mut self, end_us: TimeUs) -> StorySpec {
        for (idx, &knob) in ALL_KNOBS.iter().enumerate() {
            if let (Some(anchor), Some(pend)) = (self.knob_anchors[idx], self.knob_pending[idx])
                && (pend.value - anchor.value).abs() > 1e-4
                && pend.at_sec >= anchor.at_sec
            {
                self.curves.push(StoryCurve {
                    knob,
                    start_sec: anchor.at_sec,
                    end_sec: pend.at_sec,
                    from_val: anchor.value,
                    to_val: pend.value,
                });
            } else if let Some(anchor) = self.knob_anchors[idx] {
                let has_any = self.curves.iter().any(|c| c.knob as usize == idx);
                if !has_any {
                    self.events.push(StoryEvent {
                        at_sec: anchor.at_sec,
                        kind: StoryEventKind::Knob {
                            knob,
                            value: anchor.value,
                        },
                    });
                }
            }
        }

        let duration_sec = self.elapsed_sec(end_us).max(0.5);
        self.clips.sort_by(|a, b| a.at_sec.total_cmp(&b.at_sec));
        self.curves
            .sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        self.events.sort_by(|a, b| a.at_sec.total_cmp(&b.at_sec));

        StorySpec {
            name: self.name,
            loop_enabled: true,
            duration_sec,
            clips: self.clips,
            curves: self.curves,
            events: self.events,
        }
    }
}
