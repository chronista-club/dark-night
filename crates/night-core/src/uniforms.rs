//! GPU ConstantBuffer 用の 16-byte 整列 Uniform 構造体と純粋導出。
//! Action: `mem_1Che9wteBbA793MrGhNT5v`

use crate::blueprint::{CameraRigSpec, GridPaletteSpec, SpaceBlueprint};
use crate::eval::{ResonanceInput, evaluate_space, knob_unit, resolve_channel_value};
use crate::surface::{ControlSurfaceState, DEFAULT_KNOB_VALUES, Lpd8Knob};

/// Slang `ConstantBuffer<BunkerUniforms>` と 1:1 対応する 256-byte (`[f32; 4]` × 16) 構造体。
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BunkerGpuUniforms {
    pub cam_pos_fov: [f32; 4],
    pub cam_right_aspect: [f32; 4],
    pub cam_up_time: [f32; 4],
    pub cam_forward_fog: [f32; 4],
    pub grid_dims: [f32; 4],
    pub grid_params: [f32; 4],
    pub light_controls: [f32; 4],
    pub surface_controls: [f32; 4],
    pub tint_and_dimmer: [f32; 4],
    pub main_color_0: [f32; 4],
    pub main_color_1: [f32; 4],
    pub accent_color_0: [f32; 4],
    pub accent_color_1: [f32; 4],
    pub accent_color_2: [f32; 4],
    pub monolith_bounds: [f32; 4],
    pub pillar_and_slit: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<BunkerGpuUniforms>() == 256);

impl BunkerGpuUniforms {
    pub fn as_f32_slice(&self) -> &[f32; 64] {
        // SAFETY: BunkerGpuUniforms is #[repr(C, align(16))] with compile-time verified size == 256 bytes (64 f32s).
        unsafe { &*(self as *const Self as *const [f32; 64]) }
    }

    pub fn as_bytes(&self) -> &[u8; 256] {
        // SAFETY: 64 * 4 = 256 initialized bytes with no padding between [f32; 4] fields.
        unsafe { &*(self as *const Self as *const [u8; 256]) }
    }
}

fn safe_f32(v: f64, fallback: f32) -> f32 {
    let f = v as f32;
    if f.is_finite() { f } else { fallback }
}

fn safe_f32_clamped(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

fn safe_rgb4(rgb: [f32; 3], fallback: [f32; 3]) -> [f32; 4] {
    [
        safe_f32_clamped(rgb[0], fallback[0], 0.0, 16.0),
        safe_f32_clamped(rgb[1], fallback[1], 0.0, 16.0),
        safe_f32_clamped(rgb[2], fallback[2], 0.0, 16.0),
        1.0,
    ]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(v, v);
    if len_sq.is_finite() && len_sq > 1e-8 {
        let inv = len_sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        fallback
    }
}

pub(crate) fn kelvin_to_linear_tint(kelvin: f64) -> [f32; 3] {
    let k = safe_f32(kelvin, 5425.0).clamp(2500.0, 10_000.0);
    let t = (k - 5500.0) / 4500.0;
    let r = (1.0 - t * 0.16).clamp(0.75, 1.25);
    let g = (1.0 - t.abs() * 0.04).clamp(0.88, 1.05);
    let b = (1.0 + t * 0.22).clamp(0.70, 1.30);
    [r, g, b]
}

pub fn derive_bunker_uniforms(
    blueprint: &SpaceBlueprint,
    surface: &ControlSurfaceState,
    resonance: &ResonanceInput,
    aspect_ratio: f32,
) -> BunkerGpuUniforms {
    let playhead = resonance.playhead_time_us;
    let evaluated = evaluate_space(blueprint, surface, resonance);
    let elapsed_sec = safe_f32(
        playhead.delta_sec_from(resonance.time_origin_us).max(0.0),
        0.0,
    );

    let fallback_cam = CameraRigSpec::default();
    let cam_spec = if blueprint.cameras.is_empty() {
        &fallback_cam
    } else {
        &blueprint.cameras[surface.active_camera_index.min(blueprint.cameras.len() - 1)]
    };

    let cam_pos = [
        safe_f32(evaluated.camera_pos[0], 0.0),
        safe_f32(evaluated.camera_pos[1], 1.85),
        safe_f32(evaluated.camera_pos[2], 11.5),
    ];
    let cam_target = [
        safe_f32(cam_spec.target[0], 0.0),
        safe_f32(cam_spec.target[1], 1.9),
        safe_f32(cam_spec.target[2], -4.0),
    ];

    let forward = normalize3(sub3(cam_target, cam_pos), [0.0, 0.0, -1.0]);
    let ref_up = if dot3(forward, [0.0, 1.0, 0.0]).abs() > 0.99 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = normalize3(cross3(forward, ref_up), [1.0, 0.0, 0.0]);
    let up = normalize3(cross3(right, forward), [0.0, 1.0, 0.0]);

    let fov_deg = safe_f32(cam_spec.fov, 54.0).clamp(15.0, 130.0);
    let tan_half_fov = (fov_deg.to_radians() * 0.5).tan();
    let aspect = if aspect_ratio.is_finite() && aspect_ratio > 0.1 {
        aspect_ratio.clamp(0.2, 8.0)
    } else {
        16.0 / 9.0
    };

    let ceiling_ent = blueprint
        .entities
        .iter()
        .find(|e| e.bind_slot.as_deref() == Some("ceiling") || e.id == "ceiling-light-grid");
    let grid_spec = ceiling_ent.and_then(|e| e.grid.as_ref());
    let def_palette = GridPaletteSpec::default();
    let palette = grid_spec.map(|g| &g.palette).unwrap_or(&def_palette);

    let grid_width = ceiling_ent
        .map(|e| safe_f32(e.size[0], 18.0).max(2.0))
        .unwrap_or(18.0);
    let ceiling_y = ceiling_ent
        .map(|e| safe_f32(e.pos[1], 4.6).max(1.5))
        .unwrap_or(4.6);
    let grid_depth = ceiling_ent
        .map(|e| safe_f32(e.size[2], 32.0).max(2.0))
        .unwrap_or(32.0);
    let grid_center_z = ceiling_ent
        .map(|e| safe_f32(e.pos[2], -2.0))
        .unwrap_or(-2.0);

    let rows = grid_spec.map(|g| g.rows as f32).unwrap_or(14.0);
    let cols = grid_spec.map(|g| g.cols as f32).unwrap_or(8.0);
    let gap = grid_spec
        .map(|g| safe_f32(g.gap, 0.16).clamp(0.0, 0.45))
        .unwrap_or(0.16);
    let seed = palette.seed as f32;

    let master_dimmer = if surface.blackout {
        0.0
    } else {
        knob_unit(surface, Lpd8Knob::MasterDimmer) as f32
    };

    let eval_ceiling = evaluated
        .entities
        .iter()
        .find(|e| e.id == "ceiling-light-grid");
    let main_hdr_scale = eval_ceiling
        .map(|e| safe_f32(e.hdr_nits / 300.0, 3.0).max(0.0))
        .unwrap_or(3.0);
    let active_grid_ratio = eval_ceiling
        .map(|e| safe_f32(e.active_grid_ratio, 1.0).clamp(0.0, 1.0))
        .unwrap_or(1.0);

    let blend = knob_unit(surface, Lpd8Knob::ResonanceBlend) as f32;
    let rms = safe_f32(resonance.energy_rms, 0.0).clamp(0.0, 1.0);
    let peak = safe_f32(resonance.energy_peak, 0.0).clamp(0.0, 1.0);
    let energy_boost = (rms * 1.2 + peak * 0.45) * blend;

    let cue_scale = match resonance.cue_kind.as_deref() {
        Some("blackout") => 0.08_f32,
        Some("break") => 0.55_f32,
        _ => 1.0_f32,
    };

    let flash_boost = surface
        .last_flash_at
        .map(|at| {
            let raw_age = playhead.delta_sec_from(at);
            if raw_age.is_finite() && raw_age >= 0.0 {
                safe_f32(2.2 * (-raw_age * 5.0).exp(), 0.0)
            } else {
                0.0
            }
        })
        .unwrap_or(0.0);

    let accent_default = DEFAULT_KNOB_VALUES[Lpd8Knob::AccentMix as usize];
    let accent_knob = resolve_channel_value(
        &surface.knobs[Lpd8Knob::AccentMix as usize],
        accent_default,
        accent_default,
        |v| v,
        playhead,
    ) as f32;

    let base_accent_ratio =
        safe_f32_clamped(palette.accent_ratio, def_palette.accent_ratio, 0.0, 0.5);
    let accent_hdr_scale =
        (((accent_knob * 5.2 + energy_boost + flash_boost) * cue_scale) * master_dimmer).max(0.0);
    let effective_accent_ratio = (base_accent_ratio * (accent_knob / 0.70)).clamp(0.0, 0.35);

    let floor_default = DEFAULT_KNOB_VALUES[Lpd8Knob::FloorReflection as usize];
    let floor_knob = resolve_channel_value(
        &surface.knobs[Lpd8Knob::FloorReflection as usize],
        floor_default,
        floor_default,
        |v| v,
        playhead,
    ) as f32;
    let floor_reflectivity = (0.18 + floor_knob * 0.68).clamp(0.05, 0.92);
    let floor_roughness = (0.28 - floor_knob * 0.20).clamp(0.05, 0.35);
    let fog_anisotropy = safe_f32(blueprint.ambient.fog_anisotropy, 0.72).clamp(-0.95, 0.95);

    let backlight_intensity =
        (((0.6 + accent_knob * 1.6 + energy_boost * 0.7 + flash_boost * 0.6) * cue_scale)
            * master_dimmer)
            .max(0.0);

    let tint = kelvin_to_linear_tint(evaluated.color_temperature_kelvin);
    let fog_density = safe_f32(evaluated.fog_density, 0.035).clamp(0.0, 0.35);

    let monolith = blueprint
        .entities
        .iter()
        .find(|e| e.id == "silhouette-monolith");
    let monolith_bounds = if let Some(m) = monolith {
        [
            safe_f32(m.size[0] * 0.5, 1.5),
            safe_f32(m.size[1], 2.1),
            safe_f32(m.size[2] * 0.5, 0.5),
            safe_f32(m.pos[2], -4.5),
        ]
    } else {
        [1.5, 2.1, 0.5, -4.5]
    };

    BunkerGpuUniforms {
        cam_pos_fov: [cam_pos[0], cam_pos[1], cam_pos[2], tan_half_fov],
        cam_right_aspect: [right[0], right[1], right[2], aspect],
        cam_up_time: [up[0], up[1], up[2], elapsed_sec],
        cam_forward_fog: [forward[0], forward[1], forward[2], fog_density],
        grid_dims: [grid_width, ceiling_y, grid_depth, grid_center_z],
        grid_params: [rows, cols, gap, seed],
        light_controls: [
            main_hdr_scale,
            accent_hdr_scale,
            active_grid_ratio,
            effective_accent_ratio,
        ],
        surface_controls: [
            floor_reflectivity,
            floor_roughness,
            fog_anisotropy,
            backlight_intensity,
        ],
        tint_and_dimmer: [tint[0], tint[1], tint[2], master_dimmer],
        main_color_0: safe_rgb4(palette.main_colors[0], def_palette.main_colors[0]),
        main_color_1: safe_rgb4(palette.main_colors[1], def_palette.main_colors[1]),
        accent_color_0: safe_rgb4(palette.accent_colors[0], def_palette.accent_colors[0]),
        accent_color_1: safe_rgb4(palette.accent_colors[1], def_palette.accent_colors[1]),
        accent_color_2: safe_rgb4(palette.accent_colors[2], def_palette.accent_colors[2]),
        monolith_bounds,
        pillar_and_slit: [8.2, 0.45, -14.5, 1.35],
    }
}
