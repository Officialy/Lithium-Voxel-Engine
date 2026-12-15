//! Admission, spatial aggregation and deterministic cached-source selection.

use crate::lightning::graph::ChannelGraph;

use super::super::prepared::{SourceKey, SourceKind, TextureEmission};
use super::geometry::{self, EdgeSource, NodeState};
use super::{
    HARD_BYTES, HARD_EDGE_VISITS, HARD_NODES, HARD_PULSES, HARD_REGIONS, MAX_ARCLENGTH_M,
    MAX_LOCAL_POSITION_M, MAX_TIME_US, MappedThunder, MappingConfig, MappingError, MappingLimits,
    MappingPulse, RegionInfo, SourcePalette,
};

struct Accumulator {
    pulse_index: usize,
    pulse_id: u64,
    cell: [i32; 3],
    position_m: [f64; 3],
    mean_arclength_m: f64,
    heating: f64,
    edge_count: usize,
    bounds_min_m: [f64; 3],
    bounds_max_m: [f64; 3],
    max_edge_length_m: f64,
}

impl Accumulator {
    fn new(pulse_index: usize, pulse_id: u64, source: EdgeSource) -> Self {
        Self {
            pulse_index,
            pulse_id,
            cell: source.cell,
            position_m: source.position_m,
            mean_arclength_m: source.mean_arclength_m,
            heating: source.heating_proxy_a2_s_m,
            edge_count: 1,
            bounds_min_m: source.bounds_min_m,
            bounds_max_m: source.bounds_max_m,
            max_edge_length_m: source.length_m,
        }
    }

    fn add(&mut self, source: EdgeSource) -> Result<(), MappingError> {
        let sum = self.heating + source.heating_proxy_a2_s_m;
        if !sum.is_finite() {
            return Err(MappingError::NonFiniteHeating);
        }
        let share = source.heating_proxy_a2_s_m / sum;
        for axis in 0..3 {
            self.position_m[axis] += (source.position_m[axis] - self.position_m[axis]) * share;
            self.bounds_min_m[axis] = self.bounds_min_m[axis].min(source.bounds_min_m[axis]);
            self.bounds_max_m[axis] = self.bounds_max_m[axis].max(source.bounds_max_m[axis]);
        }
        self.mean_arclength_m += (source.mean_arclength_m - self.mean_arclength_m) * share;
        self.heating = sum;
        self.edge_count += 1;
        self.max_edge_length_m = self.max_edge_length_m.max(source.length_m);
        Ok(())
    }
}

struct AllocationBudget {
    used: usize,
    max: usize,
}

impl AllocationBudget {
    fn reserve<T>(&mut self, count: usize) -> Result<Vec<T>, MappingError> {
        let minimum = count
            .checked_mul(size_of::<T>())
            .ok_or(MappingError::MemoryBudget)?;
        if self
            .used
            .checked_add(minimum)
            .is_none_or(|bytes| bytes > self.max)
        {
            return Err(MappingError::MemoryBudget);
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| MappingError::AllocationFailed)?;
        self.used = self
            .used
            .checked_add(values.capacity() * size_of::<T>())
            .filter(|bytes| *bytes <= self.max)
            .ok_or(MappingError::MemoryBudget)?;
        Ok(values)
    }
}

pub(super) fn prepare(
    graph: &ChannelGraph,
    pulses: &[MappingPulse],
    palette: SourcePalette<'_>,
    config: MappingConfig,
    limits: MappingLimits,
) -> Result<MappedThunder, MappingError> {
    validate(config, limits)?;
    validate_palette(palette)?;
    let node_count = graph.nodes().len();
    if node_count > limits.max_nodes || pulses.len() > limits.max_pulses {
        return Err(MappingError::InputBudget);
    }
    let edge_visits = (node_count - 1)
        .checked_mul(pulses.len())
        .filter(|count| *count <= limits.max_edge_visits)
        .ok_or(MappingError::WorkBudget)?;
    let mut order = [0usize; HARD_PULSES];
    let latest_birth = graph
        .nodes()
        .iter()
        .map(|node| node.birth_time_us)
        .max()
        .unwrap_or(0);
    for (index, pulse) in pulses.iter().enumerate() {
        validate_pulse(graph, *pulse, latest_birth)?;
        order[index] = index;
    }
    order[..pulses.len()].sort_unstable_by_key(|index| pulses[*index].pulse_id);
    if order[..pulses.len()]
        .windows(2)
        .any(|pair| pulses[pair[0]].pulse_id == pulses[pair[1]].pulse_id)
    {
        return Err(MappingError::InvalidPulse);
    }
    let minimum_bytes = size_of::<MappedThunder>()
        + node_count * size_of::<NodeState>()
        + limits.max_regions
            * (size_of::<Accumulator>() + size_of::<RegionInfo>() + size_of::<TextureEmission>());
    if minimum_bytes > limits.max_bytes {
        return Err(MappingError::MemoryBudget);
    }
    let mut budget = AllocationBudget {
        used: size_of::<MappedThunder>(),
        max: limits.max_bytes,
    };
    let mut states = budget.reserve::<NodeState>(node_count)?;
    for node in graph.nodes() {
        if !node
            .position_m
            .iter()
            .all(|x| x.is_finite() && x.abs() <= MAX_LOCAL_POSITION_M)
        {
            return Err(MappingError::InvalidGeometry);
        }
        let length = graph
            .edge_length_m(node.id)
            .map_err(|_| MappingError::InvalidGeometry)?;
        if length > config.max_edge_length_m {
            return Err(MappingError::EdgeLengthLimit);
        }
        states.push(NodeState::new(length));
    }
    let mut accumulators = budget.reserve::<Accumulator>(limits.max_regions)?;
    let mut total_heating = 0.0;
    for &index in &order[..pulses.len()] {
        let pulse = pulses[index];
        geometry::reroot(graph, &mut states, pulse)?;
        let integral = pulse
            .envelope
            .integral_current_squared(0.0, pulse.integration_duration_s)
            .map_err(|_| MappingError::PulseIntegration)?;
        if !integral.is_finite() || integral < 0.0 {
            return Err(MappingError::NonFiniteHeating);
        }
        if integral == 0.0 || pulse.initial_current_share == 0.0 {
            continue;
        }
        for node in &graph.nodes()[1..] {
            let source = geometry::edge_source(graph, &states, node.id, pulse, integral, config)?;
            if source.heating_proxy_a2_s_m == 0.0 {
                continue;
            }
            total_heating += source.heating_proxy_a2_s_m;
            if !total_heating.is_finite() {
                return Err(MappingError::NonFiniteHeating);
            }
            if let Some(region) = accumulators
                .iter_mut()
                .find(|region| region.pulse_id == pulse.pulse_id && region.cell == source.cell)
            {
                region.add(source)?;
            } else {
                if accumulators.len() == limits.max_regions {
                    return Err(MappingError::RegionBudget);
                }
                accumulators.push(Accumulator::new(index, pulse.pulse_id, source));
            }
        }
    }
    accumulators.sort_unstable_by_key(|region| (region.pulse_id, region.cell));
    let mut regions = budget.reserve::<RegionInfo>(accumulators.len())?;
    let mut emissions = budget.reserve::<TextureEmission>(accumulators.len())?;
    let mut total_pressure = 0.0;
    for region in &accumulators {
        let pulse = pulses[region.pulse_index];
        let delay_us = (region.mean_arclength_m / pulse.propagation.speed_m_per_s) * 1.0e6;
        if !delay_us.is_finite() || delay_us.ceil() > (MAX_TIME_US - pulse.onset_time_us) as f64 {
            return Err(MappingError::TimeOverflow);
        }
        let emission_time_us = pulse.onset_time_us + delay_us.ceil() as u64;
        let gain = if config.pressure_scale == 0.0 {
            0.0
        } else {
            config.pressure_scale * (region.heating.sqrt() / config.reference_heating_a2_s_m.sqrt())
        };
        if !gain.is_finite() || gain > 16.0 {
            return Err(MappingError::GainBudget);
        }
        let gain = gain as f32;
        total_pressure += f64::from(gain);
        if total_pressure > config.max_total_pressure_gain {
            return Err(MappingError::GainBudget);
        }
        let keys = if region.mean_arclength_m <= config.clap_distance_m {
            palette.claps
        } else {
            palette.rolls
        };
        let source = select_source(keys, config.seed, region.pulse_id, region.cell);
        regions.push(RegionInfo {
            pulse_id: region.pulse_id,
            cell: region.cell,
            position_m: region.position_m,
            mean_arclength_m: region.mean_arclength_m,
            emission_time_us,
            heating_proxy_a2_s_m: region.heating,
            edge_count: region.edge_count,
            bounds_min_m: region.bounds_min_m,
            bounds_max_m: region.bounds_max_m,
            max_edge_length_m: region.max_edge_length_m,
            source,
            gain,
        });
        emissions.push(TextureEmission {
            source,
            position_m: region.position_m,
            emission_time_us,
            gain,
        });
    }
    let allocated_bytes = size_of::<MappedThunder>()
        + regions.capacity() * size_of::<RegionInfo>()
        + emissions.capacity() * size_of::<TextureEmission>();
    Ok(MappedThunder {
        anchor_cm: graph.anchor_cm(),
        config,
        emissions,
        regions,
        total_heating_proxy_a2_s_m: total_heating,
        edge_visits,
        allocated_bytes,
        preparation_peak_bound_bytes: budget.used,
    })
}

fn validate(config: MappingConfig, limits: MappingLimits) -> Result<(), MappingError> {
    if !config.cell_size_m.is_finite()
        || !(1.0..=1.0e6).contains(&config.cell_size_m)
        || !config.max_edge_length_m.is_finite()
        || config.max_edge_length_m <= 0.0
        || config.max_edge_length_m > config.cell_size_m
        || !config.clap_distance_m.is_finite()
        || !(0.0..=MAX_ARCLENGTH_M).contains(&config.clap_distance_m)
        || !config.reference_heating_a2_s_m.is_finite()
        || config.reference_heating_a2_s_m <= 0.0
        || !config.pressure_scale.is_finite()
        || !(0.0..=16.0).contains(&config.pressure_scale)
        || !config.max_total_pressure_gain.is_finite()
        || !(0.0..=16.0).contains(&config.max_total_pressure_gain)
        || !(1..=HARD_NODES).contains(&limits.max_nodes)
        || !(1..=HARD_PULSES).contains(&limits.max_pulses)
        || !(1..=HARD_REGIONS).contains(&limits.max_regions)
        || limits.max_edge_visits > HARD_EDGE_VISITS
        || !(size_of::<MappedThunder>()..=HARD_BYTES).contains(&limits.max_bytes)
    {
        return Err(MappingError::InvalidConfiguration);
    }
    Ok(())
}

fn validate_palette(palette: SourcePalette<'_>) -> Result<(), MappingError> {
    if palette.claps.is_empty()
        || palette.rolls.is_empty()
        || palette.claps.len().saturating_add(palette.rolls.len()) > 64
    {
        return Err(MappingError::InvalidPalette);
    }
    for (keys, kind) in [
        (palette.claps, SourceKind::Clap),
        (palette.rolls, SourceKind::Roll),
    ] {
        for (index, key) in keys.iter().enumerate() {
            if key.kind != kind || keys[..index].contains(key) {
                return Err(MappingError::InvalidPalette);
            }
        }
    }
    Ok(())
}

pub(super) fn validate_pulse(
    graph: &ChannelGraph,
    pulse: MappingPulse,
    latest_birth: u64,
) -> Result<(), MappingError> {
    if graph.node(pulse.origin).is_err()
        || pulse.onset_time_us > MAX_TIME_US
        || !pulse.propagation.speed_m_per_s.is_finite()
        || pulse.propagation.speed_m_per_s <= 0.0
        || !pulse.propagation.attenuation_length_m.is_finite()
        || pulse.propagation.attenuation_length_m <= 0.0
        || !pulse.integration_duration_s.is_finite()
        || pulse.integration_duration_s <= 0.0
        || pulse.integration_duration_s > 128.0
        || !pulse.initial_current_share.is_finite()
        || !(0.0..=1.0).contains(&pulse.initial_current_share)
    {
        return Err(MappingError::InvalidPulse);
    }
    if pulse.onset_time_us < latest_birth {
        return Err(MappingError::ChannelNotBorn);
    }
    Ok(())
}

fn select_source(keys: &[SourceKey], seed: u64, pulse: u64, cell: [i32; 3]) -> SourceKey {
    let mut hash = mix(seed ^ mix(pulse));
    for coordinate in cell {
        hash = mix(hash ^ u64::from(coordinate as u32));
    }
    keys[(hash % keys.len() as u64) as usize]
}

fn mix(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}
