//! Headless validation of generated experimental WGSL. No GPU is opened.

use lithium_core::cm_scale;

#[test]
fn centimetre_scale_wgsl_parses_and_validates() {
    let source = cm_scale::wgsl_constants()
        + r#"
@compute @workgroup_size(1)
fn main() {
    let region_metres = f32(CM_REGION_EDGE) * CM_CELL_SIZE_M;
    let children = CM_TREE_FANOUT_AXIS * CM_TREE_FANOUT_AXIS * CM_TREE_FANOUT_AXIS;
    let leaf = CM_LEAF_EDGE * CM_LEAF_EDGE * CM_LEAF_EDGE;
    let scale = (1u << CM_MAX_RENDER_LOD);
    let local = min(CM_MAX_EXACT_OFFSET, i32(CM_CELLS_PER_METER));
    let depth = CM_REGION_DEPTH;
    let total = children + leaf + scale + u32(local) + depth + CM_TREE_CHILDREN + CM_LEAF_CELLS;
    let result = region_metres + f32(total);
}
"#;
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("experimental scale must validate with baseline WGSL capabilities");
}
