//! 固定長配線盤 `SceneRigState` と GPU 第 2 定数バッファ `BunkerRigGpuBuffer`（`2,816 bytes`）。
//! Action: `mem_1ChebH2D32xdtGPfSmxYMm`

use crate::blueprint::SpaceBlueprint;
use crate::eval::{ResonanceInput, TimeUs, knob_unit, resolve_channel_value};
use crate::lpd8_midi::{Rgb8, derive_logical_pad_colors};
use crate::surface::{ControlSurfaceState, DEFAULT_KNOB_VALUES, Lpd8Knob};
use crate::uniforms::{BunkerGpuUniforms, derive_bunker_uniforms, kelvin_to_linear_tint};

pub const MAX_GRID_CELLS: usize = 168;
pub const CUSTOM_PARAM_COUNT: usize = 24;
pub const RIG_GPU_BUFFER_BYTES: usize = 2816;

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

        let mut rig_buf = BunkerRigGpuBuffer::zeroed();
        let active_cells = (self.grid_rows * self.grid_cols).min(MAX_GRID_CELLS);
        let cell_mode = clean_f32(self.cell_mode_mix, 0.0, 0.0, 1.0);
        let flash_w = (flash_boost / 2.2).clamp(0.0, 1.0);
        let mut cell_power_sum = 0.0_f32;
        for (i, src) in self.cells.iter().enumerate() {
            let base_w = clean_f32(src[3], 0.0, 0.0, 1.0);
            let apply_flash = i < active_cells && (base_w > 0.001 || cell_mode > 0.001);
            let add_flash = if apply_flash { flash_boost * 1.4 } else { 0.0 };
            let r = (clean_f32(src[0], 0.0, 0.0, 32.0) + add_flash).min(32.0) * master_dimmer;
            let g = (clean_f32(src[1], 0.0, 0.0, 32.0) + add_flash).min(32.0) * master_dimmer;
            let b = (clean_f32(src[2], 0.0, 0.0, 32.0) + add_flash).min(32.0) * master_dimmer;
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
