//! Rerooted current shares and analytic macro-edge attenuation quadrature.

use crate::lightning::graph::{ChannelGraph, NodeId};

use super::{MAX_ARCLENGTH_M, MappingConfig, MappingError, MappingPulse};

#[derive(Clone, Copy)]
pub(super) struct NodeState {
    pub length_m: f64,
    pub distance_m: f64,
    pub incoming_share: f64,
    towards_origin: usize,
    outgoing_count: usize,
}

impl NodeState {
    pub fn new(length_m: f64) -> Self {
        Self {
            length_m,
            distance_m: f64::NAN,
            incoming_share: f64::NAN,
            towards_origin: usize::MAX,
            outgoing_count: 0,
        }
    }
}

pub(super) fn reroot(
    graph: &ChannelGraph,
    states: &mut [NodeState],
    pulse: MappingPulse,
) -> Result<(), MappingError> {
    for state in states.iter_mut() {
        *state = NodeState::new(state.length_m);
    }
    let origin = pulse.origin.index();
    states[origin].distance_m = 0.0;
    states[origin].incoming_share = pulse.initial_current_share;
    let mut current = origin;
    while let Some(parent) = graph.nodes()[current].parent {
        let parent = parent.index();
        states[parent].distance_m = path_sum(states[current].distance_m, states[current].length_m)?;
        states[parent].towards_origin = current;
        current = parent;
    }
    for node in graph.nodes() {
        if states[node.id.index()].distance_m.is_nan()
            && let Some(parent) = node.parent
        {
            let index = node.id.index();
            states[index].distance_m =
                path_sum(states[parent.index()].distance_m, states[index].length_m)?;
            states[index].towards_origin = parent.index();
        }
    }
    for index in 0..states.len() {
        if index != origin {
            let parent = states[index].towards_origin;
            states[parent].outgoing_count += 1;
        }
    }
    current = origin;
    while let Some(parent) = graph.nodes()[current].parent {
        states[parent.index()].incoming_share =
            states[current].incoming_share / states[current].outgoing_count as f64;
        current = parent.index();
    }
    for node in graph.nodes() {
        let index = node.id.index();
        if states[index].incoming_share.is_nan()
            && let Some(parent) = node.parent
        {
            states[index].incoming_share = states[parent.index()].incoming_share
                / states[parent.index()].outgoing_count as f64;
        }
    }
    Ok(())
}

fn path_sum(distance: f64, length: f64) -> Result<f64, MappingError> {
    let sum = distance + length;
    if sum.is_finite() && sum <= MAX_ARCLENGTH_M {
        Ok(sum)
    } else {
        Err(MappingError::InvalidGeometry)
    }
}

pub(super) struct EdgeSource {
    pub cell: [i32; 3],
    pub position_m: [f64; 3],
    pub mean_arclength_m: f64,
    pub heating_proxy_a2_s_m: f64,
    pub bounds_min_m: [f64; 3],
    pub bounds_max_m: [f64; 3],
    pub length_m: f64,
}

pub(super) fn edge_source(
    graph: &ChannelGraph,
    states: &[NodeState],
    child: NodeId,
    pulse: MappingPulse,
    integrated_current_squared: f64,
    config: MappingConfig,
) -> Result<EdgeSource, MappingError> {
    let child_index = child.index();
    let parent = graph.nodes()[child_index]
        .parent
        .ok_or(MappingError::InvalidGeometry)?
        .index();
    let (near, far) = if states[child_index].towards_origin == parent {
        (parent, child_index)
    } else {
        (child_index, parent)
    };
    let near_position = graph.nodes()[near].position_m;
    let far_position = graph.nodes()[far].position_m;
    let length = states[child_index].length_m;
    let (effective_length, mean_offset) = attenuation_integral(
        states[near].distance_m,
        length,
        pulse.propagation.attenuation_length_m,
    );
    let mean_arclength_m = states[near].distance_m + mean_offset;
    let position_m = std::array::from_fn(|axis| {
        near_position[axis] + (far_position[axis] - near_position[axis]) * (mean_offset / length)
    });
    let cell = position_m.map(|coordinate| (coordinate / config.cell_size_m).floor() as i32);
    let share = states[far].incoming_share;
    let heating_proxy_a2_s_m = integrated_current_squared * share * share * effective_length;
    if !heating_proxy_a2_s_m.is_finite()
        || !mean_arclength_m.is_finite()
        || !position_m.iter().all(|x| x.is_finite())
    {
        return Err(MappingError::NonFiniteHeating);
    }
    Ok(EdgeSource {
        cell,
        position_m,
        mean_arclength_m,
        heating_proxy_a2_s_m,
        bounds_min_m: std::array::from_fn(|axis| near_position[axis].min(far_position[axis])),
        bounds_max_m: std::array::from_fn(|axis| near_position[axis].max(far_position[axis])),
        length_m: length,
    })
}

/// Integral and first-moment ratio of exp(-2s/lambda) over one physical edge.
/// Small exponent series avoid cancellation; the saturated limit avoids exp
/// overflow and multiplication by an unrepresentable reciprocal of lambda.
pub(super) fn attenuation_integral(start: f64, length: f64, lambda: f64) -> (f64, f64) {
    let exponent = (length / lambda) * 2.0;
    let start_gain = (-(start / lambda) * 2.0).exp();
    let (integral, mean_offset) = if exponent < 1.0e-3 {
        let square = exponent * exponent;
        let integral_ratio = 1.0 - exponent * 0.5 + square / 6.0 - square * exponent / 24.0
            + square * square / 120.0;
        let mean_fraction = 0.5 - exponent / 12.0 + square * exponent / 720.0
            - square * square * exponent / 30_240.0;
        (length * integral_ratio, length * mean_fraction)
    } else {
        let integral = (lambda * 0.5) * (-(-exponent).exp_m1());
        let mean_offset = if exponent > 50.0 {
            lambda * 0.5
        } else {
            length * (1.0 / exponent - 1.0 / exponent.exp_m1())
        };
        (integral, mean_offset)
    };
    (start_gain * integral, mean_offset)
}
