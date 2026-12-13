//! Bounded presentation curves derived from immutable electrical macro edges.
//!
//! An ancestor-only Hermite backbone rounds macro corners. Seeded dyadic detail
//! does not change graph topology, physical arclength, birth times or sound
//! sources. The accepted field-driven chords constrain this presentation; the
//! displaced curve is not a subcell field solve or a solid-clearance test.

use std::ops::Range;

use thiserror::Error;

use super::graph::{ChannelGraph, ChannelNode, GraphError, NodeId};

/// Absolute subdivision depth cap; an edge produces at most 1,024 segments.
pub const MAX_REFINEMENT_DEPTH: u8 = 10;
/// Absolute segment cap for one reference result.
pub const MAX_REFINED_SEGMENTS: usize = 1_048_576;
/// Absolute retained-memory cap, including the fixed result owner.
pub const MAX_REFINEMENT_BYTES: usize = 256 * 1024 * 1024;

/// Worker-side curve detail and independent count/byte admission limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefinementConfig {
    /// Dyadic segments per macro edge are `2^depth`; zero retains macro chords.
    pub depth: u8,
    /// First-level displacement as a fraction of macro-edge length, in `[0, 0.25]`.
    pub roughness: f64,
    /// Per-level displacement multiplier, in `[0, 1)`.
    pub decay: f64,
    /// Endpoint derivative magnitude relative to edge length, in `[0, 1]`.
    pub tangent_scale: f64,
    /// Detail identity, independent of electrical-growth and acoustic streams.
    pub seed: u64,
    /// Caller segment limit, also subject to `MAX_REFINED_SEGMENTS`.
    pub max_segments: usize,
    /// Caller retained-byte limit, also subject to `MAX_REFINEMENT_BYTES`.
    pub max_bytes: usize,
}

impl Default for RefinementConfig {
    fn default() -> Self {
        Self {
            depth: 4,
            roughness: 0.055,
            decay: 0.45,
            tangent_scale: 1.0,
            seed: 0,
            max_segments: 262_144,
            max_bytes: 64 * 1024 * 1024,
        }
    }
}

/// Identity remains unchanged when a dyadic sample survives a finer LOD.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RefinedPointId {
    /// The exact original endpoint; shared junctions retain the same identity.
    Node(NodeId),
    /// Interior edge sample in reduced dyadic form (`numerator` is odd).
    Edge {
        /// Stable child-node serial identifying the physical edge.
        child: NodeId,
        /// Odd numerator of the canonical coordinate.
        numerator: u32,
        /// Denominator is `2^depth`.
        depth: u8,
    },
}

/// One sampled presentation point with separate physical and visual metrics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefinedPoint {
    /// Stable macro-node or reduced dyadic identity.
    pub id: RefinedPointId,
    /// Metres relative to the unchanged channel anchor.
    pub position_m: [f64; 3],
    /// Exact dyadic macro-edge coordinate in `[0, 1]`, independent of detail.
    pub canonical_u: f64,
    /// Seed-rooted physical macro-chord arclength, never visual curve length.
    /// A rerooted pulse needs its own origin-aware macro-edge distance mapping.
    pub physical_arclength_m: f64,
    /// Cumulative sampled curve length from this edge's start; LOD dependent.
    pub visual_arclength_m: f64,
    /// Macro birth interpolation, rounded down to an integer microsecond.
    pub birth_time_us: u64,
}

/// One complete edge block in canonical child-node order.
#[derive(Clone, Debug, PartialEq)]
pub struct RefinedEdge {
    /// Original parent endpoint.
    pub parent: NodeId,
    /// Original child endpoint and stable edge identity.
    pub child: NodeId,
    /// Physical chord length used by pulse/source coordinates.
    pub macro_length_m: f64,
    /// Physical seed-rooted arclength at the parent.
    pub root_start_arclength_m: f64,
    /// Sampled presentation length; not an electrical or acoustic coordinate.
    pub visual_length_m: f64,
    /// Analytic seeded-displacement bound from the Hermite backbone, not a collision bound.
    pub detail_envelope_m: f64,
    points: Range<usize>,
}

impl RefinedEdge {
    /// Range in `RefinedChannel::points()`, including both exact endpoints.
    pub fn point_range(&self) -> Range<usize> {
        self.points.clone()
    }
}

/// Invalid settings, unrepresentable geometry or rejected bounded allocation.
#[derive(Debug, Error, PartialEq)]
pub enum RefinementError {
    /// Shape settings or declared hard limits are invalid.
    #[error("invalid refinement settings or hard limits")]
    InvalidConfig,
    /// The complete requested refinement would exceed the segment budget.
    #[error("refinement needs {required} segments but the limit is {limit}")]
    SegmentBudget {
        /// Requested complete segment count.
        required: usize,
        /// Caller limit.
        limit: usize,
    },
    /// The complete requested or retained storage exceeds the byte budget.
    #[error("refinement needs {required} bytes but the limit is {limit}")]
    ByteBudget {
        /// Required or actually retained bytes.
        required: usize,
        /// Caller limit.
        limit: usize,
    },
    /// Geometry or derived curve/arclength cannot be represented finitely.
    #[error("refinement geometry and derived arclength must be finite")]
    NonFiniteGeometry,
    /// Checked sizing exceeded the platform's addressable range.
    #[error("refinement sizing overflow")]
    SizeOverflow,
    /// Bounded storage could not be reserved.
    #[error("unable to reserve refinement storage")]
    Allocation,
    /// An input graph operation rejected an identity or distance.
    #[error(transparent)]
    Graph(#[from] GraphError),
}

/// Immutable worker-built presentation output with two retained flat buffers.
///
/// Complete edge blocks make existing output a prefix after graph appends.
/// At finer depth, retained dyadic positions/identities and physical coordinates
/// are exact on the same platform; sampled visual arclength is LOD dependent.
/// The underlying finite curves share endpoint derivatives in macro-distance
/// coordinates at non-root junctions (zero when `tangent_scale` is zero).
/// Their sampled polylines are only position-continuous. Floating-point rounding
/// can collapse adjacent samples; consumers must handle zero-length segments. Arbitrary
/// U-turns can overshoot or cross: this type makes no collision-free guarantee.
#[derive(Clone, Debug, PartialEq)]
pub struct RefinedChannel {
    anchor_cm: [i64; 3],
    edges: Vec<RefinedEdge>,
    points: Vec<RefinedPoint>,
    segment_count: usize,
}

impl RefinedChannel {
    /// Refines every edge or returns an error; never mutates the input graph.
    ///
    /// Counts and requested bytes are checked before allocation. Actual vector
    /// capacities are checked again after fallible reservations. Work is bounded
    /// by admitted points times `depth`; no field solve or sound preparation runs.
    pub fn new(graph: &ChannelGraph, config: RefinementConfig) -> Result<Self, RefinementError> {
        validate_config(config)?;
        let edges_len = graph.nodes().len() - 1;
        let subdivisions = 1usize << config.depth;
        let segment_count = checked_mul(edges_len, subdivisions)?;
        if segment_count > config.max_segments {
            return Err(RefinementError::SegmentBudget {
                required: segment_count,
                limit: config.max_segments,
            });
        }
        let point_count = checked_mul(edges_len, subdivisions + 1)?;
        check_bytes(storage_bytes(edges_len, point_count)?, config.max_bytes)?;
        let mut result = Self {
            anchor_cm: graph.anchor_cm(),
            edges: Vec::new(),
            points: Vec::new(),
            segment_count,
        };
        result
            .edges
            .try_reserve_exact(edges_len)
            .map_err(|_| RefinementError::Allocation)?;
        result
            .points
            .try_reserve_exact(point_count)
            .map_err(|_| RefinementError::Allocation)?;
        check_bytes(
            storage_bytes(result.edges.capacity(), result.points.capacity())?,
            config.max_bytes,
        )?;
        for child in &graph.nodes()[1..] {
            result.append_edge(graph, child, subdivisions, config)?;
        }
        Ok(result)
    }

    /// Original integer-centimetre anchor; no float world-origin conversion ran.
    pub fn anchor_cm(&self) -> [i64; 3] {
        self.anchor_cm
    }

    /// Complete edges in stable child-node order.
    pub fn edges(&self) -> &[RefinedEdge] {
        &self.edges
    }

    /// Flat point buffer; junction endpoints occur in each adjacent edge block.
    pub fn points(&self) -> &[RefinedPoint] {
        &self.points
    }

    /// Points for an existing non-root child identity, including both endpoints.
    pub fn points_for_edge(&self, child: NodeId) -> Option<&[RefinedPoint]> {
        let edge = self.edges.get(child.index().checked_sub(1)?)?;
        Some(&self.points[edge.points.clone()])
    }

    /// Total sampled segments, excluding duplicated shared endpoint records.
    pub fn segment_count(&self) -> usize {
        self.segment_count
    }

    /// Retained vector capacities plus fixed owner; no temporary storage remains.
    pub fn allocated_bytes(&self) -> usize {
        size_of::<Self>()
            + self.edges.capacity() * size_of::<RefinedEdge>()
            + self.points.capacity() * size_of::<RefinedPoint>()
    }

    fn append_edge(
        &mut self,
        graph: &ChannelGraph,
        child: &ChannelNode,
        subdivisions: usize,
        config: RefinementConfig,
    ) -> Result<(), RefinementError> {
        let parent_id = child.parent.ok_or(RefinementError::NonFiniteGeometry)?;
        let parent = graph.node(parent_id)?;
        let length = graph.edge_length_m(child.id)?;
        let chord = subtract(child.position_m, parent.position_m);
        let end_tangent = direction(chord);
        let start_tangent = if let Some(ancestor) = parent.parent {
            direction(subtract(
                parent.position_m,
                graph.node(ancestor)?.position_m,
            ))
        } else {
            end_tangent
        };
        let frame = transverse_frame(end_tangent);
        let mut detail_envelope = 0.0;
        let mut amplitude = length * config.roughness;
        for _ in 0..config.depth {
            detail_envelope += amplitude;
            amplitude *= config.decay;
        }
        if !detail_envelope.is_finite() {
            return Err(RefinementError::NonFiniteGeometry);
        }
        let curve = EdgeCurve {
            start: parent.position_m,
            chord,
            start_tangent,
            end_tangent,
            frame,
            length,
            child: child.id,
            config,
        };
        let start_distance = if parent_id == NodeId(0) {
            0.0
        } else {
            let preceding = &self.edges[parent_id.index() - 1];
            preceding.root_start_arclength_m + preceding.macro_length_m
        };
        let end_distance = start_distance + length;
        if !end_distance.is_finite() || !start_tangent.iter().all(|x| x.is_finite()) {
            return Err(RefinementError::NonFiniteGeometry);
        }
        let begin = self.points.len();
        let mut visual_distance = 0.0;
        let mut previous_position = parent.position_m;
        for i in 0..=subdivisions {
            let u = i as f64 / subdivisions as f64;
            let position = match i {
                0 => parent.position_m,
                n if n == subdivisions => child.position_m,
                _ => curve.position(i, subdivisions),
            };
            let delta = subtract(position, previous_position);
            visual_distance += delta[0].hypot(delta[1]).hypot(delta[2]);
            if !position.iter().all(|x| x.is_finite()) || !visual_distance.is_finite() {
                return Err(RefinementError::NonFiniteGeometry);
            }
            let elapsed = u128::from(child.birth_time_us - parent.birth_time_us) * i as u128
                / subdivisions as u128;
            self.points.push(RefinedPoint {
                id: point_id(parent_id, child.id, i, subdivisions, config.depth),
                position_m: position,
                canonical_u: u,
                physical_arclength_m: start_distance + length * u,
                visual_arclength_m: visual_distance,
                birth_time_us: parent.birth_time_us + elapsed as u64,
            });
            previous_position = position;
        }
        self.edges.push(RefinedEdge {
            parent: parent_id,
            child: child.id,
            macro_length_m: length,
            root_start_arclength_m: start_distance,
            visual_length_m: visual_distance,
            detail_envelope_m: detail_envelope,
            points: begin..self.points.len(),
        });
        Ok(())
    }
}

fn validate_config(config: RefinementConfig) -> Result<(), RefinementError> {
    if config.depth > MAX_REFINEMENT_DEPTH
        || !config.roughness.is_finite()
        || !(0.0..=0.25).contains(&config.roughness)
        || !config.decay.is_finite()
        || !(0.0..1.0).contains(&config.decay)
        || !config.tangent_scale.is_finite()
        || !(0.0..=1.0).contains(&config.tangent_scale)
        || !(1..=MAX_REFINED_SEGMENTS).contains(&config.max_segments)
        || !(size_of::<RefinedChannel>()..=MAX_REFINEMENT_BYTES).contains(&config.max_bytes)
    {
        Err(RefinementError::InvalidConfig)
    } else {
        Ok(())
    }
}

fn checked_mul(a: usize, b: usize) -> Result<usize, RefinementError> {
    a.checked_mul(b).ok_or(RefinementError::SizeOverflow)
}

fn storage_bytes(edges: usize, points: usize) -> Result<usize, RefinementError> {
    size_of::<RefinedChannel>()
        .checked_add(checked_mul(edges, size_of::<RefinedEdge>())?)
        .and_then(|n| n.checked_add(points.checked_mul(size_of::<RefinedPoint>())?))
        .ok_or(RefinementError::SizeOverflow)
}

fn check_bytes(required: usize, limit: usize) -> Result<(), RefinementError> {
    if required > limit {
        Err(RefinementError::ByteBudget { required, limit })
    } else {
        Ok(())
    }
}

fn point_id(parent: NodeId, child: NodeId, i: usize, count: usize, depth: u8) -> RefinedPointId {
    if i == 0 {
        return RefinedPointId::Node(parent);
    }
    if i == count {
        return RefinedPointId::Node(child);
    }
    let zeros = i.trailing_zeros() as u8;
    RefinedPointId::Edge {
        child,
        numerator: (i >> zeros) as u32,
        depth: depth - zeros,
    }
}

// Each retained dyadic sample evaluates the same nonzero levels in the same order.
// New levels are skipped by integer remainder, avoiding roundoff at old knots.
struct EdgeCurve {
    start: [f64; 3],
    chord: [f64; 3],
    start_tangent: [f64; 3],
    end_tangent: [f64; 3],
    frame: [[f64; 3]; 2],
    length: f64,
    child: NodeId,
    config: RefinementConfig,
}

impl EdgeCurve {
    fn position(&self, i: usize, count: usize) -> [f64; 3] {
        let Self {
            start,
            chord,
            start_tangent,
            end_tangent,
            frame,
            length,
            child,
            config,
        } = *self;
        let u = i as f64 / count as f64;
        let u2 = u * u;
        let h01 = u2 * (3.0 - 2.0 * u);
        let h10 = u * (1.0 - u) * (1.0 - u);
        let h11 = -u2 * (1.0 - u);
        let handle = length * config.tangent_scale;
        let mut position = std::array::from_fn(|axis| {
            start[axis]
                + chord[axis] * h01
                + handle * (start_tangent[axis] * h10 + end_tangent[axis] * h11)
        });
        let mut amplitude = length * config.roughness;
        for level in 0..config.depth {
            let width = count >> level;
            let remainder = i % width;
            if remainder != 0 && amplitude != 0.0 {
                let interval = i / width;
                let t = remainder as f64 / width as f64;
                let bubble = 16.0 * t * t * (1.0 - t) * (1.0 - t);
                let key = mix(config.seed
                    ^ u64::from(child.0).wrapping_mul(0x9e3779b97f4a7c15)
                    ^ u64::from(level).wrapping_mul(0xd1b54a32d192ed03)
                    ^ (interval as u64).wrapping_mul(0x94d049bb133111eb));
                // Each coefficient lies in [-1/sqrt(2), 1/sqrt(2)], so its vector
                // has norm <= 1 and the detail envelope is <= sum(amplitudes).
                let coefficients = [signed_unit(key), signed_unit(mix(key))];
                for axis in 0..3 {
                    position[axis] += amplitude
                        * bubble
                        * (frame[0][axis] * coefficients[0] + frame[1][axis] * coefficients[1]);
                }
            }
            amplitude *= config.decay;
        }
        position
    }
}
// Scaling before normalization avoids reciprocal overflow and rounded subnormal
// norms. The graph guarantees a finite, nonzero incoming/outgoing chord.
fn direction(chord: [f64; 3]) -> [f64; 3] {
    let largest = chord.iter().fold(0.0_f64, |a, x| a.max(x.abs()));
    let scaled = chord.map(|x| x / largest);
    let length = scaled[0].hypot(scaled[1]).hypot(scaled[2]);
    scaled.map(|x| x / length)
}

fn transverse_frame(direction: [f64; 3]) -> [[f64; 3]; 2] {
    let mut axis = 0;
    for i in 1..3 {
        if direction[i].abs() < direction[axis].abs() {
            axis = i;
        }
    }
    let mut reference = [0.0; 3];
    reference[axis] = 1.0;
    let normal = cross(direction, reference);
    let length = normal[0].hypot(normal[1]).hypot(normal[2]);
    let normal = normal.map(|x| x / length);
    [normal, cross(direction, normal)]
}

fn subtract(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}
fn signed_unit(value: u64) -> f64 {
    ((value >> 11) as f64 * (2.0 / (1u64 << 53) as f64) - 1.0) * std::f64::consts::FRAC_1_SQRT_2
}
