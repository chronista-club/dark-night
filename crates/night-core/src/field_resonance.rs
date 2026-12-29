//! ローカル常駐 `club-field` (`~<name>` / `@<owner>~<name>`) 統一 SSOT 共鳴・双方向 Vision 計算層。
//!
//! IO を一切持たない純粋計算層（`night-ffi` visionOS クロスコンパイル保護）。
//! - Sound 購読: `sound.guitar` / `sound.bass` / `sound.drums` / `sound.kbd` + `.pulse` + `.cue`
//! - Vision 双方向: `vision.camera` (`wide` | `stage` | `crowd` | `orbit`) + `vision.light`
//! - 旧 `ladyland.tracks` / `.energy` / 旧トップレベル `camera`・`ceiling`・`floor` 互換層は持たない。
//!
//! Action: `mem_1CiCXmYmkiPEX9Fz33J2Vw`（SSOT 直行: `mem_1CiBoJfWAz2HpqqSsT4zsL` / `mem_1CiCXQBCda1Bm4EcTt3V2a`）
//! Spec: `docs/spec/11-club-field-resonance.md` / Design: `docs/design/11-club-field-resonance.md`

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::blueprint::SpaceBlueprint;
use crate::burst_resonance::{CUE_SLOT, OutboundFeedItem, PULSE_SLOT};
use crate::eval::{ResonanceInput, TimeUs, knob_unit};
use crate::surface::{ControlSurfaceState, Lpd8Knob, Lpd8Pad, pitch_tension_scale};

/// Ladyland が Set する 4 パートステム slot。
pub const SOUND_GUITAR_SLOT: &str = "sound.guitar";
pub const SOUND_BASS_SLOT: &str = "sound.bass";
pub const SOUND_DRUMS_SLOT: &str = "sound.drums";
pub const SOUND_KBD_SLOT: &str = "sound.kbd";

/// DarkNight と Lnx Create が双方向 Set / 購読する空間状態 slot。
pub const VISION_CAMERA_SLOT: &str = "vision.camera";
pub const VISION_LIGHT_SLOT: &str = "vision.light";

/// `presence.List` 未対応・空リスト時のフォールバック Field 名（`~hq`）。
pub const DEFAULT_FIELD_NAME: &str = "hq";
/// `club-field` の `presence` チャネル上でホスト中 Field 一覧を問い合わせるメソッド名。
pub const PRESENCE_LIST_METHOD: &str = "List";
/// DarkNight 自身が `.cue` に載せる label（自分の echo を見分ける）。
pub const DARK_NIGHT_CUE_LABEL: &str = "dark-night";

/// 日本語入力のまま打たれた全角チルダ（`〜` U+301C、`～` U+FF5E）を `~` として読む。
const FULLWIDTH_TILDES: [char; 2] = ['\u{301C}', '\u{FF5E}'];

const MICROS_PER_MINUTE: f64 = 60_000_000.0;
/// `f32` シェーダ時間 `cam_up_time[3]` の 1 ULP を `< 2ms`（120fps `8.33ms` の 1/4 未満）に保つ経過時間上限（9 時間 = `32,400 s < 2^15 s`）。
pub const MAX_VALID_STORY_ELAPSED_US: i64 = 32_400_000_000;
/// `story_beat` 由来の起点がこれ以上ずれたらシークとみなして再アンカーする。
const PHASE_REANCHOR_TOLERANCE_US: u64 = 25_000;

/// `(bpm, story_beat)` から `f32` シェーダ時間精度と `i64` 安全性を満たす経過マイクロ秒を算出する。
pub fn valid_story_elapsed_us(bpm: f64, story_beat: f64) -> Option<i64> {
    if !bpm.is_finite()
        || !(1.0..=1_000.0).contains(&bpm)
        || !story_beat.is_finite()
        || story_beat < 0.0
    {
        return None;
    }
    let elapsed = (story_beat * MICROS_PER_MINUTE / bpm).round();
    if !elapsed.is_finite() || !(0.0..=(MAX_VALID_STORY_ELAPSED_US as f64)).contains(&elapsed) {
        return None;
    }
    Some(elapsed as i64)
}

// ───────────────────────── 正規アドレス (~<name> / @<owner>~<name>) ─────────────────────────

/// 入場先 Field の名札。`~<name>`（手元省略形、`owner = ""`）か `@<owner>~<name>`。
/// `#` は Chronista Hub の Room（`@<handle>#<slug>`）の記号であるため拒否する。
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
    #[error("`#` は Room の記号。field は `~<name>` か `@<owner>~<name>` の形で")]
    RoomHash,
    #[error("Field アドレスには `~<name>` が必要")]
    MissingTilde,
    #[error("Field アドレスの `~` は 1 つだけ")]
    MultipleTilde,
    #[error("Field 名が空")]
    EmptyName,
    #[error("Field 名に `@` を含められない")]
    AtInName,
    #[error("持ち主は `@<owner>~<name>` の形で書く")]
    OwnerMissingAt,
    #[error("`@` の後の持ち主が空")]
    EmptyOwner,
    #[error("持ち主に `@` を含められない")]
    InvalidOwner,
}

impl ClubFieldTarget {
    /// 既定フォールバックターゲット `~hq`。
    pub fn default_hq() -> Self {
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
        if raw.contains('#') {
            return Err(FieldTargetError::RoomHash);
        }
        let normalized = raw.replace(FULLWIDTH_TILDES, "~");
        let (prefix, name) = match normalized.matches('~').count() {
            0 => return Err(FieldTargetError::MissingTilde),
            1 => normalized.split_once('~').expect("exactly one '~'"),
            _ => return Err(FieldTargetError::MultipleTilde),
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

    /// 正規表記（`~hq` / `@anycreative~hq`）。`parse` の逆写像（常に半角 `~`）。
    pub fn canonical(&self) -> String {
        if self.owner.is_empty() {
            format!("~{}", self.name)
        } else {
            format!("@{}~{}", self.owner, self.name)
        }
    }
}

impl Default for ClubFieldTarget {
    fn default() -> Self {
        Self::default_hq()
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

/// `club-field` の `presence.List` が返すホスト中 Field エントリ（`{"owner": "", "name": "hq"}` 等）。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListedFieldEntry {
    pub owner: String,
    pub name: String,
}

#[derive(Deserialize)]
struct PresenceListReply {
    fields: Vec<ListedFieldEntry>,
}

impl ListedFieldEntry {
    pub fn to_target(&self) -> Option<ClubFieldTarget> {
        let canonical = if self.owner.is_empty() {
            format!("~{}", self.name)
        } else {
            format!("@{}~{}", self.owner, self.name)
        };
        ClubFieldTarget::parse(&canonical).ok()
    }
}

/// `presence.List` の結果から自動接続先を選択する純粋関数。
/// - 手元 Field（`owner == ""`、例 `~hq`）があれば最初の有効な手元 Field を最優先する。
/// - 無ければ最初の有効な `fields[0]`（例 `@anycreative~hq`）を返す。
/// - 有効な候補が 1 件も無ければ `None` を返す（呼び出し側で `~hq` へフォールバック）。
pub fn select_preferred_listed_field(entries: &[ListedFieldEntry]) -> Option<ClubFieldTarget> {
    let valid: Vec<ClubFieldTarget> = entries
        .iter()
        .filter_map(ListedFieldEntry::to_target)
        .collect();
    valid
        .iter()
        .find(|t| t.owner.is_empty())
        .or_else(|| valid.first())
        .cloned()
}

/// `presence.List` の JSON バイト列から優先 Field を抽出する。
pub fn parse_and_select_listed_field(payload: &[u8]) -> Option<ClubFieldTarget> {
    let reply: PresenceListReply = serde_json::from_slice(payload).ok()?;
    select_preferred_listed_field(&reply.fields)
}

// ───────────────────────── Sound 4 パートステム ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundStemKind {
    Guitar,
    Bass,
    Drums,
    Kbd,
}

impl SoundStemKind {
    pub const ALL: [Self; 4] = [Self::Guitar, Self::Bass, Self::Drums, Self::Kbd];

    pub fn slot_name(self) -> &'static str {
        match self {
            Self::Guitar => SOUND_GUITAR_SLOT,
            Self::Bass => SOUND_BASS_SLOT,
            Self::Drums => SOUND_DRUMS_SLOT,
            Self::Kbd => SOUND_KBD_SLOT,
        }
    }

    pub fn from_slot(slot: &str) -> Option<Self> {
        match slot {
            SOUND_GUITAR_SLOT => Some(Self::Guitar),
            SOUND_BASS_SLOT => Some(Self::Bass),
            SOUND_DRUMS_SLOT => Some(Self::Drums),
            SOUND_KBD_SLOT => Some(Self::Kbd),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundStemState {
    pub level: f64,
    pub peak: f64,
    pub muted: bool,
    pub voices: u32,
    pub active: Option<String>,
}

impl SoundStemState {
    pub fn effective_level(&self) -> f64 {
        if self.muted { 0.0 } else { self.level }
    }

    pub fn effective_peak(&self) -> f64 {
        if self.muted {
            0.0
        } else {
            self.peak.max(self.level)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundStemsSnapshot {
    pub guitar: Option<SoundStemState>,
    pub bass: Option<SoundStemState>,
    pub drums: Option<SoundStemState>,
    pub kbd: Option<SoundStemState>,
}

impl SoundStemsSnapshot {
    pub fn get(&self, kind: SoundStemKind) -> Option<&SoundStemState> {
        match kind {
            SoundStemKind::Guitar => self.guitar.as_ref(),
            SoundStemKind::Bass => self.bass.as_ref(),
            SoundStemKind::Drums => self.drums.as_ref(),
            SoundStemKind::Kbd => self.kbd.as_ref(),
        }
    }

    fn set(&mut self, kind: SoundStemKind, state: SoundStemState) {
        match kind {
            SoundStemKind::Guitar => self.guitar = Some(state),
            SoundStemKind::Bass => self.bass = Some(state),
            SoundStemKind::Drums => self.drums = Some(state),
            SoundStemKind::Kbd => self.kbd = Some(state),
        }
    }

    pub fn any_present(&self) -> bool {
        self.guitar.is_some() || self.bass.is_some() || self.drums.is_some() || self.kbd.is_some()
    }

    /// 4 パートステムから全体 `(energy_rms, energy_peak)` を合成する。
    /// ソロ 1 パートでも空間が痩せず、4 パート合奏時にフルバンドの厚みへ膨らむよう
    /// `0.65 * active_rms + 0.35 * band_rms` で合成する。
    pub fn synthesize_energy(&self) -> (f64, f64) {
        let mut sum_sq = 0.0_f64;
        let mut active_count = 0_usize;
        let mut max_peak = 0.0_f64;

        for kind in SoundStemKind::ALL {
            if let Some(stem) = self.get(kind) {
                let lvl = clamp_unit(stem.effective_level());
                let pk = clamp_unit(stem.effective_peak());
                if pk > max_peak {
                    max_peak = pk;
                }
                if lvl > 1e-4 {
                    sum_sq += lvl * lvl;
                    active_count += 1;
                }
            }
        }

        if active_count == 0 {
            return (0.0, max_peak);
        }

        let active_rms = (sum_sq / (active_count as f64)).sqrt();
        let band_rms = (sum_sq / 4.0).sqrt();
        let rms = clamp_unit(0.65 * active_rms + 0.35 * band_rms);
        (rms, max_peak.max(rms))
    }
}

// ───────────────────────── wire 形 ─────────────────────────

fn de_f64_or_zero<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(0.0))
}

fn de_u32_or_zero<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let opt = Option::<i64>::deserialize(deserializer)?;
    Ok(opt.unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32)
}

fn de_bool_or_false<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(false))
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
struct WireSoundStem {
    #[serde(default, deserialize_with = "de_f64_or_zero")]
    level: f64,
    #[serde(default)]
    peak: Option<f64>,
    #[serde(default, deserialize_with = "de_bool_or_false")]
    muted: bool,
    #[serde(default, deserialize_with = "de_u32_or_zero")]
    voices: u32,
    #[serde(default)]
    active: Option<String>,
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

/// Field の統一 SSOT slot（`sound.{guitar,bass,drums,kbd}` / `.pulse` / `.cue`）を
/// `local_now_us` 時計ドメインの [`ResonanceInput`] へ写すバッファ。
#[derive(Clone, Debug, Default)]
pub struct FieldResonanceBuffer {
    slot_revs: BTreeMap<String, u64>,
    stems: SoundStemsSnapshot,
    pulse: Option<PulseState>,
    time_origin_us: Option<TimeUs>,
    last_cue_seq: Option<u64>,
    live_cue: Option<LiveCue>,
}

impl FieldResonanceBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    /// `Join` 応答の snapshot を反映する。過去の `.cue` はベースライン記録のみで発火させない。
    pub fn apply_snapshot_slots(
        &mut self,
        slots: impl IntoIterator<Item = (String, u64, Vec<u8>)>,
        local_now_us: TimeUs,
    ) {
        for (slot, rev, payload) in slots {
            if slot == CUE_SLOT {
                if self.rev_is_newer(&slot, rev) {
                    self.slot_revs.insert(slot, rev);
                    if let Ok(cue) = serde_json::from_slice::<WireFieldCue>(&payload)
                        && let Some(seq) = cue.seq
                    {
                        self.last_cue_seq = Some(self.last_cue_seq.unwrap_or(0).max(seq));
                    }
                }
                continue;
            }
            self.apply_slot_update(&slot, rev, &payload, local_now_us);
        }
    }

    /// `Join` 後のライブ更新を 1 件反映する。音楽共鳴に効いたら `true`。
    pub fn apply_slot_update(
        &mut self,
        slot: &str,
        rev: u64,
        payload: &[u8],
        local_now_us: TimeUs,
    ) -> bool {
        if let Some(stem_kind) = SoundStemKind::from_slot(slot) {
            if !self.rev_is_newer(slot, rev) {
                return false;
            }
            let Ok(parsed) = serde_json::from_slice::<WireSoundStem>(payload) else {
                return false;
            };
            let level = clamp_unit(parsed.level);
            let peak = clamp_unit(parsed.peak.unwrap_or(level)).max(level);
            self.stems.set(
                stem_kind,
                SoundStemState {
                    level,
                    peak,
                    muted: parsed.muted,
                    voices: parsed.voices,
                    active: parsed.active.filter(|s| !s.is_empty()),
                },
            );
            self.slot_revs.insert(slot.to_string(), rev);
            return true;
        }

        if !matches!(slot, PULSE_SLOT | CUE_SLOT) {
            return false;
        }
        if !self.rev_is_newer(slot, rev) {
            return false;
        }

        match slot {
            PULSE_SLOT => match serde_json::from_slice::<WireFieldPulse>(payload) {
                Ok(p) => {
                    self.apply_pulse(p, local_now_us);
                    self.slot_revs.insert(slot.to_string(), rev);
                    true
                }
                Err(_) => false,
            },
            CUE_SLOT => {
                // 不正 JSON でも rev は進める（同じ rev の再配送で発火し直さない）
                self.slot_revs.insert(slot.to_string(), rev);
                match serde_json::from_slice::<WireFieldCue>(payload) {
                    Ok(cue) => {
                        if let Some(seq) = cue.seq {
                            self.last_cue_seq = Some(self.last_cue_seq.unwrap_or(0).max(seq));
                        }
                        let trimmed = cue.kind.trim();
                        if trimmed.is_empty()
                            || trimmed.len() > crate::burst_resonance::MAX_CUE_KIND_BYTES
                        {
                            return false;
                        }
                        if cue.label.as_deref() == Some(DARK_NIGHT_CUE_LABEL) {
                            // 自分の Set の echo。ローカルではすでに光っている
                            false
                        } else {
                            self.live_cue = Some(LiveCue {
                                kind: trimmed.to_string(),
                                at_time_us: local_now_us,
                            });
                            true
                        }
                    }
                    Err(_) => false,
                }
            }
            _ => false,
        }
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

        let elapsed_us = match (bpm, p.story_beat, p.playing) {
            (Some(bpm), Some(beat), true) => valid_story_elapsed_us(bpm, beat),
            _ => None,
        };
        let (Some(bpm), Some(elapsed_us)) = (bpm, elapsed_us) else {
            self.time_origin_us = None;
            return;
        };
        let implied = TimeUs(local_now_us.0.saturating_sub(elapsed_us));

        let reanchor = match (self.time_origin_us, prev) {
            (Some(origin), Some(prev)) => {
                let bpm_changed = prev.bpm.is_none_or(|b| (b - bpm).abs() > 1e-9);
                let drift = implied.0.abs_diff(origin.0);
                !prev.playing || bpm_changed || drift > PHASE_REANCHOR_TOLERANCE_US
            }
            _ => true,
        };
        if reanchor {
            self.time_origin_us = Some(implied);
        }
    }

    /// `sound.{guitar,bass,drums,kbd}` / `.pulse` / ライブ `.cue` のどれかがあれば `true`。
    pub fn has_musical_signal(&self) -> bool {
        self.stems.any_present() || self.pulse.is_some() || self.live_cue.is_some()
    }

    pub fn stems(&self) -> &SoundStemsSnapshot {
        &self.stems
    }

    /// 最後に見た `.cue` の最大 `seq`（snapshot のベースラインを含む）。
    pub fn last_cue_seq(&self) -> Option<u64> {
        self.last_cue_seq
    }

    /// `playhead_time_us` は常に `local_now_us`（`Flash` / `cue_at_time_us` と同じ時計）。
    pub fn sample_at(&self, local_now_us: TimeUs) -> ResonanceInput {
        let (energy_rms, energy_peak) = self.stems.synthesize_energy();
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

// ───────────────────── Vision (`vision.camera` / `vision.light`) 双方向 ─────────────────────

/// `clubs/bunker.kdl` 等のカメラ index を `vision.camera` 標準リグ名（`wide` | `crowd` | `stage` | `orbit`）へ写す。
pub fn camera_index_to_vision_rig(blueprint: &SpaceBlueprint, camera_index: usize) -> &'static str {
    if !blueprint.cameras.is_empty() {
        let idx = camera_index.min(blueprint.cameras.len() - 1);
        match blueprint.cameras[idx].id.as_str() {
            "wide" => return "wide",
            "crowd" | "low-grid" => return "crowd",
            "stage" | "silhouette" => return "stage",
            "orbit" | "closeup" => return "orbit",
            _ => {}
        }
    }
    match camera_index {
        0 => "wide",
        1 => "crowd",
        2 => "stage",
        _ => "orbit",
    }
}

/// `vision.camera` の `rig` 名から `blueprint` 上のカメラ index を解決する。未知の名前は `None`。
pub fn vision_rig_to_camera_index(blueprint: &SpaceBlueprint, rig: &str) -> Option<usize> {
    let trimmed = rig.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(exact) = blueprint.cameras.iter().position(|c| c.id == trimmed) {
        return Some(exact);
    }
    let aliased_id = match trimmed {
        "wide" => Some(("wide", 0_usize)),
        "crowd" | "low-grid" => Some(("low-grid", 1_usize)),
        "stage" | "silhouette" => Some(("silhouette", 2_usize)),
        "orbit" | "closeup" => Some(("closeup", 3_usize)),
        _ => None,
    }?;
    if let Some(pos) = blueprint.cameras.iter().position(|c| c.id == aliased_id.0) {
        return Some(pos);
    }
    if blueprint.cameras.is_empty() {
        Some(aliased_id.1)
    } else {
        Some(aliased_id.1.min(blueprint.cameras.len() - 1))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldLightDirective {
    pub ceiling: Option<f64>,
    pub floor: Option<f64>,
    pub density: Option<f64>,
    pub accent_mix: Option<f64>,
    pub blackout: bool,
    pub released: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldVisionDirective {
    CameraRig(String),
    Light(FieldLightDirective),
}

#[derive(Debug, Deserialize)]
struct WireVisionLight {
    #[serde(default)]
    ceiling: Option<f64>,
    #[serde(default)]
    floor: Option<f64>,
    #[serde(default)]
    density: Option<f64>,
    #[serde(default)]
    accent_mix: Option<f64>,
    #[serde(default, deserialize_with = "de_bool_or_false")]
    blackout: bool,
    #[serde(default, deserialize_with = "de_bool_or_false")]
    released: bool,
}

/// 外部（`Lnx Create` 等）が Set した `vision.camera` / `vision.light` を [`FieldVisionDirective`] へパースする。
pub fn parse_vision_directive(slot: &str, payload: &[u8]) -> Option<FieldVisionDirective> {
    match slot {
        VISION_CAMERA_SLOT => {
            let val: Value = serde_json::from_slice(payload).ok()?;
            let rig = val
                .get("rig")
                .and_then(Value::as_str)
                .or_else(|| val.as_str())?
                .trim();
            if rig.is_empty() {
                None
            } else {
                Some(FieldVisionDirective::CameraRig(rig.to_string()))
            }
        }
        VISION_LIGHT_SLOT => {
            let parsed: WireVisionLight = serde_json::from_slice(payload).ok()?;
            let clean_opt = |v: Option<f64>| v.filter(|x| x.is_finite());
            Some(FieldVisionDirective::Light(FieldLightDirective {
                ceiling: clean_opt(parsed.ceiling),
                floor: clean_opt(parsed.floor),
                density: clean_opt(parsed.density),
                accent_mix: clean_opt(parsed.accent_mix),
                blackout: parsed.blackout,
                released: parsed.released,
            }))
        }
        _ => None,
    }
}

/// 外部からの [`FieldVisionDirective`] を [`ControlSurfaceState`] へ適用する。状態が変化したら `true`。
pub fn apply_vision_directive(
    surface: &mut ControlSurfaceState,
    blueprint: &SpaceBlueprint,
    directive: &FieldVisionDirective,
    playhead: TimeUs,
) -> bool {
    let before = surface.clone();
    match directive {
        FieldVisionDirective::CameraRig(rig) => {
            let Some(idx) = vision_rig_to_camera_index(blueprint, rig) else {
                return false;
            };
            surface.active_camera_index = idx;
        }
        FieldVisionDirective::Light(light) => {
            if light.released {
                surface.blackout = false;
                surface.hit_pad(Lpd8Pad::ReleaseOverrides, playhead);
            } else {
                surface.blackout = light.blackout;
                // Blackout ON 時に Lnx Create が送る ceiling: 0.0 / floor: 0.0 で元のノブ位置を潰さない
                if !light.blackout {
                    if let Some(ceiling) = light.ceiling {
                        let k1 = ((ceiling - 0.25) / 4.5).clamp(0.0, 1.0);
                        surface.turn_knob(Lpd8Knob::CeilingIntensity, k1);
                    }
                    if let Some(floor) = light.floor {
                        surface.turn_knob(Lpd8Knob::FloorReflection, floor.clamp(0.0, 1.0));
                    }
                    if let Some(dens) = light.density {
                        surface.turn_knob(Lpd8Knob::GridDensity, dens.clamp(0.0, 1.0));
                    }
                    if let Some(acc) = light.accent_mix {
                        surface.turn_knob(Lpd8Knob::AccentMix, acc.clamp(0.0, 1.0));
                    }
                }
            }
        }
    }
    *surface != before
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct QuantizedVisionLight {
    ceiling_milli: i32,
    floor_milli: i32,
    density_milli: i32,
    accent_milli: i32,
    blackout: bool,
    released: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FieldVisionPlanner {
    last_camera_rig: Option<&'static str>,
    last_light: Option<QuantizedVisionLight>,
    last_cue_count: u64,
    cue_seq_floor: u64,
}

impl FieldVisionPlanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_cue_baseline(emitted_cue_count: u64, initial_cue_seq_floor: u64) -> Self {
        Self {
            last_cue_count: emitted_cue_count,
            cue_seq_floor: initial_cue_seq_floor,
            ..Self::default()
        }
    }

    /// Field 上で観測した `.cue` の `seq` を取り込み、次回送出 `seq` が必ずそれを上回るようにする。
    pub fn observe_cue_seq(&mut self, seq: u64) {
        self.cue_seq_floor = self.cue_seq_floor.max(seq);
    }

    /// 外部 `vision.camera` を取り込んだ直後のカメラリグ状態のみを記録し、同値のエコー再送を防ぐ。
    pub fn absorb_applied_camera(
        &mut self,
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
    ) {
        self.last_camera_rig = Some(camera_index_to_vision_rig(
            blueprint,
            surface.active_camera_index,
        ));
    }

    /// 外部 `vision.light` を取り込んだ直後の照明状態のみを記録し、同値のエコー再送を防ぐ。
    pub fn absorb_applied_light(&mut self, surface: &ControlSurfaceState) {
        let (q_light, _) = Self::compute_vision_light(surface);
        self.last_light = Some(q_light);
    }

    /// 外部 [`FieldVisionDirective`] を [`apply_vision_directive`] で取り込んだ直後、
    /// 該当する slot（`vision.camera` または `vision.light`）の送出プランナ状態のみを同期させる。
    /// 引き継いでいない他方の slot（ローカル override 側や未シード側）の初回 `Set` を潰さない。
    pub fn absorb_applied_directive(
        &mut self,
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
        directive: &FieldVisionDirective,
    ) {
        match directive {
            FieldVisionDirective::CameraRig(rig) => {
                if vision_rig_to_camera_index(blueprint, rig).is_some() {
                    self.absorb_applied_camera(blueprint, surface);
                }
            }
            FieldVisionDirective::Light(_) => {
                self.absorb_applied_light(surface);
            }
        }
    }

    /// 外部 `vision.camera` と `vision.light` の双方を取り込んだ直後の `surface` を一括記録する。
    pub fn absorb_applied_surface(
        &mut self,
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
    ) {
        self.absorb_applied_camera(blueprint, surface);
        self.absorb_applied_light(surface);
    }

    fn compute_vision_light(surface: &ControlSurfaceState) -> (QuantizedVisionLight, Value) {
        let k1 = knob_unit(surface, Lpd8Knob::CeilingIntensity);
        let k2 = knob_unit(surface, Lpd8Knob::GridDensity);
        let k3 = knob_unit(surface, Lpd8Knob::AccentMix);
        let k4 = knob_unit(surface, Lpd8Knob::FloorReflection);
        let dimmer = if surface.blackout {
            0.0
        } else {
            knob_unit(surface, Lpd8Knob::MasterDimmer)
        };

        let has_active_mod = |k: Lpd8Knob| {
            let ch = &surface.knobs[k as usize];
            ch.overridden || ch.story_value.is_some()
        };
        let pitch_active = surface.pitch_bend.is_finite() && surface.pitch_bend.abs() > 1e-4;
        let light_overridden = surface.blackout
            || pitch_active
            || has_active_mod(Lpd8Knob::CeilingIntensity)
            || has_active_mod(Lpd8Knob::GridDensity)
            || has_active_mod(Lpd8Knob::AccentMix)
            || has_active_mod(Lpd8Knob::FloorReflection);
        let released = !light_overridden;

        let ceiling = (k1 * 4.5 + 0.25) * dimmer * pitch_tension_scale(surface.pitch_bend);
        let floor = k4 * dimmer;

        let key = QuantizedVisionLight {
            ceiling_milli: (ceiling * 1000.0).round() as i32,
            floor_milli: (floor * 1000.0).round() as i32,
            density_milli: (k2 * 1000.0).round() as i32,
            accent_milli: (k3 * 1000.0).round() as i32,
            blackout: surface.blackout,
            released,
        };
        let payload = json!({
            "ceiling": ceiling,
            "floor": floor,
            "density": k2,
            "accent_mix": k3,
            "blackout": surface.blackout,
            "released": released,
        });
        (key, payload)
    }

    /// `club-field` へ送出する差分（`vision.camera` / `vision.light` / `.cue` のみ）を計画する。
    pub fn diff(
        &mut self,
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
    ) -> Vec<OutboundFeedItem> {
        let mut out = Vec::new();

        let rig = camera_index_to_vision_rig(blueprint, surface.active_camera_index);
        if self.last_camera_rig != Some(rig) {
            self.last_camera_rig = Some(rig);
            out.push(OutboundFeedItem {
                slot: VISION_CAMERA_SLOT.to_string(),
                value: json!({ "rig": rig }),
                immediate: true,
            });
        }

        if surface.emitted_cue_count > self.last_cue_count {
            self.last_cue_count = surface.emitted_cue_count;
            self.cue_seq_floor = self.cue_seq_floor.saturating_add(1);
            out.push(OutboundFeedItem {
                slot: CUE_SLOT.to_string(),
                value: json!({
                    "seq": self.cue_seq_floor,
                    "kind": "drop",
                    "label": DARK_NIGHT_CUE_LABEL,
                }),
                immediate: true,
            });
        }

        let (q_light, light_val) = Self::compute_vision_light(surface);
        if self.last_light != Some(q_light) {
            let immediate = match self.last_light {
                None => true,
                Some(prev) => {
                    prev.blackout != q_light.blackout || prev.released != q_light.released
                }
            };
            self.last_light = Some(q_light);
            out.push(OutboundFeedItem {
                slot: VISION_LIGHT_SLOT.to_string(),
                value: light_val,
                immediate,
            });
        }

        out
    }
}
