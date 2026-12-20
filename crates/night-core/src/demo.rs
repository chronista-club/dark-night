//! スタンドアロン・デモ共鳴エンジン＆ライブ接続優先調停（純粋計算層）。
//! Action: `mem_1Chm3m3fva3YZL2Gvz4gGF`

use crate::eval::{ResonanceInput, TimeUs};

pub const DEMO_BPM: f64 = 124.0;
const BEATS_PER_PHRASE: f64 = 16.0;

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if (edge1 - edge0).abs() < 1e-9 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Generates a deterministic, phase-bounded `124.0 BPM` standalone musical resonance
/// so first-time users and App Review testers experience living spatial dynamics
/// without external `FloorBurst` servers or physical MIDI gear.
pub fn evaluate_demo_resonance(
    playhead: TimeUs,
    cycle_pos_sec: f64,
    cycle_dur_sec: f64,
) -> ResonanceInput {
    let t = if playhead.0 > 0 {
        (playhead.0 as f64) / 1_000_000.0
    } else {
        0.0
    };
    let dur = if cycle_dur_sec.is_finite() && cycle_dur_sec > 1.0 {
        cycle_dur_sec
    } else {
        32.0
    };
    let wrapped_pos = if cycle_pos_sec.is_finite() {
        cycle_pos_sec.rem_euclid(dur)
    } else {
        12.0
    };
    let norm = (wrapped_pos / dur).clamp(0.0, 1.0);

    let wake = smoothstep(0.02, 0.18, norm);
    let climax = 0.38 * smoothstep(0.68, 0.76, norm);
    let taper = 1.0 - 0.72 * smoothstep(0.92, 0.995, norm);
    let env = (0.18 + 0.82 * wake + climax) * taper;

    let beat_period_sec = 60.0 / DEMO_BPM;
    let phrase_period_sec = beat_period_sec * BEATS_PER_PHRASE;
    let beat_pos = (t.rem_euclid(beat_period_sec)) / beat_period_sec;
    let two_beat_phase =
        (t.rem_euclid(beat_period_sec * 2.0)) / (beat_period_sec * 2.0) * std::f64::consts::TAU;

    let kick = (-beat_pos * 5.2).exp();
    let groove = 0.5 + 0.5 * two_beat_phase.sin();

    let energy_rms = (0.04 + (0.28 + 0.22 * groove + 0.20 * kick) * env).clamp(0.0, 1.0);
    let energy_peak = (0.06 + (0.42 + 0.56 * kick) * env)
        .max(energy_rms)
        .clamp(0.0, 1.0);

    // Emit a periodic phrase cue at the start of every 16-beat bar after initial 1s
    let phrase_idx = (t / phrase_period_sec).floor();
    let (cue_kind, cue_at_time_us) = if phrase_idx >= 1.0 {
        let cue_sec = phrase_idx * phrase_period_sec;
        let cue_us = (cue_sec * 1_000_000.0).min((i64::MAX / 2) as f64) as i64;
        (Some("drop".to_string()), Some(TimeUs(cue_us)))
    } else {
        (None, None)
    };

    ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: playhead,
        energy_rms,
        energy_peak,
        pulse_bpm: Some(DEMO_BPM),
        cue_kind,
        cue_at_time_us,
    }
}

/// Arbitrates between live `FloorBurst` stream and standalone demo pulse:
/// - Live `FloorBurst` ALWAYS wins whenever connected (`burst_connected && !burst_disabled`).
/// - Otherwise, when `demo_enabled` is true, returns `evaluate_demo_resonance(...)`.
/// - When both are inactive, returns a zero-energy standby `ResonanceInput` at `playhead`.
pub fn resolve_effective_resonance(
    burst_connected: bool,
    burst_disabled: bool,
    demo_enabled: bool,
    live_resonance: &ResonanceInput,
    playhead: TimeUs,
    cycle_pos_sec: f64,
    cycle_dur_sec: f64,
) -> ResonanceInput {
    if burst_connected && !burst_disabled {
        return live_resonance.clone();
    }
    if demo_enabled {
        return evaluate_demo_resonance(playhead, cycle_pos_sec, cycle_dur_sec);
    }
    ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: playhead,
        energy_rms: 0.0,
        energy_peak: 0.0,
        pulse_bpm: None,
        cue_kind: None,
        cue_at_time_us: None,
    }
}

/// 共鳴の出どころ（優先順: `FloorBurst` ＞ `ClubField` ＞ `Demo` ＞ `Standby`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResonanceSource {
    FloorBurst,
    ClubField,
    Demo,
    Standby,
}

/// `floor-burst` / `club-field` / Demo の接続状況と、それぞれのサンプル。
#[derive(Clone, Copy, Debug)]
pub struct LiveResonanceSources<'a> {
    pub burst_connected: bool,
    pub burst_disabled: bool,
    pub burst: &'a ResonanceInput,
    pub field_connected: bool,
    pub field_disabled: bool,
    /// Field 上に `sound.{guitar,bass,drums,kbd}` / `.pulse` / ライブ `.cue` のどれかがある
    pub field_has_signal: bool,
    pub field: &'a ResonanceInput,
    pub demo_enabled: bool,
}

impl LiveResonanceSources<'_> {
    pub fn active_source(&self) -> ResonanceSource {
        if self.burst_connected && !self.burst_disabled {
            ResonanceSource::FloorBurst
        } else if self.field_connected && !self.field_disabled && self.field_has_signal {
            ResonanceSource::ClubField
        } else if self.demo_enabled {
            ResonanceSource::Demo
        } else {
            ResonanceSource::Standby
        }
    }
}

/// [`resolve_effective_resonance`] に `club-field` を加えた調停:
/// `floor-burst` ＞ `club-field`（接続中・有効・信号あり）＞ `Demo:124BPM` ＞ 無音待機。
pub fn resolve_effective_resonance_with_field(
    sources: &LiveResonanceSources<'_>,
    playhead: TimeUs,
    cycle_pos_sec: f64,
    cycle_dur_sec: f64,
) -> ResonanceInput {
    match sources.active_source() {
        ResonanceSource::FloorBurst => sources.burst.clone(),
        ResonanceSource::ClubField => sources.field.clone(),
        ResonanceSource::Demo | ResonanceSource::Standby => resolve_effective_resonance(
            false,
            false,
            sources.demo_enabled,
            sources.burst,
            playhead,
            cycle_pos_sec,
            cycle_dur_sec,
        ),
    }
}
