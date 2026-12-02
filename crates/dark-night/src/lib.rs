//! `dark-night` — 空間演奏楽器アプリケーション配線層。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`

use std::path::Path;

use anyhow::{Context, Result};
use night_core::{
    ControlSurfaceState, EvaluatedSpaceFrame, ResonanceInput, SpaceBlueprint, evaluate_space,
};
use night_graph::{CompiledGraph, build_default_bunker_graph};

#[derive(Clone, Debug)]
pub struct BootInspection {
    pub blueprint: SpaceBlueprint,
    pub initial_frame: EvaluatedSpaceFrame,
    pub compiled_graph: CompiledGraph,
}

pub fn inspect_bunker_path(path: &Path) -> Result<BootInspection> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read club blueprint: {}", path.display()))?;
    let blueprint = SpaceBlueprint::parse_kdl(&raw).context("failed to parse club blueprint")?;
    let surface = ControlSurfaceState::new();
    let initial_frame = evaluate_space(&blueprint, &surface, &ResonanceInput::default());
    let compiled_graph = build_default_bunker_graph()
        .compile()
        .context("failed to compile default bunker render graph")?;

    Ok(BootInspection {
        blueprint,
        initial_frame,
        compiled_graph,
    })
}
