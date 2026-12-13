//! Bounded binary64 electrostatic reference for storm-local channel growth.
//!
//! The uniform grid solves `laplacian(phi) = -rho / epsilon`. Its six outer
//! faces are prescribed-potential nodes. All floating nodes represent one
//! electrically connected equipotential conductor with a specified net charge.
//! This CPU reference is independent of world geometry and is not a GPU or
//! real-time plasma simulation.

mod grid;
mod solve;

#[cfg(test)]
mod tests;

/// A grid node address, with x fastest in the linear representation.
pub type Cell = [usize; 3];

/// Hard allocation ceiling for this CPU reference, independent of caller limits.
pub const MAX_REFERENCE_CELLS: usize = 128 * 128 * 128;

/// Uniform-grid dimensions and SI conversion factors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldConfig {
    /// Node counts including prescribed-potential outer faces; each is at least 3.
    pub dimensions: [usize; 3],
    /// Equal distance in metres between adjacent nodes on every axis.
    pub spacing_m: f64,
    /// Position of node `[0, 0, 0]` in the event's local metre frame.
    pub origin_m: [f64; 3],
    /// Spatially constant permittivity in farads per metre.
    pub permittivity_f_per_m: f64,
    /// Caller admission limit, additionally restricted by `MAX_REFERENCE_CELLS`.
    pub max_cells: usize,
}

/// Boundary semantics at one grid node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Boundary {
    /// Air node whose potential is solved from volume charge and neighbours.
    Free,
    /// A prescribed conductor or domain-boundary potential, in volts.
    FixedPotential(f64),
    /// Part of the grid's single floating equipotential conductor.
    FloatingConductor,
}

/// Explicit termination settings for one bounded solve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolveConfig {
    /// Maximum complete relaxation sweeps; zero only measures the current state.
    pub max_iterations: usize,
    /// Maximum voltage-equivalent equation residual for successful convergence.
    pub tolerance_v: f64,
}

/// Solver outcome, including budget exhaustion without claiming convergence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolveReport {
    /// Number of sweeps actually performed during this call.
    pub iterations: usize,
    /// Maximum absolute normalized stencil or floating-constraint residual, in volts.
    pub residual_v: f64,
    /// Whether the requested residual tolerance was met.
    pub converged: bool,
    /// Shared conductor potential, absent when the grid contains no floating nodes.
    pub floating_potential_v: Option<f64>,
    /// Surface-flux charge of the floating conductor, in coulombs, if present.
    pub floating_charge_c: Option<f64>,
}

/// Invalid data or a numerical/allocation failure; iteration exhaustion is a report.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum FieldError {
    /// A dimension, scale, iteration tolerance or finite-value requirement failed.
    #[error("invalid electrostatic field configuration: {0}")]
    InvalidConfig(&'static str),
    /// The requested node count exceeds its caller or implementation budget.
    #[error("electrostatic field cell budget exceeded")]
    CellBudgetExceeded,
    /// A cell does not belong to this finite domain.
    #[error("electrostatic cell {cell:?} is outside dimensions {dimensions:?}")]
    OutOfBounds {
        /// Requested node address.
        cell: Cell,
        /// Available node counts.
        dimensions: [usize; 3],
    },
    /// Outer faces cannot become free or floating without another boundary model.
    #[error("outer electrostatic boundary cell {0:?} must have a fixed potential")]
    OuterBoundaryMustBeFixed(Cell),
    /// A nonzero conductor charge was requested without a conductor.
    #[error("a nonzero floating charge requires floating conductor nodes")]
    MissingFloatingConductor,
    /// A checked finite input combination overflowed during solving.
    #[error("electrostatic calculation exceeded finite binary64 range")]
    NumericalOverflow,
    /// A bounded allocation was refused by the allocator.
    #[error("electrostatic field allocation failed")]
    AllocationFailed,
}

/// Reusable field buffers and one optional floating-conductor constraint.
///
/// Volume charge is applied only at `Boundary::Free` nodes. A source value
/// remains stored when its node becomes a conductor but is dormant there;
/// this prescribed-source reference does not itself conserve storm charge.
/// All buffers are allocated or explicitly resized before relaxation sweeps.
#[derive(Debug)]
pub struct FieldGrid {
    config: FieldConfig,
    potential: Vec<f64>,
    scratch: Vec<f64>,
    charge: Vec<f64>,
    boundary: Vec<Boundary>,
    floating_indices: Vec<usize>,
    floating_dirty: bool,
    floating_target_c: f64,
    floating_potential_v: f64,
    source_scale: f64,
    face_capacitance_f: f64,
}
