//! Reproducible field-grown discharges shared by visual and acoustic laboratories.
//!
//! The charge density is an authored dipole. Channel nodes are selected by the
//! field solver, never by a separately drawn visual or acoustic path. The small
//! centimetre fixture rescales the geometry and charge together to preserve the
//! voltage problem; it is an inspection scene, not a life-size storm model.

use super::field::{Cell, FieldConfig, FieldError, FieldGrid, SolveConfig, SolveReport};
use super::graph::{ChannelGraph, NodeId};
use super::growth::{
    AllClear, CandidateConstraint, CandidateNeighborhood, ConductorMode, ConstraintFailure,
    GrowthConfig, GrowthError, GrowthStop, SequentialGrowth,
};
use super::pulse::{HeidlerConfig, HeidlerPulse, MtleConfig, PulseError};
use super::thunder::mapping::MappingPulse;

mod grounded;
pub use grounded::{GroundedConfig, GroundedDischarge};

#[cfg(test)]
mod tests;

/// Nodes per axis, including the six prescribed-potential outer faces.
pub const DIPOLE_SIDE: usize = 19;
/// Maximum channel size of the reproducible laboratory fixture.
pub const DIPOLE_MAX_NODES: usize = 192;

/// Placement and work limits of one shared deterministic laboratory discharge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DipoleConfig {
    /// Seed for the local integer random stream used by growth.
    pub seed: u64,
    /// Physical distance between field samples, in metres.
    pub spacing_m: f64,
    /// Minimum field corner relative to the integer world anchor, in metres.
    pub origin_m: [f64; 3],
    /// Integer-centimetre world anchor, kept separate from local floating values.
    pub anchor_cm: [i64; 3],
    /// Maximum accepted macro nodes, including the seed; at most 192.
    pub max_nodes: usize,
}

impl Default for DipoleConfig {
    fn default() -> Self {
        Self {
            seed: 7,
            spacing_m: 40.0,
            origin_m: [-360.0, 300.0, -360.0],
            anchor_cm: [0; 3],
            max_nodes: DIPOLE_MAX_NODES,
        }
    }
}

impl DipoleConfig {
    /// A metre-sized inspection discharge contained in a two-region cm window.
    ///
    /// A power-of-two spatial reduction preserves the discrete voltage problem.
    /// Growth still has its documented floating-point limits. Acoustic distances
    /// remain the actual small physical distances; no sound-time rescale occurs.
    pub fn centimetre(seed: u64) -> Self {
        Self {
            seed,
            spacing_m: 40.0 / 128.0,
            origin_m: [-360.0 / 128.0, 0.5, -360.0 / 128.0],
            ..Self::default()
        }
    }
}

/// Failed preparation, including an explicitly unconverged accepted graph.
#[derive(Debug, thiserror::Error)]
pub enum LaboratoryError {
    /// A caller-supplied work or physical limit is invalid.
    #[error("invalid discharge laboratory configuration: {0}")]
    InvalidConfig(&'static str),
    /// Field validation or allocation failed.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// Bounded sequential growth failed.
    #[error(transparent)]
    Growth(#[from] GrowthError),
    /// The final accepted graph did not reach the specified residual tolerance.
    #[error("discharge field did not converge after {iterations} sweeps (residual {residual_v} V)")]
    Unconverged {
        /// Number of completed relaxation sweeps in the refused solve.
        iterations: usize,
        /// Maximum normalized equation residual, in volts.
        residual_v: f64,
    },
    /// A grounded fixture exhausted or refused its work before a converged contact.
    #[error("grounded discharge did not attach: {0:?}")]
    NotAttached(GrowthStop),
    /// A physical frontier could not be classified under the admitted host state.
    #[error("discharge geometry was refused at {cell:?} from {parent:?}: {reason}")]
    ConstraintRefused {
        /// Explicit missing-data, budget, binding or contact-contract reason.
        reason: ConstraintFailure,
        /// Existing graph parent of the refused candidate.
        parent: NodeId,
        /// Candidate field cell associated with the refusal.
        cell: Cell,
    },
}

/// One field-grown graph and a converged field that covers all accepted nodes.
pub struct DipoleDischarge {
    growth: SequentialGrowth,
    stop: GrowthStop,
    final_field: SolveReport,
    latest_birth_us: u64,
    branch_points: usize,
}

impl DipoleDischarge {
    /// Prepare the bounded laboratory on a worker, preserving accepted topology.
    ///
    /// Every step and the final enlarged conductor must converge. This routine
    /// deliberately performs no clock, output-device, world or file operations.
    pub fn generate(config: DipoleConfig) -> Result<Self, LaboratoryError> {
        Self::generate_constrained(config, CandidateNeighborhood::Axial6, &mut AllClear)
    }

    /// Grow the same authored dipole with explicit directional and host admission.
    ///
    /// Known physical stalls and graph/domain budgets can publish a converged
    /// graph. Unknown geometry, exhausted host queries and invalid bindings refuse
    /// the complete factory result; no truncated unknown path is published.
    pub fn generate_constrained(
        config: DipoleConfig,
        neighborhood: CandidateNeighborhood,
        constraint: &mut impl CandidateConstraint,
    ) -> Result<Self, LaboratoryError> {
        if config.max_nodes == 0 || config.max_nodes > DIPOLE_MAX_NODES {
            return Err(LaboratoryError::InvalidConfig(
                "node budget must be in 1..=192",
            ));
        }
        let voltage_scale = (40.0 / config.spacing_m).powi(2);
        if !voltage_scale.is_finite() || voltage_scale <= 0.0 {
            return Err(LaboratoryError::InvalidConfig(
                "spacing must have a finite positive charge scale",
            ));
        }
        let mut field = FieldGrid::new(FieldConfig {
            dimensions: [DIPOLE_SIDE; 3],
            spacing_m: config.spacing_m,
            origin_m: config.origin_m,
            permittivity_f_per_m: 8.854_187_812_8e-12,
            max_cells: DIPOLE_SIDE.pow(3),
        })?;
        for z in 1..DIPOLE_SIDE - 1 {
            for y in 1..DIPOLE_SIDE - 1 {
                for x in 1..DIPOLE_SIDE - 1 {
                    let radial = (x as f64 - 9.0).powi(2) + (z as f64 - 9.0).powi(2);
                    let upper = (-(radial + (y as f64 - 13.0).powi(2)) / 18.0).exp();
                    let lower = (-(radial + (y as f64 - 5.0).powi(2)) / 18.0).exp();
                    field
                        .set_charge_density([x, y, z], 6.0e-10 * (upper - lower) * voltage_scale)?;
                }
            }
        }
        let mut growth = SequentialGrowth::new_with_neighborhood(
            field,
            GrowthConfig {
                seed_cell: [9; 3],
                random_seed: config.seed,
                anchor_cm: config.anchor_cm,
                max_nodes: config.max_nodes,
                exponent: 2.0,
                threshold_v_per_m: 0.0,
                reference_field_v_per_m: 1000.0 / (config.spacing_m / 40.0),
                seed_time_us: 0,
                step_time_us: 500,
                solve: SolveConfig {
                    max_iterations: 3000,
                    tolerance_v: 0.05,
                },
                conductor: ConductorMode::FloatingBidirectional { charge_c: 0.0 },
                attachment_cells: Vec::new(),
            },
            neighborhood,
        )?;
        let stop = growth.run_constrained(constraint)?;
        if let GrowthStop::FieldNotConverged {
            iterations,
            residual_v,
        } = stop
        {
            return Err(LaboratoryError::Unconverged {
                iterations,
                residual_v,
            });
        }
        if let GrowthStop::ConstraintRefused {
            reason,
            parent,
            cell,
        } = stop
        {
            return Err(LaboratoryError::ConstraintRefused {
                reason,
                parent,
                cell,
            });
        }
        let final_field = growth.solve_current_field()?;
        if !final_field.converged {
            return Err(LaboratoryError::Unconverged {
                iterations: final_field.iterations,
                residual_v: final_field.residual_v,
            });
        }
        let graph = growth.graph();
        let mut children = [0_u16; DIPOLE_MAX_NODES];
        for node in graph.nodes() {
            if let Some(parent) = node.parent {
                children[parent.index()] += 1;
            }
        }
        let latest_birth_us = graph
            .nodes()
            .iter()
            .map(|n| n.birth_time_us)
            .max()
            .unwrap_or(0);
        let branch_points = children.iter().filter(|&&count| count > 1).count();
        Ok(Self {
            growth,
            stop,
            final_field,
            latest_birth_us,
            branch_points,
        })
    }

    /// Physical graph shared by sound mapping and visual presentation.
    pub fn graph(&self) -> &ChannelGraph {
        self.growth.graph()
    }

    /// Complete solver owner, retained when field inspection or accounting is needed.
    pub fn growth(&self) -> &SequentialGrowth {
        &self.growth
    }

    /// Explicit growth termination reason; reaching capacity is not attachment.
    pub fn stop(&self) -> &GrowthStop {
        &self.stop
    }

    /// Convergence evidence for the entire accepted graph.
    pub fn final_field(&self) -> SolveReport {
        self.final_field
    }

    /// Latest accepted node birth relative to the event origin, in microseconds.
    pub fn latest_birth_us(&self) -> u64 {
        self.latest_birth_us
    }

    /// Nodes with more than one child in the canonical physical tree.
    pub fn branch_points(&self) -> usize {
        self.branch_points
    }

    /// Shared current pulse for the visual exposure and acoustic heating paths.
    ///
    /// The default onset follows the final node by 20 ms. This is an authored
    /// laboratory discharge timing, not a computed electrical circuit response.
    pub fn pulse(&self, peak_current_a: f64) -> Result<MappingPulse, PulseError> {
        Ok(MappingPulse {
            pulse_id: 1,
            origin: NodeId(0),
            onset_time_us: self.latest_birth_us + 20_000,
            envelope: HeidlerPulse::new(HeidlerConfig {
                peak_current_a,
                rise_time_s: 2.0e-6,
                decay_time_s: 50.0e-6,
                exponent: 3.0,
            })?,
            propagation: MtleConfig {
                speed_m_per_s: 1.0e8,
                attenuation_length_m: 1500.0,
            },
            integration_duration_s: 0.02,
            initial_current_share: 1.0,
        })
    }

    /// Transfer the solver owner to a laboratory that needs its original API.
    pub fn into_growth(self) -> SequentialGrowth {
        self.growth
    }
}
