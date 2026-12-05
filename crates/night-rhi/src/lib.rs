//! `night-rhi` — 表現の自由度・拡張性に天井を作らない薄い自前 RHI 境界。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`

#[cfg(target_os = "macos")]
pub mod metal;
pub mod slang;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use slang::{compile_slang_file, load_or_compile_msl};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendApi {
    Metal,
    Vulkan,
    WebGpu,
    Null,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShaderTarget {
    Msl,
    Spirv,
    Wgsl,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub backend: BackendApi,
    pub ray_tracing: bool,
    pub bindless_resources: bool,
    pub edr_hdr_display: bool,
    pub dynamic_foveation: bool,
    pub multiview_stereo: bool,
    pub max_push_constant_bytes: u32,
}

impl DeviceCapabilities {
    pub fn apple_vision_pro_metal() -> Self {
        Self {
            backend: BackendApi::Metal,
            ray_tracing: true,
            bindless_resources: true,
            edr_hdr_display: true,
            dynamic_foveation: true,
            multiview_stereo: true,
            max_push_constant_bytes: 4096,
        }
    }

    pub fn macos_edr_metal() -> Self {
        Self {
            backend: BackendApi::Metal,
            ray_tracing: true,
            bindless_resources: true,
            edr_hdr_display: true,
            dynamic_foveation: false,
            multiview_stereo: false,
            max_push_constant_bytes: 4096,
        }
    }

    pub fn meta_quest_vulkan() -> Self {
        Self {
            backend: BackendApi::Vulkan,
            ray_tracing: false,
            bindless_resources: true,
            edr_hdr_display: false,
            dynamic_foveation: true,
            multiview_stereo: true,
            max_push_constant_bytes: 256,
        }
    }

    pub fn browser_webgpu_baseline() -> Self {
        Self {
            backend: BackendApi::WebGpu,
            ray_tracing: false,
            bindless_resources: false,
            edr_hdr_display: false,
            dynamic_foveation: false,
            multiview_stereo: false,
            max_push_constant_bytes: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureFormat {
    Rgba16FloatHdr,
    Rgba8UnormSrgb,
    Depth32Float,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureDesc {
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub array_layers: u32,
    pub format: TextureFormat,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferDesc {
    pub label: String,
    pub size_bytes: u64,
    pub host_visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlangEntryPoint {
    pub module_path: String,
    pub entry_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderModuleDesc {
    pub entry: SlangEntryPoint,
    pub target: ShaderTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StereoTargetDesc {
    pub width_per_eye: u32,
    pub height_per_eye: u32,
    pub format: TextureFormat,
    pub foveated: bool,
}

impl ShaderModuleDesc {
    pub fn for_backend(entry: SlangEntryPoint, backend: BackendApi) -> Result<Self, RhiError> {
        let target = native_shader_target(backend)?;
        Ok(Self { entry, target })
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RhiError {
    #[error("backend {0:?} has no native shader target")]
    UnsupportedShaderTarget(BackendApi),
    #[error("feature '{feature}' requires native capability on {backend:?}")]
    UnsupportedCapability {
        backend: BackendApi,
        feature: &'static str,
    },
    #[error("slang compilation failed for '{path}': {details}")]
    SlangCompileFailed { path: String, details: String },
    #[error("native backend error: {0}")]
    BackendError(String),
}

pub fn native_shader_target(backend: BackendApi) -> Result<ShaderTarget, RhiError> {
    match backend {
        BackendApi::Metal => Ok(ShaderTarget::Msl),
        BackendApi::Vulkan => Ok(ShaderTarget::Spirv),
        BackendApi::WebGpu => Ok(ShaderTarget::Wgsl),
        BackendApi::Null => Err(RhiError::UnsupportedShaderTarget(BackendApi::Null)),
    }
}

pub trait RhiDevice: Send + Sync {
    fn capabilities(&self) -> &DeviceCapabilities;
}
