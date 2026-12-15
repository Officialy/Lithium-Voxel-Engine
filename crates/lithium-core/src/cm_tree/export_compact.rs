//! Exports in which identical leaves and identical branch subtrees each
//! occupy one record.
//!
//! A branch is identified by its default material, exception mask and
//! the references of its children, which are interned first. Two
//! branches therefore share one index exactly when their subtrees decode
//! to the same cells at the same depth-relative positions. Indices are
//! assigned in post-order of first occurrence over x-fast roots, so the
//! output depends only on content, never on pointer identity or edit
//! history. Every budget counts distinct records only and is checked
//! before the record is admitted; canonical leaf bytes are cloned only
//! after the whole window has been admitted.

use super::super::{Node, TreeSnapshot};
use super::{
    ExportBranch, ExportError, ExportLimits, ExportRef, ExportWindow, SnapshotExport, admit,
    admit_indexed,
};
use crate::cm_leaf::CompressedLeaf;
use std::collections::BTreeMap;

/// Totally ordered encoding of a child reference for interning keys.
fn code(reference: ExportRef) -> u64 {
    match reference {
        ExportRef::Uniform(material) => u64::from(material),
        ExportRef::Branch(index) => (1 << 32) | u64::from(index),
        ExportRef::Leaf(index) => (2 << 32) | u64::from(index),
        ExportRef::Unknown => 3 << 32,
    }
}

/// Default material, exception mask and child codes of one branch.
type BranchKey = (u8, u64, Box<[u64]>);

struct Interner<'a> {
    limits: ExportLimits,
    leaves: BTreeMap<&'a [u8], u32>,
    leaf_order: Vec<&'a CompressedLeaf>,
    leaf_bytes: usize,
    branches: BTreeMap<BranchKey, u32>,
    /// Pointer-identical subtrees already interned. A lookup shortcut
    /// only: the content key would return the same reference.
    seen: BTreeMap<usize, ExportRef>,
    output: SnapshotExport,
}

fn reserve<T>(vector: &mut Vec<T>, extra: usize) -> Result<(), ExportError> {
    vector
        .try_reserve(extra)
        .map_err(|_| ExportError::Allocation)
}

impl<'a> Interner<'a> {
    fn leaf(&mut self, leaf: &'a CompressedLeaf) -> Result<ExportRef, ExportError> {
        if let Some(&index) = self.leaves.get(leaf.as_bytes()) {
            return Ok(ExportRef::Leaf(index));
        }
        let count = admit_indexed(
            self.leaf_order.len(),
            1,
            self.limits.leaves,
            ExportError::LeafBudget,
        )?;
        self.leaf_bytes = admit(
            self.leaf_bytes,
            leaf.encoded_len(),
            self.limits.leaf_bytes,
            ExportError::LeafByteBudget,
        )?;
        let index = u32::try_from(count - 1).map_err(|_| ExportError::Overflow)?;
        reserve(&mut self.leaf_order, 1)?;
        self.leaf_order.push(leaf);
        self.leaves.insert(leaf.as_bytes(), index);
        Ok(ExportRef::Leaf(index))
    }

    fn node(&mut self, node: &'a Node) -> Result<ExportRef, ExportError> {
        let branch = match node {
            Node::Uniform(material) => return Ok(ExportRef::Uniform(*material)),
            Node::Leaf(handle) => return self.leaf(handle.leaf()),
            Node::Branch(branch) => branch,
        };
        let pointer = std::sync::Arc::as_ptr(branch) as usize;
        if let Some(&reference) = self.seen.get(&pointer) {
            return Ok(reference);
        }
        let mut children = Vec::new();
        reserve(&mut children, branch.children.len())?;
        for child in &branch.children {
            children.push(self.node(child)?);
        }
        let key: BranchKey = (
            branch.default,
            branch.mask,
            children.iter().copied().map(code).collect(),
        );
        let reference = match self.branches.get(&key) {
            Some(&index) => ExportRef::Branch(index),
            None => {
                let output = &mut self.output;
                let count = admit_indexed(
                    output.branches.len(),
                    1,
                    self.limits.branches,
                    ExportError::BranchBudget,
                )?;
                let first = output.children.len();
                admit_indexed(
                    first,
                    children.len(),
                    self.limits.child_refs,
                    ExportError::ChildRefBudget,
                )?;
                let index = u32::try_from(count - 1).map_err(|_| ExportError::Overflow)?;
                let first_child = u32::try_from(first).map_err(|_| ExportError::Overflow)?;
                reserve(&mut output.branches, 1)?;
                reserve(&mut output.children, children.len())?;
                output.children.extend_from_slice(&children);
                output.branches.push(ExportBranch {
                    default_material: branch.default,
                    mask: branch.mask,
                    first_child,
                });
                self.branches.insert(key, index);
                ExportRef::Branch(index)
            }
        };
        self.seen.insert(pointer, reference);
        Ok(reference)
    }
}

impl TreeSnapshot {
    /// As [`Self::export_shared`], but identical branch subtrees also share
    /// one index. Branch and leaf indices follow post-order of first
    /// occurrence, so a parent's index exceeds its children's. Every limit
    /// except `roots` counts distinct records; `child_refs` counts the
    /// child spans of distinct branches. Roots keep x-fast order and
    /// unknown roots stay distinct from air. The decoded cells equal
    /// those of [`Self::export`]. No partial result is returned on failure.
    pub fn export_compact(
        &self,
        window: ExportWindow,
        limits: ExportLimits,
    ) -> Result<SnapshotExport, ExportError> {
        let roots = window.root_count()?;
        if roots > limits.roots {
            return Err(ExportError::RootBudget);
        }
        let mut interner = Interner {
            limits,
            leaves: BTreeMap::new(),
            leaf_order: Vec::new(),
            leaf_bytes: 0,
            branches: BTreeMap::new(),
            seen: BTreeMap::new(),
            output: SnapshotExport {
                window,
                revision: self.revision(),
                registry: self.registry(),
                roots: Vec::new(),
                branches: Vec::new(),
                children: Vec::new(),
                leaves: Vec::new(),
            },
        };
        let mut references = Vec::new();
        references
            .try_reserve_exact(roots)
            .map_err(|_| ExportError::Allocation)?;
        for index in 0..roots {
            references.push(match self.roots.get(&window.root_key(index)) {
                Some(node) => interner.node(node)?,
                None => ExportRef::Unknown,
            });
        }
        let Interner {
            leaf_order,
            mut output,
            ..
        } = interner;
        output.roots = references;
        output
            .leaves
            .try_reserve_exact(leaf_order.len())
            .map_err(|_| ExportError::Allocation)?;
        output.leaves.extend(leaf_order.into_iter().cloned());
        Ok(output)
    }
}
