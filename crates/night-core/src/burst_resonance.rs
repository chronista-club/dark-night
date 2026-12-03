//! `floor-burst` (`club.chronista.floor_burst`) 用の純粋 `TimeUs` 共鳴バッファと送出差分プランナ。
//! Action: `mem_1CheU7x8uXqDQ31RkyHHeg`

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::blueprint::SpaceBlueprint;
use crate::eval::{ResonanceInput, TimeUs, knob_unit};
use crate::surface::{ControlSurfaceState, Lpd8Knob};

pub const ENERGY_SLOT: &str = ".energy";
pub const PULSE_SLOT: &str = ".pulse";
pub const CUE_SLOT: &str = ".cue";
pub const TIMELINE_SLOT: &str = ".timeline";
pub const PRESENCE_SLOT: &str = ".presence";

pub const AUDIO_CHUNK_HEADER_LEN: usize = 32;
const MICROS_PER_MINUTE: f64 = 60_000_000.0;
const S24_SCALE: f64 = 8_388_608.0;
const MAX_PENDING_UPDATES: usize = 512;
const ENERGY_HOLD_SEC: f64 = 0.20;
const ENERGY_DECAY_TAU_SEC: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BurstTempo {
    pub micros_per_beat: i64,
}

impl BurstTempo {
    pub fn bpm(self) -> Option<f64> {
        if self.micros_per_beat <= 0 {
            return None;
        }
        let bpm = MICROS_PER_MINUTE / (self.micros_per_beat as f64);
        if bpm.is_finite() && (1.0..=1_000.0).contains(&bpm) {
            Some(bpm)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BurstTimeline {
    #[serde(default)]
    pub tempo: Option<BurstTempo>,
    #[serde(default)]
    pub beat_origin: i64,
    pub time_origin_us: TimeUs,
}

impl BurstTimeline {
    pub fn is_valid(&self) -> bool {
        self.tempo.is_none_or(|t| t.micros_per_beat > 0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BurstSlotValue {
    pub rev: u64,
    pub at_time_us: TimeUs,
    #[serde(default)]
    pub at_beats: i64,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BurstSlotUpdate {
    pub slot: String,
    pub entry: BurstSlotValue,
}

fn de_f64_or_zero<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(0.0))
}

fn de_string_or_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize)]
struct WireEnergy {
    #[serde(default, deserialize_with = "de_f64_or_zero")]
    rms: f64,
    #[serde(default, deserialize_with = "de_f64_or_zero")]
    peak: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct WirePulse {
    #[serde(default)]
    bpm: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
struct WireCue {
    kind: String,
    #[serde(default, deserialize_with = "de_string_or_empty")]
    #[allow(dead_code)]
    label: String,
}

fn clamp_unit(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn add_micros_clamped(base: TimeUs, delta_us: i128) -> TimeUs {
    let sum = (i128::from(base.0) + delta_us).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    TimeUs(sum as i64)
}

fn decay_energy(val: f64, at_us: TimeUs, playhead_us: TimeUs) -> f64 {
    let clean = clamp_unit(val);
    let age_sec = playhead_us.delta_sec_from(at_us).max(0.0);
    if !age_sec.is_finite() {
        return 0.0;
    }
    if age_sec <= ENERGY_HOLD_SEC {
        clean
    } else {
        clean * (-(age_sec - ENERGY_HOLD_SEC) / ENERGY_DECAY_TAU_SEC).exp()
    }
}

fn unpack_s24le(bytes: [u8; 3]) -> i32 {
    let raw = (bytes[0] as i32) | ((bytes[1] as i32) << 8) | ((bytes[2] as i32) << 16);
    (raw << 8) >> 8
}

#[derive(Clone, Copy, Debug)]
struct PcmEnergySample {
    rms: f64,
    peak: f64,
    at_time_us: TimeUs,
}

#[derive(Clone, Debug)]
pub struct TimedResonanceBuffer {
    timeline: BurstTimeline,
    timeline_rev: u64,
    server_anchor_us: TimeUs,
    local_anchor_us: TimeUs,
    last_audio_seq: Option<u64>,
    last_pcm_energy: Option<PcmEnergySample>,
    active: BTreeMap<String, BurstSlotValue>,
    pending: Vec<BurstSlotUpdate>,
}

impl TimedResonanceBuffer {
    pub fn new(timeline: BurstTimeline, local_now_us: TimeUs) -> Self {
        Self {
            timeline,
            timeline_rev: 0,
            server_anchor_us: timeline.time_origin_us,
            local_anchor_us: local_now_us,
            last_audio_seq: None,
            last_pcm_energy: None,
            active: BTreeMap::new(),
            pending: Vec::new(),
        }
    }

    pub fn playhead_at(&self, local_now_us: TimeUs) -> TimeUs {
        let elapsed = (i128::from(local_now_us.0) - i128::from(self.local_anchor_us.0)).max(0);
        add_micros_clamped(self.server_anchor_us, elapsed)
    }

    pub fn apply_snapshot(
        &mut self,
        slots: BTreeMap<String, BurstSlotValue>,
        history: Vec<BurstSlotUpdate>,
        local_now_us: TimeUs,
    ) {
        if let Some(tl_entry) = slots.get(TIMELINE_SLOT) {
            self.timeline_rev = tl_entry.rev;
            if let Ok(parsed) = serde_json::from_value::<BurstTimeline>(tl_entry.value.clone())
                && parsed.is_valid()
            {
                self.timeline = parsed;
            }
        }

        // Anchor initial playhead to max of timeline.time_origin_us and live telemetry slots (.energy / .pulse),
        // without jumping ahead to future scheduled .cue slots!
        let mut initial_anchor = self.timeline.time_origin_us;
        for (slot, entry) in &slots {
            if (slot == ENERGY_SLOT || slot == PULSE_SLOT) && entry.at_time_us > initial_anchor {
                initial_anchor = entry.at_time_us;
            }
        }
        self.server_anchor_us = initial_anchor;
        self.local_anchor_us = local_now_us;

        for (slot, entry) in slots {
            if slot == PRESENCE_SLOT || slot == TIMELINE_SLOT {
                continue;
            }
            self.push_pending(BurstSlotUpdate { slot, entry });
        }
        for update in history {
            if update.slot == PRESENCE_SLOT || update.slot == TIMELINE_SLOT {
                continue;
            }
            self.push_pending(update);
        }
        self.advance_to(initial_anchor);
    }

    pub fn schedule_update(&mut self, update: BurstSlotUpdate, local_now_us: TimeUs) {
        if update.slot == PRESENCE_SLOT {
            return;
        }
        if update.slot == TIMELINE_SLOT {
            if update.entry.rev > self.timeline_rev
                && let Ok(parsed) =
                    serde_json::from_value::<BurstTimeline>(update.entry.value.clone())
                && parsed.is_valid()
            {
                self.timeline = parsed;
                self.timeline_rev = update.entry.rev;
                if self.last_audio_seq.is_none() {
                    self.server_anchor_us = parsed.time_origin_us;
                    self.local_anchor_us = local_now_us;
                }
            }
            return;
        }

        // In Free-Time without audio chunks, keep clock aligned with live .energy/.pulse telemetry
        if self.last_audio_seq.is_none()
            && (update.slot == ENERGY_SLOT || update.slot == PULSE_SLOT)
        {
            let cur = self.playhead_at(local_now_us);
            if update.entry.at_time_us > cur {
                self.server_anchor_us = update.entry.at_time_us;
                self.local_anchor_us = local_now_us;
            }
        }

        self.push_pending(update);
    }

    fn push_pending(&mut self, update: BurstSlotUpdate) {
        self.pending.push(update);
        self.pending
            .sort_by_key(|u| (u.entry.at_time_us, u.entry.rev));
        if self.pending.len() > MAX_PENDING_UPDATES {
            let excess = self.pending.len() - MAX_PENDING_UPDATES;
            self.pending.drain(0..excess);
        }
    }

    pub fn ingest_audio_chunk(&mut self, data: &[u8], local_now_us: TimeUs) -> bool {
        if data.len() < AUDIO_CHUNK_HEADER_LEN {
            return false;
        }
        let seq = u64::from_le_bytes(data[0..8].try_into().unwrap());
        let begin_time_us = TimeUs(i64::from_le_bytes(data[8..16].try_into().unwrap()));
        let num_frames = u16::from_le_bytes(data[24..26].try_into().unwrap()) as usize;
        let sample_rate = u32::from_le_bytes(data[26..30].try_into().unwrap());
        let channels = data[30] as usize;
        let codec_tag = data[31];

        let bytes_per_sample = match codec_tag {
            1 => 3usize, // PcmS24Le
            2 => 4usize, // PcmF32Le
            _ => return false,
        };
        if sample_rate == 0 || channels == 0 {
            return false;
        }
        let Some(total_samples) = num_frames.checked_mul(channels) else {
            return false;
        };
        let Some(expected_payload) = total_samples.checked_mul(bytes_per_sample) else {
            return false;
        };
        if data.len() - AUDIO_CHUNK_HEADER_LEN != expected_payload {
            return false;
        }

        let cur_playhead = self.playhead_at(local_now_us);
        let gap_us = (i128::from(begin_time_us.0) - i128::from(cur_playhead.0)).abs();
        let should_anchor = match self.last_audio_seq {
            None => true,
            Some(prev_seq) => {
                (seq > prev_seq && begin_time_us >= cur_playhead) || gap_us > 1_000_000
            }
        };
        if should_anchor {
            self.server_anchor_us = begin_time_us;
            self.local_anchor_us = local_now_us;
        }
        if self.last_audio_seq.is_none_or(|prev| seq > prev) || gap_us > 1_000_000 {
            self.last_audio_seq = Some(seq);
        }

        let payload = &data[AUDIO_CHUNK_HEADER_LEN..];
        let mut sum_sq = 0.0_f64;
        let mut peak = 0.0_f64;
        if total_samples > 0 {
            if codec_tag == 1 {
                for chunk in payload.chunks_exact(3) {
                    let s = (unpack_s24le([chunk[0], chunk[1], chunk[2]]) as f64 / S24_SCALE)
                        .clamp(-1.0, 1.0);
                    let a = s.abs();
                    sum_sq += s * s;
                    if a > peak {
                        peak = a;
                    }
                }
            } else {
                for chunk in payload.chunks_exact(4) {
                    let raw = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as f64;
                    let s = if raw.is_finite() {
                        raw.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    };
                    let a = s.abs();
                    sum_sq += s * s;
                    if a > peak {
                        peak = a;
                    }
                }
            }
            let rms = (sum_sq / (total_samples as f64)).sqrt().clamp(0.0, 1.0);
            self.last_pcm_energy = Some(PcmEnergySample {
                rms,
                peak: peak.clamp(0.0, 1.0),
                at_time_us: begin_time_us,
            });
        }

        true
    }

    fn advance_to(&mut self, playhead_time_us: TimeUs) {
        let mut remaining = Vec::with_capacity(self.pending.len());
        for update in self.pending.drain(..) {
            if update.entry.at_time_us <= playhead_time_us {
                let newer = self
                    .active
                    .get(&update.slot)
                    .is_none_or(|cur| update.entry.rev > cur.rev);
                if newer {
                    self.active.insert(update.slot, update.entry);
                }
            } else {
                remaining.push(update);
            }
        }
        self.pending = remaining;
    }

    pub fn sample_at(&mut self, local_now_us: TimeUs) -> ResonanceInput {
        let playhead = self.playhead_at(local_now_us);
        self.advance_to(playhead);

        let slot_energy = self.active.get(ENERGY_SLOT).and_then(|entry| {
            let parsed: WireEnergy = serde_json::from_value(entry.value.clone()).ok()?;
            Some((
                decay_energy(parsed.rms, entry.at_time_us, playhead),
                decay_energy(parsed.peak, entry.at_time_us, playhead),
                entry.at_time_us,
            ))
        });

        let (energy_rms, energy_peak) = match (slot_energy, self.last_pcm_energy) {
            (Some((s_rms, s_peak, s_at)), Some(pcm)) => {
                if pcm.at_time_us.delta_sec_from(s_at) > 0.25 {
                    (
                        decay_energy(pcm.rms, pcm.at_time_us, playhead),
                        decay_energy(pcm.peak, pcm.at_time_us, playhead),
                    )
                } else {
                    (s_rms, s_peak)
                }
            }
            (Some((s_rms, s_peak, _)), None) => (s_rms, s_peak),
            (None, Some(pcm)) => (
                decay_energy(pcm.rms, pcm.at_time_us, playhead),
                decay_energy(pcm.peak, pcm.at_time_us, playhead),
            ),
            (None, None) => (0.0, 0.0),
        };

        let pulse_bpm = self
            .active
            .get(PULSE_SLOT)
            .and_then(|entry| serde_json::from_value::<WirePulse>(entry.value.clone()).ok())
            .and_then(|p| p.bpm)
            .filter(|b| b.is_finite() && (1.0..=1_000.0).contains(b))
            .or_else(|| self.timeline.tempo.and_then(|t| t.bpm()));

        let (cue_kind, cue_at_time_us) = self
            .active
            .get(CUE_SLOT)
            .and_then(|entry| {
                let parsed: WireCue = serde_json::from_value(entry.value.clone()).ok()?;
                Some((Some(parsed.kind), Some(entry.at_time_us)))
            })
            .unwrap_or((None, None));

        ResonanceInput {
            time_origin_us: self.timeline.time_origin_us,
            playhead_time_us: playhead,
            energy_rms,
            energy_peak,
            pulse_bpm,
            cue_kind,
            cue_at_time_us,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutboundFeedItem {
    pub slot: String,
    pub value: Value,
    pub immediate: bool,
}

#[derive(Clone, Debug, Default)]
pub struct OutboundSurfaceTracker {
    last_camera_id: Option<String>,
    last_ceiling_key: Option<(i32, i32, i32, bool)>,
    last_floor_key: Option<(i32, bool)>,
    last_cue_count: u64,
}

impl OutboundSurfaceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_cue_baseline(emitted_cue_count: u64) -> Self {
        Self {
            last_cue_count: emitted_cue_count,
            ..Self::default()
        }
    }

    pub fn diff(
        &mut self,
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
    ) -> Vec<OutboundFeedItem> {
        let mut out = Vec::new();

        let cam_id = if blueprint.cameras.is_empty() {
            "wide".to_string()
        } else {
            blueprint.cameras[surface.active_camera_index.min(blueprint.cameras.len() - 1)]
                .id
                .clone()
        };
        if self.last_camera_id.as_deref() != Some(cam_id.as_str()) {
            self.last_camera_id = Some(cam_id.clone());
            out.push(OutboundFeedItem {
                slot: "camera".to_string(),
                value: json!({ "rig": cam_id }),
                immediate: true,
            });
        }

        if surface.emitted_cue_count > self.last_cue_count {
            self.last_cue_count = surface.emitted_cue_count;
            out.push(OutboundFeedItem {
                slot: CUE_SLOT.to_string(),
                value: json!({
                    "kind": "drop",
                    "label": "dark-night",
                }),
                immediate: true,
            });
        }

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

        let ceiling_overridden = surface.blackout
            || has_active_mod(Lpd8Knob::CeilingIntensity)
            || has_active_mod(Lpd8Knob::GridDensity)
            || has_active_mod(Lpd8Knob::AccentMix);
        let q_ceiling = (
            (k1 * dimmer * 1000.0).round() as i32,
            (k2 * 1000.0).round() as i32,
            (k3 * 1000.0).round() as i32,
            ceiling_overridden,
        );
        if ceiling_overridden && self.last_ceiling_key != Some(q_ceiling) {
            self.last_ceiling_key = Some(q_ceiling);
            out.push(OutboundFeedItem {
                slot: "ceiling".to_string(),
                value: json!({
                    "intensity": (k1 * 4.5 + 0.25) * dimmer,
                    "density": k2,
                    "accent_mix": k3,
                    "blackout": surface.blackout,
                }),
                immediate: false,
            });
        } else if !ceiling_overridden && self.last_ceiling_key.is_some_and(|k| k.3) {
            self.last_ceiling_key = Some(q_ceiling);
            out.push(OutboundFeedItem {
                slot: "ceiling".to_string(),
                value: json!({ "released": true }),
                immediate: true,
            });
        }

        let floor_overridden = surface.blackout || has_active_mod(Lpd8Knob::FloorReflection);
        let q_floor = ((k4 * dimmer * 1000.0).round() as i32, floor_overridden);
        if floor_overridden && self.last_floor_key != Some(q_floor) {
            self.last_floor_key = Some(q_floor);
            out.push(OutboundFeedItem {
                slot: "floor".to_string(),
                value: json!({
                    "intensity": (0.2 + k4 * 1.8) * dimmer,
                    "reflection": k4,
                }),
                immediate: false,
            });
        } else if !floor_overridden && self.last_floor_key.is_some_and(|k| k.1) {
            self.last_floor_key = Some(q_floor);
            out.push(OutboundFeedItem {
                slot: "floor".to_string(),
                value: json!({ "released": true }),
                immediate: true,
            });
        }

        out
    }
}
