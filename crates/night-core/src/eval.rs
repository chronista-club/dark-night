//! 実時間 `TimeUs` とバンド共鳴シグナル・操作卓からの空間フレーム純粋導出。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::blueprint::{CameraRigSpec, SpaceBlueprint};
use crate::surface::{ControlSurfaceState, DEFAULT_KNOB_VALUES, KnobChannel, Lpd8Knob};

const OVERRIDE_RELEASE_TAU_SEC: f64 = 0.35;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TimeUs(pub i64);

impl TimeUs {
    /// `i128` 昇格により `i64::MIN` / `i64::MAX` 境界でもオーバーフローしない秒差分。
    pub fn delta_sec_from(self, earlier: TimeUs) -> f64 {
        let diff_us = i128::from(self.0) - i128::from(earlier.0);
        (diff_us as f64) / 1_000_000.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResonanceInput {
    pub time_origin_us: TimeUs,
    pub playhead_time_us: TimeUs,
    pub energy_rms: f64,
    pub energy_peak: f64,
    pub pulse_bpm: Option<f64>,
    pub cue_kind: Option<String>,
    pub cue_at_time_us: Option<TimeUs>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedSpaceEntity {
    pub id: String,
    pub hdr_nits: f64,
    pub light_intensity: f64,
    pub active_grid_ratio: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedSpaceFrame {
    pub club_name: String,
    pub active_camera_id: String,
    pub camera_pos: [f64; 3],
    pub fog_density: f64,
    pub color_temperature_kelvin: f64,
    pub entities: Vec<EvaluatedSpaceEntity>,
}

fn sanitize_unit_with(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        fallback.clamp(0.0, 1.0)
    }
}

fn sanitize_non_negative(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        fallback.max(0.0)
    }
}

fn sanitize_finite(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

pub(crate) fn knob_unit(surface: &ControlSurfaceState, knob: Lpd8Knob) -> f64 {
    surface.effective_knob_unit(knob)
}

fn blend_released(
    auto_val: f64,
    manual_from_val: f64,
    released_at: TimeUs,
    playhead: TimeUs,
) -> f64 {
    let raw_age = playhead.delta_sec_from(released_at);
    if !raw_age.is_finite() || raw_age < 0.0 {
        return auto_val;
    }
    let retain = (-raw_age / OVERRIDE_RELEASE_TAU_SEC).exp();
    manual_from_val * retain + auto_val * (1.0 - retain)
}

pub(crate) fn resolve_channel_value(
    channel: &KnobChannel,
    default_knob: f64,
    auto_target: f64,
    map_manual: impl Fn(f64) -> f64,
    playhead: TimeUs,
) -> f64 {
    let story_or_auto = match channel.story_value {
        Some(sv) if sv.is_finite() => map_manual(sv.clamp(0.0, 1.0)),
        _ => auto_target,
    };
    if channel.overridden {
        map_manual(sanitize_unit_with(channel.value, default_knob))
    } else if let Some((prev_knob, rel_at)) = channel.released_from {
        let manual_val = map_manual(sanitize_unit_with(prev_knob, default_knob));
        blend_released(story_or_auto, manual_val, rel_at, playhead)
    } else {
        story_or_auto
    }
}

pub fn evaluate_space(
    blueprint: &SpaceBlueprint,
    surface: &ControlSurfaceState,
    resonance: &ResonanceInput,
) -> EvaluatedSpaceFrame {
    let playhead = resonance.playhead_time_us;
    let elapsed_sec = sanitize_non_negative(playhead.delta_sec_from(resonance.time_origin_us), 0.0);

    let rms = sanitize_unit_with(resonance.energy_rms, 0.0);
    let peak = sanitize_unit_with(resonance.energy_peak, 0.0);
    let blend = knob_unit(surface, Lpd8Knob::ResonanceBlend);
    let energy_boost = (rms * 1.4 + peak * 0.55) * blend;

    let (cue_scale, cue_flash) = if let Some(kind) = resonance.cue_kind.as_deref() {
        let cue_origin = resonance.cue_at_time_us.unwrap_or(playhead);
        let age_sec = sanitize_non_negative(playhead.delta_sec_from(cue_origin), 0.0);
        match kind {
            "blackout" => (0.08, 0.0),
            "break" => (0.55, 0.25 * (-age_sec * 2.5).exp()),
            "build" => (1.08, 0.75 * (-age_sec * 2.0).exp()),
            "pulse" => (1.0, 0.90 * (-age_sec * 4.5).exp()),
            "drop" | "downbeat" => (1.0, 1.2 * (-age_sec * 3.0).exp()),
            _ => (1.0, 0.4 * (-age_sec * 3.0).exp()),
        }
    } else {
        (1.0, 0.0)
    };

    let pad_flash = surface
        .last_flash_at
        .map(|flash_at| {
            let raw_age = playhead.delta_sec_from(flash_at);
            if raw_age.is_finite() && raw_age >= 0.0 {
                1.8 * (-raw_age * 5.0).exp()
            } else {
                0.0
            }
        })
        .unwrap_or(0.0);

    let master_dimmer = if surface.blackout {
        0.0
    } else {
        knob_unit(surface, Lpd8Knob::MasterDimmer)
    };

    let fallback_cam = CameraRigSpec::default();
    let cam = if blueprint.cameras.is_empty() {
        &fallback_cam
    } else {
        let idx = surface.active_camera_index.min(blueprint.cameras.len() - 1);
        &blueprint.cameras[idx]
    };

    let cam_orbit_default = sanitize_finite(cam.orbit_speed, 0.0).clamp(-10.0, 10.0);
    let orbit_speed = resolve_channel_value(
        &surface.knobs[Lpd8Knob::CameraOrbit as usize],
        DEFAULT_KNOB_VALUES[Lpd8Knob::CameraOrbit as usize],
        cam_orbit_default,
        |v| v * 0.8,
        playhead,
    );

    let orbit_driver = resonance
        .pulse_bpm
        .filter(|bpm| bpm.is_finite() && (1.0..=1_000.0).contains(bpm))
        .map(|bpm| elapsed_sec * (bpm / 60.0))
        .unwrap_or(elapsed_sec);

    let raw_angle = orbit_driver * orbit_speed;
    let angle = if raw_angle.is_finite() {
        raw_angle.rem_euclid(TAU)
    } else {
        0.0
    };

    let cam_pos = [
        sanitize_finite(cam.pos[0], 0.0),
        sanitize_finite(cam.pos[1], 2.2),
        sanitize_finite(cam.pos[2], 12.0),
    ];
    let cam_target = [
        sanitize_finite(cam.target[0], 0.0),
        sanitize_finite(cam.target[1], 2.0),
        sanitize_finite(cam.target[2], -4.0),
    ];
    let dx = cam_pos[0] - cam_target[0];
    let dz = cam_pos[2] - cam_target[2];
    let camera_pos = [
        sanitize_finite(
            cam_target[0] + dx * angle.cos() - dz * angle.sin(),
            cam_pos[0],
        ),
        cam_pos[1],
        sanitize_finite(
            cam_target[2] + dx * angle.sin() + dz * angle.cos(),
            cam_pos[2],
        ),
    ];

    let base_fog = sanitize_unit_with(blueprint.ambient.fog_density, 0.03);
    let fog_density = resolve_channel_value(
        &surface.knobs[Lpd8Knob::FogDensity as usize],
        DEFAULT_KNOB_VALUES[Lpd8Knob::FogDensity as usize],
        base_fog,
        |v| v * 0.15,
        playhead,
    );

    let default_kelvin = 3500.0 + DEFAULT_KNOB_VALUES[Lpd8Knob::ColorTemperature as usize] * 5500.0;
    let color_temperature_kelvin = resolve_channel_value(
        &surface.knobs[Lpd8Knob::ColorTemperature as usize],
        DEFAULT_KNOB_VALUES[Lpd8Knob::ColorTemperature as usize],
        default_kelvin,
        |v| 3500.0 + v * 5500.0,
        playhead,
    );

    let grid_ratio = resolve_channel_value(
        &surface.knobs[Lpd8Knob::GridDensity as usize],
        DEFAULT_KNOB_VALUES[Lpd8Knob::GridDensity as usize],
        DEFAULT_KNOB_VALUES[Lpd8Knob::GridDensity as usize],
        |v| v,
        playhead,
    );

    let auto_drive = (1.0 + energy_boost + cue_flash + pad_flash) * cue_scale;

    let mut entities = Vec::with_capacity(blueprint.entities.len());
    for ent in &blueprint.entities {
        let slot = ent.bind_slot.as_deref().unwrap_or("");
        let drive_factor = match slot {
            "ceiling" => resolve_channel_value(
                &surface.knobs[Lpd8Knob::CeilingIntensity as usize],
                DEFAULT_KNOB_VALUES[Lpd8Knob::CeilingIntensity as usize],
                auto_drive,
                |v| v * 1.5 + pad_flash,
                playhead,
            ),
            "silhouette" => resolve_channel_value(
                &surface.knobs[Lpd8Knob::SilhouetteBacklight as usize],
                DEFAULT_KNOB_VALUES[Lpd8Knob::SilhouetteBacklight as usize],
                auto_drive,
                |v| v * 1.4 + pad_flash,
                playhead,
            ),
            _ => auto_drive,
        };

        let base_nits = sanitize_non_negative(ent.shader.hdr_nits, 100.0);
        let hdr_nits = sanitize_non_negative(base_nits * drive_factor * master_dimmer, 0.0);

        let base_light = ent
            .light
            .as_ref()
            .map(|l| sanitize_non_negative(l.intensity, 0.0))
            .unwrap_or(0.0);
        let light_intensity = sanitize_non_negative(base_light * drive_factor * master_dimmer, 0.0);

        let active_grid_ratio = if ent.grid.is_some() { grid_ratio } else { 1.0 };

        entities.push(EvaluatedSpaceEntity {
            id: ent.id.clone(),
            hdr_nits,
            light_intensity,
            active_grid_ratio,
        });
    }

    EvaluatedSpaceFrame {
        club_name: blueprint.name.clone(),
        active_camera_id: cam.id.clone(),
        camera_pos,
        fog_density: sanitize_non_negative(fog_density, 0.03),
        color_temperature_kelvin: sanitize_non_negative(color_temperature_kelvin, default_kelvin),
        entities,
    }
}
