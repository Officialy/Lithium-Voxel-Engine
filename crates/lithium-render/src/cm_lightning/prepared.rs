//! Worker-side physical pulse allocation and immutable presentation packets.

use super::{LightningEdgeBounds, LightningError};
use bytemuck::{Pod, Zeroable};
use lithium_atmosphere::lightning::{
    graph::ChannelGraph,
    pulse::MtlePulse,
    refinement::{RefinedChannel, RefinementConfig},
    thunder::mapping::MappingPulse,
};
use lithium_core::cm_tree::ExportWindow;

const MAX_EDGES: usize = 512;
const MAX_SEGMENTS: usize = 4096;
const MAX_PULSES: usize = 16;
const MAX_BYTES: usize = 16 << 20;

/// A 48-byte storage record; WGSL twin `LightningSegment` in `cm_lightning.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct LightningSegment {
    /// Window-local start in centimetres followed by the positive core radius.
    pub start_radius_cm: [f32; 4],
    /// Window-local end and this segment's fraction of its physical edge.
    pub end_fraction_cm: [f32; 4],
    /// Canonical physical edge index, independent of visual refinement.
    pub edge: u32,
    /// Reserved zero words for the 16-byte storage alignment.
    pub reserved: [u32; 3],
}

/// Integrated squared current divided by an authored exposure scale.
/// WGSL twin `LightningEnergy` in `cm_lightning.wgsl` (16 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct LightningEnergy {
    /// Nonnegative, bounded presentation exposure, not a radiometric unit.
    pub value: f32,
    /// Reserved zero words.
    pub reserved: [u32; 3],
}

const _: () = {
    assert!(size_of::<LightningSegment>() == 48);
    assert!(size_of::<LightningEnergy>() == 16);
};

/// Explicit preparation and retained-memory allowances.
#[derive(Clone, Copy, Debug)]
pub struct LightningLimits {
    /// Physical edges, hard-capped at 512.
    pub max_edges: usize,
    /// Presentation segments, hard-capped at 4096.
    pub max_segments: usize,
    /// Independent current pulses, hard-capped at 16.
    pub max_pulses: usize,
    /// Retained and conservative simultaneous preparation bytes, at most 16 MiB.
    pub max_bytes: usize,
}

impl Default for LightningLimits {
    fn default() -> Self {
        Self {
            max_edges: 256,
            max_segments: 2048,
            max_pulses: 8,
            max_bytes: 4 << 20,
        }
    }
}

/// Authored presentation controls, separate from current and acoustic physics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightningStyle {
    /// Core radius in centimetres; soft glow is truncated at four radii.
    pub radius_cm: f32,
    /// Linear RGB emission tint, each component in `[0, 16]`.
    pub tint: [f32; 3],
    /// A² s per unit of frame-integrated brightness, positive and finite.
    pub exposure_a2_s: f64,
    /// Surface irradiance-proxy scale in square centimetres, in `[0, 1e6]`.
    /// The baseline constructor uses unshadowed direct light; the opt-in storm
    /// tier uses voxel visibility. The channel itself is always depth clipped.
    pub surface_gain_cm2: f32,
}

impl Default for LightningStyle {
    fn default() -> Self {
        Self {
            radius_cm: 0.35,
            tint: [0.65, 0.78, 1.0],
            exposure_a2_s: 10_000.0,
            surface_gain_cm2: 64.0,
        }
    }
}

#[derive(Clone, Copy)]
struct PulseEdge {
    distance_m: f64,
    share: f64,
}

/// One immutable event prepared for one integer-anchored centimetre window.
/// Geometry, allocations and source pulse identities never change at render time.
pub struct PreparedLightning {
    window: ExportWindow,
    style: LightningStyle,
    segments: Vec<LightningSegment>,
    bounds: Vec<LightningEdgeBounds>,
    pulses: Vec<MappingPulse>,
    edges: Vec<PulseEdge>,
    edge_count: usize,
}

impl PreparedLightning {
    /// Refine all physical edges and cache equal outward branch-current shares.
    /// Integer world anchors are subtracted before floating-point conversion.
    /// Every refined endpoint must remain inside the bounded export window.
    /// Pulses sum their individual I² exposures; overlapping-current cross terms
    /// and a calibrated light conversion are deliberately outside this model.
    pub fn new(
        graph: &ChannelGraph,
        pulses: &[MappingPulse],
        window: ExportWindow,
        refinement: RefinementConfig,
        style: LightningStyle,
        limits: LightningLimits,
    ) -> Result<Self, LightningError> {
        validate(style, limits)?;
        if window
            .regions()
            .iter()
            .any(|&count| !(1..=2).contains(&count))
        {
            return Err(LightningError::Binding);
        }
        let edge_count = graph.nodes().len().saturating_sub(1);
        let subdivisions = 1usize
            .checked_shl(u32::from(refinement.depth))
            .ok_or(LightningError::Budget)?;
        let segment_count = edge_count
            .checked_mul(subdivisions)
            .ok_or(LightningError::Budget)?;
        if edge_count == 0
            || edge_count > limits.max_edges
            || pulses.is_empty()
            || pulses.len() > limits.max_pulses
            || segment_count > limits.max_segments
        {
            return Err(LightningError::Budget);
        }
        // Covers the retained arrays plus refinement points/edges and all temporary
        // reroot vectors. Count bounds above keep the products representable.
        let preparation_bytes = size_of::<Self>()
            + segment_count * (size_of::<LightningSegment>() + 192)
            + edge_count * (256 + size_of::<LightningEdgeBounds>())
            + pulses.len() * (size_of::<MappingPulse>() + edge_count * size_of::<PulseEdge>());
        if preparation_bytes > limits.max_bytes {
            return Err(LightningError::Budget);
        }
        let mut result = Self {
            window,
            style,
            segments: Vec::new(),
            bounds: Vec::new(),
            pulses: Vec::new(),
            edges: Vec::new(),
            edge_count,
        };
        reserve(&mut result.segments, segment_count)?;
        reserve(&mut result.bounds, edge_count)?;
        reserve(&mut result.pulses, pulses.len())?;
        reserve(&mut result.edges, pulses.len() * edge_count)?;
        for (index, pulse) in pulses.iter().enumerate() {
            if pulses[..index]
                .iter()
                .any(|other| other.pulse_id == pulse.pulse_id)
                || !pulse.initial_current_share.is_finite()
                || !(0.0..=1.0).contains(&pulse.initial_current_share)
                || pulse.onset_time_us > 128_000_000
                || graph
                    .nodes()
                    .iter()
                    .any(|node| node.birth_time_us > pulse.onset_time_us)
                || !pulse.integration_duration_s.is_finite()
                || !(0.0..=128.0).contains(&pulse.integration_duration_s)
                || pulse.integration_duration_s == 0.0
            {
                return Err(LightningError::Invalid);
            }
            let _ = MtlePulse::new(pulse.envelope, pulse.propagation)?;
            graph.node(pulse.origin)?;
            result.append_pulse(graph, *pulse)?;
            result.pulses.push(*pulse);
        }
        let refined = RefinedChannel::new(
            graph,
            RefinementConfig {
                max_segments: limits.max_segments,
                max_bytes: limits.max_bytes,
                ..refinement
            },
        )?;
        let origin = window.anchor_cm();
        let delta: [i128; 3] = std::array::from_fn(|axis| {
            i128::from(graph.anchor_cm()[axis]) - i128::from(origin[axis])
        });
        // Avoid cancellation from unrelated astronomical anchors before conversion.
        if delta.iter().any(|value| value.unsigned_abs() > 1_000_000) {
            return Err(LightningError::Binding);
        }
        for (index, edge) in refined.edges().iter().enumerate() {
            let first = result.segments.len();
            let points = &refined.points()[edge.point_range()];
            for pair in points.windows(2) {
                let local = |position: [f64; 3]| -> Result<[f32; 3], LightningError> {
                    let mut value = [0.0; 3];
                    for axis in 0..3 {
                        let cm = delta[axis] as f64 + position[axis] * 100.0;
                        if !cm.is_finite() || cm < 0.0 || cm > f64::from(window.extent_cm()[axis]) {
                            return Err(LightningError::Binding);
                        }
                        value[axis] = cm as f32;
                    }
                    Ok(value)
                };
                let a = local(pair[0].position_m)?;
                let b = local(pair[1].position_m)?;
                result.segments.push(LightningSegment {
                    start_radius_cm: [a[0], a[1], a[2], style.radius_cm],
                    end_fraction_cm: [
                        b[0],
                        b[1],
                        b[2],
                        (pair[1].canonical_u - pair[0].canonical_u) as f32,
                    ],
                    edge: index as u32,
                    reserved: [0; 3],
                });
            }
            result.bounds.push(LightningEdgeBounds::new(
                first,
                &result.segments[first..],
                index,
            ));
        }
        if result.allocated_bytes() > limits.max_bytes {
            return Err(LightningError::Budget);
        }
        Ok(result)
    }

    fn append_pulse(
        &mut self,
        graph: &ChannelGraph,
        pulse: MappingPulse,
    ) -> Result<(), LightningError> {
        let distances = graph.distances_from(pulse.origin)?;
        let count = graph.nodes().len();
        let mut outgoing = Vec::new();
        let mut shares = Vec::new();
        let mut towards = Vec::new();
        reserve(&mut outgoing, count)?;
        reserve(&mut shares, count)?;
        reserve(&mut towards, count)?;
        outgoing.resize(count, 0usize);
        shares.resize(count, f64::NAN);
        towards.resize(count, usize::MAX);
        let origin = pulse.origin.index();
        let mut current = origin;
        while let Some(parent) = graph.nodes()[current].parent {
            towards[parent.index()] = current;
            current = parent.index();
        }
        for node in graph.nodes() {
            let index = node.id.index();
            if index != origin && towards[index] == usize::MAX {
                towards[index] = node.parent.ok_or(LightningError::Invalid)?.index();
            }
            if index != origin {
                outgoing[towards[index]] += 1;
            }
        }
        shares[origin] = pulse.initial_current_share;
        current = origin;
        while let Some(parent) = graph.nodes()[current].parent {
            shares[parent.index()] = shares[current] / outgoing[current] as f64;
            current = parent.index();
        }
        // Topology, not rounded arclength comparisons, determines direction.
        // Ancestors of the pulse origin are already set; all other parents
        // precede their children in the canonical append sequence.
        for node in graph.nodes() {
            let index = node.id.index();
            if shares[index].is_nan() {
                let parent = node.parent.ok_or(LightningError::Invalid)?.index();
                shares[index] = shares[parent] / outgoing[parent] as f64;
            }
        }
        for child in &graph.nodes()[1..] {
            let parent = child.parent.ok_or(LightningError::Invalid)?.index();
            let c = child.id.index();
            let far = if towards[c] == parent { c } else { parent };
            self.edges.push(PulseEdge {
                distance_m: 0.5 * (distances[parent] + distances[c]),
                share: shares[far],
            });
        }
        Ok(())
    }

    /// Write one exposure value per physical edge without allocation. This
    /// bounded numerical quadrature belongs on a worker, never an audio callback.
    /// Times are integer event-relative microseconds; subtract onset before f64.
    /// The caller keeps successful output with its integer interval. On error,
    /// the output may contain a prefix and must not be published.
    pub fn write_exposure(
        &self,
        start_us: u64,
        end_us: u64,
        output: &mut [LightningEnergy],
    ) -> Result<(), LightningError> {
        if output.len() != self.edge_count {
            return Err(LightningError::ExposureCount);
        }
        if start_us >= end_us || end_us - start_us > 1_000_000 {
            return Err(LightningError::Invalid);
        }
        for (edge, slot) in output.iter_mut().enumerate() {
            let mut value = 0.0;
            for (index, pulse) in self.pulses.iter().enumerate() {
                let start = (i128::from(start_us) - i128::from(pulse.onset_time_us)) as f64 * 1e-6;
                let end = ((i128::from(end_us) - i128::from(pulse.onset_time_us)) as f64 * 1e-6)
                    .min(pulse.integration_duration_s);
                let allocation = self.edges[index * self.edge_count + edge];
                if end > start {
                    value += MtlePulse::new(pulse.envelope, pulse.propagation)?
                        .integral_current_squared(
                            allocation.distance_m,
                            start,
                            end,
                            allocation.share,
                        )?
                        / self.style.exposure_a2_s;
                }
            }
            if !value.is_finite() || !(0.0..=1e6).contains(&value) {
                return Err(LightningError::Invalid);
            }
            *slot = LightningEnergy {
                value: value as f32,
                reserved: [0; 3],
            };
        }
        Ok(())
    }

    /// Immutable segment packet order; all segments of one physical edge are adjacent.
    pub fn segments(&self) -> &[LightningSegment] {
        &self.segments
    }

    /// Conservative plasma support bounds in canonical physical-edge order.
    pub fn edge_bounds(&self) -> &[LightningEdgeBounds] {
        &self.bounds
    }
    /// Exposure slot count, independent of visual detail.
    pub fn edge_count(&self) -> usize {
        self.edge_count
    }
    /// Integer window interpreting every presentation position.
    pub fn window(&self) -> ExportWindow {
        self.window
    }
    /// Authored light conversion and appearance.
    pub fn style(&self) -> LightningStyle {
        self.style
    }
    /// Retained vector capacities plus fixed owner, excluding source graph and GPU copies.
    pub fn allocated_bytes(&self) -> usize {
        size_of::<Self>()
            + self.segments.capacity() * size_of::<LightningSegment>()
            + self.bounds.capacity() * size_of::<LightningEdgeBounds>()
            + self.pulses.capacity() * size_of::<MappingPulse>()
            + self.edges.capacity() * size_of::<PulseEdge>()
    }
}

fn reserve<T>(target: &mut Vec<T>, count: usize) -> Result<(), LightningError> {
    target
        .try_reserve_exact(count)
        .map_err(|_| LightningError::Allocation)
}

fn validate(style: LightningStyle, limits: LightningLimits) -> Result<(), LightningError> {
    if !(1..=MAX_EDGES).contains(&limits.max_edges)
        || !(1..=MAX_SEGMENTS).contains(&limits.max_segments)
        || !(1..=MAX_PULSES).contains(&limits.max_pulses)
        || !(1..=MAX_BYTES).contains(&limits.max_bytes)
    {
        return Err(LightningError::Budget);
    }
    if !style.radius_cm.is_finite()
        || !(0.01..=16.0).contains(&style.radius_cm)
        || !style.exposure_a2_s.is_finite()
        || !(1e-12..=1e24).contains(&style.exposure_a2_s)
        || style
            .tint
            .iter()
            .any(|x| !x.is_finite() || !(0.0..=16.0).contains(x))
        || !style.surface_gain_cm2.is_finite()
        || !(0.0..=1e6).contains(&style.surface_gain_cm2)
    {
        return Err(LightningError::Invalid);
    }
    Ok(())
}
