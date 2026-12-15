# Physical attachment and directional growth (R08)

The atmosphere crate now admits a host geometry query before selecting a new
leader segment. It remains independent of engine, voxel-tree, GPU and audio-device
crates. The engine adapter supplies snapshot and material interpretation; this
contract supplies the electrical and graph invariants.

## Public entry points

`SequentialGrowth::new` retains `CandidateNeighborhood::Axial6`.
`new_with_neighborhood` opts into `Cubic26`. The neighbourhood is immutable for an
event. `step` and `run` use the explicit `AllClear` laboratory adapter;
`step_constrained` and `run_constrained` accept a `CandidateConstraint`.

The host interface is small:

```rust
pub trait CandidateConstraint {
    fn identity(&self) -> ConstraintIdentity;
    fn classify(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure>;
}
```

`ConstraintIdentity([u64; 4])` identifies the authoritative snapshot lineage and
revision, material registry and electrical profile. The host owns that mapping.
Its value must remain unchanged throughout an event, including within a query.
The all-zero identity is reserved by convention for `AllClear`, which validates
no world geometry.

The query contains an integer-centimetre anchor, the graph parent, source and
destination field cells, local-metre segment endpoints and an optional admitted
fixed target voltage. Classification covers the **whole segment**, including
diagonal intersections. Checking only the destination voxel is insufficient.

| Host result | Growth behaviour |
|---|---|
| `Clear` | Admit a free-air candidate. |
| `Blocked` | Remove a known obstruction from this frontier. |
| `Contact` | Validate a surface point and matching admitted target voltage. |
| `Unavailable` | Refuse the entire frontier. |
| `BudgetExhausted` | Refuse the entire frontier. |
| `UnboundMaterial` | Refuse the entire frontier. |
| `IdentityChanged` | Refuse the entire frontier. |
| `InvalidContact` | Refuse the entire frontier. |

All driven, electrically admissible candidates are classified before a random
draw or graph addition. A failed query does not silently remove an unknown
candidate and renormalize the remaining weights. It returns the sticky
`GrowthStop::ConstraintRefused { reason, parent, cell }`; graph and RNG state are
unchanged. Field relaxation and the host's work counters can already have
advanced. A frontier containing only known geometric blockers ends with
`GeometryBlocked`.

`Clear` on a prescribed attachment target is invalid: an actual constrained
attachment requires `Contact`. `AllClear` returns a declared synthetic contact at
the target's field centre so the original laboratory path remains available.

## Geometry and electrical state have separate authority

`AttachmentContact` contains a local-metre surface position, target voltage and a
host `contact_id`. The host retains its exact voxel cell, entry faces and other
geometry under that ID. Core validation requires finite data, a matching admitted
voltage and a positive-length point on the candidate segment. A conductor without
an admitted fixed-potential field target is not enough to invent a new electrical
boundary condition.

`AcceptedAttachment` adds the graph `NodeId`, field `Cell` and constraint identity.
The graph's terminal position is the accepted physical surface point. The field
cell remains the declared electrical sample. For the small grounded fixture the
field target lies at 10 cm, inside a floor whose top is at 12 cm; the terminal
graph node lies on that 12 cm surface. Sound and light use the physical graph.

The finite-difference boundary still lives on its field sample. Contact does not
remesh the Poisson operator to the subcell surface, and candidate field drive uses
the proposed field-sample segment length. These are explicit discretization
approximations. Voxel obstructions constrain growth; they do not yet supply a
spatial dielectric or induced-charge boundary to every field cell.

After accepting contact, the complete connected channel changes to the target
voltage, floating charge is cleared, and the enlarged conductor is solved again.
`GrowthStop::Attached` is emitted only when that final solve converges. An
exhausted final solve retains the geometric receipt but stops with
`FieldNotConverged`; a contact receipt alone is not authorization to emit a return
pulse. `last_solve_node_count()` identifies the graph covered by its report.

## More directions without a diagonal voltage advantage

`Axial6` preserves the original order: −x, +x, −y, +y, −z, +z. `Cubic26` begins
with those six, followed by the remaining offsets in z/y/x order with x changing
fastest. It adds twelve face diagonals and eight body diagonals. The Poisson
operator remains the same six-point finite-difference stencil.

For neighbour offset **d**, length is

\[
\ell = h\sqrt{d_x^2+d_y^2+d_z^2},\qquad
D = \sigma\frac{V_\mathrm{parent}-V_\mathrm{candidate}}{\ell}-E_\mathrm{threshold}.
\]

Positive drive enters the existing dimensionless power law and stable log-sum
selection. The six-neighbour path retains its exact unit length factor and
arithmetic order. The 26-neighbour mode uses lengths h, √2 h and √3 h, so a longer
diagonal does not receive an artificial advantage from its larger voltage drop.

A candidate must touch exactly one occupied cell in the selected neighbourhood.
This conservative rule prevents hidden diagonal mergers and physical cycles in
the tree reference. It also ensures that an unoccupied field target is enumerated
for at most one parent. Each target has at most one positively driven polarity.
No endpoint snapping, forced trunk, decorative physical branch or arbitrary
fallback path is introduced.

The expanded directions still form a cubic grid. They improve directional
coverage; they do not establish rotationally invariant branching statistics or a
validated leader-plasma simulation. Finite-difference error, discrete angular
sampling, fixed branch polarity and the no-merger rule remain model limits.

## Explicit storage and work

For N admitted graph nodes, C field cells and M = 6 or 26 directions:

| Resource | Bound |
|---|---|
| Graph and node-to-field association | N entries |
| Occupancy and attachment masks | C entries each |
| Reserved frontier | min(C, M N) candidates |
| Host classifications in one step | min(C, M k), with k existing nodes |
| Host classifications over a full event | at most M N (N−1) / 2 |
| Host exact probes and retained contact receipts | caller's independent declared budget |

The frontier reserves storage in construction and checks capacity before each
push. `candidate_capacity()`, `candidate_query_limit()` and
`last_constraint_queries()` expose its bounds and actual last-step work. The
query limit is an upper bound; driven candidates, occupied cells and blockers
usually reduce it. The laboratory maximum is 192 nodes in 19³ field cells, giving
frontier reservations of 1,152 axial or 4,992 cubic candidates. The conservative
whole-event cubic query bound is 476,736; a host can choose a smaller budget and
receive an explicit refusal when it is exhausted.

The implementation remains a sequential CPU reference. Whole-grid solves after
each accepted node are worker preparation work. These changes do not move growth
into an audio callback or claim a real-time frame budget.

## Grounded fixture and regression evidence

`GroundedDischarge::generate(GroundedConfig, &mut impl CandidateConstraint)` is a
separate laboratory factory. `GroundedConfig::centimetre(7)` uses a controlled
linear vertical Dirichlet background, an interior positive source at 100 kV,
explicit zero-volt bottom targets, 26-neighbour growth and the same 192-node cap.
It requires a converged physical attachment and otherwise returns a typed
`LaboratoryError`. Its `MappingPulse` is rooted at the accepted attachment node,
so return-current path distance is zero at the contact. The Heidler/MTLE envelope
is shared with the existing laboratory; pulse timing and current remain authored.
The R07 floating `DipoleDischarge` and B thunder synthesis remain available.

For broad intracloud topology, `DipoleDischarge::generate_constrained(config,
neighborhood, constraint)` runs the original authored dipole through the same
physical admission contract, with an explicit choice of 6 or 26 directions.
Known geometric stalls and graph/domain budgets can publish the accepted graph
after its final field converges. Unavailable geometry, exhausted host queries,
missing electrical bindings and contact-contract errors return typed
`LaboratoryError::ConstraintRefused` instead of publishing a partial unknown
event. The original `generate(config)` remains the exact axial/all-clear wrapper.

Focused tests exercise:

- A frozen R07 (`602ab6e`) 9³/seed-41 axial unit reference captured from an isolated
  build: 24 nodes, 23 unit-length edges and six branch points, with identical canonical
  parents, positions, polarities and birth times. Its final solve performs 91
  sweeps and reports a 9.207827059154461e-8 V residual at 1e-7 V tolerance.
  This is separate from the full 19³/192-node R07 viewer discharge.
- Equal all-clear axial graph, field values, final RNG state and solver report.
- Missing data, query budget, missing electrical binding and changed host identity
  before selection, including refusal after earlier candidates were admitted.
- A physical contact before its field target, invalid points/voltages, and an
  accepted contact whose final solve has no convergence work available.
- All 26 signed lattice directions in a unit uniform electric field at the same
  threshold. At 0.9 V/m, the cubic mode follows each matching direction; the axial
  reference cannot advance along the 20 diagonal directions because their axial
  projections are below threshold. At 1.01 V/m, none gains spurious diagonal drive.
- A thin obstacle crossing a diagonal whose endpoints are both clear.
- Deterministic cubic topology, finite edge lengths, bounded frontier storage,
  no hidden neighbouring conductor mergers, and final field convergence.
- A grounded 12 cm surface contact, separate 10 cm electrical sample, full-graph
  convergence and an attachment-root pulse.

Run the focused crate checks with:

```sh
cargo test -p lithium-atmosphere --lib lightning
```
