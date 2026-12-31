//! Single source of truth for the experimental centimetre backend.
//!
//! The existing clipmap still uses consts.rs and common.wgsl. These values
//! are for the new backend only; they must not alter legacy rendering.

/// Finest grid cells per physical metre.
pub const CM_PER_METER: i64 = 100;
/// Finest cell edge in physical metres (binary64 approximation).
pub const CELL_SIZE_M: f64 = 1.0 / CM_PER_METER as f64;
/// Maximum absolute integer cell minimum, in centimetres.
pub const WORLD_LIMIT_CM: i64 = 13_400_000_000;
/// Maximum absolute world point in metres.
pub const WORLD_LIMIT_M: f64 = WORLD_LIMIT_CM as f64 / CM_PER_METER as f64;
/// Dense leaf edge in finest grid cells.
pub const LEAF_EDGE_CM: u16 = 8;
/// Number of cells in a dense leaf.
pub const LEAF_CELL_COUNT: usize =
    LEAF_EDGE_CM as usize * LEAF_EDGE_CM as usize * LEAF_EDGE_CM as usize;
/// Subdivision factor along each axis.
pub const TREE_FANOUT_AXIS: u16 = 4;
/// Number of children of an internal node.
pub const TREE_CHILD_COUNT: usize =
    TREE_FANOUT_AXIS as usize * TREE_FANOUT_AXIS as usize * TREE_FANOUT_AXIS as usize;
/// Internal node levels in one region (512 -> 128 -> 32 -> 8).
pub const REGION_DEPTH: u8 = 3;
/// Logical region edge in finest cells.
pub const REGION_EDGE_CM: i64 =
    LEAF_EDGE_CM as i64 * (TREE_FANOUT_AXIS as i64).pow(REGION_DEPTH as u32);
/// Inclusive exact-integer f32 offset limit (not a fractional ray budget).
pub const MAX_EXACT_F32_OFFSET_CM: i32 = 1 << 24;
/// Largest supported experimental render LOD, inclusive. This does not
/// impose a fixed window count or constrain exact storage depth.
pub const MAX_RENDER_LOD: u8 = 11;

const _: () = assert!(REGION_EDGE_CM == 512);
const _: () = assert!(LEAF_CELL_COUNT == 512 && TREE_CHILD_COUNT == 64);
const _: () = assert!(WORLD_LIMIT_CM < (1_i64 << 53));

/// Finest cells along one edge at a dyadic render LOD.
pub const fn lod_edge_cm(lod: u8) -> Option<u32> {
    if lod <= MAX_RENDER_LOD {
        Some(1_u32 << lod)
    } else {
        None
    }
}

/// Generate the new backend's WGSL constants directly from Rust.
/// No independently maintained numeric WGSL literals or i64 shader values.
/// Deliberately not injected into any legacy shader at present.
pub fn wgsl_constants() -> String {
    format!(
        "// Generated from lithium_core::cm_scale; experimental backend.\n\
         const CM_CELLS_PER_METER: u32 = {CM_PER_METER}u;\n\
         const CM_REGION_EDGE: u32 = {REGION_EDGE_CM}u;\n\
         const CM_LEAF_EDGE: u32 = {LEAF_EDGE_CM}u;\n\
         const CM_LEAF_CELLS: u32 = {LEAF_CELL_COUNT}u;\n\
         const CM_TREE_FANOUT_AXIS: u32 = {TREE_FANOUT_AXIS}u;\n\
         const CM_TREE_CHILDREN: u32 = {TREE_CHILD_COUNT}u;\n\
         const CM_REGION_DEPTH: u32 = {REGION_DEPTH}u;\n\
         const CM_MAX_RENDER_LOD: u32 = {MAX_RENDER_LOD}u;\n\
         const CM_MAX_EXACT_OFFSET: i32 = {MAX_EXACT_F32_OFFSET_CM}i;\n\
         const CM_CELL_SIZE_M: f32 = 1.0 / f32(CM_CELLS_PER_METER);\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_scale_and_lod() {
        assert_eq!(CM_PER_METER, 100);
        assert_eq!(CELL_SIZE_M, 0.01);
        assert_eq!(REGION_EDGE_CM, 512);
        assert_eq!(lod_edge_cm(0), Some(1));
        assert_eq!(lod_edge_cm(11), Some(2048));
        assert_eq!(lod_edge_cm(12), None);
        assert_eq!(lod_edge_cm(u8::MAX), None);
    }

    #[test]
    fn generated_shader_contract_is_stable() {
        assert_eq!(
            wgsl_constants(),
            "// Generated from lithium_core::cm_scale; experimental backend.\n\
             const CM_CELLS_PER_METER: u32 = 100u;\n\
             const CM_REGION_EDGE: u32 = 512u;\n\
             const CM_LEAF_EDGE: u32 = 8u;\n\
             const CM_LEAF_CELLS: u32 = 512u;\n\
             const CM_TREE_FANOUT_AXIS: u32 = 4u;\n\
             const CM_TREE_CHILDREN: u32 = 64u;\n\
             const CM_REGION_DEPTH: u32 = 3u;\n\
             const CM_MAX_RENDER_LOD: u32 = 11u;\n\
             const CM_MAX_EXACT_OFFSET: i32 = 16777216i;\n\
             const CM_CELL_SIZE_M: f32 = 1.0 / f32(CM_CELLS_PER_METER);\n"
        );
    }
}
