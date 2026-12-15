//! Standalone, metre-local botanical assets and bounded centimetre sampling.
//!
//! These assets are not installed in the legacy terrain pipeline. Recipes,
//! parent attachments and foliage remain independent of voxel resolution.
//! Semantic voxel classes require an explicit material-registry mapping before
//! any world integration.

mod grow;
mod model;
mod species;
mod stand;
pub use stand::{BranchCuts, Planting, grow_in_stand};
mod voxel;
mod woodland;
pub use woodland::Woodland;

pub use grow::generate;
pub use model::{Attachment, Branch, BranchPoint, Bud, Foliage, FoliageKind, TreeAsset};
pub use species::{GenerationLimits, Habit, Species, TreeCatalogue, TreeRecipe};
pub use voxel::{
    BakeError, BakeLimits, BakedTree, RegionCache, VOXELIZER_VERSION, VoxelCrop, VoxelSampler,
};

/// Version of the standalone tree graph and seeded recipe interpretation.
pub const ARBOR_VERSION: u32 = 3;

/// Invalid inputs or a refused bounded generation request.
#[derive(Debug, thiserror::Error)]
pub enum TreeError {
    /// A physical recipe is inconsistent or outside the supported asset bounds.
    #[error("invalid tree recipe: {0}")]
    InvalidRecipe(&'static str),
    /// A graph is disconnected, malformed or contains invalid geometry.
    #[error("invalid tree graph: {0}")]
    InvalidGraph(&'static str),
    /// A request exceeds a declared work or allocation limit.
    #[error("tree budget exceeded: {0}")]
    Budget(&'static str),
    /// A recipe catalogue could not be parsed.
    #[error("invalid tree catalogue: {0}")]
    Catalogue(String),
}
