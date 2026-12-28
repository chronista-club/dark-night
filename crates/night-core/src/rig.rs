//! 固定長配線盤 `SceneRigState` と GPU 第 2 定数バッファ `BunkerRigGpuBuffer`（`2,816 bytes`）。
//! Action: `mem_1ChebH2D32xdtGPfSmxYMm`

use crate::blueprint::SpaceBlueprint;
use crate::eval::{ResonanceInput, TimeUs, knob_unit, resolve_channel_value};
use crate::lpd8_midi::{Rgb8, derive_logical_pad_colors};
use crate::surface::{
    ControlSurfaceState, DEFAULT_KNOB_VALUES, Lpd8Knob, pitch_tension_color_bias,
    pitch_tension_scale,
};
use crate::uniforms::{BunkerGpuUniforms, derive_bunker_uniforms, kelvin_to_linear_tint};

pub const MAX_GRID_CELLS: usize = 168;
pub const CUSTOM_PARAM_COUNT: usize = 24;
pub const RIG_GPU_BUFFER_BYTES: usize = 2816;
pub const CEILING_OVERVIEW_ROWS: usize = 14;
pub const CEILING_OVERVIEW_COLS: usize = 8;
pub const CEILING_OVERVIEW_CELLS: usize = CEILING_OVERVIEW_ROWS * CEILING_OVERVIEW_COLS;
pub const CEILING_OVERVIEW_RGB_BYTES: usize = CEILING_OVERVIEW_CELLS * 3;

/// Slang `ConstantBuffer<BunkerRigBuffer>` (`[[buffer(1)]]`) と 1:1 対応する 2,816-byte (`[f32; 4]` × 176) 構造体。
/// Metal の `setFragmentBytes` インライン上限 (`4,096 bytes`) に収まるためヒープ確保・MTLBuffer 管理不要。
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BunkerRigGpuBuffer {
    /// `x`: monolith X offset, `y`: monolith Y offset, `z`: cell avg power boost, `w`: global cell mode mix (`0..=1`)
    pub rig_meta: [f32; 4],
    /// `x`: monolith Z offset, `y`: monolith height scale delta (`0.0` => `1.0x`), `zw`: reserved
    pub monolith_extra: [f32; 4],
    /// 24 custom shader floats (`float4` × 6)
    pub custom_params: [[f32; 4]; 6],
    /// Per-panel override (`xyz` = linear RGB HDR emission, `w` = blend weight `0..=1`)
    pub grid_cells: [[f32; 4]; MAX_GRID_CELLS],
}

const _: () = assert!(std::mem::size_of::<BunkerRigGpuBuffer>() == RIG_GPU_BUFFER_BYTES);
const _: () = assert!(RIG_GPU_BUFFER_BYTES <= 4096);

impl Default for BunkerRigGpuBuffer {
    fn default() -> Self {
        Self::zeroed()
    }
}

impl BunkerRigGpuBuffer {
    pub const fn zeroed() -> Self {
        Self {
            rig_meta: [0.0; 4],
            monolith_extra: [0.0; 4],
            custom_params: [[0.0; 4]; 6],
            grid_cells: [[0.0; 4]; MAX_GRID_CELLS],
        }
    }

    pub fn as_f32_slice(&self) -> &[f32; 704] {
        // SAFETY: BunkerRigGpuBuffer is #[repr(C, align(16))] with compile-time verified size == 2816 bytes (704 f32s).
        unsafe { &*(self as *const Self as *const [f32; 704]) }
    }

    pub fn as_bytes(&self) -> &[u8; RIG_GPU_BUFFER_BYTES] {
        // SAFETY: 704 * 4 = 2816 initialized bytes with no padding between [f32; 4] fields.
        unsafe { &*(self as *const Self as *const [u8; RIG_GPU_BUFFER_BYTES]) }
    }
}

fn clean_f32(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

/// スクリプトの自動演出値 `auto_val` と物理 LPD8 ノブ操作（および `P8` 解除時の 0.35s 指数補間）を融合する純粋関数。
pub fn blend_knob_channel(
    surface: &ControlSurfaceState,
    knob: Lpd8Knob,
    auto_val: f64,
    manual_min: f64,
    manual_max: f64,
    playhead: TimeUs,
) -> f64 {
    let idx = knob as usize;
    let safe_auto = if auto_val.is_finite() { auto_val } else { 0.0 };
    let lo = if manual_min.is_finite() {
        manual_min
    } else {
        0.0
    };
    let hi = if manual_max.is_finite() {
        manual_max
    } else {
        1.0
    };
    resolve_channel_value(
        &surface.knobs[idx],
        DEFAULT_KNOB_VALUES[idx],
        safe_auto,
        |unit| lo + (hi - lo) * unit,
        playhead,
    )
}

/// `night-script` (Luau) が毎フレーム 0 アロケーションでインプレース書き換えする固定長配線盤。
#[derive(Clone, Debug)]
pub struct SceneRigState {
    pub grid_rows: usize,
    pub grid_cols: usize,
    pub main_hdr_scale: Option<f32>,
    pub accent_hdr_scale: Option<f32>,
    pub active_grid_ratio: Option<f32>,
    pub effective_accent_ratio: Option<f32>,
    pub floor_reflectivity: Option<f32>,
    pub floor_roughness: Option<f32>,
    pub fog_density: Option<f32>,
    pub backlight_intensity: Option<f32>,
    pub kelvin: Option<f64>,
    pub monolith_offset: [f32; 3],
    pub monolith_scale_y: f32,
    pub cell_mode_mix: f32,
    pub cells: [[f32; 4]; MAX_GRID_CELLS],
    pub custom_params: [f32; CUSTOM_PARAM_COUNT],
    pub pad_leds: [Rgb8; 8],
}

impl SceneRigState {
    pub fn from_baseline(
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
        _resonance: &ResonanceInput,
    ) -> Self {
        let ceiling_ent = blueprint
            .entities
            .iter()
            .find(|e| e.bind_slot.as_deref() == Some("ceiling") || e.id == "ceiling-light-grid");
        let grid_spec = ceiling_ent.and_then(|e| e.grid.as_ref());
        let rows = grid_spec.map(|g| (g.rows as usize).max(1)).unwrap_or(14);
        let cols = grid_spec.map(|g| (g.cols as usize).max(1)).unwrap_or(8);

        Self {
            grid_rows: rows,
            grid_cols: cols,
            main_hdr_scale: None,
            accent_hdr_scale: None,
            active_grid_ratio: None,
            effective_accent_ratio: None,
            floor_reflectivity: None,
            floor_roughness: None,
            fog_density: None,
            backlight_intensity: None,
            kelvin: None,
            monolith_offset: [0.0; 3],
            monolith_scale_y: 1.0,
            cell_mode_mix: 0.0,
            cells: [[0.0; 4]; MAX_GRID_CELLS],
            custom_params: [0.0; CUSTOM_PARAM_COUNT],
            pad_leds: derive_logical_pad_colors(surface),
        }
    }

    pub fn set_cell_mode(&mut self, mix: f32) {
        self.cell_mode_mix = clean_f32(mix, 0.0, 0.0, 1.0);
    }

    pub fn clear_cells(&mut self, rgb: [f32; 3], mix: f32) {
        let r = clean_f32(rgb[0], 0.0, 0.0, 32.0);
        let g = clean_f32(rgb[1], 0.0, 0.0, 32.0);
        let b = clean_f32(rgb[2], 0.0, 0.0, 32.0);
        let w = clean_f32(mix, 0.0, 0.0, 1.0);
        let total = (self.grid_rows * self.grid_cols).min(MAX_GRID_CELLS);
        for slot in self.cells.iter_mut().take(total) {
            *slot = [r, g, b, w];
        }
    }

    pub fn set_cell(&mut self, row: usize, col: usize, rgb: [f32; 3], mix: f32) {
        if row >= self.grid_rows || col >= self.grid_cols {
            return;
        }
        let idx = row * self.grid_cols + col;
        if idx >= MAX_GRID_CELLS {
            return;
        }
        self.cells[idx] = [
            clean_f32(rgb[0], 0.0, 0.0, 32.0),
            clean_f32(rgb[1], 0.0, 0.0, 32.0),
            clean_f32(rgb[2], 0.0, 0.0, 32.0),
            clean_f32(mix, 0.0, 0.0, 1.0),
        ];
    }

    pub fn set_monolith_offset(&mut self, offset: [f32; 3]) {
        self.monolith_offset = [
            clean_f32(offset[0], 0.0, -12.0, 12.0),
            clean_f32(offset[1], 0.0, -2.0, 4.0),
            clean_f32(offset[2], 0.0, -12.0, 12.0),
        ];
    }

    pub fn set_monolith_scale_y(&mut self, scale_y: f32) {
        self.monolith_scale_y = clean_f32(scale_y, 1.0, 0.1, 3.0);
    }

    pub fn set_custom_param(&mut self, index: usize, value: f32) {
        if index < CUSTOM_PARAM_COUNT {
            self.custom_params[index] = clean_f32(value, 0.0, -1_000.0, 1_000.0);
        }
    }

    pub fn to_gpu_buffers(
        &self,
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
        resonance: &ResonanceInput,
        aspect_ratio: f32,
    ) -> (BunkerGpuUniforms, BunkerRigGpuBuffer) {
        let mut u = derive_bunker_uniforms(blueprint, surface, resonance, aspect_ratio);
        let master_dimmer = if surface.blackout {
            0.0
        } else {
            knob_unit(surface, Lpd8Knob::MasterDimmer) as f32
        };
        let flash_boost = surface
            .last_flash_at
            .map(|at| {
                let raw_age = resonance.playhead_time_us.delta_sec_from(at);
                if raw_age.is_finite() && raw_age >= 0.0 {
                    clean_f32((2.2 * (-raw_age * 5.0).exp()) as f32, 0.0, 0.0, 4.0)
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);

        if let Some(v) = self.main_hdr_scale {
            u.light_controls[0] =
                (clean_f32(v, u.light_controls[0], 0.0, 32.0) + flash_boost * 1.6).min(32.0)
                    * master_dimmer;
        }
        if let Some(v) = self.accent_hdr_scale {
            u.light_controls[1] = (clean_f32(v, u.light_controls[1], 0.0, 32.0) + flash_boost)
                .min(32.0)
                * master_dimmer;
        }
        if let Some(v) = self.active_grid_ratio {
            u.light_controls[2] = clean_f32(v, u.light_controls[2], 0.0, 1.0);
        }
        if let Some(v) = self.effective_accent_ratio {
            u.light_controls[3] = clean_f32(v, u.light_controls[3], 0.0, 1.0);
        }
        if let Some(refl) = self.floor_reflectivity {
            let r = clean_f32(refl, u.surface_controls[0], 0.02, 0.96);
            u.surface_controls[0] = r;
            if self.floor_roughness.is_none() {
                u.surface_controls[1] = (0.30 - r * 0.24).clamp(0.04, 0.35);
            }
        }
        if let Some(rough) = self.floor_roughness {
            u.surface_controls[1] = clean_f32(rough, u.surface_controls[1], 0.03, 0.50);
        }
        if let Some(fog) = self.fog_density {
            u.cam_forward_fog[3] = clean_f32(fog, u.cam_forward_fog[3], 0.0, 0.35);
        }
        if let Some(back) = self.backlight_intensity {
            u.surface_controls[3] =
                (clean_f32(back, u.surface_controls[3], 0.0, 24.0) + flash_boost * 0.6).min(24.0)
                    * master_dimmer;
        }
        if let Some(k) = self.kelvin {
            let tint = kelvin_to_linear_tint(k);
            u.tint_and_dimmer[0] = tint[0];
            u.tint_and_dimmer[1] = tint[1];
            u.tint_and_dimmer[2] = tint[2];
        }

        // Pitch タッチストリップ (案1: 光のテンション・ベンド — 元のノブ設定値を汚さない一時スウェル/ダッキング & 色温度シフト)
        let tension_scale = pitch_tension_scale(surface.pitch_bend) as f32;
        let tension_lift = if surface.pitch_bend.is_finite() && surface.pitch_bend > 0.0 {
            (surface.pitch_bend.clamp(0.0, 1.0) as f32) * 0.55 * master_dimmer
        } else {
            0.0
        };
        let color_bias = pitch_tension_color_bias(surface.pitch_bend);
        u.light_controls[0] = (u.light_controls[0] * tension_scale + tension_lift).clamp(0.0, 32.0);
        u.light_controls[1] =
            (u.light_controls[1] * tension_scale + tension_lift * 0.8).clamp(0.0, 32.0);
        u.surface_controls[3] =
            (u.surface_controls[3] * tension_scale + tension_lift * 0.4).clamp(0.0, 24.0);
        u.tint_and_dimmer[0] = (u.tint_and_dimmer[0] * color_bias[0]).clamp(0.2, 2.0);
        u.tint_and_dimmer[1] = (u.tint_and_dimmer[1] * color_bias[1]).clamp(0.2, 2.0);
        u.tint_and_dimmer[2] = (u.tint_and_dimmer[2] * color_bias[2]).clamp(0.2, 2.0);

        let mut rig_buf = BunkerRigGpuBuffer::zeroed();
        let active_cells = (self.grid_rows * self.grid_cols).min(MAX_GRID_CELLS);
        let cell_mode = clean_f32(self.cell_mode_mix, 0.0, 0.0, 1.0);
        let flash_w = (flash_boost / 2.2).clamp(0.0, 1.0);
        let mut cell_power_sum = 0.0_f32;
        for (i, src) in self.cells.iter().enumerate() {
            let base_w = clean_f32(src[3], 0.0, 0.0, 1.0);
            let apply_flash = i < active_cells && (base_w > 0.001 || cell_mode > 0.001);
            let add_flash = if apply_flash { flash_boost * 1.4 } else { 0.0 };
            let add_lift = if apply_flash { tension_lift } else { 0.0 };
            let r = ((clean_f32(src[0], 0.0, 0.0, 32.0) * tension_scale + add_flash).min(32.0)
                * master_dimmer
                + add_lift)
                .min(32.0);
            let g = ((clean_f32(src[1], 0.0, 0.0, 32.0) * tension_scale + add_flash).min(32.0)
                * master_dimmer
                + add_lift)
                .min(32.0);
            let b = ((clean_f32(src[2], 0.0, 0.0, 32.0) * tension_scale + add_flash).min(32.0)
                * master_dimmer
                + add_lift)
                .min(32.0);
            let w = if apply_flash {
                base_w.max(flash_w)
            } else {
                base_w
            };
            rig_buf.grid_cells[i] = [r, g, b, w];
            if i < active_cells {
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                cell_power_sum += luma * w;
            }
        }
        let avg_cell_power = if active_cells > 0 {
            (cell_power_sum / (active_cells as f32)).clamp(0.0, 16.0)
        } else {
            0.0
        };

        rig_buf.rig_meta = [
            clean_f32(self.monolith_offset[0], 0.0, -12.0, 12.0),
            clean_f32(self.monolith_offset[1], 0.0, -2.0, 4.0),
            avg_cell_power,
            clean_f32(self.cell_mode_mix, 0.0, 0.0, 1.0),
        ];
        rig_buf.monolith_extra = [
            clean_f32(self.monolith_offset[2], 0.0, -12.0, 12.0),
            clean_f32(self.monolith_scale_y - 1.0, 0.0, -0.9, 2.0),
            0.0,
            0.0,
        ];

        for (vec_idx, slot) in rig_buf.custom_params.iter_mut().enumerate() {
            let base = vec_idx * 4;
            *slot = [
                clean_f32(self.custom_params[base], 0.0, -1_000.0, 1_000.0),
                clean_f32(self.custom_params[base + 1], 0.0, -1_000.0, 1_000.0),
                clean_f32(self.custom_params[base + 2], 0.0, -1_000.0, 1_000.0),
                clean_f32(self.custom_params[base + 3], 0.0, -1_000.0, 1_000.0),
            ];
        }

        (u, rig_buf)
    }
}

fn hdr_linear_to_srgb_u8(linear: f32) -> u8 {
    if !linear.is_finite() || linear <= 1e-4 {
        return 0;
    }
    let compressed = linear / (3.2 + linear);
    let srgb = compressed.clamp(0.0, 1.0).powf(1.0 / 2.2);
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

fn shader_pcg_hash(v: u32) -> u32 {
    let state = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let shift = (state >> 28).wrapping_add(4);
    let word = ((state >> shift) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

fn shader_hash01(a: u32, b: u32, seed: u32) -> f32 {
    let h = shader_pcg_hash(
        a.wrapping_mul(374_761_393)
            .wrapping_add(b.wrapping_mul(668_265_263))
            .wrapping_add(seed.wrapping_mul(2_246_822_519)),
    );
    ((h & 0x00ff_ffff) as f32) / ((0x0100_0000_u32) as f32)
}

fn shader_smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 案β `Compose` 上部の空間俯瞰ストリップ向けに、`shaders/bunker_scene.slang` (`evalCeilingGrid`) と同じ合成式で
/// `14 × 8 = 112` 天井リグのトーンマップ済み sRGB (`[u8; 336]`) を純粋導出する。
pub fn derive_ceiling_overview_srgb_112(
    blueprint: &SpaceBlueprint,
    surface: &ControlSurfaceState,
    rig: &SceneRigState,
    resonance: &ResonanceInput,
) -> [u8; CEILING_OVERVIEW_RGB_BYTES] {
    if surface.blackout {
        return [0u8; CEILING_OVERVIEW_RGB_BYTES];
    }
    let (u, rig_buf) = rig.to_gpu_buffers(blueprint, surface, resonance, 16.0 / 9.0);
    let dimmer = clean_f32(u.tint_and_dimmer[3], 0.0, 0.0, 1.0);
    if dimmer <= 1e-4 {
        return [0u8; CEILING_OVERVIEW_RGB_BYTES];
    }

    let tint = [
        clean_f32(u.tint_and_dimmer[0], 1.0, 0.2, 2.0),
        clean_f32(u.tint_and_dimmer[1], 1.0, 0.2, 2.0),
        clean_f32(u.tint_and_dimmer[2], 1.0, 0.2, 2.0),
    ];
    // NOTE: u.light_controls[0] (`main_hdr`) と u.light_controls[1] (`accent_hdr`) は
    // `derive_bunker_uniforms` / `to_gpu_buffers` 側で既に `master_dimmer` 適用済みのため二重乗算しない。
    let main_hdr = clean_f32(u.light_controls[0], 0.0, 0.0, 32.0);
    let accent_hdr = clean_f32(u.light_controls[1], 0.0, 0.0, 32.0);
    let density = clean_f32(u.light_controls[2], 0.0, 0.0, 1.0);
    let accent_ratio = clean_f32(u.light_controls[3], 0.0, 0.0, 1.0);
    let cell_mode = clean_f32(rig_buf.rig_meta[3], 0.0, 0.0, 1.0);
    let seed = clean_f32(u.grid_params[3], 0.0, 0.0, 4_294_967_000.0) as u32;
    let elapsed_sec = clean_f32(u.cam_up_time[3], 0.0, -1_000_000.0, 1_000_000.0);
    let cols_f = CEILING_OVERVIEW_COLS as f32;

    let mut out = [0u8; CEILING_OVERVIEW_RGB_BYTES];
    for (idx, &cell) in rig_buf
        .grid_cells
        .iter()
        .enumerate()
        .take(CEILING_OVERVIEW_CELLS)
    {
        let row = (idx / CEILING_OVERVIEW_COLS) as u32;
        let col = (idx % CEILING_OVERVIEW_COLS) as u32;

        let h_active = shader_hash01(col + 11, row + 29, seed ^ 0x9e37);
        let center_weight = 1.0 - (((col as f32 + 0.5) / cols_f) * 2.0 - 1.0).abs() * 0.35;
        let active_threshold = density * (0.75 + 0.25 * center_weight);

        let proc_rgb = if h_active > active_threshold {
            [0.004 * dimmer, 0.005 * dimmer, 0.008 * dimmer]
        } else {
            let h_role = shader_hash01(col, row, seed);
            let h_sub = shader_hash01(col + 101, row + 211, seed.wrapping_add(7));
            let h_var = shader_hash01(col + 313, row + 419, seed.wrapping_add(19));

            if h_role < accent_ratio {
                let acc = if h_sub < 0.38 {
                    u.accent_color_0
                } else if h_sub < 0.74 {
                    u.accent_color_1
                } else {
                    u.accent_color_2
                };
                let pulse = 0.94 + 0.06 * (elapsed_sec * 1.7 + h_var * std::f32::consts::TAU).sin();
                [
                    acc[0] * accent_hdr * pulse,
                    acc[1] * accent_hdr * pulse,
                    acc[2] * accent_hdr * pulse,
                ]
            } else {
                let tone_mix = shader_smoothstep(0.20, 0.80, h_sub);
                let variation = 0.90 + 0.20 * h_var;
                [
                    (u.main_color_0[0] * (1.0 - tone_mix) + u.main_color_1[0] * tone_mix)
                        * main_hdr
                        * variation,
                    (u.main_color_0[1] * (1.0 - tone_mix) + u.main_color_1[1] * tone_mix)
                        * main_hdr
                        * variation,
                    (u.main_color_0[2] * (1.0 - tone_mix) + u.main_color_1[2] * tone_mix)
                        * main_hdr
                        * variation,
                ]
            }
        };

        // Exact shaders/bunker_scene.slang:155-163 blend:
        // panelLinear = lerp(proceduralLinear * (1.0 - globalCellMode), cell.xyz, clamp(cell.w, 0, 1))
        let cell_mix = clean_f32(cell[3], 0.0, 0.0, 1.0);
        let base_r = proc_rgb[0] * (1.0 - cell_mode);
        let base_g = proc_rgb[1] * (1.0 - cell_mode);
        let base_b = proc_rgb[2] * (1.0 - cell_mode);
        let lin_r = (base_r * (1.0 - cell_mix) + cell[0] * cell_mix) * tint[0];
        let lin_g = (base_g * (1.0 - cell_mix) + cell[1] * cell_mix) * tint[1];
        let lin_b = (base_b * (1.0 - cell_mix) + cell[2] * cell_mix) * tint[2];

        let base = idx * 3;
        out[base] = hdr_linear_to_srgb_u8(lin_r);
        out[base + 1] = hdr_linear_to_srgb_u8(lin_g);
        out[base + 2] = hdr_linear_to_srgb_u8(lin_b);
    }
    out
}
