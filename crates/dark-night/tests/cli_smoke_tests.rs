// Action: mem_1ChcmjBajKJAQLnnTaUdYB
// Medium integration test: night-core + night-graph + clubs/bunker.kdl

use std::path::PathBuf;

use dark_night::inspect_bunker_path;

#[test]
fn boots_bunker_blueprint_and_compiles_initial_frame_and_render_graph() {
    let bunker_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl");
    let inspection = inspect_bunker_path(&bunker_path).expect("inspect bunker.kdl");

    assert_eq!(inspection.blueprint.name, "dark-night-bunker");
    assert_eq!(inspection.initial_frame.active_camera_id, "wide");
    assert_eq!(inspection.compiled_graph.execution_order.len(), 4);
}
