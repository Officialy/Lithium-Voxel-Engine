//! Checked accepted-event persistence; decoding never re-solves or regrows a graph.

mod codec;
#[cfg(test)]
mod tests;

use super::graph::{ChannelGraph, ChannelNode, GraphError, MAX_REFERENCE_NODES};
use super::pulse::PulseError;
use super::schedule::EventKey;
use super::thunder::mapping::{MappingError, MappingPulse};

const MAX_PULSES: usize = 8;
const MAX_RECORD_BYTES: usize = 16 * 1024 * 1024;

/// Count and combined payload limits, checked before reserving decoded storage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecordLimits {
    /// Maximum accepted graph nodes, in 1..=65,536.
    pub max_nodes: usize,
    /// Maximum nonempty pulse sequence, in 1..=8.
    pub max_pulses: usize,
    /// Encoded bytes plus retained graph/pulse vector payload, at most 16 MiB.
    /// Borrowed inputs, fixed owners and allocator bookkeeping are excluded.
    pub max_bytes: usize,
}

impl Default for RecordLimits {
    fn default() -> Self {
        Self {
            max_nodes: 8192,
            max_pulses: 8,
            max_bytes: 2 * 1024 * 1024,
        }
    }
}

/// Unsupported, malformed or unadmitted accepted-event data.
#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    /// Caller limits exceed the documented hard limits or admit no objects.
    #[error("invalid accepted-event record limits")]
    InvalidLimits,
    /// A record has no graph or exceeds its admitted node count.
    #[error("accepted-event node budget exceeded")]
    NodeBudget,
    /// A record has no pulses or exceeds its admitted pulse count.
    #[error("accepted-event pulse budget exceeded")]
    PulseBudget,
    /// Encoded and retained payload cannot fit the caller's byte budget.
    #[error("accepted-event byte budget exceeded")]
    ByteBudget,
    /// Magic, flags or reserved bytes are invalid.
    #[error("invalid accepted-event record header or reserved field")]
    InvalidHeader,
    /// This reader cannot interpret the requested version/model.
    #[error("unsupported accepted-event record version {0}")]
    UnsupportedVersion(u16),
    /// Declared records do not fit the available bytes.
    #[error("accepted-event record is truncated")]
    Truncated,
    /// Bytes remain after the complete declared canonical record.
    #[error("accepted-event record has trailing bytes")]
    TrailingBytes,
    /// Node serials, parent order, root semantics or polarity are noncanonical.
    #[error("accepted-event node topology is not canonical")]
    NonCanonicalNode,
    /// Pulse serials repeat or are not in strictly increasing encoded order.
    #[error("accepted-event pulse IDs are duplicate or noncanonical")]
    DuplicatePulseId,
    /// Graph geometry, positive edge lengths or parent-relative timing is invalid.
    #[error(transparent)]
    Graph(#[from] GraphError),
    /// Heidler shape or propagation description is invalid.
    #[error(transparent)]
    Pulse(#[from] PulseError),
    /// Origin, event-relative timing, duration or current share violates mapping.
    #[error(transparent)]
    Mapping(#[from] MappingError),
    /// A fallible bounded reservation failed.
    #[error("unable to reserve accepted-event record storage")]
    Allocation,
}

/// Immutable accepted topology and pulse descriptions with replay identity.
///
/// The opaque provenance words are host-owned. Loading does not validate a world
/// snapshot, authorize voxel edits, or reinterpret material electrical semantics.
/// The source seed reproduces preparation choices, not field-growth decisions.
pub struct AcceptedEvent {
    key: EventKey,
    source_seed: u64,
    provenance: [u64; 4],
    graph: ChannelGraph,
    pulses: Vec<MappingPulse>,
}

impl AcceptedEvent {
    /// Copy a validated accepted graph and canonicalize a nonempty pulse sequence.
    ///
    /// Count, work and byte limits are checked before allocation. Node positions
    /// retain their exact finite IEEE-754 bits, including signed zero. Pulse IDs
    /// are sorted once and must be unique. No lightning growth runs here.
    pub fn capture(
        key: EventKey,
        source_seed: u64,
        provenance: [u64; 4],
        graph: &ChannelGraph,
        pulses: &[MappingPulse],
        limits: RecordLimits,
    ) -> Result<Self, RecordError> {
        preflight(graph.nodes().len(), pulses.len(), limits)?;
        for (index, pulse) in pulses.iter().enumerate() {
            pulse.validate_for_graph(graph)?;
            if pulses[..index]
                .iter()
                .any(|earlier| earlier.pulse_id == pulse.pulse_id)
            {
                return Err(RecordError::DuplicatePulseId);
            }
        }
        let root = &graph.nodes()[0];
        let mut accepted = ChannelGraph::new(
            graph.anchor_cm(),
            root.position_m,
            root.birth_time_us,
            graph.nodes().len(),
        )?;
        for node in graph.nodes().iter().skip(1) {
            accepted.append(
                node.parent.ok_or(RecordError::NonCanonicalNode)?,
                node.position_m,
                node.birth_time_us,
                node.polarity.ok_or(RecordError::NonCanonicalNode)?,
            )?;
        }
        let mut copied = Vec::new();
        copied
            .try_reserve_exact(pulses.len())
            .map_err(|_| RecordError::Allocation)?;
        copied.extend_from_slice(pulses);
        copied.sort_unstable_by_key(|pulse| pulse.pulse_id);
        let event = Self {
            key,
            source_seed,
            provenance,
            graph: accepted,
            pulses: copied,
        };
        event.validate_storage(limits)?;
        Ok(event)
    }

    /// Persistent storm lineage and event serial.
    pub fn key(&self) -> EventKey {
        self.key
    }

    /// Original seed used by visual/acoustic source preparation.
    pub fn source_seed(&self) -> u64 {
        self.source_seed
    }

    /// Caller-bound opaque snapshot/profile/model provenance.
    pub fn provenance(&self) -> [u64; 4] {
        self.provenance
    }

    /// Accepted physical graph; decoding reconstructs these nodes directly.
    pub fn graph(&self) -> &ChannelGraph {
        &self.graph
    }

    /// Validated pulses in strictly increasing event-local ID order.
    pub fn pulses(&self) -> &[MappingPulse] {
        &self.pulses
    }

    fn validate_storage(&self, limits: RecordLimits) -> Result<usize, RecordError> {
        let encoded = preflight(self.graph.nodes().len(), self.pulses.len(), limits)?;
        let retained =
            self.graph.allocated_bytes() + self.pulses.capacity() * size_of::<MappingPulse>();
        if retained
            .checked_add(encoded)
            .is_none_or(|total| total > limits.max_bytes)
        {
            return Err(RecordError::ByteBudget);
        }
        Ok(encoded)
    }
}

fn preflight(nodes: usize, pulses: usize, limits: RecordLimits) -> Result<usize, RecordError> {
    if !(1..=MAX_REFERENCE_NODES).contains(&limits.max_nodes)
        || !(1..=MAX_PULSES).contains(&limits.max_pulses)
        || !(1..=MAX_RECORD_BYTES).contains(&limits.max_bytes)
    {
        return Err(RecordError::InvalidLimits);
    }
    if nodes == 0 || nodes > limits.max_nodes {
        return Err(RecordError::NodeBudget);
    }
    if pulses == 0 || pulses > limits.max_pulses {
        return Err(RecordError::PulseBudget);
    }
    let encoded = codec::HEADER_BYTES + nodes * codec::NODE_BYTES + pulses * codec::PULSE_BYTES;
    let retained = nodes * size_of::<ChannelNode>() + pulses * size_of::<MappingPulse>();
    if encoded + retained > limits.max_bytes {
        return Err(RecordError::ByteBudget);
    }
    Ok(encoded)
}
