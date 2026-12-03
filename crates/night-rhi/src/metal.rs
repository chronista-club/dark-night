//! macOS 生 Metal 3/4 バックエンド実装（`objc2-metal` / `CAMetalLayer` EDR 対応）。
//! Action: `mem_1Che9wteBbA793MrGhNT5v`

use std::ffi::c_void;
use std::path::Path;
use std::ptr::NonNull;

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::NSView;
use objc2_core_foundation::CGSize;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice,
    MTLDrawable, MTLLibrary, MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion,
    MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLRenderPipelineState, MTLResourceOptions, MTLSamplerAddressMode, MTLSamplerDescriptor,
    MTLSamplerMinMagFilter, MTLSamplerState, MTLSize, MTLStoreAction, MTLTexture,
    MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

use crate::{RhiError, ShaderTarget, compile_slang_file};

pub struct MetalWindowSurface {
    layer: Retained<CAMetalLayer>,
}

struct CachedTexture2D {
    width: u32,
    height: u32,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
}

pub const RIG_BUFFER_LEN: usize = 2816;
static ZERO_RIG_BYTES: [u8; RIG_BUFFER_LEN] = [0u8; RIG_BUFFER_LEN];

struct TwoPassEncodeParams<'a> {
    hdr_tex: &'a ProtocolObject<dyn MTLTexture>,
    dst_tex: &'a ProtocolObject<dyn MTLTexture>,
    post_pipeline: &'a ProtocolObject<dyn MTLRenderPipelineState>,
    width: u32,
    height: u32,
    scene_uniform_bytes: &'a [u8; 256],
    scene_rig_bytes: &'a [u8; RIG_BUFFER_LEN],
    bloom_intensity: f32,
    edr_output: bool,
}

pub struct MetalBunkerRenderer {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    device_name: String,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    scene_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    post_edr_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    post_sdr_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    linear_sampler: Retained<ProtocolObject<dyn MTLSamplerState>>,
    hdr_scene_tex: Option<CachedTexture2D>,
    sdr_readback_tex: Option<CachedTexture2D>,
}

fn compile_library(
    device: &ProtocolObject<dyn MTLDevice>,
    slang_path: &Path,
) -> Result<Retained<ProtocolObject<dyn MTLLibrary>>, RhiError> {
    let msl = compile_slang_file(slang_path, ShaderTarget::Msl)?;
    let ns_src = NSString::from_str(&msl);
    device
        .newLibraryWithSource_options_error(&ns_src, None)
        .map_err(|err| RhiError::BackendError(format!("Metal MSL compile error: {err}")))
}

fn build_fullscreen_pipeline(
    device: &ProtocolObject<dyn MTLDevice>,
    library: &ProtocolObject<dyn MTLLibrary>,
    vs_name: &str,
    fs_name: &str,
    color_format: MTLPixelFormat,
) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>, RhiError> {
    let vs_ns = NSString::from_str(vs_name);
    let fs_ns = NSString::from_str(fs_name);
    let vs_fn = library.newFunctionWithName(&vs_ns).ok_or_else(|| {
        RhiError::BackendError(format!("missing Metal vertex function '{vs_name}'"))
    })?;
    let fs_fn = library.newFunctionWithName(&fs_ns).ok_or_else(|| {
        RhiError::BackendError(format!("missing Metal fragment function '{fs_name}'"))
    })?;

    let desc = MTLRenderPipelineDescriptor::new();
    desc.setVertexFunction(Some(&vs_fn));
    desc.setFragmentFunction(Some(&fs_fn));
    let color_att = unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) };
    color_att.setPixelFormat(color_format);

    device
        .newRenderPipelineStateWithDescriptor_error(&desc)
        .map_err(|err| RhiError::BackendError(format!("Metal pipeline creation failed: {err}")))
}

fn create_2d_texture(
    device: &ProtocolObject<dyn MTLDevice>,
    width: u32,
    height: u32,
    format: MTLPixelFormat,
    usage: MTLTextureUsage,
    options: MTLResourceOptions,
) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, RhiError> {
    let desc = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            format,
            width.max(1) as usize,
            height.max(1) as usize,
            false,
        )
    };
    desc.setUsage(usage);
    desc.setResourceOptions(options);
    device
        .newTextureWithDescriptor(&desc)
        .ok_or_else(|| RhiError::BackendError("failed to allocate MTLTexture".to_string()))
}

impl MetalBunkerRenderer {
    pub fn new(scene_slang: &Path, post_slang: &Path) -> Result<Self, RhiError> {
        let device = MTLCreateSystemDefaultDevice().ok_or_else(|| {
            RhiError::BackendError("no Metal-capable GPU device found".to_string())
        })?;

        let device_name = device.name().to_string();
        let queue = device.newCommandQueue().ok_or_else(|| {
            RhiError::BackendError("failed to create MTLCommandQueue".to_string())
        })?;

        let scene_lib = compile_library(&device, scene_slang)?;
        let post_lib = compile_library(&device, post_slang)?;

        let scene_pipeline = build_fullscreen_pipeline(
            &device,
            &scene_lib,
            "vsMain",
            "fsMain",
            MTLPixelFormat::RGBA16Float,
        )?;
        let post_edr_pipeline = build_fullscreen_pipeline(
            &device,
            &post_lib,
            "vsPost",
            "fsPost",
            MTLPixelFormat::RGBA16Float,
        )?;
        let post_sdr_pipeline = build_fullscreen_pipeline(
            &device,
            &post_lib,
            "vsPost",
            "fsPost",
            MTLPixelFormat::RGBA8Unorm,
        )?;

        let samp_desc = MTLSamplerDescriptor::new();
        samp_desc.setMinFilter(MTLSamplerMinMagFilter::Linear);
        samp_desc.setMagFilter(MTLSamplerMinMagFilter::Linear);
        samp_desc.setSAddressMode(MTLSamplerAddressMode::ClampToEdge);
        samp_desc.setTAddressMode(MTLSamplerAddressMode::ClampToEdge);
        let linear_sampler = device
            .newSamplerStateWithDescriptor(&samp_desc)
            .ok_or_else(|| {
                RhiError::BackendError("failed to create MTLSamplerState".to_string())
            })?;

        Ok(Self {
            device,
            device_name,
            queue,
            scene_pipeline,
            post_edr_pipeline,
            post_sdr_pipeline,
            linear_sampler,
            hdr_scene_tex: None,
            sdr_readback_tex: None,
        })
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    fn ensure_hdr_scene_texture(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, RhiError> {
        let w = width.max(1);
        let h = height.max(1);
        let needs_alloc = match &self.hdr_scene_tex {
            Some(c) => c.width != w || c.height != h,
            None => true,
        };
        if needs_alloc {
            let texture = create_2d_texture(
                &self.device,
                w,
                h,
                MTLPixelFormat::RGBA16Float,
                MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead,
                MTLResourceOptions::StorageModePrivate,
            )?;
            self.hdr_scene_tex = Some(CachedTexture2D {
                width: w,
                height: h,
                texture,
            });
        }
        Ok(self.hdr_scene_tex.as_ref().unwrap().texture.clone())
    }

    fn ensure_sdr_readback_texture(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, RhiError> {
        let w = width.max(1);
        let h = height.max(1);
        let needs_alloc = match &self.sdr_readback_tex {
            Some(c) => c.width != w || c.height != h,
            None => true,
        };
        if needs_alloc {
            let texture = create_2d_texture(
                &self.device,
                w,
                h,
                MTLPixelFormat::RGBA8Unorm,
                MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead,
                MTLResourceOptions::StorageModeShared,
            )?;
            self.sdr_readback_tex = Some(CachedTexture2D {
                width: w,
                height: h,
                texture,
            });
        }
        Ok(self.sdr_readback_tex.as_ref().unwrap().texture.clone())
    }

    fn encode_two_pass(
        &self,
        cmd_buf: &ProtocolObject<dyn MTLCommandBuffer>,
        params: &TwoPassEncodeParams<'_>,
    ) -> Result<(), RhiError> {
        // Pass 1: Bunker HDR Scene -> RGBA16Float
        let pass1_desc = MTLRenderPassDescriptor::renderPassDescriptor();
        let att0 = unsafe { pass1_desc.colorAttachments().objectAtIndexedSubscript(0) };
        att0.setTexture(Some(params.hdr_tex));
        att0.setLoadAction(MTLLoadAction::DontCare);
        att0.setStoreAction(MTLStoreAction::Store);

        let enc1 = cmd_buf
            .renderCommandEncoderWithDescriptor(&pass1_desc)
            .ok_or_else(|| RhiError::BackendError("failed to create Pass 1 encoder".to_string()))?;
        enc1.setRenderPipelineState(&self.scene_pipeline);
        let u_ptr = NonNull::new(params.scene_uniform_bytes.as_ptr() as *mut c_void).unwrap();
        let rig_ptr = NonNull::new(params.scene_rig_bytes.as_ptr() as *mut c_void).unwrap();
        unsafe {
            enc1.setVertexBytes_length_atIndex(u_ptr, 256, 0);
            enc1.setFragmentBytes_length_atIndex(u_ptr, 256, 0);
            enc1.setVertexBytes_length_atIndex(rig_ptr, RIG_BUFFER_LEN, 1);
            enc1.setFragmentBytes_length_atIndex(rig_ptr, RIG_BUFFER_LEN, 1);
            enc1.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
        }
        enc1.endEncoding();

        // Pass 2: HDR Bloom + ToneMap -> Destination Texture
        let pass2_desc = MTLRenderPassDescriptor::renderPassDescriptor();
        let post_att = unsafe { pass2_desc.colorAttachments().objectAtIndexedSubscript(0) };
        post_att.setTexture(Some(params.dst_tex));
        post_att.setLoadAction(MTLLoadAction::DontCare);
        post_att.setStoreAction(MTLStoreAction::Store);

        let post_uniforms: [f32; 4] = [
            1.0 / (params.width.max(1) as f32),
            1.0 / (params.height.max(1) as f32),
            params.bloom_intensity.clamp(0.0, 4.0),
            if params.edr_output { 1.0 } else { 0.0 },
        ];
        let post_ptr = NonNull::new(post_uniforms.as_ptr() as *mut c_void).unwrap();

        let enc2 = cmd_buf
            .renderCommandEncoderWithDescriptor(&pass2_desc)
            .ok_or_else(|| RhiError::BackendError("failed to create Pass 2 encoder".to_string()))?;
        enc2.setRenderPipelineState(params.post_pipeline);
        unsafe {
            enc2.setVertexBytes_length_atIndex(post_ptr, 16, 0);
            enc2.setFragmentBytes_length_atIndex(post_ptr, 16, 0);
            enc2.setVertexTexture_atIndex(Some(params.hdr_tex), 0);
            enc2.setFragmentTexture_atIndex(Some(params.hdr_tex), 0);
            enc2.setVertexSamplerState_atIndex(Some(&self.linear_sampler), 0);
            enc2.setFragmentSamplerState_atIndex(Some(&self.linear_sampler), 0);
            enc2.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
        }
        enc2.endEncoding();

        Ok(())
    }

    pub fn render_rgba8_frame(
        &mut self,
        width: u32,
        height: u32,
        scene_uniform_bytes: &[u8; 256],
        bloom_intensity: f32,
    ) -> Result<Vec<u8>, RhiError> {
        self.render_rgba8_frame_with_rig(
            width,
            height,
            scene_uniform_bytes,
            &ZERO_RIG_BYTES,
            bloom_intensity,
        )
    }

    pub fn render_rgba8_frame_with_rig(
        &mut self,
        width: u32,
        height: u32,
        scene_uniform_bytes: &[u8; 256],
        scene_rig_bytes: &[u8; RIG_BUFFER_LEN],
        bloom_intensity: f32,
    ) -> Result<Vec<u8>, RhiError> {
        let mut pixels = Vec::new();
        self.render_rgba8_frame_with_rig_into(
            width,
            height,
            scene_uniform_bytes,
            scene_rig_bytes,
            bloom_intensity,
            &mut pixels,
        )?;
        Ok(pixels)
    }

    pub fn render_rgba8_frame_with_rig_into(
        &mut self,
        width: u32,
        height: u32,
        scene_uniform_bytes: &[u8; 256],
        scene_rig_bytes: &[u8; RIG_BUFFER_LEN],
        bloom_intensity: f32,
        out_pixels: &mut Vec<u8>,
    ) -> Result<(), RhiError> {
        const MAX_METAL_TEX_DIM: u32 = 16_384;
        let w = width.max(1);
        let h = height.max(1);
        if w > MAX_METAL_TEX_DIM || h > MAX_METAL_TEX_DIM {
            return Err(RhiError::BackendError(format!(
                "requested frame size {w}x{h} exceeds Metal 2D texture limit ({MAX_METAL_TEX_DIM})"
            )));
        }
        let bytes_per_row = (w as usize)
            .checked_mul(4)
            .ok_or_else(|| RhiError::BackendError("frame row byte size overflow".to_string()))?;
        let total_bytes = bytes_per_row
            .checked_mul(h as usize)
            .ok_or_else(|| RhiError::BackendError("frame buffer byte size overflow".to_string()))?;

        let hdr_tex = self.ensure_hdr_scene_texture(w, h)?;
        let out_tex = self.ensure_sdr_readback_texture(w, h)?;

        autoreleasepool(|_| {
            let cmd_buf = self.queue.commandBuffer().ok_or_else(|| {
                RhiError::BackendError("failed to create MTLCommandBuffer".to_string())
            })?;
            self.encode_two_pass(
                &cmd_buf,
                &TwoPassEncodeParams {
                    hdr_tex: &hdr_tex,
                    dst_tex: &out_tex,
                    post_pipeline: &self.post_sdr_pipeline,
                    width: w,
                    height: h,
                    scene_uniform_bytes,
                    scene_rig_bytes,
                    bloom_intensity,
                    edr_output: false,
                },
            )?;
            cmd_buf.commit();
            cmd_buf.waitUntilCompleted();
            Ok::<(), RhiError>(())
        })?;

        out_pixels.resize(total_bytes, 0u8);
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width: w as usize,
                height: h as usize,
                depth: 1,
            },
        };
        let dst_ptr = NonNull::new(out_pixels.as_mut_ptr() as *mut c_void).unwrap();
        unsafe {
            out_tex.getBytes_bytesPerRow_fromRegion_mipmapLevel(dst_ptr, bytes_per_row, region, 0);
        }
        Ok(())
    }

    /// # Safety
    /// `ns_view_ptr` must be a valid pointer to an AppKit `NSView` on the main thread.
    pub unsafe fn attach_edr_surface(
        &self,
        ns_view_ptr: *mut c_void,
        width: u32,
        height: u32,
    ) -> Result<MetalWindowSurface, RhiError> {
        if ns_view_ptr.is_null() {
            return Err(RhiError::BackendError("NSView pointer is null".to_string()));
        }
        let ns_view: &NSView = unsafe { &*(ns_view_ptr as *const NSView) };
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(&self.device));
        layer.setPixelFormat(MTLPixelFormat::RGBA16Float);
        layer.setWantsExtendedDynamicRangeContent(true);
        layer.setDrawableSize(CGSize {
            width: f64::from(width.max(1)),
            height: f64::from(height.max(1)),
        });
        ns_view.setWantsLayer(true);
        ns_view.setLayer(Some(&layer));

        Ok(MetalWindowSurface { layer })
    }

    pub fn resize_surface(&self, surface: &MetalWindowSurface, width: u32, height: u32) {
        surface.layer.setDrawableSize(CGSize {
            width: f64::from(width.max(1)),
            height: f64::from(height.max(1)),
        });
    }

    pub fn render_to_edr_surface(
        &mut self,
        surface: &MetalWindowSurface,
        width: u32,
        height: u32,
        scene_uniform_bytes: &[u8; 256],
        bloom_intensity: f32,
    ) -> Result<(), RhiError> {
        self.render_to_edr_surface_with_rig(
            surface,
            width,
            height,
            scene_uniform_bytes,
            &ZERO_RIG_BYTES,
            bloom_intensity,
        )
    }

    pub fn render_to_edr_surface_with_rig(
        &mut self,
        surface: &MetalWindowSurface,
        width: u32,
        height: u32,
        scene_uniform_bytes: &[u8; 256],
        scene_rig_bytes: &[u8; RIG_BUFFER_LEN],
        bloom_intensity: f32,
    ) -> Result<(), RhiError> {
        let w = width.max(1);
        let h = height.max(1);
        let hdr_tex = self.ensure_hdr_scene_texture(w, h)?;

        autoreleasepool(|_| {
            let Some(drawable) = surface.layer.nextDrawable() else {
                return Ok(());
            };
            let dst_tex = drawable.texture();
            let cmd_buf = self.queue.commandBuffer().ok_or_else(|| {
                RhiError::BackendError("failed to create MTLCommandBuffer".to_string())
            })?;
            self.encode_two_pass(
                &cmd_buf,
                &TwoPassEncodeParams {
                    hdr_tex: &hdr_tex,
                    dst_tex: &dst_tex,
                    post_pipeline: &self.post_edr_pipeline,
                    width: w,
                    height: h,
                    scene_uniform_bytes,
                    scene_rig_bytes,
                    bloom_intensity,
                    edr_output: true,
                },
            )?;
            let mtl_drawable: &ProtocolObject<dyn MTLDrawable> =
                ProtocolObject::from_ref(&*drawable);
            cmd_buf.presentDrawable(mtl_drawable);
            cmd_buf.commit();
            Ok(())
        })
    }
}
