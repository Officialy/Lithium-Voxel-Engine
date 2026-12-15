//! Bounded sequential dielectric-breakdown growth with optional host constraints.
//!
//! This CPU laboratory model re-solves after each accepted cell. It is not a
//! real-time GPU implementation or a validated full leader/plasma model.

use super::field::{Boundary, Cell, FieldError, FieldGrid, SolveConfig, SolveReport};
use super::graph::{ChannelGraph, GraphError, LeaderPolarity, NodeId};
use thiserror::Error;

mod constraints;
mod frontier;
mod neighborhood;
pub use constraints::{
    AcceptedAttachment, AllClear, AttachmentContact, CandidateConstraint, CandidateSegment,
    ConstraintFailure, ConstraintIdentity, SegmentDecision,
};
pub use neighborhood::CandidateNeighborhood;

/// Electrical boundary policy for the connected channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConductorMode {
    /// Prescribed-potential electrode reference with one leader polarity.
    FixedPotential {
        /// Shared channel potential in volts until an admitted attachment.
        potential_v: f64,
        /// Sign of the advancing leader.
        polarity: LeaderPolarity,
    },
    /// One floating conductor whose neutral seed can launch either polarity.
    FloatingBidirectional {
        /// Explicit total conductor charge in coulombs, initially usually zero.
        charge_c: f64,
    },
}

/// Explicit bounds and physical parameters for one reference event.
#[derive(Clone, Debug)]
pub struct GrowthConfig {
    /// Free interior cell where the channel begins.
    pub seed_cell: Cell,
    /// Deterministic random stream seed; accepted graphs remain replay authority.
    pub random_seed: u64,
    /// Integer-centimetre world anchor for the field's local metre positions.
    pub anchor_cm: [i64; 3],
    /// Total admitted macro nodes, including the seed.
    pub max_nodes: usize,
    /// Positive breakdown exponent, bounded at 64 in this reference.
    pub exponent: f64,
    /// Nonnegative polarity-aware field threshold in V/m.
    pub threshold_v_per_m: f64,
    /// Positive reference field for dimensionless growth weights, in V/m.
    pub reference_field_v_per_m: f64,
    /// Seed birth time relative to the event origin, in microseconds.
    pub seed_time_us: u64,
    /// Positive elapsed microseconds per accepted reference growth step.
    pub step_time_us: u64,
    /// Bounded field solve performed before each frontier selection.
    pub solve: SolveConfig,
    /// Shared conductor potential/charge and branch polarity policy.
    pub conductor: ConductorMode,
    /// Prescribed-potential cells explicitly admitted as attachment targets.
    ///
    /// These are laboratory targets, not automatically validated voxel impacts.
    pub attachment_cells: Vec<Cell>,
}

/// Why an event stopped; a caller can distinguish capacity from physical stall.
#[derive(Clone, Debug, PartialEq)]
pub enum GrowthStop {
    /// The configured graph capacity was reached.
    NodeBudget,
    /// No candidate exceeds its polarity-aware threshold.
    Stalled,
    /// All positively driven candidates lie on unadmitted prescribed boundaries.
    BoundaryLimited,
    /// No candidate remains after known host obstructions are removed.
    GeometryBlocked,
    /// A whole frontier was refused before random selection or graph mutation.
    ConstraintRefused {
        /// Explicit missing-data, capacity, identity or contact-contract failure.
        reason: ConstraintFailure,
        /// Candidate parent, or the seed when identity failed before scanning.
        parent: NodeId,
        /// Candidate field cell, or the seed when identity failed before scanning.
        cell: Cell,
    },
    /// Growth was refused because its field solve did not reach tolerance.
    FieldNotConverged {
        /// Iterations actually performed by the final attempted solve.
        iterations: usize,
        /// Remaining normalized potential residual in volts.
        residual_v: f64,
    },
    /// The last graph node reached an explicitly admitted fixed-potential target.
    Attached {
        /// New terminal graph node; suitable as a return-pulse origin.
        node: NodeId,
        /// Electrical-grid attachment coordinate.
        cell: Cell,
        /// Prescribed potential imposed on the channel after attachment.
        potential_v: f64,
    },
}

/// One accepted graph addition or a terminal event status.
#[derive(Clone, Debug, PartialEq)]
pub enum GrowthStep {
    /// One free-air cell became part of the persistent conductor.
    Added(NodeId),
    /// Terminal state; subsequent steps return the same reason without new work.
    Stopped(GrowthStop),
}

/// Invalid input or failed arithmetic; no physical fallback branch is invented.
#[derive(Debug, Error)]
pub enum GrowthError {
    /// Underlying grid validation or arithmetic failure.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// Invalid channel geometry or exhausted allocation.
    #[error(transparent)]
    Graph(#[from] GraphError),
    /// Growth controls must be finite, bounded and physically signed.
    #[error("invalid growth configuration: {0}")]
    InvalidConfig(&'static str),
    /// A frontier driving field was not finite.
    #[error("frontier weight arithmetic was not finite")]
    NonFiniteWeight,
    /// Reserving reference buffers failed.
    #[error("unable to reserve bounded growth storage")]
    Allocation,
}

#[derive(Clone, Copy)]
struct Candidate {
    cell: Cell,
    parent: NodeId,
    polarity: LeaderPolarity,
    log_weight: f64,
    contact: Option<AttachmentContact>,
}

/// Owns a bounded field, persistent tree and reusable frontier scratch storage.
///
/// All randomness is local and integer seeded. Floating-point field solves and
/// logarithms are not promised bit-identical across architectures: persist the
/// accepted graph for authoritative replay. Both directional modes are grid models.
pub struct SequentialGrowth {
    field: FieldGrid,
    config: GrowthConfig,
    graph: ChannelGraph,
    cells: Vec<Cell>,
    occupied: Vec<Option<NodeId>>,
    attachment: Vec<bool>,
    candidates: Vec<Candidate>,
    neighborhood: CandidateNeighborhood,
    constraint_identity: Option<ConstraintIdentity>,
    accepted_attachment: Option<AcceptedAttachment>,
    last_constraint_queries: usize,
    rng: SplitMix64,
    stopped: Option<GrowthStop>,
    last_solve: Option<SolveReport>,
    last_solve_nodes: usize,
}

impl SequentialGrowth {
    /// Validates and installs one connected seed into an otherwise unowned field.
    pub fn new(field: FieldGrid, config: GrowthConfig) -> Result<Self, GrowthError> {
        Self::new_with_neighborhood(field, config, CandidateNeighborhood::Axial6)
    }

    /// Installs one seed with an explicit, immutable candidate neighbourhood.
    pub fn new_with_neighborhood(
        mut field: FieldGrid,
        config: GrowthConfig,
        neighborhood: CandidateNeighborhood,
    ) -> Result<Self, GrowthError> {
        validate_config(&config)?;
        if field.boundary(config.seed_cell)? != Boundary::Free {
            return Err(GrowthError::InvalidConfig(
                "seed must be a free interior cell",
            ));
        }
        let dimensions = field.dimensions();
        let count = dimensions.iter().product::<usize>();
        if config.max_nodes > count {
            return Err(GrowthError::InvalidConfig(
                "node budget exceeds field cells",
            ));
        }
        if config.attachment_cells.capacity() > count {
            return Err(GrowthError::InvalidConfig(
                "attachment storage exceeds field cell count",
            ));
        }
        for z in 0..dimensions[2] {
            for y in 0..dimensions[1] {
                for x in 0..dimensions[0] {
                    if field.boundary([x, y, z])? == Boundary::FloatingConductor {
                        return Err(GrowthError::InvalidConfig(
                            "growth owns its entire floating conductor mask",
                        ));
                    }
                }
            }
        }
        let graph = ChannelGraph::new(
            config.anchor_cm,
            field.position_m(config.seed_cell)?,
            config.seed_time_us,
            config.max_nodes,
        )?;
        let mut occupied = reserved_vec(count)?;
        occupied.resize(count, None);
        let mut attachment = reserved_vec(count)?;
        attachment.resize(count, false);
        for &cell in &config.attachment_cells {
            if !matches!(field.boundary(cell)?, Boundary::FixedPotential(_)) {
                return Err(GrowthError::InvalidConfig(
                    "attachment targets must have prescribed potential",
                ));
            }
            attachment[cell_index(cell, dimensions)] = true;
        }
        let mut cells = reserved_vec(config.max_nodes)?;
        cells.push(config.seed_cell);
        occupied[cell_index(config.seed_cell, dimensions)] = Some(NodeId(0));
        match config.conductor {
            ConductorMode::FixedPotential { potential_v, .. } => {
                // This owner uses prescribed potential, so an unused floating
                // charge request from the supplied field is no longer active.
                field.set_floating_charge_c(0.0)?;
                field.set_boundary(config.seed_cell, Boundary::FixedPotential(potential_v))?;
            }
            ConductorMode::FloatingBidirectional { charge_c } => {
                field.set_floating_charge_c(charge_c)?;
                field.set_boundary(config.seed_cell, Boundary::FloatingConductor)?;
            }
        }
        // The tree-adjacency guard gives each unoccupied target at most one
        // parent, and only one polarity can have positive drive at that parent.
        let candidates = reserved_vec(
            config
                .max_nodes
                .saturating_mul(neighborhood.count())
                .min(count),
        )?;
        let rng = SplitMix64(config.random_seed);
        Ok(Self {
            field,
            config,
            graph,
            cells,
            occupied,
            attachment,
            candidates,
            neighborhood,
            constraint_identity: None,
            accepted_attachment: None,
            last_constraint_queries: 0,
            rng,
            stopped: None,
            last_solve: None,
            last_solve_nodes: 0,
        })
    }

    /// Accepted canonical graph, independent of renderer tessellation.
    pub fn graph(&self) -> &ChannelGraph {
        &self.graph
    }

    /// Current electrical field, useful for residual and diagnostic exports.
    ///
    /// Adding a node changes its boundary before the next solve. Compare
    /// `last_solve_node_count` with the graph size before using convergence data.
    pub fn field(&self) -> &FieldGrid {
        &self.field
    }

    /// Last bounded solve report, including the post-attachment solve if present.
    ///
    /// `Attached` is published only after this report covers the terminal node
    /// and converges. A refused final solve may still retain a contact receipt.
    pub fn last_solve(&self) -> Option<&SolveReport> {
        self.last_solve.as_ref()
    }

    /// Graph size to which `last_solve` applies, or `None` before the first solve.
    ///
    /// A successful free-air addition invalidates the earlier field solution;
    /// a node-budget stop does not silently solve the enlarged conductor.
    pub fn last_solve_node_count(&self) -> Option<usize> {
        self.last_solve.as_ref().map(|_| self.last_solve_nodes)
    }

    /// Explicitly solves the current graph for diagnostics, without growing it.
    ///
    /// This can converge a final budget-limited graph. It neither clears its
    /// stopped status nor implies that an unconverged report is acceptable.
    pub fn solve_current_field(&mut self) -> Result<SolveReport, GrowthError> {
        self.last_solve = None;
        let report = self.field.solve(self.config.solve)?;
        self.last_solve = Some(report);
        self.last_solve_nodes = self.graph.nodes().len();
        Ok(report)
    }

    /// Current vector storage across the field, graph and growth scratch buffers.
    ///
    /// Fixed-size owners and allocator overhead are excluded; retained capacity
    /// is included even where a frontier or attachment list is currently empty.
    pub fn allocated_bytes(&self) -> usize {
        self.field.allocated_bytes()
            + self.graph.allocated_bytes()
            + self.cells.capacity() * size_of::<Cell>()
            + self.occupied.capacity() * size_of::<Option<NodeId>>()
            + self.attachment.capacity() * size_of::<bool>()
            + self.candidates.capacity() * size_of::<Candidate>()
            + self.config.attachment_cells.capacity() * size_of::<Cell>()
    }

    /// Immutable directional sampling selected at construction.
    pub fn neighborhood(&self) -> CandidateNeighborhood {
        self.neighborhood
    }

    /// Reserved frontier capacity; no frontier push reallocates during growth.
    pub fn candidate_capacity(&self) -> usize {
        self.candidates.capacity()
    }

    /// Upper bound on candidate-segment queries in one step.
    pub fn candidate_query_limit(&self) -> usize {
        self.config
            .max_nodes
            .saturating_mul(self.neighborhood.count())
            .min(self.occupied.len())
    }

    /// Actual candidate queries in the last attempted frontier scan.
    pub fn last_constraint_queries(&self) -> usize {
        self.last_constraint_queries
    }

    /// Physical contact receipt, separate from the terminal field sample.
    ///
    /// A receipt alone does not authorize a pulse: require an `Attached` stop.
    pub fn attachment(&self) -> Option<&AcceptedAttachment> {
        self.accepted_attachment.as_ref()
    }

    /// Terminal state, or `None` while another bounded step is allowed.
    pub fn stopped(&self) -> Option<&GrowthStop> {
        self.stopped.as_ref()
    }

    /// Performs one field solve and admits at most one new macro node.
    pub fn step(&mut self) -> Result<GrowthStep, GrowthError> {
        self.step_constrained(&mut AllClear)
    }

    /// Solve and classify the entire driven frontier before drawing randomness.
    ///
    /// A refusal leaves graph and RNG untouched. Numerical field relaxation and
    /// the host's own bounded query counters may already have advanced.
    pub fn step_constrained(
        &mut self,
        constraint: &mut impl CandidateConstraint,
    ) -> Result<GrowthStep, GrowthError> {
        if let Some(reason) = &self.stopped {
            return Ok(GrowthStep::Stopped(reason.clone()));
        }
        if self.graph.nodes().len() == self.config.max_nodes {
            return Ok(self.stop(GrowthStop::NodeBudget));
        }
        let identity = constraint.identity();
        if self
            .constraint_identity
            .is_some_and(|bound| bound != identity)
        {
            return Ok(self.stop(GrowthStop::ConstraintRefused {
                reason: ConstraintFailure::IdentityChanged,
                parent: NodeId(0),
                cell: self.config.seed_cell,
            }));
        }
        self.constraint_identity = Some(identity);
        let solve = self.solve_current_field()?;
        let unconverged = (!solve.converged).then_some(GrowthStop::FieldNotConverged {
            iterations: solve.iterations,
            residual_v: solve.residual_v,
        });
        if let Some(reason) = unconverged {
            return Ok(self.stop(reason));
        }
        if let Some(reason) = self.collect_frontier(constraint)? {
            return Ok(self.stop(reason));
        }
        let selected = self.select_candidate()?;
        let birth_time_us =
            self.config.seed_time_us + self.graph.nodes().len() as u64 * self.config.step_time_us;
        let id = self.graph.append(
            selected.parent,
            match selected.contact {
                Some(contact) => contact.position_m,
                None => self.field.position_m(selected.cell)?,
            },
            birth_time_us,
            selected.polarity,
        )?;
        self.cells.push(selected.cell);
        self.occupied[cell_index(selected.cell, self.field.dimensions())] = Some(id);
        if let Some(contact) = selected.contact {
            let potential_v = contact.potential_v;
            self.accepted_attachment = Some(AcceptedAttachment {
                node: id,
                cell: selected.cell,
                constraint_identity: identity,
                contact,
            });
            self.field.set_floating_charge_c(0.0)?;
            for &cell in &self.cells {
                self.field
                    .set_boundary(cell, Boundary::FixedPotential(potential_v))?;
            }
            let final_solve = self.solve_current_field()?;
            return Ok(self.stop(if final_solve.converged {
                GrowthStop::Attached {
                    node: id,
                    cell: selected.cell,
                    potential_v,
                }
            } else {
                GrowthStop::FieldNotConverged {
                    iterations: final_solve.iterations,
                    residual_v: final_solve.residual_v,
                }
            }));
        }
        let boundary = match self.config.conductor {
            ConductorMode::FixedPotential { potential_v, .. } => {
                Boundary::FixedPotential(potential_v)
            }
            ConductorMode::FloatingBidirectional { .. } => Boundary::FloatingConductor,
        };
        self.field.set_boundary(selected.cell, boundary)?;
        Ok(GrowthStep::Added(id))
    }

    /// Runs the bounded event to an explicit stopping reason.
    pub fn run(&mut self) -> Result<GrowthStop, GrowthError> {
        self.run_constrained(&mut AllClear)
    }

    /// Run a bounded event using one immutable host binding for all candidates.
    pub fn run_constrained(
        &mut self,
        constraint: &mut impl CandidateConstraint,
    ) -> Result<GrowthStop, GrowthError> {
        loop {
            if let GrowthStep::Stopped(reason) = self.step_constrained(constraint)? {
                return Ok(reason);
            }
        }
    }

    fn stop(&mut self, reason: GrowthStop) -> GrowthStep {
        self.stopped = Some(reason.clone());
        GrowthStep::Stopped(reason)
    }

    fn allows_polarity(&self, branch: Option<LeaderPolarity>, sign: LeaderPolarity) -> bool {
        match (self.config.conductor, branch) {
            (ConductorMode::FixedPotential { polarity, .. }, _) => polarity == sign,
            (ConductorMode::FloatingBidirectional { .. }, Some(polarity)) => polarity == sign,
            (ConductorMode::FloatingBidirectional { .. }, None) => true,
        }
    }

    fn select_candidate(&mut self) -> Result<Candidate, GrowthError> {
        let maximum = self
            .candidates
            .iter()
            .map(|c| c.log_weight)
            .fold(f64::NEG_INFINITY, f64::max);
        let total: f64 = self
            .candidates
            .iter()
            .map(|c| (c.log_weight - maximum).exp())
            .sum();
        if !total.is_finite() || total <= 0.0 {
            return Err(GrowthError::NonFiniteWeight);
        }
        let target = self.rng.unit_f64() * total;
        let mut cumulative = 0.0;
        let mut final_positive = None;
        for &candidate in &self.candidates {
            let weight = (candidate.log_weight - maximum).exp();
            if weight > 0.0 {
                final_positive = Some(candidate);
            }
            cumulative += weight;
            if cumulative > target {
                return Ok(candidate);
            }
        }
        // Rounding can place the draw at the final cumulative boundary.
        final_positive.ok_or(GrowthError::NonFiniteWeight)
    }
}

fn validate_config(config: &GrowthConfig) -> Result<(), GrowthError> {
    if !config.exponent.is_finite() || config.exponent <= 0.0 || config.exponent > 64.0 {
        return Err(GrowthError::InvalidConfig("exponent must be in (0, 64]"));
    }
    if !config.threshold_v_per_m.is_finite() || config.threshold_v_per_m < 0.0 {
        return Err(GrowthError::InvalidConfig(
            "threshold must be finite and nonnegative",
        ));
    }
    if !config.reference_field_v_per_m.is_finite() || config.reference_field_v_per_m <= 0.0 {
        return Err(GrowthError::InvalidConfig(
            "reference field must be finite and positive",
        ));
    }
    if config.step_time_us == 0 || config.max_nodes == 0 {
        return Err(GrowthError::InvalidConfig(
            "node budget and step time must be positive",
        ));
    }
    if (config.max_nodes - 1)
        .try_into()
        .ok()
        .and_then(|n: u64| n.checked_mul(config.step_time_us))
        .and_then(|duration| config.seed_time_us.checked_add(duration))
        .is_none()
    {
        return Err(GrowthError::InvalidConfig(
            "event time overflows microsecond timestamp",
        ));
    }
    let electrical_value = match config.conductor {
        ConductorMode::FixedPotential { potential_v, .. } => potential_v,
        ConductorMode::FloatingBidirectional { charge_c } => charge_c,
    };
    if !electrical_value.is_finite() {
        return Err(GrowthError::InvalidConfig(
            "conductor parameter must be finite",
        ));
    }
    Ok(())
}

fn cell_index(cell: Cell, size: [usize; 3]) -> usize {
    cell[0] + size[0] * (cell[1] + size[1] * cell[2])
}

fn reserved_vec<T>(capacity: usize) -> Result<Vec<T>, GrowthError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(capacity)
        .map_err(|_| GrowthError::Allocation)?;
    Ok(result)
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn unit_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^= value >> 31;
        (value >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }
}

#[cfg(test)]
#[path = "growth_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "growth/constraint_tests.rs"]
mod constraint_tests;

#[cfg(test)]
#[path = "growth/neighborhood_tests.rs"]
mod neighborhood_tests;
