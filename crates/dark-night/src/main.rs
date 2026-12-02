use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use dark_night::inspect_bunker_path;

#[derive(Debug, Parser)]
#[command(
    name = "dark-night",
    version,
    about = "DarkNight — Spatial Performance Instrument"
)]
struct Cli {
    /// Path to .club KDL blueprint file
    #[arg(long, default_value = "clubs/bunker.kdl")]
    club: PathBuf,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let inspection = inspect_bunker_path(&cli.club)?;
    println!(
        "DarkNight ready: club='{}' cameras={} entities={} passes={}",
        inspection.blueprint.name,
        inspection.blueprint.cameras.len(),
        inspection.blueprint.entities.len(),
        inspection.compiled_graph.execution_order.join(" -> ")
    );
    Ok(())
}
