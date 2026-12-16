//! R4 B05 V1. A complete 512³ scene plus one known-air root for exterior rays.

use super::Result;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_leaf::{DenseLeaf, LeafCodec};
use lithium_core::cm_scale::{LEAF_CELL_COUNT, REGION_EDGE_CM, TREE_CHILD_COUNT};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{
    CellBox, ExportError, ExportLimits, ExportWindow, Query, REGION_GENERATION_WORK, TreeLimits,
    TreeSnapshot, TreeWorld,
};
use lithium_render::cm_gpu::{CmGpuError, HEADER_WORDS, PackedSnapshot};

pub(super) const SEED: u32 = 0xb05c_2026;
pub(super) const SLAB_DEPTH: u32 = 128;
pub(super) const SLABS: u32 = REGION_EDGE_CM as u32 / SLAB_DEPTH;
const SPARSE_BAND_CM: u32 = SLAB_DEPTH / 2;
const RANDOM_PRESENT: [u128; SLABS as usize] = [33_423_219, 33_423_808, 33_423_133, 33_424_025];

pub(super) fn window() -> Result<ExportWindow> {
    Ok(ExportWindow::new(RegionKey::new([-1, 0, 0])?, [2, 1, 1])?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scene {
    Checker,
    Random,
    // Mixed leaves in the first 64 cm along X, then uniform air.
    Sparse,
    // Index of a complete layer of first-level subtrees. Only rays whose
    // entire segment stays in this layer may use the resulting upload.
    Slab(u32),
}

// Each coordinate has the same material regardless of generation order
// and whether the caller is producing a full region or one layer.
fn seeded_hash(index: u32) -> u32 {
    let mut v = index ^ SEED;
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb_352d);
    v = (v ^ (v >> 15)).wrapping_mul(0x846c_a68b);
    v ^ (v >> 16)
}

pub(super) fn random_material(index: u32) -> u8 {
    (seeded_hash(index) >> 24) as u8
}

impl Scene {
    fn leaf(self, [x, y, z]: [u32; 3]) -> DenseLeaf {
        if self == Self::Sparse {
            let mut cells = [0; LEAF_CELL_COUNT];
            if x < SPARSE_BAND_CM {
                // Hash the region's x-fastest leaf index. Its top nine
                // hash bits select one x-fastest cell within the leaf.
                let leaf = x / 8 + 64 * (y / 8 + 64 * (z / 8));
                cells[(seeded_hash(leaf) >> 23) as usize] = 7;
            }
            return cells;
        }
        if let Self::Slab(layer) = self
            && z / SLAB_DEPTH != layer
        {
            return [0; LEAF_CELL_COUNT];
        }
        std::array::from_fn(|i| {
            let i = i as u32;
            let x = x + (i & 7);
            let y = y + ((i >> 3) & 7);
            let z = z + (i >> 6);
            if self == Self::Checker {
                (7 * ((x + y + z) & 1)) as u8
            } else {
                random_material(x + 512 * (y + 512 * z))
            }
        })
    }

    pub(super) fn present(self) -> u128 {
        match self {
            Self::Checker => 512_u128.pow(3) / 2,
            Self::Random => RANDOM_PRESENT.iter().sum(),
            Self::Sparse => 8 * 64 * 64,
            Self::Slab(layer) => RANDOM_PRESENT[layer as usize],
        }
    }

    fn limits(self) -> ExportLimits {
        // Both a slab and the sparse band intersect 16 first-level cubes.
        // Only the near half of each sparse cube contains mixed leaves.
        let (children, per_child, record_bytes) = match self {
            Self::Checker => (TREE_CHILD_COUNT, TREE_CHILD_COUNT, 72),
            Self::Random => (TREE_CHILD_COUNT, TREE_CHILD_COUNT, 516),
            Self::Slab(_) => (TREE_CHILD_COUNT / SLABS as usize, TREE_CHILD_COUNT, 516),
            Self::Sparse => (TREE_CHILD_COUNT / SLABS as usize, TREE_CHILD_COUNT / 2, 12),
        };
        let grandchildren = children * per_child;
        let leaves = grandchildren * TREE_CHILD_COUNT;
        ExportLimits {
            roots: 2,
            branches: 1 + children + grandchildren,
            child_refs: children + grandchildren + leaves,
            leaves,
            leaf_bytes: leaves * record_bytes,
        }
    }

    fn words(self) -> usize {
        let cap = self.limits();
        HEADER_WORDS
            + cap.roots
            + 4 * cap.branches
            + cap.child_refs
            + 2 * cap.leaves
            + cap.leaf_bytes / 4
    }

    /// Materialize the same seeded region with room for later interactive
    /// edits when the caller supplies a larger budget.
    pub(super) fn build(self, limits: TreeLimits) -> Result<TreeWorld> {
        let mut world = TreeWorld::new(RegistryKey([0xb5; 32]), limits);
        let revision = world.fill_region(0, RegionKey::new([-1, 0, 0])?, 0)?;
        world.generate_region(
            revision,
            RegionKey::new([0; 3])?,
            REGION_GENERATION_WORK,
            |p| self.leaf(p),
        )?;
        Ok(world)
    }

    pub(super) fn generate(self) -> Result<TreeSnapshot> {
        let cap = self.limits();
        let (unique, charged, serialized) = match self {
            Self::Checker => (1, 128, 72),
            // The seed visits all 512 possible single-cell positions.
            Self::Sparse => (LEAF_CELL_COUNT, LEAF_CELL_COUNT * 32, LEAF_CELL_COUNT * 12),
            Self::Random | Self::Slab(_) => (cap.leaves, cap.leaves * 1024, cap.leaf_bytes),
        };
        let world = self.build(TreeLimits {
            leaf_bytes: charged,
            leaf_entries: unique,
            branches: cap.branches,
            regions: cap.roots,
            edits: 0,
        })?;
        let stats = world.leaf_stats();
        let snapshot = world.snapshot();
        let region = CellBox::new([0; 3], [REGION_EDGE_CM; 3])?;
        if stats.live_entries != unique
            || stats.charged_payload != charged
            || stats.serialized_payload != serialized
            || world.live_branches() != cap.branches
            || snapshot.present_count(region, 1) != Query::Ready(self.present())
        {
            return Err(format!("{self:?} unexpected tree or material counts: {stats:?}").into());
        }
        eprintln!(
            "B05 {self:?} present={} unique={unique} serialized={serialized} charged={charged} branches={} child_refs={}",
            self.present(),
            cap.branches,
            cap.child_refs,
        );
        Ok(snapshot)
    }

    // Probe both limits just below the required size, then retry on the
    // same immutable source. No incomplete export or pack can be published.
    pub(super) fn pack(self, snapshot: &TreeSnapshot) -> Result<PackedSnapshot> {
        let window = window()?;
        let cap = self.limits();
        let short = ExportLimits {
            leaf_bytes: cap.leaf_bytes - 1,
            ..cap
        };
        if !matches!(
            snapshot.export(window, short),
            Err(ExportError::LeafByteBudget)
        ) {
            return Err(format!("{self:?} expected a leaf-byte refusal").into());
        }
        let export = snapshot.export(window, cap)?;
        let codec = match self {
            Self::Checker => LeafCodec::Binary,
            Self::Sparse => LeafCodec::Sparse,
            Self::Random | Self::Slab(_) => LeafCodec::Raw8,
        };
        if export.branches().len() != cap.branches
            || export.children().len() != cap.child_refs
            || export.leaves().len() != cap.leaves
            || export.leaves().iter().any(|leaf| leaf.codec() != codec)
        {
            return Err(format!("{self:?} unexpected export shape or codec").into());
        }
        let words = self.words();
        if !matches!(
            PackedSnapshot::new(&export, words - 1),
            Err(CmGpuError::WordBudget)
        ) {
            return Err(format!("{self:?} expected a word-budget refusal").into());
        }
        let packed = PackedSnapshot::new(&export, words)?;
        if packed.words().len() != words {
            return Err(format!("{self:?} unexpected packed length").into());
        }
        eprintln!(
            "B05 {self:?} {codec:?} occurrences={} exported={} packed={} bytes",
            cap.leaves,
            cap.leaf_bytes,
            words * 4,
        );
        Ok(packed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_band_has_one_seeded_cell_per_leaf_then_known_air() {
        for (origin, occupied) in [
            ([0, 0, 0], 141),
            ([8, 0, 0], 470),
            ([0, 8, 0], 400),
            ([0, 0, 8], 36),
            ([56, 504, 504], 66),
        ] {
            let mut expected = [0; LEAF_CELL_COUNT];
            expected[occupied] = 7;
            assert_eq!(Scene::Sparse.leaf(origin), expected);
        }
        for origin in [[64, 0, 0], [64, 504, 504], [504; 3]] {
            assert_eq!(Scene::Sparse.leaf(origin), [0; LEAF_CELL_COUNT]);
        }
    }

    #[test]
    fn sparse_band_interns_every_local_position_and_exports_all_occurrences() -> Result<()> {
        let scene = Scene::Sparse;
        let snapshot = scene.generate()?;
        let packed = scene.pack(&snapshot)?;
        assert_eq!(size_of_val(packed.words()), 797_080);
        Ok(())
    }

    #[test]
    fn seeded_x_fastest_materials_are_stable_across_layers() {
        let first = Scene::Random.leaf([0; 3]);
        assert_eq!(&first[..4], &[70, 235, 33, 163]);
        assert_eq!((first[8], first[64]), (182, 74));
        assert_eq!(Scene::Random.leaf([504; 3])[511], 177);
        for layer in 0..SLABS {
            let origin = [16, 32, layer * SLAB_DEPTH];
            assert_eq!(Scene::Slab(layer).leaf(origin), Scene::Random.leaf(origin));
            assert_eq!(Scene::Slab((layer + 1) % SLABS).leaf(origin), [0; 512]);
            let checker = Scene::Checker.leaf(origin);
            assert_eq!(
                (checker[0], checker[1], checker[8], checker[64]),
                (0, 7, 7, 7)
            );
        }
    }

    #[test]
    fn only_full_random_exceeds_the_default_binding() {
        let default = wgpu::Limits::default().max_storage_buffer_binding_size;
        for (scene, bytes) in [
            (Scene::Checker, 22_103_384),
            (Scene::Random, 138_495_320),
            (Scene::Slab(0), 34_623_896),
        ] {
            assert_eq!(scene.words() * 4, bytes);
            assert_eq!(bytes as u64 > default, scene == Scene::Random);
        }
    }
}
