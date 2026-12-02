// Action: mem_1ChcmjBajKJAQLnnTaUdYB
// Spec: docs/spec/01-dark-night.md (REQ-DN-004)

use night_rhi::{
    BackendApi, BufferDesc, DeviceCapabilities, RhiError, ShaderModuleDesc, ShaderTarget,
    SlangEntryPoint, StereoTargetDesc, TextureDesc, TextureFormat, native_shader_target,
};

#[test]
fn req_dn_004_native_capabilities_are_not_capped_by_webgpu_baseline() {
    let vision_pro = DeviceCapabilities::apple_vision_pro_metal();
    assert_eq!(vision_pro.backend, BackendApi::Metal);
    assert!(vision_pro.ray_tracing);
    assert!(vision_pro.bindless_resources);
    assert!(vision_pro.edr_hdr_display);
    assert!(vision_pro.dynamic_foveation);
    assert!(vision_pro.multiview_stereo);

    let mac_edr = DeviceCapabilities::macos_edr_metal();
    assert_eq!(mac_edr.backend, BackendApi::Metal);
    assert!(mac_edr.ray_tracing);
    assert!(mac_edr.edr_hdr_display);

    let quest = DeviceCapabilities::meta_quest_vulkan();
    assert_eq!(quest.backend, BackendApi::Vulkan);
    assert!(quest.multiview_stereo);

    let web = DeviceCapabilities::browser_webgpu_baseline();
    assert_eq!(web.backend, BackendApi::WebGpu);
    assert!(!web.ray_tracing);
    assert!(!web.dynamic_foveation);
}

#[test]
fn req_dn_004_maps_each_backend_to_native_slang_compilation_target() {
    assert_eq!(
        native_shader_target(BackendApi::Metal).unwrap(),
        ShaderTarget::Msl
    );
    assert_eq!(
        native_shader_target(BackendApi::Vulkan).unwrap(),
        ShaderTarget::Spirv
    );
    assert_eq!(
        native_shader_target(BackendApi::WebGpu).unwrap(),
        ShaderTarget::Wgsl
    );
    assert_eq!(
        native_shader_target(BackendApi::Null).unwrap_err(),
        RhiError::UnsupportedShaderTarget(BackendApi::Null)
    );

    let module = ShaderModuleDesc::for_backend(
        SlangEntryPoint {
            module_path: "shaders/ceiling_grid.slang".to_string(),
            entry_name: " ceiling_main".trim().to_string(),
        },
        BackendApi::Metal,
    )
    .expect("resolve Metal Slang module");
    assert_eq!(module.target, ShaderTarget::Msl);

    let _tex = TextureDesc {
        label: "hdr_color".to_string(),
        width: 3840,
        height: 2160,
        array_layers: 1,
        format: TextureFormat::Rgba16FloatHdr,
    };
    let _buf = BufferDesc {
        label: "frame_uniforms".to_string(),
        size_bytes: 256,
        host_visible: true,
    };
    let stereo = StereoTargetDesc {
        width_per_eye: 3660,
        height_per_eye: 3200,
        format: TextureFormat::Rgba16FloatHdr,
        foveated: true,
    };
    assert!(stereo.foveated);
}
