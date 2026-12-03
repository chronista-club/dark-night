//! Apple Vision Pro (`visionOS`) 向けの 6DoF 非対称ステレオ投影・`DNVP` 72-byte 同期パケット。
//! Action: `mem_1ChfL19xRwj9Jhkr6B8XEs`

use crate::eval::{ResonanceInput, TimeUs};
use crate::rig::BunkerRigGpuBuffer;
use crate::surface::{ControlSurfaceState, Lpd8Knob};
use crate::uniforms::BunkerGpuUniforms;

pub const DNVP_PACKET_BYTES: usize = 72;
const DNVP_MAGIC: [u8; 4] = [b'D', b'N', b'V', 1];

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

fn clean_f32(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

fn normalize3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq.is_finite() && len_sq > 1e-8 {
        let inv = len_sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        fallback
    }
}

/// Per-eye 6DoF pose and asymmetric field-of-view tangents from `CompositorServices`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeViewPose {
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    /// Positive angle tangents `[tan_left, tan_right, tan_top, tan_bottom]`
    pub tangents: [f32; 4],
    /// Hardware depth coefficients `[ndc_a, ndc_b]` for `sv_depth = clamp(ndc_a + ndc_b / view_dist, 0, 1)`
    pub depth_proj: [f32; 2],
}

impl EyeViewPose {
    pub fn apply_to_buffers(&self, u: &mut BunkerGpuUniforms, rig: &mut BunkerRigGpuBuffer) {
        let pos = [
            clean_f32(self.position[0], 0.0, -50.0, 50.0),
            clean_f32(self.position[1], 1.65, 0.08, 12.0),
            clean_f32(self.position[2], 4.5, -50.0, 50.0),
        ];
        let right = normalize3(self.right, [1.0, 0.0, 0.0]);
        let up = normalize3(self.up, [0.0, 1.0, 0.0]);
        let forward = normalize3(self.forward, [0.0, 0.0, -1.0]);

        let tan_l = clean_f32(self.tangents[0], 0.9, 0.05, 6.0);
        let tan_r = clean_f32(self.tangents[1], 0.9, 0.05, 6.0);
        let tan_t = clean_f32(self.tangents[2], 0.9, 0.05, 6.0);
        let tan_b = clean_f32(self.tangents[3], 0.9, 0.05, 6.0);

        let half_span_x = 0.5 * (tan_r + tan_l);
        let offset_x = 0.5 * (tan_r - tan_l);
        let half_span_y = (0.5 * (tan_t + tan_b)).max(1e-4);
        let offset_y = 0.5 * (tan_t - tan_b);

        u.cam_pos_fov = [pos[0], pos[1], pos[2], half_span_y];
        u.cam_right_aspect = [right[0], right[1], right[2], half_span_x / half_span_y];
        u.cam_up_time[0] = up[0];
        u.cam_up_time[1] = up[1];
        u.cam_up_time[2] = up[2];
        u.cam_forward_fog[0] = forward[0];
        u.cam_forward_fog[1] = forward[1];
        u.cam_forward_fog[2] = forward[2];

        rig.monolith_extra[2] = offset_x;
        rig.monolith_extra[3] = offset_y;
        rig.custom_params[5][0] = clean_f32(self.depth_proj[0], 0.0, -10.0, 10.0);
        rig.custom_params[5][1] = clean_f32(self.depth_proj[1], 0.1, -1_000.0, 1_000.0);
    }
}

/// 72-byte Little-Endian UDP state synchronization packet (`DNVP` v1) from Mac `dark-night` to Vision Pro.
#[derive(Clone, Debug, PartialEq)]
pub struct DnvpPacket {
    pub blackout: bool,
    pub active_camera_index: usize,
    pub seq: u64,
    pub sender_playhead: TimeUs,
    pub knobs: [f32; 8],
    pub override_mask: u8,
    pub energy_rms: f32,
    pub energy_peak: f32,
    pub pulse_bpm: f32,
    pub pattern_index: Option<u8>,
    pub flash_seq: u8,
    pub cue_seq: u8,
}

impl DnvpPacket {
    pub fn from_live_state(
        surface: &ControlSurfaceState,
        resonance: &ResonanceInput,
        pattern_index: Option<u8>,
        seq: u64,
        flash_seq: u8,
    ) -> Self {
        let mut knobs = [0.0_f32; 8];
        let mut override_mask = 0u8;
        for (i, &k) in ALL_KNOBS.iter().enumerate() {
            knobs[i] = surface.effective_knob_unit(k) as f32;
            if surface.knobs[i].overridden || surface.knobs[i].story_value.is_some() {
                override_mask |= 1u8 << i;
            }
        }
        Self {
            blackout: surface.blackout,
            active_camera_index: surface.active_camera_index.min(3),
            seq,
            sender_playhead: resonance.playhead_time_us,
            knobs,
            override_mask,
            energy_rms: clean_f32(resonance.energy_rms as f32, 0.0, 0.0, 1.0),
            energy_peak: clean_f32(resonance.energy_peak as f32, 0.0, 0.0, 1.0),
            pulse_bpm: resonance
                .pulse_bpm
                .map(|b| clean_f32(b as f32, 0.0, 0.0, 400.0))
                .unwrap_or(0.0),
            pattern_index,
            flash_seq,
            cue_seq: (surface.emitted_cue_count & 0xFF) as u8,
        }
    }

    pub fn to_bytes(&self) -> [u8; DNVP_PACKET_BYTES] {
        let mut buf = [0u8; DNVP_PACKET_BYTES];
        buf[0..4].copy_from_slice(&DNVP_MAGIC);
        let mut flags = 0u32;
        if self.blackout {
            flags |= 1;
        }
        if self.pattern_index.is_none() {
            flags |= 1 << 1;
        }
        flags |= ((self.active_camera_index.min(3) as u32) & 0x3) << 2;
        buf[4..8].copy_from_slice(&flags.to_le_bytes());
        buf[8..16].copy_from_slice(&self.seq.to_le_bytes());
        buf[16..24].copy_from_slice(&self.sender_playhead.0.to_le_bytes());
        for (i, &kv) in self.knobs.iter().enumerate() {
            let off = 24 + i * 4;
            buf[off..off + 4].copy_from_slice(&clean_f32(kv, 0.5, 0.0, 1.0).to_le_bytes());
        }
        buf[56..60].copy_from_slice(&clean_f32(self.energy_rms, 0.0, 0.0, 1.0).to_le_bytes());
        buf[60..64].copy_from_slice(&clean_f32(self.energy_peak, 0.0, 0.0, 1.0).to_le_bytes());
        buf[64..68].copy_from_slice(&clean_f32(self.pulse_bpm, 0.0, 0.0, 400.0).to_le_bytes());
        buf[68] = self.override_mask;
        buf[69] = self.pattern_index.unwrap_or(255);
        buf[70] = self.flash_seq;
        buf[71] = self.cue_seq;
        buf
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < DNVP_PACKET_BYTES || bytes[0..4] != DNVP_MAGIC {
            return None;
        }
        let flags = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
        let seq = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
        let playhead_raw = i64::from_le_bytes(bytes[16..24].try_into().ok()?);

        let mut knobs = [0.0_f32; 8];
        for (i, slot) in knobs.iter_mut().enumerate() {
            let off = 24 + i * 4;
            let raw = f32::from_le_bytes(bytes[off..off + 4].try_into().ok()?);
            *slot = clean_f32(raw, 0.5, 0.0, 1.0);
        }
        let energy_rms = clean_f32(
            f32::from_le_bytes(bytes[56..60].try_into().ok()?),
            0.0,
            0.0,
            1.0,
        );
        let energy_peak = clean_f32(
            f32::from_le_bytes(bytes[60..64].try_into().ok()?),
            0.0,
            0.0,
            1.0,
        );
        let pulse_bpm = clean_f32(
            f32::from_le_bytes(bytes[64..68].try_into().ok()?),
            0.0,
            0.0,
            400.0,
        );
        let override_mask = bytes[68];
        let pat_raw = bytes[69];
        let pattern_index = if (flags & (1 << 1)) != 0 || pat_raw == 255 {
            None
        } else {
            Some(pat_raw)
        };

        Some(Self {
            blackout: (flags & 1) != 0,
            active_camera_index: ((flags >> 2) & 0x3) as usize,
            seq,
            sender_playhead: TimeUs(playhead_raw),
            knobs,
            override_mask,
            energy_rms,
            energy_peak,
            pulse_bpm,
            pattern_index,
            flash_seq: bytes[70],
            cue_seq: bytes[71],
        })
    }

    pub fn apply_to_receiver(
        &self,
        surface: &mut ControlSurfaceState,
        local_now: TimeUs,
        last_flash_seq: &mut u8,
        last_cue_seq: &mut u8,
    ) -> (ResonanceInput, Option<u8>) {
        surface.blackout = self.blackout;
        surface.active_camera_index = self.active_camera_index.min(3);
        for (i, &knob) in ALL_KNOBS.iter().enumerate() {
            if (self.override_mask & (1u8 << i)) != 0 {
                surface.turn_knob(knob, f64::from(self.knobs[i]));
            } else {
                surface.knobs[i].overridden = false;
                surface.knobs[i].released_from = None;
                surface.knobs[i].story_value = None;
                surface.knobs[i].value = f64::from(self.knobs[i]);
            }
        }
        if self.flash_seq != *last_flash_seq {
            *last_flash_seq = self.flash_seq;
            surface.last_flash_at = Some(local_now);
        }
        let mut cue_kind = None;
        let mut cue_at = None;
        if self.cue_seq != *last_cue_seq {
            *last_cue_seq = self.cue_seq;
            cue_kind = Some("drop".to_string());
            cue_at = Some(local_now);
        }

        let res = ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: local_now,
            energy_rms: f64::from(self.energy_rms),
            energy_peak: f64::from(self.energy_peak),
            pulse_bpm: (self.pulse_bpm > 1.0).then_some(f64::from(self.pulse_bpm)),
            cue_kind,
            cue_at_time_us: cue_at,
        };
        (res, self.pattern_index)
    }
}
