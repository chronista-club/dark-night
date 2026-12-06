//! ローカル KDL 設定（言語 `en`/`ja`/`de`・スタンドアロンデモ ON/OFF）の読み書き I/O 層。
//! Action: `mem_1Chm3m3fva3YZL2Gvz4gGF`

use std::path::Path;

use anyhow::{Context, Result};
use night_core::UserPrefs;

pub fn load_user_prefs_or_default(path: &Path) -> UserPrefs {
    match std::fs::read_to_string(path) {
        Ok(raw) => UserPrefs::parse_kdl(&raw),
        Err(_) => UserPrefs::default(),
    }
}

pub fn save_user_prefs(path: &Path, prefs: UserPrefs) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create preferences dir {}", parent.display()))?;
    }
    std::fs::write(path, prefs.to_kdl())
        .with_context(|| format!("failed to write preferences KDL {}", path.display()))?;
    Ok(())
}
