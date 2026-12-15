//! Bounded physical-channel quadrature for cached procedural thunder sources.
//!
//! A pulse is integrated once, then its squared current is split and attenuated
//! along the immutable macro tree. Each physical edge contributes an analytic
//! heating proxy at its attenuation-weighted centroid. Spatial cells merge those
//! contributions into a small set of textures independently of visual detail.
//! Pulses contribute separate squared-current integrals; cross terms between
//! overlapping pulses are absent. This is a source-placement approximation,
//! not calibrated acoustic radiation or a channel circuit model.

mod build;
mod geometry;

use thiserror::Error;

use crate::lightning::graph::{ChannelGraph, NodeId};
use crate::lightning::pulse::{HeidlerPulse, MtleConfig};

use super::prepared::{SourceKey, TextureEmission};

const HARD_NODES: usize = 65_536;
const HARD_PULSES: usize = 8;
const HARD_REGIONS: usize = 64;
const HARD_EDGE_VISITS: usize = (HARD_NODES - 1) * HARD_PULSES;
const HARD_BYTES: usize = 16 * 1024 * 1024;
const MAX_TIME_US: u64 = 128_000_000;
const MAX_LOCAL_POSITION_M: f64 = 1.0e9;
const MAX_ARCLENGTH_M: f64 = 1.0e7;

/// One current pulse applied after the supplied physical channel exists.
#[derive(Clone, Copy, Debug)]
pub struct MappingPulse {
    /// Stable event-local pulse serial; duplicate serials are rejected.
    pub pulse_id: u64,
    /// Physical pulse origin, including an attachment for a return stroke.
    pub origin: NodeId,
    /// Event-relative onset in microseconds, at most 128 seconds.
    /// Every supplied macro node must already exist at this time.
    pub onset_time_us: u64,
    /// Peak-normalized current envelope integrated once on the worker.
    pub envelope: HeidlerPulse,
    /// Current-front speed and exponential current attenuation length.
    pub propagation: MtleConfig,
    /// Source integration window after onset, in `(0, 128]` seconds.
    /// This finite window is explicit; omitted envelope tails are not estimated.
    pub integration_duration_s: f64,
    /// Initial current fraction in `[0, 1]` before equal junction splitting.
    pub initial_current_share: f64,
}

impl MappingPulse {
    /// Validate this pulse against the same graph/timing rules used by mapping.
    ///
    /// This checks one pulse; collection owners also reject duplicate pulse IDs.
    /// It performs no integration, synthesis or allocation.
    pub fn validate_for_graph(&self, graph: &ChannelGraph) -> Result<(), MappingError> {
        let latest_birth = graph
            .nodes()
            .iter()
            .map(|node| node.birth_time_us)
            .max()
            .unwrap_or(0);
        build::validate_pulse(graph, *self, latest_birth)
    }
}

/// Fixed cached textures available to the mapper; order is part of its identity.
#[derive(Clone, Copy, Debug)]
pub struct SourcePalette<'a> {
    /// Nonempty unique clap keys, all with clap kind.
    pub claps: &'a [SourceKey],
    /// Nonempty unique roll keys, all with roll kind.
    pub rolls: &'a [SourceKey],
}

/// Physical clustering and an explicit, uncalibrated pressure conversion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MappingConfig {
    /// Local-frame cubic cell edge in `[1, 1_000_000]` metres.
    pub cell_size_m: f64,
    /// Largest admitted macro edge, positive and no greater than cell size.
    /// An edge belongs wholly to its weighted-centroid cell; it is not split.
    pub max_edge_length_m: f64,
    /// Regions at or below this mean graph distance use a clap texture.
    /// More distant regions use a roll. This is an artistic classification.
    pub clap_distance_m: f64,
    /// Positive finite reference for the integrated `A² s m` heating proxy.
    /// No channel resistance or acoustic efficiency is implied.
    pub reference_heating_a2_s_m: f64,
    /// Pressure multiplier in `[0, 16]`; gain is this times sqrt(proxy/reference).
    pub pressure_scale: f64,
    /// Admitted sum of source pressure gains, in `[0, 16]`.
    /// Exceeding it fails; no event normalization or energy discard occurs.
    pub max_total_pressure_gain: f64,
    /// Texture-selection stream, independent of electrical and visual randomness.
    pub seed: u64,
}

impl Default for MappingConfig {
    fn default() -> Self {
        Self {
            cell_size_m: 500.0,
            max_edge_length_m: 250.0,
            clap_distance_m: 500.0,
            reference_heating_a2_s_m: 1.0e8,
            pressure_scale: 1.0,
            max_total_pressure_gain: 4.0,
            seed: 0,
        }
    }
}

/// Complete worker admission, including scratch and output vector capacities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MappingLimits {
    /// Maximum input nodes, at most 65,536; default 8,192.
    pub max_nodes: usize,
    /// Maximum pulse inputs, at most eight; default four.
    pub max_pulses: usize,
    /// Maximum nonzero pulse/cell regions, at most 64; default 16.
    pub max_regions: usize,
    /// Maximum physical edge/pulse visits, including silent pulses.
    pub max_edge_visits: usize,
    /// Owner plus cumulative vector payload capacity, at most 16 MiB.
    /// Fixed stack frames, allocator metadata and borrowed inputs are excluded.
    pub max_bytes: usize,
}

impl Default for MappingLimits {
    fn default() -> Self {
        Self {
            max_nodes: 8_192,
            max_pulses: 4,
            max_regions: 16,
            max_edge_visits: 32_768,
            max_bytes: 2 * 1024 * 1024,
        }
    }
}

/// A rejected complete mapping; partial or normalized results are never returned.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum MappingError {
    /// Clustering, conversion or admission settings are outside finite bounds.
    #[error("thunder mapping configuration or limits are invalid")]
    InvalidConfiguration,
    /// A palette is empty, duplicated, too large or contains the wrong kind.
    #[error("thunder source palette must contain bounded unique clap and roll keys")]
    InvalidPalette,
    /// A pulse has invalid parameters, origin or duplicate identity.
    #[error("thunder mapping pulse is invalid or repeats an identity")]
    InvalidPulse,
    /// The pulse would excite channel geometry that does not yet exist.
    #[error("thunder pulse starts before the complete supplied channel exists")]
    ChannelNotBorn,
    /// Input nodes or pulses exceed their configured count.
    #[error("thunder mapping input exceeds the node or pulse budget")]
    InputBudget,
    /// Complete edge/pulse work exceeds its admitted count.
    #[error("thunder mapping exceeds its physical edge-visit budget")]
    WorkBudget,
    /// More distinct nonzero pulse/cells exist than admitted.
    #[error("thunder mapping exceeds its source-region budget")]
    RegionBudget,
    /// Minimum or actual cumulative vector capacities exceed the byte budget.
    #[error("thunder mapping exceeds its preparation memory budget")]
    MemoryBudget,
    /// A fallible allocation failed on the preparation worker.
    #[error("thunder mapping allocation failed")]
    AllocationFailed,
    /// A coordinate, edge or path is outside the admitted local geometry range.
    #[error("thunder mapping geometry is outside its finite admitted range")]
    InvalidGeometry,
    /// One macro edge is too long for the configured clustering approximation.
    #[error("thunder mapping macro edge exceeds its admitted physical length")]
    EdgeLengthLimit,
    /// Source integration rejected the interval or exceeded its own work cap.
    #[error("thunder mapping pulse integration failed")]
    PulseIntegration,
    /// A representative emission time exceeds the event-relative time range.
    #[error("thunder mapping emission time exceeds 128 seconds")]
    TimeOverflow,
    /// Proxy, weighted quantities or sums cannot be represented finitely.
    #[error("thunder mapping heating or weighted quantity is not finite")]
    NonFiniteHeating,
    /// A source or aggregate pressure gain exceeds its explicit admission.
    #[error("thunder mapping pressure gain exceeds its budget")]
    GainBudget,
}

/// Physical support and identity of one source, in matching emission order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionInfo {
    /// Stable event-local current pulse identity.
    pub pulse_id: u64,
    /// Cell coordinates obtained by floor(local weighted-edge centroid / size).
    pub cell: [i32; 3],
    /// Heating-weighted source position in the graph's local metre frame.
    pub position_m: [f64; 3],
    /// Heating-weighted graph distance from this pulse's physical origin.
    pub mean_arclength_m: f64,
    /// Onset plus representative current-front delay, rounded upward to µs.
    pub emission_time_us: u64,
    /// Sum of edge integrals of squared allocated current, in `A² s m`.
    pub heating_proxy_a2_s_m: f64,
    /// Count of nonzero physical macro edges assigned to this region.
    pub edge_count: usize,
    /// Minimum of all contributing edge endpoints, not merely source centroids.
    pub bounds_min_m: [f64; 3],
    /// Maximum of all contributing edge endpoints, exposing coarse support.
    pub bounds_max_m: [f64; 3],
    /// Longest contributing macro edge; physical resampling invariance is absent.
    pub max_edge_length_m: f64,
    /// Cached texture identity chosen from the fixed palette.
    pub source: SourceKey,
    /// Unnormalized source pressure gain, before distance loss and panning.
    pub gain: f32,
}

/// Immutable source mapping prepared independently of a listener and visual LOD.
#[derive(Debug, PartialEq)]
pub struct MappedThunder {
    anchor_cm: [i64; 3],
    config: MappingConfig,
    emissions: Vec<TextureEmission>,
    regions: Vec<RegionInfo>,
    total_heating_proxy_a2_s_m: f64,
    edge_visits: usize,
    allocated_bytes: usize,
    preparation_peak_bound_bytes: usize,
}

impl MappedThunder {
    /// Admit all counts/storage, integrate current and group physical sources.
    ///
    /// Pulses are processed by serial, then cells by lexicographic coordinate.
    /// Equal current splitting conserves incoming current at every rerooted
    /// junction. Squared branch fractions therefore weight heating, not pressure.
    /// The complete input graph must exist before every pulse starts. Region
    /// centroids approximate extended sources; spatial bounds expose their size.
    /// Local coordinates are limited to absolute 1e9 metres and rerooted graph
    /// arclength to 1e7 metres. Physical edge subdivision or cell-size changes
    /// may change the quadrature; presentation-only refinement cannot do so.
    pub fn prepare(
        graph: &ChannelGraph,
        pulses: &[MappingPulse],
        palette: SourcePalette<'_>,
        config: MappingConfig,
        limits: MappingLimits,
    ) -> Result<Self, MappingError> {
        build::prepare(graph, pulses, palette, config, limits)
    }

    /// Event-local sources in stable pulse/cell order, ready for preparation.
    pub fn emissions(&self) -> &[TextureEmission] {
        &self.emissions
    }

    /// Physical metadata in exactly the same order as `emissions()`.
    pub fn regions(&self) -> &[RegionInfo] {
        &self.regions
    }

    /// Integer-centimetre anchor; source positions remain local to this anchor.
    pub fn anchor_cm(&self) -> [i64; 3] {
        self.anchor_cm
    }

    /// Validated clustering and pressure-conversion settings.
    pub fn config(&self) -> MappingConfig {
        self.config
    }

    /// Complete nonnegative edge heating proxy before spatial grouping.
    /// Summing the region proxies agrees up to floating summation roundoff.
    pub fn total_heating_proxy_a2_s_m(&self) -> f64 {
        self.total_heating_proxy_a2_s_m
    }

    /// Admitted physical edge/pulse visits, including silent inputs.
    pub fn edge_visits(&self) -> usize {
        self.edge_visits
    }

    /// Retained output vector capacities and this fixed-size owner, in bytes.
    pub fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }

    /// Cumulative accounted vector capacities plus owner, a conservative bound.
    /// This excludes borrowed graph/palette inputs and fixed stack/allocator data.
    pub fn preparation_peak_bound_bytes(&self) -> usize {
        self.preparation_peak_bound_bytes
    }
}

#[cfg(test)]
mod tests;
