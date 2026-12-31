use super::layout::{Branch, Header, LeafDescriptor, check_window};
use super::{CmGpuError, HEADER_WORDS, SNAPSHOT_MAGIC, SNAPSHOT_VERSION};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{ExportRef, ExportWindow, SnapshotExport};

/// Immutable, contiguous V1 GPU words plus their CPU world association.
/// Packing does not retain a tree/store handle or change the source snapshot.
#[derive(Clone, Debug)]
pub struct PackedSnapshot {
    words: Vec<u32>,
    window: ExportWindow,
    registry: RegistryKey,
    revision: u64,
}

impl PackedSnapshot {
    /// Pack a trusted bounded export within a caller-provided word budget.
    /// This allowance covers serialized words, not allocator overhead.
    pub fn new(export: &SnapshotExport, max_words: usize) -> Result<Self, CmGpuError> {
        check_window(export.window())?;
        let words = pack_words(export, max_words, SNAPSHOT_VERSION)?;
        Ok(Self {
            words,
            window: export.window(),
            registry: export.registry(),
            revision: export.revision(),
        })
    }

    /// Complete immutable storage-buffer words, header first.
    pub fn words(&self) -> &[u32] {
        &self.words
    }

    /// Integer world anchor and extents attached to this particular upload.
    pub fn window(&self) -> ExportWindow {
        self.window
    }

    /// Pinned material-registry fingerprint.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// Source snapshot revision; not a globally unique cache key.
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

// The public constructor for each version validates its own root limits.
pub(super) fn pack_words(
    export: &SnapshotExport,
    max_words: usize,
    version: u32,
) -> Result<Vec<u32>, CmGpuError> {
    let nodes = export.branches().len();
    let leaves = export.leaves().len();
    if nodes > 1 << 30 || leaves > 1 << 30 {
        return Err(CmGpuError::Overflow);
    }
    let node_base = sum(HEADER_WORDS, export.roots().len())?;
    let children_base = sum(node_base, product(nodes, 4)?)?;
    let leaves_base = sum(children_base, export.children().len())?;
    let payload_base = sum(leaves_base, product(leaves, 2)?)?;
    let payload_words = export
        .leaves()
        .iter()
        .try_fold(0, |count, leaf| sum(count, leaf.encoded_len() / 4))?;
    let total = sum(payload_base, payload_words)?;
    let total_u32 = narrow(total)?;
    if total > max_words {
        return Err(CmGpuError::WordBudget);
    }
    let [nx, ny, nz] = export.window().regions();
    let header = Header {
        words: [
            SNAPSHOT_MAGIC,
            version,
            total_u32,
            narrow(export.roots().len())?,
            nx,
            ny,
            nz,
            narrow(node_base)?,
            narrow(nodes)?,
            narrow(children_base)?,
            narrow(export.children().len())?,
            narrow(leaves_base)?,
            narrow(leaves)?,
            narrow(payload_base)?,
            narrow(payload_words)?,
            0,
        ],
    };
    let mut words = Vec::new();
    words
        .try_reserve_exact(total)
        .map_err(|_| CmGpuError::Allocation)?;
    words.extend_from_slice(&header.words);
    words.extend(export.roots().iter().copied().map(reference));
    for branch in export.branches() {
        let record = Branch {
            first_child: branch.first_child,
            mask_lo: branch.mask as u32,
            mask_hi: (branch.mask >> 32) as u32,
            default_material: u32::from(branch.default_material),
        };
        words.extend_from_slice(bytemuck::cast_slice(&[record]));
    }
    words.extend(export.children().iter().copied().map(reference));
    let mut offset = 0;
    for leaf in export.leaves() {
        let record = LeafDescriptor {
            offset,
            byte_len: narrow(leaf.encoded_len())?,
        };
        words.extend_from_slice(bytemuck::cast_slice(&[record]));
        offset += record.byte_len / 4;
    }
    for leaf in export.leaves() {
        for bytes in leaf.as_bytes().as_chunks::<4>().0 {
            words.push(u32::from_le_bytes(*bytes));
        }
    }
    debug_assert_eq!(words.len(), total);
    Ok(words)
}

fn reference(value: ExportRef) -> u32 {
    match value {
        ExportRef::Unknown => 3 << 30,
        ExportRef::Uniform(material) => u32::from(material),
        ExportRef::Branch(index) => (1 << 30) | index,
        ExportRef::Leaf(index) => (2 << 30) | index,
    }
}

fn sum(a: usize, b: usize) -> Result<usize, CmGpuError> {
    a.checked_add(b).ok_or(CmGpuError::Overflow)
}

fn product(a: usize, b: usize) -> Result<usize, CmGpuError> {
    a.checked_mul(b).ok_or(CmGpuError::Overflow)
}

fn narrow(value: usize) -> Result<u32, CmGpuError> {
    u32::try_from(value).map_err(|_| CmGpuError::Overflow)
}
