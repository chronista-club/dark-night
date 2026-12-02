// Action: mem_1ChcmjBajKJAQLnnTaUdYB
// Spec: docs/spec/01-dark-night.md (REQ-DN-005)

use night_graph::{GraphError, RenderGraph, ResourceId, build_default_bunker_graph};
use night_rhi::TextureFormat;

#[test]
fn req_dn_005_compiles_default_bunker_render_graph_and_derives_barriers() {
    let graph = build_default_bunker_graph();
    let compiled = graph.compile().expect("compile bunker graph");

    assert_eq!(
        compiled.execution_order,
        vec![
            "ShadowRayQuery",
            "BunkerGeometry",
            "VolumetricGridLight",
            "HdrBloomToneMap",
        ]
    );
    assert!(
        compiled
            .barriers
            .iter()
            .any(|b| b.from_pass == "BunkerGeometry" && b.to_pass == "VolumetricGridLight")
    );

    // Virtual Buffer resources also participate in pass dependency barriers
    let mut compute_graph = RenderGraph::new();
    let light_buf = compute_graph.create_buffer("grid_light_ssbo", 4096);
    let out_tex = compute_graph.create_texture("out_hdr", TextureFormat::Rgba16FloatHdr);
    compute_graph.add_pass("CullGridLights", vec![], vec![light_buf]);
    compute_graph.add_pass("ShadeGrid", vec![light_buf], vec![out_tex]);
    let compiled_compute = compute_graph
        .compile()
        .expect("compile buffer+texture graph");
    assert_eq!(
        compiled_compute.execution_order,
        vec!["CullGridLights", "ShadeGrid"]
    );
}

#[test]
fn req_dn_005_detects_dependency_cycles_and_unproduced_resources() {
    let mut cyclic = RenderGraph::new();
    let tex_a = cyclic.create_texture("tex_a", TextureFormat::Rgba16FloatHdr);
    let tex_b = cyclic.create_texture("tex_b", TextureFormat::Rgba16FloatHdr);
    cyclic.add_pass("PassA", vec![tex_b], vec![tex_a]);
    cyclic.add_pass("PassB", vec![tex_a], vec![tex_b]);

    let err = cyclic.compile().unwrap_err();
    assert!(matches!(err, GraphError::CycleDetected(_)));

    let mut unproduced = RenderGraph::new();
    let ghost = unproduced.create_texture("ghost_depth", TextureFormat::Depth32Float);
    unproduced.add_pass("Consumer", vec![ghost], vec![]);
    assert_eq!(
        unproduced.compile().unwrap_err(),
        GraphError::UnproducedResource {
            resource_name: "ghost_depth".to_string(),
            reader_pass: "Consumer".to_string(),
        }
    );

    let mut unknown = RenderGraph::new();
    unknown.add_pass("BadPass", vec![ResourceId(99)], vec![]);
    assert_eq!(
        unknown.compile().unwrap_err(),
        GraphError::UnknownResource(ResourceId(99), "BadPass".to_string())
    );
}
