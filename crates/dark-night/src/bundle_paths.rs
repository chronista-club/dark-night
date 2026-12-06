//! macOS `.app` バンドル実行時のリソース経路解決および App Sandbox 書き込み先退避。
//! Action: `mem_1ChjKXzbsZ1NnAaL8aZgZd`, `mem_1Chm3m3fva3YZL2Gvz4gGF`

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

pub const DEFAULT_CLUB_REL: &str = "clubs/bunker.kdl";
pub const DEFAULT_SHADERS_REL: &str = "shaders";
pub const DEFAULT_PATTERNS_REL: &str = "patterns";
pub const DEFAULT_STORY_REL: &str = "stories/bunker_session.kdl";
pub const DEFAULT_BUNDLE_STORY_REL: &str = "stories/showcase_32s.kdl";
pub const DEFAULT_CAPTURE_OUT_REL: &str = "stories/captured_latest.kdl";
pub const DEFAULT_PREFS_FILENAME: &str = "preferences.kdl";
pub const APP_SUPPORT_SUBDIR: &str = "Library/Application Support/DarkNight";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimePathOverrides {
    pub club: Option<PathBuf>,
    pub shaders_dir: Option<PathBuf>,
    pub patterns_dir: Option<PathBuf>,
    pub story: Option<PathBuf>,
    pub capture_out: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimePaths {
    pub is_app_bundle: bool,
    pub club: PathBuf,
    pub shaders_dir: PathBuf,
    pub patterns_dir: PathBuf,
    pub story: PathBuf,
    pub capture_out: PathBuf,
    pub preferences_path: PathBuf,
}

/// Returns `<App>.app/Contents/Resources` when `exe_path` resides at
/// `<App>.app/Contents/MacOS/<bin>` and the sibling `Resources` directory exists.
pub fn bundle_resources_dir_from_exe(exe_path: &Path) -> Option<PathBuf> {
    let macos_dir = exe_path.parent()?;
    if macos_dir.file_name() != Some(OsStr::new("MacOS")) {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name() != Some(OsStr::new("Contents")) {
        return None;
    }
    let app_dir = contents_dir.parent()?;
    let is_app_bundle = app_dir
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
    if !is_app_bundle {
        return None;
    }
    let resources_dir = contents_dir.join("Resources");
    if resources_dir.is_dir() {
        Some(resources_dir)
    } else {
        None
    }
}

/// Resolves runtime asset and writable output paths for both standalone CLI runs
/// and macOS `.app` bundle (including App Sandbox) launches.
pub fn resolve_runtime_paths(
    exe_path: Option<&Path>,
    home_dir: Option<&Path>,
    overrides: &RuntimePathOverrides,
) -> RuntimePaths {
    let bundle_res = exe_path.and_then(bundle_resources_dir_from_exe);
    let is_app_bundle = bundle_res.is_some();

    let resolve_read_asset = |override_opt: &Option<PathBuf>, default_rel: &str| -> PathBuf {
        if let Some(explicit) = override_opt {
            explicit.clone()
        } else if let Some(res) = &bundle_res {
            res.join(default_rel)
        } else {
            PathBuf::from(default_rel)
        }
    };

    let story = if let Some(explicit) = &overrides.story {
        explicit.clone()
    } else if let Some(res) = &bundle_res {
        res.join(DEFAULT_BUNDLE_STORY_REL)
    } else {
        PathBuf::from(DEFAULT_STORY_REL)
    };

    let app_support_dir = if let Some(home) = home_dir {
        home.join(APP_SUPPORT_SUBDIR)
    } else {
        std::env::temp_dir().join("DarkNight")
    };

    let capture_out = if let Some(explicit) = &overrides.capture_out {
        explicit.clone()
    } else if is_app_bundle {
        app_support_dir.join(DEFAULT_CAPTURE_OUT_REL)
    } else {
        PathBuf::from(DEFAULT_CAPTURE_OUT_REL)
    };

    RuntimePaths {
        is_app_bundle,
        club: resolve_read_asset(&overrides.club, DEFAULT_CLUB_REL),
        shaders_dir: resolve_read_asset(&overrides.shaders_dir, DEFAULT_SHADERS_REL),
        patterns_dir: resolve_read_asset(&overrides.patterns_dir, DEFAULT_PATTERNS_REL),
        story,
        capture_out,
        preferences_path: app_support_dir.join(DEFAULT_PREFS_FILENAME),
    }
}
