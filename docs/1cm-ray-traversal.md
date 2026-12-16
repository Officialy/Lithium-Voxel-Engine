# Exact CPU centimetre ray traversal

`lithium_core::cm_ray` adds an independent reference query to the experimental
`TreeSnapshot`. It finds the first **non-air** centimetre cell. Material zero
means known air; collision solidity, opacity, transparency transitions and
object transforms are separate future contracts. The active legacy renderer
still uses `World::raycast` and 16 cells per metre.

## Segment and ownership contract

`RayOrigin::new(WorldVoxel, [f64; 3])` stores an integer cell and fractional
centimetre offsets. Each fraction must be finite and in `[0, 1)`. Fractions
are never added to a large floating world coordinate. The final valid cell
can contain an origin fraction, so the continuous ray domain is
`[-WORLD_LIMIT_CM, WORLD_LIMIT_CM + 1)` on each axis.

`ExactRay::segment(origin, displacement_cm)` defines
`P(u) = origin + u * displacement_cm` for `0 <= u < 1`. Its endpoint is
excluded. Displacement components retain their represented binary64 values;
the constructor does not normalize their ratios. All components must be
finite, at least one must be nonzero, and each absolute component must be at
most `2 * WORLD_LIMIT_CM + 1` centimetres. That component limit spans the
entire bounded world. An endpoint can be outside the domain; traversal stops
once a coordinate leaves it. A zero-length segment is an input error.

These are explicitly centimetre segments. An implicit `WorldPoint` adapter
would be incorrect: the existing metre conversion floors the exact
represented binary64 value multiplied by 100, and its exact fractional
remainder is not always representable by one `f64`. A future metre/direction
adapter must state its rounding policy. Intended decimal grid addresses can
use integer `WorldVoxel` directly.

| Situation | Ownership / result |
|---|---|
| Origin on an integer plane, travelling negatively | Start in the negative-side cell |
| Origin on a parallel integer plane, including signed-zero displacement | Positive half-open side |
| First interval contains non-air | Hit at zero distance; no invented entry faces |
| Simultaneous edge/corner crossings | Advance every tied axis; ignore tangent-only cells |
| Entry at `u = 1` | Exact miss at the excluded endpoint |
| Missing region before a possible farther hit | `Query::Pending(region)` |
| Work allowance exhausted | `Query::BudgetExceeded` |
| Segment ends, or leaves the valid domain, through known air | `Query::Ready(None)` |

`RayHit` carries the exact cell, material and snapshot revision. `faces` is
`None` for the initial interval; otherwise `EntryFaces::normals()` gives
`-1`, `0` or `+1` on each axis. More than one nonzero component denotes
multiple entry faces, not a diagonal unit normal. `t_m` is an approximate
binary64 Euclidean distance. Its rounding is never used to choose a cell,
order intersections or decide hit/miss.

## Traversal and numerical decisions

The private `TreeSnapshot::ray_block` follows at most three Tree64 branches
and returns the containing uniform cube. An implicit child inherits its
branch's default material, which can be non-air. A mixed leaf returns one
sampled centimetre cell. This keeps storage internals private and avoids
reference-count clones on reads.

Known uniform air skips to the earliest cube exit. Plane times are derived
from the original split origin every time, without accumulated `t += delta`.
The query compares exact dyadic cross-products, so an epsilon cannot erase a
short positive interval. In particular, `1 - minimum_subnormal` remains
strictly less than one even though binary64 subtraction would round it to
one. Parallel axes never divide by zero.

After skipping a cube, each nonparallel axis uses a bounded integer binary
search of its cell planes to determine the next cell. It does not evaluate
and floor a rounded `origin + displacement * t`. Every simultaneous cell
plane contributes an entry face, even if it was not a face of the skipped
cube. The integer addresses therefore remain correct across negative,
internal-tree and region boundaries.

`cm_ray/numeric.rs` implements only the required nonnegative arithmetic.
Represented fractions have denominator at most `2^1074`; bounded integer
plane distances need fewer than 36 integer bits. Multiplying a distance
numerator by a binary64 significand adds at most 53 bits, below the capacity
of the fixed twenty-word array. Exponents are compared separately, and
division is reserved for the final reported distance. This is an intentionally
conservative CPU reference algorithm, not a throughput optimization or a WGSL
implementation.

## Work and memory bounds

The caller supplies a node-probe allowance. A root/child probe, including an
implicit uniform child, consumes one unit; a full root is one probe and a
mixed leaf path is four. The allowance therefore bounds restarts as well as
lookup work. Each air-block skip needs at most three ten-step integer
searches over a maximum 512-cell edge. Arithmetic uses fixed stack arrays;
the query allocates no heap memory and pins no extra snapshot handles.

A fixture crosses five 512 cm air regions and hits a one-centimetre wall in
the sixth within 32 node probes. That verifies hierarchical skipping; it is
not a frame-time or GPU-performance result. No per-frame budget has been
measured, and this query is not connected to the frame loop.

## Verification

Fourteen ray tests execute in both Cargo and the dependency-free harness:

- Input validation, inside hits, all signs/parallel axes, exclusive endpoints
  and the adjacent representable endpoint.
- Exact edge/corner ties, near ties, subnormal offsets and tiny segments.
- Unknown-region ordering, tangent-only unknown regions, bounded work and
  one-centimetre walls after hierarchical air skips.
- Translation through negative/region/far-world coordinates, partial domain
  edge regions, retained snapshot geometry and revision identity.
- Exact arithmetic comparisons and subnormal residual preservation.
- An independent dense 64³ oracle: **4,096 seeded segments plus 2,736
  integer-boundary/tie segments**. The oracle steps individual cells with
  integer-rational event ordering using `i128` cross-products; it shares no
  production traversal or wide-arithmetic helper. Cell, material, faces and
  revision compare exactly. Only the reported metre distance has tolerance.

The full foundation has 54 tests after the two additional mixed-fill tree
tests. See [the review checkpoint](1cm-review-checkpoint.md) for actual
commands and outcomes. These checks cover the CPU portions of RAY-001
through RAY-009, RAY-012/RAY-013 and TREE-005. The catalogue's broader stage
gates remain open: GPU parity, persistence/eviction, rotated objects and
transparent-medium transitions have not been implemented by this query.

## Next dependency

Define a checked snapshot-to-GPU ABI and a small software-rendered 1 cm
scene, compare GPU hits with this CPU reference, then measure it on the
target adapter. The reference's exact arithmetic is not a proposal to put
twenty-word arithmetic into a shader. Any faster numerical policy must
state its bounds and preserve the accepted geometry contract.
