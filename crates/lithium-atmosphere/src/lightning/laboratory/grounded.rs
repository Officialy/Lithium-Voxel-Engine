//! Controlled prescribed-potential fixture for physical host-validated attachment.

use super::{
    DIPOLE_MAX_NODES, DIPOLE_SIDE, DipoleConfig, DipoleDischarge, LaboratoryError, MappingPulse,
};
use crate::lightning::field::{Boundary, Cell, FieldConfig, FieldGrid, SolveConfig, SolveReport};
use crate::lightning::graph::{ChannelGraph, LeaderPolarity};
use crate::lightning::growth::{
    AcceptedAttachment, CandidateConstraint, CandidateNeighborhood, ConductorMode, GrowthConfig,
    GrowthError, GrowthStop, SequentialGrowth,
};
use crate::lightning::pulse::PulseError;

/// Placement and bounded controls for the separate grounded inspection fixture.
///
/// The external Dirichlet field is linear in height. This controlled electrode
/// experiment is distinct from the R07 floating dipole and preserves that fixture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundedConfig {
    /// Shared placement, anchor, RNG seed and maximum accepted node count.
    pub placement: DipoleConfig,
    /// Explicit directional sampling; the inspection default uses 26 neighbours.
    pub neighborhood: CandidateNeighborhood,
    /// Interior cell where the prescribed positive leader starts.
    pub seed_cell: Cell,
    /// Seed/conductor potential before contact, in volts.
    pub source_potential_v: f64,
    /// Ground-plane potential applied to the connected channel after contact.
    pub ground_potential_v: f64,
}

impl GroundedConfig {
    /// Small fixture whose bottom field samples lie at 10 cm above world origin.
    ///
    /// In the cm viewer the floor ends at 12 cm. A host therefore records the
    /// actual surface intersection above the bottom electrical sample. Its
    /// snapshot and electrical profile remain caller-owned and mandatory.
    pub fn centimetre(seed: u64) -> Self {
        let mut placement = DipoleConfig::centimetre(seed);
        placement.origin_m[1] = 0.10;
        Self {
            placement,
            neighborhood: CandidateNeighborhood::Cubic26,
            seed_cell: [9, 14, 9],
            source_potential_v: 100_000.0,
            ground_potential_v: 0.0,
        }
    }
}

/// A converged attached graph with physical geometry and an attachment-root pulse.
pub struct GroundedDischarge {
    discharge: DipoleDischarge,
    attachment: AcceptedAttachment,
}

impl GroundedDischarge {
    /// Grow against immutable host geometry; publish only a converged attachment.
    ///
    /// Unknown geometry, budget exhaustion, missing electrical bindings, a
    /// physical stall and a missed target all remain explicit failures. No path
    /// is shortened, snapped or fabricated to complete this fixture.
    pub fn generate(
        config: GroundedConfig,
        constraint: &mut impl CandidateConstraint,
    ) -> Result<Self, LaboratoryError> {
        let placement = config.placement;
        if placement.max_nodes == 0 || placement.max_nodes > DIPOLE_MAX_NODES {
            return Err(LaboratoryError::InvalidConfig(
                "node budget must be in 1..=192",
            ));
        }
        if config
            .seed_cell
            .iter()
            .any(|&c| c == 0 || c >= DIPOLE_SIDE - 1)
        {
            return Err(LaboratoryError::InvalidConfig(
                "grounded seed must be interior",
            ));
        }
        let voltage_difference = config.source_potential_v - config.ground_potential_v;
        if !config.ground_potential_v.is_finite()
            || !config.source_potential_v.is_finite()
            || !voltage_difference.is_finite()
            || voltage_difference <= 0.0
        {
            return Err(LaboratoryError::InvalidConfig(
                "grounded source voltage must be finite and above ground",
            ));
        }
        let mut field = FieldGrid::new(FieldConfig {
            dimensions: [DIPOLE_SIDE; 3],
            spacing_m: placement.spacing_m,
            origin_m: placement.origin_m,
            permittivity_f_per_m: 8.854_187_812_8e-12,
            max_cells: DIPOLE_SIDE.pow(3),
        })?;
        for z in 0..DIPOLE_SIDE {
            for y in 0..DIPOLE_SIDE {
                for x in 0..DIPOLE_SIDE {
                    if [x, y, z].iter().any(|&v| v == 0 || v == DIPOLE_SIDE - 1) {
                        let voltage = config.ground_potential_v
                            + voltage_difference * (y as f64 / config.seed_cell[1] as f64);
                        field.set_boundary([x, y, z], Boundary::FixedPotential(voltage))?;
                    }
                }
            }
        }
        let mut attachment_cells = Vec::new();
        attachment_cells
            .try_reserve_exact((DIPOLE_SIDE - 2).pow(2))
            .map_err(|_| GrowthError::Allocation)?;
        for z in 1..DIPOLE_SIDE - 1 {
            for x in 1..DIPOLE_SIDE - 1 {
                attachment_cells.push([x, 0, z]);
            }
        }
        let mut growth = SequentialGrowth::new_with_neighborhood(
            field,
            GrowthConfig {
                seed_cell: config.seed_cell,
                random_seed: placement.seed,
                anchor_cm: placement.anchor_cm,
                max_nodes: placement.max_nodes,
                exponent: 2.0,
                threshold_v_per_m: 0.0,
                reference_field_v_per_m: voltage_difference
                    / (config.seed_cell[1] as f64 * placement.spacing_m),
                seed_time_us: 0,
                step_time_us: 500,
                solve: SolveConfig {
                    max_iterations: 3000,
                    tolerance_v: 0.05,
                },
                conductor: ConductorMode::FixedPotential {
                    potential_v: config.source_potential_v,
                    polarity: LeaderPolarity::Positive,
                },
                attachment_cells,
            },
            config.neighborhood,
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
        if !matches!(stop, GrowthStop::Attached { .. }) {
            return Err(LaboratoryError::NotAttached(stop));
        }
        let attachment = *growth.attachment().ok_or(LaboratoryError::InvalidConfig(
            "attached growth must retain its contact",
        ))?;
        let final_field = *growth.last_solve().ok_or(LaboratoryError::InvalidConfig(
            "attached growth must retain its final solve",
        ))?;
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
            discharge: DipoleDischarge {
                growth,
                stop,
                final_field,
                latest_birth_us,
                branch_points,
            },
            attachment,
        })
    }

    /// Physical graph, including its terminal contact point on the host surface.
    pub fn graph(&self) -> &ChannelGraph {
        self.discharge.graph()
    }

    /// Solver owner, including the independent terminal field sample.
    pub fn growth(&self) -> &SequentialGrowth {
        self.discharge.growth()
    }

    /// Accepted host receipt; the final field has converged before this is exposed.
    pub fn attachment(&self) -> &AcceptedAttachment {
        &self.attachment
    }

    /// Explicit successful attachment status.
    pub fn stop(&self) -> &GrowthStop {
        self.discharge.stop()
    }

    /// Convergence evidence including the newly imposed grounded conductor.
    pub fn final_field(&self) -> SolveReport {
        self.discharge.final_field()
    }

    /// Latest accepted node birth relative to the event origin, in microseconds.
    pub fn latest_birth_us(&self) -> u64 {
        self.discharge.latest_birth_us()
    }

    /// Branch-point count in the accepted physical tree.
    pub fn branch_points(&self) -> usize {
        self.discharge.branch_points()
    }

    /// Shared return pulse whose zero path distance is the actual contact node.
    pub fn pulse(&self, peak_current_a: f64) -> Result<MappingPulse, PulseError> {
        let mut pulse = self.discharge.pulse(peak_current_a)?;
        pulse.origin = self.attachment.node;
        Ok(pulse)
    }

    /// Transfer the original converged solver owner to a caller.
    pub fn into_growth(self) -> SequentialGrowth {
        self.discharge.into_growth()
    }
}
