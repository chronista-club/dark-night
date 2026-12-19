//! ローカル常駐 `club-field` (`#<name>` / `@<owner>#<name>`) 用の純粋共鳴バッファ。
//!
//! IO を持たない。`dark-night` の `FieldSlave` ブリッジが受け取った slot の
//! `(rev, payload)` を流し込み、`sample_at(local_now_us)` で [`ResonanceInput`] を得る。
//!
//! Action: `mem_1Ci8fp9GP8m7ArbhDKgPJd`（Epic: `mem_1Ci8fi2Qxccmv5pxCt61hn`）
//! Spec: `docs/spec/11-club-field-resonance.md` / Design: `docs/design/11-club-field-resonance.md`

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer};

use crate::burst_resonance::{CUE_SLOT, ENERGY_SLOT, PULSE_SLOT};
use crate::eval::{ResonanceInput, TimeUs};

/// Ladyland が Set するトラック一覧 slot。
pub const LADYLAND_TRACKS_SLOT: &str = "ladyland.tracks";
/// 既定ターゲット Field 名（`#studio`）。
pub const DEFAULT_FIELD_NAME: &str = "studio";
/// DarkNight 自身が `.cue` に載せる label（自分の echo を見分ける）。
pub const DARK_NIGHT_CUE_LABEL: &str = "dark-night";

const MICROS_PER_MINUTE: f64 = 60_000_000.0;
/// `story_beat` 由来の起点がこれ以上ずれたらシークとみなして再アンカーする。
const PHASE_REANCHOR_TOLERANCE_US: i64 = 25_000;

// ───────────────────────── 正規アドレス ─────────────────────────

/// 入場先 Field の名札。`#<name>`（手元省略形、`owner = ""`）か `@<owner>#<name>`。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClubFieldTarget {
    pub owner: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FieldTargetError {
    #[error("Field アドレスが空")]
    Empty,
    #[error("Field アドレスに空白を含められない")]
    Whitespace,
    #[error("Field アドレスには `#<name>` が必要")]
    MissingHash,
    #[error("Field アドレスの `#` は 1 つだけ")]
    MultipleHash,
    #[error("Field 名が空")]
    EmptyName,
    #[error("Field 名に `@` を含められない")]
    AtInName,
    #[error("持ち主は `@<owner>` の形で書く")]
    OwnerMissingAt,
    #[error("`@` の後の持ち主が空")]
    EmptyOwner,
    #[error("持ち主に `@` を含められない")]
    InvalidOwner,
}

impl ClubFieldTarget {
    /// 既定ターゲット `#studio`。
    pub fn default_studio() -> Self {
        Self {
            owner: String::new(),
            name: DEFAULT_FIELD_NAME.to_string(),
        }
    }

    pub fn parse(raw: &str) -> Result<Self, FieldTargetError> {
        if raw.is_empty() {
            return Err(FieldTargetError::Empty);
        }
        if raw.chars().any(char::is_whitespace) {
            return Err(FieldTargetError::Whitespace);
        }
        let (prefix, name) = match raw.matches('#').count() {
            0 => return Err(FieldTargetError::MissingHash),
            1 => raw.split_once('#').expect("exactly one '#'"),
            _ => return Err(FieldTargetError::MultipleHash),
        };
        if name.is_empty() {
            return Err(FieldTargetError::EmptyName);
        }
        if name.contains('@') {
            return Err(FieldTargetError::AtInName);
        }
        let owner = if prefix.is_empty() {
            ""
        } else {
            let Some(owner) = prefix.strip_prefix('@') else {
                return Err(FieldTargetError::OwnerMissingAt);
            };
            if owner.is_empty() {
                return Err(FieldTargetError::EmptyOwner);
            }
            if owner.contains('@') {
                return Err(FieldTargetError::InvalidOwner);
            }
            owner
        };
        Ok(Self {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    /// 正規表記（`#studio` / `@anycreative#hq`）。`parse` の逆写像。
    pub fn canonical(&self) -> String {
        if self.owner.is_empty() {
            format!("#{}", self.name)
        } else {
            format!("@{}#{}", self.owner, self.name)
        }
    }
}

impl Default for ClubFieldTarget {
    fn default() -> Self {
        Self::default_studio()
    }
}

impl FromStr for ClubFieldTarget {
    type Err = FieldTargetError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for ClubFieldTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

// ───────────────────────── wire 形 ─────────────────────────

fn de_f64_or_zero<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(0.0))
}

fn clamp_unit(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn valid_bpm(bpm: Option<f64>) -> Option<f64> {
    bpm.filter(|b| b.is_finite() && (1.0..=1_000.0).contains(b))
}

#[derive(Debug, Deserialize)]
struct WireFieldEnergy {
    #[serde(default, deserialize_with = "de_f64_or_zero")]
    rms: f64,
    #[serde(default, deserialize_with = "de_f64_or_zero")]
    peak: f64,
}

#[derive(Debug, Deserialize)]
struct WireFieldPulse {
    #[serde(default)]
    bpm: Option<f64>,
    #[serde(default)]
    playing: bool,
    #[serde(default)]
    story_beat: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct WireFieldCue {
    #[serde(default)]
    seq: Option<u64>,
    kind: String,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireLadylandTrack {
    id: u32,
    #[serde(default)]
    #[allow(dead_code)]
    name: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    color: Option<String>,
    #[serde(default)]
    selected: bool,
    #[serde(default, deserialize_with = "de_f64_or_zero")]
    level: f64,
}

/// `ladyland.tracks` の要約（共鳴に要る分だけ）。
#[derive(Clone, Debug, PartialEq)]
pub struct LadylandTrackSummary {
    pub track_count: usize,
    /// 選択中トラックの `id`（1..=64）。
    pub selected_track: Option<u32>,
    /// `max(level)`（`[0, 1]` クランプ済み）。
    pub max_level: f64,
    /// `sqrt(mean(level^2))`（`[0, 1]` クランプ済み）。
    pub rms_level: f64,
}

impl LadylandTrackSummary {
    /// 壊れた JSON・型違いは `None`。
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let tracks: Vec<WireLadylandTrack> = serde_json::from_slice(payload).ok()?;
        let levels: Vec<f64> = tracks.iter().map(|t| clamp_unit(t.level)).collect();
        let max_level = levels.iter().copied().fold(0.0_f64, f64::max);
        let rms_level = if levels.is_empty() {
            0.0
        } else {
            clamp_unit((levels.iter().map(|l| l * l).sum::<f64>() / levels.len() as f64).sqrt())
        };
        Some(Self {
            track_count: tracks.len(),
            selected_track: tracks.iter().find(|t| t.selected).map(|t| t.id),
            max_level,
            rms_level,
        })
    }
}

// ───────────────────────── 共鳴バッファ ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
struct PulseState {
    bpm: Option<f64>,
    playing: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct LiveCue {
    kind: String,
    at_time_us: TimeUs,
}

/// Field の slot を `local_now_us` 時計ドメインの [`ResonanceInput`] へ写すバッファ。
///
/// - slot ごとに `rev` が単調増加したときだけ受理する。
/// - 初期 snapshot の `.cue` はベースライン記録のみで発火しない。
/// - `.energy` は保持（強制減衰しない）。未設定なら `ladyland.tracks` から導出。
/// - `.pulse` の `story_beat` で `time_origin_us` を位相ロックする（25ms 超のずれ・
///   BPM 変化・再生開始でのみ再アンカー）。
#[derive(Clone, Debug, Default)]
pub struct FieldResonanceBuffer {
    slot_revs: BTreeMap<String, u64>,
    energy: Option<(f64, f64)>,
    tracks: Option<LadylandTrackSummary>,
    pulse: Option<PulseState>,
    time_origin_us: Option<TimeUs>,
    last_cue_seq: Option<u64>,
    live_cue: Option<LiveCue>,
}

impl FieldResonanceBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    /// `Join` 応答の snapshot を反映する。過去の `.cue` は発火させない。
    pub fn apply_snapshot_slots(
        &mut self,
        slots: impl IntoIterator<Item = (String, u64, Vec<u8>)>,
        local_now_us: TimeUs,
    ) {
        for (slot, rev, payload) in slots {
            if slot == CUE_SLOT {
                if self.rev_is_newer(&slot, rev) {
                    self.slot_revs.insert(slot, rev);
                    if let Ok(cue) = serde_json::from_slice::<WireFieldCue>(&payload) {
                        self.last_cue_seq = cue.seq.or(self.last_cue_seq);
                    }
                }
                continue;
            }
            self.apply_slot_update(&slot, rev, &payload, local_now_us);
        }
    }

    /// `Join` 後のライブ更新を 1 件反映する。共鳴に効いたら `true`。
    pub fn apply_slot_update(
        &mut self,
        slot: &str,
        rev: u64,
        payload: &[u8],
        local_now_us: TimeUs,
    ) -> bool {
        if !matches!(
            slot,
            ENERGY_SLOT | PULSE_SLOT | CUE_SLOT | LADYLAND_TRACKS_SLOT
        ) {
            return false;
        }
        if !self.rev_is_newer(slot, rev) {
            return false;
        }
        let applied = match slot {
            ENERGY_SLOT => match serde_json::from_slice::<WireFieldEnergy>(payload) {
                Ok(e) => {
                    self.energy = Some((clamp_unit(e.rms), clamp_unit(e.peak)));
                    true
                }
                Err(_) => false,
            },
            LADYLAND_TRACKS_SLOT => match LadylandTrackSummary::parse(payload) {
                Some(summary) => {
                    self.tracks = Some(summary);
                    true
                }
                None => false,
            },
            PULSE_SLOT => match serde_json::from_slice::<WireFieldPulse>(payload) {
                Ok(p) => {
                    self.apply_pulse(p, local_now_us);
                    true
                }
                Err(_) => false,
            },
            CUE_SLOT => {
                // 不正 JSON でも rev は進める（同じ rev の再配送で発火し直さない）
                self.slot_revs.insert(slot.to_string(), rev);
                return match serde_json::from_slice::<WireFieldCue>(payload) {
                    Ok(cue) => {
                        self.last_cue_seq = cue.seq.or(self.last_cue_seq);
                        if cue.label.as_deref() == Some(DARK_NIGHT_CUE_LABEL) {
                            // 自分の Set の echo。ローカルではすでに光っている
                            false
                        } else {
                            self.live_cue = Some(LiveCue {
                                kind: cue.kind,
                                at_time_us: local_now_us,
                            });
                            true
                        }
                    }
                    Err(_) => false,
                };
            }
            _ => false,
        };
        if applied {
            self.slot_revs.insert(slot.to_string(), rev);
        }
        applied
    }

    fn rev_is_newer(&self, slot: &str, rev: u64) -> bool {
        self.slot_revs.get(slot).is_none_or(|&cur| rev > cur)
    }

    fn apply_pulse(&mut self, p: WireFieldPulse, local_now_us: TimeUs) {
        let bpm = valid_bpm(p.bpm);
        let prev = self.pulse;
        self.pulse = Some(PulseState {
            bpm,
            playing: p.playing,
        });

        let beat = p.story_beat.filter(|b| b.is_finite() && *b >= 0.0);
        let (Some(bpm), Some(beat), true) = (bpm, beat, p.playing) else {
            self.time_origin_us = None;
            return;
        };
        let elapsed = (beat * MICROS_PER_MINUTE / bpm).round();
        let elapsed_us = if elapsed.is_finite() {
            elapsed.min(i64::MAX as f64) as i64
        } else {
            return;
        };
        let implied = TimeUs(local_now_us.0.saturating_sub(elapsed_us));

        let reanchor = match (self.time_origin_us, prev) {
            (Some(origin), Some(prev)) => {
                let bpm_changed = prev.bpm.is_none_or(|b| (b - bpm).abs() > 1e-9);
                let drift = (i128::from(implied.0) - i128::from(origin.0)).abs();
                !prev.playing || bpm_changed || drift > i128::from(PHASE_REANCHOR_TOLERANCE_US)
            }
            _ => true,
        };
        if reanchor {
            self.time_origin_us = Some(implied);
        }
    }

    /// `.energy` / `.pulse` / `ladyland.tracks` / ライブ `.cue` のどれかがあれば `true`。
    pub fn has_musical_signal(&self) -> bool {
        self.energy.is_some()
            || self.pulse.is_some()
            || self.tracks.is_some()
            || self.live_cue.is_some()
    }

    pub fn track_summary(&self) -> Option<&LadylandTrackSummary> {
        self.tracks.as_ref()
    }

    /// 最後に見た `.cue` の `seq`（snapshot のベースラインを含む）。
    pub fn last_cue_seq(&self) -> Option<u64> {
        self.last_cue_seq
    }

    /// `playhead_time_us` は常に `local_now_us`（`Flash` / `cue_at_time_us` と同じ時計）。
    pub fn sample_at(&self, local_now_us: TimeUs) -> ResonanceInput {
        let (energy_rms, energy_peak) = self
            .energy
            .or_else(|| self.tracks.as_ref().map(|t| (t.rms_level, t.max_level)))
            .unwrap_or((0.0, 0.0));
        let (cue_kind, cue_at_time_us) = match &self.live_cue {
            Some(cue) => (Some(cue.kind.clone()), Some(cue.at_time_us)),
            None => (None, None),
        };
        ResonanceInput {
            time_origin_us: self.time_origin_us.unwrap_or(TimeUs(0)),
            playhead_time_us: local_now_us,
            energy_rms,
            energy_peak,
            pulse_bpm: self.pulse.and_then(|p| p.bpm),
            cue_kind,
            cue_at_time_us,
        }
    }
}
