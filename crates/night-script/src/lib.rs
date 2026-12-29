//! `night-script` — `mlua` (`luau` サンドボックス) によるパターン評価＆無停止ホットリロード層。
//! Action: `mem_1ChebH2D32xdtGPfSmxYMm`

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use mlua::chunk::ChunkMode;
use mlua::{Function, Lua, RegistryKey, UserData, UserDataFields, UserDataMethods, Value, VmState};
use night_core::{
    ControlSurfaceState, Lpd8Knob, ResonanceInput, Rgb8, SceneRigState, SpaceBlueprint, TimeUs,
    blend_knob_channel,
};
use thiserror::Error;

const MAX_INTERRUPT_POLLS: usize = 50_000;
const MAX_LUAU_MEMORY_BYTES: usize = 16 * 1024 * 1024;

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

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error("luau error: {0}")]
    Lua(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<mlua::Error> for ScriptError {
    fn from(err: mlua::Error) -> Self {
        Self::Lua(err.to_string())
    }
}

fn clamp_u8(v: f64) -> u8 {
    if v.is_finite() {
        v.round().clamp(0.0, 255.0) as u8
    } else {
        0
    }
}

fn sanitize_f64(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

struct ScriptInput {
    surface: ControlSurfaceState,
    playhead: TimeUs,
    time_sec: f64,
    rows: usize,
    cols: usize,
    energy_rms: f64,
    energy_peak: f64,
    bpm: f64,
    has_bpm: bool,
    cue: String,
    cue_age: f64,
    flash: f64,
}

impl UserData for ScriptInput {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("time", |_, this| Ok(this.time_sec));
        fields.add_field_method_get("rows", |_, this| Ok(this.rows));
        fields.add_field_method_get("cols", |_, this| Ok(this.cols));
        fields.add_field_method_get("energy_rms", |_, this| Ok(this.energy_rms));
        fields.add_field_method_get("energy_peak", |_, this| Ok(this.energy_peak));
        fields.add_field_method_get("bpm", |_, this| Ok(this.bpm));
        fields.add_field_method_get("has_bpm", |_, this| Ok(this.has_bpm));
        fields.add_field_method_get("cue", |_, this| Ok(this.cue.clone()));
        fields.add_field_method_get("cue_age", |_, this| Ok(this.cue_age));
        fields.add_field_method_get("flash", |_, this| Ok(this.flash));
        fields.add_field_method_get("camera", |_, this| Ok(this.surface.active_camera_index + 1));
        fields.add_field_method_get("blackout", |_, this| Ok(this.surface.blackout));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("knob", |_, this, idx: usize| {
            if (1..=8).contains(&idx) {
                Ok(this.surface.effective_knob_unit(ALL_KNOBS[idx - 1]))
            } else {
                Ok(0.0)
            }
        });
        methods.add_method("knob_overridden", |_, this, idx: usize| {
            if (1..=8).contains(&idx) {
                Ok(this.surface.knobs[idx - 1].overridden)
            } else {
                Ok(false)
            }
        });
        methods.add_method(
            "blend_knob",
            |_, this, (idx, auto_val, min_val, max_val): (usize, f64, f64, f64)| {
                if (1..=8).contains(&idx) {
                    Ok(blend_knob_channel(
                        &this.surface,
                        ALL_KNOBS[idx - 1],
                        auto_val,
                        min_val,
                        max_val,
                        this.playhead,
                    ))
                } else {
                    Ok(sanitize_f64(auto_val, 0.0))
                }
            },
        );
    }
}

fn register_rig_type(lua: &Lua) -> Result<(), mlua::Error> {
    lua.register_userdata_type::<SceneRigState>(|reg| {
        reg.add_method_mut("set_cell_mode", |_, this, mix: f32| {
            this.set_cell_mode(mix);
            Ok(())
        });
        reg.add_method_mut(
            "clear_cells",
            |_, this, (r, g, b, mix): (f32, f32, f32, f32)| {
                this.clear_cells([r, g, b], mix);
                Ok(())
            },
        );
        reg.add_method_mut(
            "set_cell",
            |_, this, (row, col, r, g, b, mix): (usize, usize, f32, f32, f32, f32)| {
                if row >= 1 && col >= 1 {
                    this.set_cell(row - 1, col - 1, [r, g, b], mix);
                }
                Ok(())
            },
        );
        reg.add_method_mut("set_main_light", |_, this, scale: f32| {
            if scale.is_finite() {
                this.main_hdr_scale = Some(scale.clamp(0.0, 32.0));
            }
            Ok(())
        });
        reg.add_method_mut("set_accent_light", |_, this, scale: f32| {
            if scale.is_finite() {
                this.accent_hdr_scale = Some(scale.clamp(0.0, 32.0));
            }
            Ok(())
        });
        reg.add_method_mut("set_grid_density", |_, this, ratio: f32| {
            if ratio.is_finite() {
                this.active_grid_ratio = Some(ratio.clamp(0.0, 1.0));
            }
            Ok(())
        });
        reg.add_method_mut("set_accent_ratio", |_, this, ratio: f32| {
            if ratio.is_finite() {
                this.effective_accent_ratio = Some(ratio.clamp(0.0, 1.0));
            }
            Ok(())
        });
        reg.add_method_mut("set_floor_reflection", |_, this, refl: f32| {
            if refl.is_finite() {
                this.floor_reflectivity = Some(refl.clamp(0.02, 0.96));
            }
            Ok(())
        });
        reg.add_method_mut("set_floor_roughness", |_, this, rough: f32| {
            if rough.is_finite() {
                this.floor_roughness = Some(rough.clamp(0.03, 0.50));
            }
            Ok(())
        });
        reg.add_method_mut("set_fog", |_, this, density: f32| {
            if density.is_finite() {
                this.fog_density = Some(density.clamp(0.0, 0.35));
            }
            Ok(())
        });
        reg.add_method_mut("set_backlight", |_, this, inten: f32| {
            if inten.is_finite() {
                this.backlight_intensity = Some(inten.clamp(0.0, 24.0));
            }
            Ok(())
        });
        reg.add_method_mut("set_kelvin", |_, this, kelvin: f64| {
            if kelvin.is_finite() {
                this.kelvin = Some(kelvin.clamp(2500.0, 10_000.0));
            }
            Ok(())
        });
        reg.add_method_mut(
            "set_monolith_offset",
            |_, this, (dx, dy, dz): (f32, f32, f32)| {
                this.set_monolith_offset([dx, dy, dz]);
                Ok(())
            },
        );
        reg.add_method_mut("set_monolith_scale_y", |_, this, scale_y: f32| {
            this.set_monolith_scale_y(scale_y);
            Ok(())
        });
        reg.add_method_mut("set_custom", |_, this, (idx, val): (usize, f32)| {
            if idx >= 1 {
                this.set_custom_param(idx - 1, val);
            }
            Ok(())
        });
        reg.add_method_mut(
            "set_pad_led",
            |_, this, (pad, r, g, b): (usize, f64, f64, f64)| {
                if (1..=8).contains(&pad) {
                    this.pad_leds[pad - 1] = Rgb8::new(clamp_u8(r), clamp_u8(g), clamp_u8(b));
                }
                Ok(())
            },
        );
    })
}

pub struct LuauPatternEngine {
    name: String,
    lua: Lua,
    tick_key: RegistryKey,
    interrupt_steps: Arc<AtomicUsize>,
}

impl LuauPatternEngine {
    pub fn from_source(name: impl Into<String>, source: &str) -> Result<Self, ScriptError> {
        let name = name.into();
        // Reject NUL bytes and pre-v9 control prefixes upfront, and enforce `ChunkMode::Text` ("t")
        // so `luaL_loadbufferenv` / `luaL_isbytecode` also blocks Luau v9..v14 headers (0x09..=0x0E + types_version 1..=3)
        // before any bytes can reach `luau_load`.
        if source.as_bytes().first().is_some_and(|&b| b < b'\t') || source.bytes().any(|b| b == 0) {
            return Err(ScriptError::Lua(
                "binary bytecode chunks are forbidden in sandbox".to_string(),
            ));
        }

        let lua = Lua::new();
        lua.set_memory_limit(MAX_LUAU_MEMORY_BYTES)?;
        register_rig_type(&lua)?;

        let interrupt_steps = Arc::new(AtomicUsize::new(0));
        let steps_cb = Arc::clone(&interrupt_steps);
        lua.set_interrupt(move |_lua| {
            if steps_cb.fetch_add(1, Ordering::Relaxed) > MAX_INTERRUPT_POLLS {
                Err(mlua::Error::RuntimeError(
                    "luau instruction budget exceeded (infinite loop guard)".to_string(),
                ))
            } else {
                Ok(VmState::Continue)
            }
        });

        let globals = lua.globals();
        globals.set("require", Value::Nil)?;
        globals.set("loadstring", Value::Nil)?;
        globals.set("collectgarbage", Value::Nil)?;
        lua.sandbox(true)?;
        interrupt_steps.store(0, Ordering::Relaxed);
        lua.load(source)
            .set_name(format!("={name}"))
            .set_mode(ChunkMode::Text)
            .exec()?;

        let tick_fn: Function = lua.globals().get("tick").map_err(|_| {
            ScriptError::Lua(format!(
                "pattern '{name}' must define global `function tick(inp, rig)`"
            ))
        })?;
        let tick_key = lua.create_registry_value(tick_fn)?;

        Ok(Self {
            name,
            lua,
            tick_key,
            interrupt_steps,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn evaluate_into(
        &mut self,
        surface: &ControlSurfaceState,
        resonance: &ResonanceInput,
        rig: &mut SceneRigState,
    ) -> Result<(), ScriptError> {
        let playhead = resonance.playhead_time_us;
        let time_sec = sanitize_f64(
            playhead.delta_sec_from(resonance.time_origin_us).max(0.0),
            0.0,
        );
        let energy_rms = sanitize_f64(resonance.energy_rms, 0.0).clamp(0.0, 1.0);
        let energy_peak = sanitize_f64(resonance.energy_peak, 0.0).clamp(0.0, 1.0);
        let valid_bpm = resonance
            .pulse_bpm
            .filter(|b| b.is_finite() && (1.0..=1_000.0).contains(b));
        let cue_age = resonance
            .cue_at_time_us
            .map(|at| {
                let d = playhead.delta_sec_from(at);
                if d.is_finite() && d >= 0.0 { d } else { 999.0 }
            })
            .unwrap_or(999.0);

        let flash = surface
            .last_flash_at
            .map(|at| {
                let d = playhead.delta_sec_from(at);
                if d.is_finite() && d >= 0.0 {
                    (-d * 5.0).exp().clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);

        let inp = ScriptInput {
            surface: surface.clone(),
            playhead,
            time_sec,
            rows: rig.grid_rows,
            cols: rig.grid_cols,
            energy_rms,
            energy_peak,
            bpm: valid_bpm.unwrap_or(120.0),
            has_bpm: valid_bpm.is_some(),
            cue: resonance.cue_kind.clone().unwrap_or_default(),
            cue_age,
            flash,
        };

        self.interrupt_steps.store(0, Ordering::Relaxed);
        let tick_fn: Function = self.lua.registry_value(&self.tick_key)?;
        self.lua.scope(|scope| {
            let inp_ud = scope.create_userdata_ref(&inp)?;
            let rig_ud = scope.create_any_userdata_ref_mut(rig)?;
            tick_fn.call::<()>((inp_ud, rig_ud))
        })?;

        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn is_regular_nonsymlink_luau(path: &Path) -> bool {
    is_luau_path(path)
        && std::fs::symlink_metadata(path)
            .is_ok_and(|m| m.file_type().is_file() && !m.file_type().is_symlink())
}

fn read_file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return None;
    }
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

fn is_luau_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("luau") || ext.eq_ignore_ascii_case("lua"))
}

fn stem_display_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pattern")
        .to_string()
}

struct PatternSlot {
    name: String,
    path: PathBuf,
    stamp: Option<FileStamp>,
    engine: Option<LuauPatternEngine>,
}

pub struct PatternBank {
    dir: Option<PathBuf>,
    slots: Vec<PatternSlot>,
    active_index: Option<usize>,
    last_error: Option<String>,
}

impl PatternBank {
    pub fn empty() -> Self {
        Self {
            dir: None,
            slots: Vec::new(),
            active_index: None,
            last_error: None,
        }
    }

    pub fn load_dir(dir: &Path) -> Result<Self, ScriptError> {
        if !dir.exists() {
            return Ok(Self {
                dir: Some(dir.to_path_buf()),
                slots: Vec::new(),
                active_index: None,
                last_error: None,
            });
        }

        let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| is_regular_nonsymlink_luau(p))
            .collect();
        paths.sort();

        let mut slots = Vec::with_capacity(paths.len());
        let mut last_error = None;

        for path in paths {
            let name = stem_display_name(&path);
            let stamp = read_file_stamp(&path);
            match std::fs::read_to_string(&path)
                .map_err(ScriptError::from)
                .and_then(|src| LuauPatternEngine::from_source(&name, &src))
            {
                Ok(engine) => slots.push(PatternSlot {
                    name,
                    path,
                    stamp,
                    engine: Some(engine),
                }),
                Err(err) => {
                    last_error = Some(err.to_string());
                    slots.push(PatternSlot {
                        name,
                        path,
                        stamp,
                        engine: None,
                    });
                }
            }
        }

        let active_index = if slots.is_empty() { None } else { Some(0) };
        Ok(Self {
            dir: Some(dir.to_path_buf()),
            slots,
            active_index,
            last_error,
        })
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn active_name(&self) -> &str {
        match self.active_index.and_then(|i| self.slots.get(i)) {
            Some(slot) => &slot.name,
            None => "off",
        }
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active_index
    }

    pub fn select_index(&mut self, idx: Option<usize>) -> bool {
        match idx {
            None => {
                self.active_index = None;
                self.last_error = None;
                true
            }
            Some(i) if i < self.slots.len() => {
                self.active_index = Some(i);
                self.last_error = None;
                true
            }
            Some(_) => false,
        }
    }

    pub fn from_named_sources(sources: &[(&str, &str)]) -> Self {
        let mut slots = Vec::with_capacity(sources.len());
        let mut last_error = None;
        for &(name, src) in sources {
            match LuauPatternEngine::from_source(name, src) {
                Ok(engine) => slots.push(PatternSlot {
                    name: name.to_string(),
                    path: PathBuf::new(),
                    stamp: None,
                    engine: Some(engine),
                }),
                Err(err) => {
                    last_error = Some(err.to_string());
                    slots.push(PatternSlot {
                        name: name.to_string(),
                        path: PathBuf::new(),
                        stamp: None,
                        engine: None,
                    });
                }
            }
        }
        let active_index = if slots.is_empty() { None } else { Some(0) };
        Self {
            dir: None,
            slots,
            active_index,
            last_error,
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn select_by_query(&mut self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q == "off" || q == "none" {
            self.active_index = None;
            return true;
        }
        if let Some(pos) = self
            .slots
            .iter()
            .position(|s| s.name.to_ascii_lowercase().contains(&q))
        {
            self.active_index = Some(pos);
            self.last_error = None;
            return true;
        }
        false
    }

    pub fn next_pattern(&mut self) {
        if self.slots.is_empty() {
            self.active_index = None;
            return;
        }
        self.active_index = match self.active_index {
            Some(idx) => Some((idx + 1) % self.slots.len()),
            None => Some(0),
        };
        self.last_error = None;
    }

    pub fn prev_pattern(&mut self) {
        if self.slots.is_empty() {
            self.active_index = None;
            return;
        }
        self.active_index = match self.active_index {
            Some(0) | None => Some(self.slots.len() - 1),
            Some(idx) => Some(idx - 1),
        };
        self.last_error = None;
    }

    pub fn set_bypass(&mut self) {
        self.active_index = None;
        self.last_error = None;
    }

    /// Checks pattern directory & file timestamps; hot-reloads modified or newly added `.luau` scripts
    /// without interrupting the currently running engine if a newly saved edit has a syntax error.
    pub fn poll_hot_reload(&mut self) -> bool {
        let mut reloaded_any = false;

        // 1. Discover any newly dropped `.luau` files in `dir`
        if let Some(dir) = &self.dir
            && let Ok(entries) = std::fs::read_dir(dir)
        {
            let known: BTreeSet<PathBuf> = self.slots.iter().map(|s| s.path.clone()).collect();
            let mut new_paths: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|entry| entry.path()))
                .filter(|p| is_regular_nonsymlink_luau(p) && !known.contains(p))
                .collect();
            new_paths.sort();
            for path in new_paths {
                let name = stem_display_name(&path);
                let stamp = read_file_stamp(&path);
                match std::fs::read_to_string(&path)
                    .map_err(ScriptError::from)
                    .and_then(|src| LuauPatternEngine::from_source(&name, &src))
                {
                    Ok(engine) => {
                        self.slots.push(PatternSlot {
                            name,
                            path,
                            stamp,
                            engine: Some(engine),
                        });
                        if self.active_index.is_none() {
                            self.active_index = Some(self.slots.len() - 1);
                        }
                        self.last_error = None;
                        reloaded_any = true;
                    }
                    Err(err) => {
                        self.last_error = Some(err.to_string());
                        self.slots.push(PatternSlot {
                            name,
                            path,
                            stamp,
                            engine: None,
                        });
                    }
                }
            }
        }

        // 2. Reload modified files
        for slot in &mut self.slots {
            let current_stamp = read_file_stamp(&slot.path);
            if current_stamp.is_some() && current_stamp != slot.stamp {
                slot.stamp = current_stamp;
                match std::fs::read_to_string(&slot.path)
                    .map_err(ScriptError::from)
                    .and_then(|src| LuauPatternEngine::from_source(&slot.name, &src))
                {
                    Ok(new_engine) => {
                        slot.engine = Some(new_engine);
                        self.last_error = None;
                        reloaded_any = true;
                    }
                    Err(err) => {
                        // Keep previous `slot.engine` alive so live output never drops!
                        self.last_error = Some(err.to_string());
                    }
                }
            }
        }

        reloaded_any
    }

    pub fn evaluate_frame(
        &mut self,
        blueprint: &SpaceBlueprint,
        surface: &ControlSurfaceState,
        resonance: &ResonanceInput,
    ) -> SceneRigState {
        let mut rig = SceneRigState::from_baseline(blueprint, surface, resonance);
        let Some(idx) = self.active_index else {
            return rig;
        };
        let Some(slot) = self.slots.get_mut(idx) else {
            return rig;
        };
        let Some(engine) = slot.engine.as_mut() else {
            return rig;
        };

        let backup = rig.clone();
        if let Err(err) = engine.evaluate_into(surface, resonance, &mut rig) {
            self.last_error = Some(err.to_string());
            return backup;
        }
        rig
    }
}
