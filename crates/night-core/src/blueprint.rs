//! `SpaceBlueprint` KDL パーサ（`floor-burst` `.club` 構文と上位互換）。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`

use club_kdl::{Document, Node, Value};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BlueprintError {
    #[error("KDL parse error: {0}")]
    KdlParse(String),
    #[error("missing root 'club' node in blueprint")]
    MissingClubRoot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AmbientSpec {
    pub color: String,
    pub fog_density: f64,
    pub fog_anisotropy: f64,
}

impl Default for AmbientSpec {
    fn default() -> Self {
        Self {
            color: "#020305".to_string(),
            fog_density: 0.03,
            fog_anisotropy: 0.65,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraRigSpec {
    pub id: String,
    pub pos: [f64; 3],
    pub target: [f64; 3],
    pub fov: f64,
    pub orbit_speed: f64,
}

impl Default for CameraRigSpec {
    fn default() -> Self {
        Self {
            id: "wide".to_string(),
            pos: [0.0, 2.2, 12.0],
            target: [0.0, 2.0, -4.0],
            fov: 52.0,
            orbit_speed: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridPaletteSpec {
    pub main_colors: [[f32; 3]; 2],
    pub accent_colors: [[f32; 3]; 3],
    pub accent_ratio: f32,
    pub seed: u32,
}

impl Default for GridPaletteSpec {
    fn default() -> Self {
        Self {
            main_colors: [[0.91, 0.94, 1.0], [0.48, 0.65, 1.0]],
            accent_colors: [[1.0, 0.35, 0.03], [0.03, 0.79, 1.0], [1.0, 0.04, 0.11]],
            accent_ratio: 0.10,
            seed: 42,
        }
    }
}

fn srgb_channel_to_linear(c: u8) -> f32 {
    let s = (c as f32) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub fn parse_hex_srgb_to_linear(hex: &str) -> Option<[f32; 3]> {
    let trimmed = hex.trim().strip_prefix('#')?;
    if trimmed.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
    let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
    let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
    Some([
        srgb_channel_to_linear(r),
        srgb_channel_to_linear(g),
        srgb_channel_to_linear(b),
    ])
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridSpec {
    pub rows: u32,
    pub cols: u32,
    pub gap: f64,
    pub palette: GridPaletteSpec,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShaderSpec {
    pub kind: String,
    pub slang_path: Option<String>,
    pub metal_path: Option<String>,
    pub base_color: String,
    pub hdr_nits: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LightSpec {
    pub kind: String,
    pub intensity: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpaceEntity {
    pub id: String,
    pub primitive: String,
    pub asset: Option<String>,
    pub size: [f64; 3],
    pub pos: [f64; 3],
    pub rot: [f64; 3],
    pub scale: [f64; 3],
    pub grid: Option<GridSpec>,
    pub shader: ShaderSpec,
    pub light: Option<LightSpec>,
    pub bind_slot: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpaceBlueprint {
    pub name: String,
    pub owner: String,
    pub ambient: AmbientSpec,
    pub cameras: Vec<CameraRigSpec>,
    pub entities: Vec<SpaceEntity>,
}

fn value_as_f64(val: &Value<'_>) -> Option<f64> {
    val.as_float()
        .or_else(|| val.as_integer().map(|i| i as f64))
        .filter(|v| v.is_finite())
}

fn value_as_u32(val: &Value<'_>) -> Option<u32> {
    val.as_integer().and_then(|i| u32::try_from(i).ok())
}

fn prop_str(node: &Node<'_>, key: &str) -> Option<String> {
    node.prop(key).and_then(|v| v.as_string()).map(String::from)
}

fn prop_f64(node: &Node<'_>, key: &str, default: f64) -> f64 {
    node.prop(key).and_then(value_as_f64).unwrap_or(default)
}

fn parse_vec3(raw: Option<&str>, default: [f64; 3]) -> [f64; 3] {
    let Some(s) = raw else {
        return default;
    };
    let nums: Vec<f64> = s
        .split([',', ' '])
        .filter(|part| !part.trim().is_empty())
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .collect();
    if nums.len() >= 3 {
        [nums[0], nums[1], nums[2]]
    } else {
        default
    }
}

impl SpaceBlueprint {
    pub fn parse_kdl(src: &str) -> Result<Self, BlueprintError> {
        let doc = Document::parse(src).map_err(|e| BlueprintError::KdlParse(e.to_string()))?;
        let club_node = doc
            .as_node()
            .child("club")
            .ok_or(BlueprintError::MissingClubRoot)?;

        let name = club_node
            .arg(0)
            .and_then(|v| v.as_string())
            .unwrap_or("unnamed-club")
            .to_string();
        let owner = prop_str(club_node, "owner").unwrap_or_else(|| "chronista".to_string());

        let ambient = if let Some(amb) = club_node.child("ambient") {
            AmbientSpec {
                color: prop_str(amb, "color").unwrap_or_else(|| "#020305".to_string()),
                fog_density: prop_f64(amb, "fog-density", 0.03).clamp(0.0, 1.0),
                fog_anisotropy: prop_f64(amb, "fog-anisotropy", 0.65).clamp(-1.0, 1.0),
            }
        } else {
            AmbientSpec::default()
        };

        let mut cameras = Vec::new();
        for cam_node in club_node.children_named("camera") {
            let id = cam_node
                .arg(0)
                .and_then(|v| v.as_string())
                .unwrap_or("default")
                .to_string();
            let pos = parse_vec3(
                cam_node.prop("pos").and_then(|v| v.as_string()),
                [0.0, 2.2, 12.0],
            );
            let target = parse_vec3(
                cam_node.prop("target").and_then(|v| v.as_string()),
                [0.0, 2.0, -4.0],
            );
            let fov = prop_f64(cam_node, "fov", 52.0).clamp(10.0, 150.0);
            let orbit_speed = prop_f64(cam_node, "orbit-speed", 0.0);
            cameras.push(CameraRigSpec {
                id,
                pos,
                target,
                fov,
                orbit_speed,
            });
        }
        if cameras.is_empty() {
            cameras.push(CameraRigSpec::default());
        }

        let mut entities = Vec::new();
        for ent_node in club_node.children_named("entity") {
            let id = ent_node
                .arg(0)
                .and_then(|v| v.as_string())
                .unwrap_or("entity")
                .to_string();

            let (primitive, asset, size) = if let Some(m) = ent_node.child("model") {
                (
                    prop_str(m, "primitive")
                        .or_else(|| prop_str(m, "fallback-primitive"))
                        .unwrap_or_else(|| "box".to_string()),
                    prop_str(m, "asset"),
                    parse_vec3(m.prop("size").and_then(|v| v.as_string()), [1.0, 1.0, 1.0]),
                )
            } else {
                ("box".to_string(), None, [1.0, 1.0, 1.0])
            };

            let (pos, rot, scale) = if let Some(t) = ent_node.child("transform") {
                (
                    parse_vec3(t.prop("pos").and_then(|v| v.as_string()), [0.0, 0.0, 0.0]),
                    parse_vec3(t.prop("rot").and_then(|v| v.as_string()), [0.0, 0.0, 0.0]),
                    parse_vec3(t.prop("scale").and_then(|v| v.as_string()), [1.0, 1.0, 1.0]),
                )
            } else {
                ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
            };

            let grid = ent_node.child("grid").map(|g| {
                let def_pal = GridPaletteSpec::default();
                let mut main_colors = def_pal.main_colors;
                if let Some(main_node) = g.child("main") {
                    for (idx, slot) in main_colors.iter_mut().enumerate() {
                        if let Some(col) = main_node
                            .arg(idx)
                            .and_then(|v| v.as_string())
                            .and_then(parse_hex_srgb_to_linear)
                        {
                            *slot = col;
                        }
                    }
                }
                let mut accent_colors = def_pal.accent_colors;
                if let Some(acc_node) = g.child("accent") {
                    for (idx, slot) in accent_colors.iter_mut().enumerate() {
                        if let Some(col) = acc_node
                            .arg(idx)
                            .and_then(|v| v.as_string())
                            .and_then(parse_hex_srgb_to_linear)
                        {
                            *slot = col;
                        }
                    }
                }
                let accent_ratio = (prop_f64(g, "accent-ratio", f64::from(def_pal.accent_ratio))
                    as f32)
                    .clamp(0.0, 0.5);
                let seed = g
                    .prop("seed")
                    .and_then(value_as_u32)
                    .unwrap_or(def_pal.seed);

                GridSpec {
                    rows: g.prop("rows").and_then(value_as_u32).unwrap_or(1).max(1),
                    cols: g.prop("cols").and_then(value_as_u32).unwrap_or(1).max(1),
                    gap: prop_f64(g, "gap", 0.1).max(0.0),
                    palette: GridPaletteSpec {
                        main_colors,
                        accent_colors,
                        accent_ratio,
                        seed,
                    },
                }
            });

            let shader = if let Some(s) = ent_node.child("shader") {
                ShaderSpec {
                    kind: prop_str(s, "kind").unwrap_or_else(|| "standard".to_string()),
                    slang_path: prop_str(s, "slang"),
                    metal_path: prop_str(s, "metal"),
                    base_color: prop_str(s, "base-color").unwrap_or_else(|| "#ffffff".to_string()),
                    hdr_nits: prop_f64(s, "hdr-nits", 100.0).max(0.0),
                }
            } else {
                ShaderSpec {
                    kind: "standard".to_string(),
                    slang_path: None,
                    metal_path: None,
                    base_color: "#ffffff".to_string(),
                    hdr_nits: 100.0,
                }
            };

            let light = ent_node.child("light").map(|l| LightSpec {
                kind: prop_str(l, "kind").unwrap_or_else(|| "omni".to_string()),
                intensity: prop_f64(l, "intensity", 1.0).max(0.0),
            });

            let bind_slot = ent_node.child("bind").and_then(|b| prop_str(b, "slot"));

            entities.push(SpaceEntity {
                id,
                primitive,
                asset,
                size,
                pos,
                rot,
                scale,
                grid,
                shader,
                light,
                bind_slot,
            });
        }

        Ok(Self {
            name,
            owner,
            ambient,
            cameras,
            entities,
        })
    }
}
