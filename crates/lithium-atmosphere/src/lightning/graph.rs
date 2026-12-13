//! Persistent tree topology in a bounded local metre frame.

use thiserror::Error;

/// Maximum nodes admitted by this CPU reference representation.
pub const MAX_REFERENCE_NODES: usize = 65_536;

/// Stable append-only node serial within one channel event, never a world pool index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeId(pub u32);

impl NodeId {
    /// Index of this serial in the append-only canonical node sequence.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Sign of the advancing leader; positive growth follows the electric field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderPolarity {
    /// A positive leader follows decreasing potential.
    Positive,
    /// A negative leader follows increasing potential.
    Negative,
}

impl LeaderPolarity {
    /// Multiplier for the outward channel-to-air potential drop.
    pub fn sign(self) -> f64 {
        match self {
            Self::Positive => 1.0,
            Self::Negative => -1.0,
        }
    }
}

/// One physical macro node; visual subdivisions do not add nodes here.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelNode {
    /// Stable serial, equal to the node's canonical append position.
    pub id: NodeId,
    /// Existing parent, or `None` for the single neutral seed.
    pub parent: Option<NodeId>,
    /// Metres relative to the graph's integer-centimetre world anchor.
    pub position_m: [f64; 3],
    /// Physical time in microseconds relative to the event's time origin.
    pub birth_time_us: u64,
    /// Polarity of the advancing branch; the initiating seed is neutral.
    pub polarity: Option<LeaderPolarity>,
}

/// Input or capacity failures that leave the existing graph unchanged.
#[derive(Debug, Error, PartialEq)]
pub enum GraphError {
    /// A finite reference allocation is required before graph construction.
    #[error("node capacity must be in 1..={MAX_REFERENCE_NODES}")]
    InvalidCapacity,
    /// The caller-supplied node does not belong to this graph.
    #[error("node {0:?} is not in this graph")]
    UnknownNode(NodeId),
    /// A position or resulting distance is not finite.
    #[error("channel positions and distances must be finite")]
    NonFiniteGeometry,
    /// An edge must have positive physical length.
    #[error("channel edges must have positive length")]
    ZeroLengthEdge,
    /// A child cannot predate the segment from which it grew.
    #[error("a child birth time precedes its parent")]
    BirthBeforeParent,
    /// No more macro nodes may be admitted to this event.
    #[error("the configured node budget is exhausted")]
    NodeBudget,
    /// Allocating the bounded graph storage was unsuccessful.
    #[error("unable to reserve channel graph storage")]
    Allocation,
}

/// A connected append-only channel tree with stable event-local identities.
///
/// Appending checks topology, finite geometry, time and capacity. Geometry
/// collision/attachment validation belongs to the caller's world snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelGraph {
    anchor_cm: [i64; 3],
    max_nodes: usize,
    nodes: Vec<ChannelNode>,
}

impl ChannelGraph {
    /// Starts a neutral seed and reserves the explicitly bounded node capacity.
    pub fn new(
        anchor_cm: [i64; 3],
        root_position_m: [f64; 3],
        root_birth_time_us: u64,
        max_nodes: usize,
    ) -> Result<Self, GraphError> {
        if !(1..=MAX_REFERENCE_NODES).contains(&max_nodes) {
            return Err(GraphError::InvalidCapacity);
        }
        if !root_position_m.iter().all(|x| x.is_finite()) {
            return Err(GraphError::NonFiniteGeometry);
        }
        let mut nodes = Vec::new();
        nodes
            .try_reserve_exact(max_nodes)
            .map_err(|_| GraphError::Allocation)?;
        nodes.push(ChannelNode {
            id: NodeId(0),
            parent: None,
            position_m: root_position_m,
            birth_time_us: root_birth_time_us,
            polarity: None,
        });
        Ok(Self {
            anchor_cm,
            max_nodes,
            nodes,
        })
    }

    /// Integer world anchor; subtract anchors before converting to floating metres.
    pub fn anchor_cm(&self) -> [i64; 3] {
        self.anchor_cm
    }

    /// Canonical stable append order, suitable for explicit replay/export.
    pub fn nodes(&self) -> &[ChannelNode] {
        &self.nodes
    }

    /// Retrieves a node while preserving invalid-identity errors at the API boundary.
    pub fn node(&self, id: NodeId) -> Result<&ChannelNode, GraphError> {
        self.nodes
            .get(id.index())
            .ok_or(GraphError::UnknownNode(id))
    }

    /// Number of macro nodes allocated to this event's capacity budget.
    pub fn max_nodes(&self) -> usize {
        self.max_nodes
    }

    /// Allocated node storage in bytes, excluding the fixed-size graph owner.
    pub fn allocated_bytes(&self) -> usize {
        self.nodes.capacity() * size_of::<ChannelNode>()
    }

    /// Adds one child without changing existing IDs or coordinates.
    pub fn append(
        &mut self,
        parent: NodeId,
        position_m: [f64; 3],
        birth_time_us: u64,
        polarity: LeaderPolarity,
    ) -> Result<NodeId, GraphError> {
        if self.nodes.len() == self.max_nodes {
            return Err(GraphError::NodeBudget);
        }
        let parent_node = self.node(parent)?;
        let length = distance_m(parent_node.position_m, position_m)?;
        if length == 0.0 {
            return Err(GraphError::ZeroLengthEdge);
        }
        if birth_time_us < parent_node.birth_time_us {
            return Err(GraphError::BirthBeforeParent);
        }
        // Capacity is capped below u32::MAX at construction.
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(ChannelNode {
            id,
            parent: Some(parent),
            position_m,
            birth_time_us,
            polarity: Some(polarity),
        });
        Ok(id)
    }

    /// Length of the edge ending at `id`, or zero for the root.
    pub fn edge_length_m(&self, id: NodeId) -> Result<f64, GraphError> {
        let node = self.node(id)?;
        match node.parent {
            Some(parent) => distance_m(self.node(parent)?.position_m, node.position_m),
            None => Ok(0.0),
        }
    }

    /// Arclength from a particular pulse origin to every canonical node.
    ///
    /// Rerooting changes only this derived distance table. A ground return pulse
    /// uses its attachment node rather than the original initiating seed.
    pub fn distances_from(&self, origin: NodeId) -> Result<Vec<f64>, GraphError> {
        self.node(origin)?;
        let mut distances = Vec::new();
        distances
            .try_reserve_exact(self.nodes.len())
            .map_err(|_| GraphError::Allocation)?;
        distances.resize(self.nodes.len(), f64::NAN);
        distances[origin.index()] = 0.0;
        let mut current = origin;
        while let Some(parent) = self.nodes[current.index()].parent {
            distances[parent.index()] =
                checked_sum(distances[current.index()], self.edge_length_m(current)?)?;
            current = parent;
        }
        // Parents always precede children, and every ancestor of origin is set.
        for node in &self.nodes {
            if distances[node.id.index()].is_nan()
                && let Some(parent) = node.parent
            {
                distances[node.id.index()] =
                    checked_sum(distances[parent.index()], self.edge_length_m(node.id)?)?;
            }
        }
        Ok(distances)
    }
}

fn checked_sum(a: f64, b: f64) -> Result<f64, GraphError> {
    let sum = a + b;
    if sum.is_finite() {
        Ok(sum)
    } else {
        Err(GraphError::NonFiniteGeometry)
    }
}

fn distance_m(a: [f64; 3], b: [f64; 3]) -> Result<f64, GraphError> {
    if !a.iter().chain(b.iter()).all(|x| x.is_finite()) {
        return Err(GraphError::NonFiniteGeometry);
    }
    let distance = (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]);
    if distance.is_finite() {
        Ok(distance)
    } else {
        Err(GraphError::NonFiniteGeometry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rerooted_distances_follow_branches_not_euclidean_distance() {
        let mut graph = ChannelGraph::new([-100, 200, 0], [0.0; 3], 10, 5).unwrap();
        let a = graph
            .append(NodeId(0), [3.0, 0.0, 0.0], 11, LeaderPolarity::Positive)
            .unwrap();
        let b = graph
            .append(a, [3.0, 4.0, 0.0], 12, LeaderPolarity::Positive)
            .unwrap();
        let c = graph
            .append(NodeId(0), [0.0, 0.0, 2.0], 13, LeaderPolarity::Negative)
            .unwrap();
        assert_eq!(
            graph.distances_from(NodeId(0)).unwrap(),
            [0.0, 3.0, 7.0, 2.0]
        );
        assert_eq!(graph.distances_from(b).unwrap(), [7.0, 4.0, 0.0, 9.0]);
        assert_eq!(graph.distances_from(c).unwrap(), [2.0, 5.0, 9.0, 0.0]);
        assert_eq!(graph.anchor_cm(), [-100, 200, 0]);
        assert_eq!(graph.nodes()[b.index()].parent, Some(a));
    }

    #[test]
    fn invalid_appends_preserve_existing_graph() {
        let mut graph = ChannelGraph::new([0; 3], [0.0; 3], 10, 2).unwrap();
        let original = graph.clone();
        for (parent, position, time, error) in [
            (
                NodeId(7),
                [1.0, 0.0, 0.0],
                10,
                GraphError::UnknownNode(NodeId(7)),
            ),
            (NodeId(0), [0.0; 3], 10, GraphError::ZeroLengthEdge),
            (
                NodeId(0),
                [f64::NAN, 0.0, 0.0],
                10,
                GraphError::NonFiniteGeometry,
            ),
            (NodeId(0), [1.0, 0.0, 0.0], 9, GraphError::BirthBeforeParent),
        ] {
            assert_eq!(
                graph.append(parent, position, time, LeaderPolarity::Positive),
                Err(error)
            );
            assert_eq!(graph, original);
        }
        graph
            .append(NodeId(0), [1.0, 0.0, 0.0], 11, LeaderPolarity::Positive)
            .unwrap();
        assert_eq!(
            graph.append(NodeId(0), [2.0, 0.0, 0.0], 12, LeaderPolarity::Positive),
            Err(GraphError::NodeBudget)
        );
    }

    #[test]
    fn capacity_and_nonfinite_root_are_rejected() {
        assert_eq!(
            ChannelGraph::new([0; 3], [0.0; 3], 0, 0),
            Err(GraphError::InvalidCapacity)
        );
        assert_eq!(
            ChannelGraph::new([0; 3], [0.0; 3], 0, MAX_REFERENCE_NODES + 1),
            Err(GraphError::InvalidCapacity)
        );
        assert_eq!(
            ChannelGraph::new([0; 3], [f64::INFINITY; 3], 0, 1),
            Err(GraphError::NonFiniteGeometry)
        );
    }
}
