//! Khronos Slang (`slangc`) コンパイラブリッジ。
//! Action: `mem_1Che9wteBbA793MrGhNT5v`

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{RhiError, ShaderTarget};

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
