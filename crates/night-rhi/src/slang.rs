//! Khronos Slang (`slangc`) コンパイラブリッジ＆事前コンパイル `.msl` ローダ。
//! Action: `mem_1Che9wteBbA793MrGhNT5v`, `mem_1ChjKXzbsZ1NnAaL8aZgZd`

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use crate::{RhiError, ShaderTarget};

pub fn should_use_precompiled_msl(
    slang_exists: bool,
    msl_exists: bool,
    slang_mtime: Option<SystemTime>,
    msl_mtime: Option<SystemTime>,
) -> bool {
    if !msl_exists {
        return false;
    }
    if !slang_exists {
        return true;
    }
    matches!((msl_mtime, slang_mtime), (Some(msl), Some(slang)) if msl >= slang)
}

pub fn load_or_compile_msl(slang_path: &Path) -> Result<String, RhiError> {
    let msl_path = if slang_path.extension().and_then(|e| e.to_str()) == Some("msl") {
        slang_path.to_path_buf()
    } else {
        slang_path.with_extension("msl")
    };

    let slang_meta = if slang_path == msl_path {
        None
    } else {
        std::fs::metadata(slang_path).ok()
    };
    let msl_meta = std::fs::metadata(&msl_path).ok();

    if should_use_precompiled_msl(
        slang_meta.is_some(),
        msl_meta.is_some(),
        slang_meta.as_ref().and_then(|m| m.modified().ok()),
        msl_meta.as_ref().and_then(|m| m.modified().ok()),
    ) {
        return std::fs::read_to_string(&msl_path).map_err(|e| RhiError::SlangCompileFailed {
            path: msl_path.display().to_string(),
            details: format!("failed to read precompiled MSL: {e}"),
        });
    }

    compile_slang_file(slang_path, ShaderTarget::Msl)
}

fn resolve_slangc_binary() -> PathBuf {
    if let Some(custom) = std::env::var_os("SLANGC") {
        return PathBuf::from(custom);
    }
    let fallback = Path::new("/Applications/kitty.app/Contents/MacOS/slangc");
    if Command::new("slangc").arg("-v").output().is_ok() {
        PathBuf::from("slangc")
    } else if fallback.exists() {
        fallback.to_path_buf()
    } else {
        PathBuf::from("slangc")
    }
}

pub fn compile_slang_file(slang_path: &Path, target: ShaderTarget) -> Result<String, RhiError> {
    let target_name = match target {
        ShaderTarget::Msl => "metal",
        ShaderTarget::Spirv => "spirv-asm",
        ShaderTarget::Wgsl => "wgsl",
    };

    let path_str = slang_path.display().to_string();
    let bin = resolve_slangc_binary();
    let output = Command::new(&bin)
        .arg(slang_path)
        .arg("-target")
        .arg(target_name)
        .output()
        .map_err(|e| RhiError::SlangCompileFailed {
            path: path_str.clone(),
            details: format!("failed to execute '{}': {e}", bin.display()),
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RhiError::SlangCompileFailed {
            path: path_str,
            details: format!("exit {:?}: {}", output.status.code(), stderr.trim()),
        });
    }

    String::from_utf8(output.stdout).map_err(|e| RhiError::SlangCompileFailed {
        path: path_str,
        details: format!("generated shader source is not valid UTF-8: {e}"),
    })
}
