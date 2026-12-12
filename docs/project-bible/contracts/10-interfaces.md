# 10 · Interface contracts and candidate ABI

All snippets are proposed pseudocode or Rust shapes, not compiled patches. Choose actual crate types after inspecting root dependencies. No `lithium-core -> render` dependency. Suggested dependency graph: app/server -> render, stream, gen, sim, entity, net, audio -> storage/spatial/fluid-api -> core; storage may depend on core; spatial may depend on storage interfaces; fluid-api only core types; external solver implements fluid API, not import app. Avoid spatial/storage circular dependency by defining query traits in core or a dedicated low-level API crate.

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct WorldVoxel(pub [i64;3]);
#[derive(Clone, Copy)]
pub struct VoxelAabb { pub min: WorldVoxel, pub max_exclusive: WorldVoxel }
pub struct RegionKey { pub world: WorldId, pub coord: [i64;3] }
pub struct Revision(pub u64); // monotonic; checked overflow, never wrap silently
pub enum Query<T> { Ready(T), Pending(RequestId), Outside, BudgetExceeded, Conflict, Cancelled }
pub enum Occupancy { Empty, Uniform(MaterialId), Mixed }
pub struct ExactHit { pub cell: WorldVoxel, pub t_m: f64, pub face: Option<Face>, pub material: MaterialId, pub object: Option<ObjectId>, pub revision: Revision }
pub trait GeometrySnapshot: Send + Sync {
    fn revision(&self) -> Revision;
    fn voxel(&self, p: WorldVoxel) -> Query<MaterialId>;
    fn classify(&self, bounds: VoxelAabb) -> Query<Occupancy>;
    fn raycast(&self, ray: RayM, interval: RayInterval) -> Query<Option<ExactHit>>;
    fn solid_count(&self, bounds: VoxelAabb) -> Query<u128>;
    fn shared_aperture(&self, face: GridFace) -> Query<FaceAperture>;
    fn fluid_components(&self, bounds: VoxelAabb) -> Query<PortalGraph>;
}
pub struct GeometryDelta { pub txn: TxnId, pub tick: u64, pub bounds: VoxelAabb, pub before: Revision, pub after: Revision }
pub trait GeometryStore {
    fn snapshot(&self) -> Arc<dyn GeometrySnapshot>;
    fn prepare(&self, cmd: EditCommand) -> Result<PreparedEdit, EditError>;
    fn commit(&mut self, prepared: PreparedEdit) -> Result<GeometryDelta, EditError>;
}
```
`Query::Pending` requires caller schedule/await materialisation outside GPU rendering. `Option::None` means exact no hit, never missing data. `VoxelAabb` validation min<max on each axis, checked volume; zero volume query may return zero explicitly. `solid_count` physical-solid predicate version fixed by snapshot. `FaceAperture` includes canonical oriented axis+rectangle, open area count in cm² and optional portal bitsets/component labels. Need actual shared face from both neighbours. `PortalGraph` components have count and face patches with bounded encoding; budget error if huge. Snapshot queries immutable and revision-consistent. `PreparedEdit` contains expected versions, reserved memory and delta; multi-subsystem coordinator fluid `prepare_displace` participates before commit. If any conflict, abort reservations and retry. After validation, final publication must be infallible or use journal rollback; do not commit one side then hope second succeeds.

```rust
pub trait VoxelGenerator {
    fn version(&self) -> GeneratorVersion;
    fn classify(&self, key: RegionKey, bounds: VoxelAabb) -> RegionClass;
    fn generate_leaf(&self, origin: WorldVoxel) -> Result<CanonicalLeaf, GenError>;
}
pub enum RegionClass { Empty, Uniform(MaterialId), Mixed }
// CPU immutable canonical payload; exact encoding deterministic.
pub struct CanonicalLeaf { pub material_ids: [MaterialId;512] }
pub struct PageKey { pub region: RegionKey, pub revision: Revision, pub representation: Representation, pub part: u32 }
pub struct PageHandle { pub slot: u32, pub generation: u32 }
pub struct PageRequest { pub key: PageKey, pub epoch: u64, pub priority: u32, pub reason: RequestReason }
pub enum ResidencyState { Absent, Requested, Generating, CpuReady, UploadQueued, Uploaded, Published, Retiring, Failed }
```
Logical PageKey identifies content, PageHandle allocation identity. Do not reuse generation counter while stale handles possible; checked rollover requires global invalidation. GPU compact IDs mapped to CPU keys; no direct i64 world coords in portable shader. Example WGSL ABI:

```wgsl
struct Node { child_base: u32, mask_lo: u32, mask_hi: u32, flags: u32 }
struct PageEntry { arena: u32, offset_words: u32, length_words: u32, generation: u32 }
fn lower_mask(n: u32) -> u32 {
  if n == 0u { return 0u; }
  if n >= 32u { return 0xffffffffu; }
  return (1u << n) - 1u;
}
fn child_rank(n: Node, i: u32) -> u32 {
  if i < 32u { return countOneBits(n.mask_lo & lower_mask(i)); }
  return countOneBits(n.mask_lo) + countOneBits(n.mask_hi & lower_mask(i - 32u));
}
```
Caller verifies child i<64 and presence; rank indexes dense child refs. Host #[repr(C)] `[u32;4]` align 4 and size16, verify shader offsets via tests and actual WGSL parser; uniform-buffer rules differ from storage. PageEntry requires state/validity representation or reserved sentinel plus table generation; sketch omits that bit layout. Offset range, arena/binding, generation and payload length validated before decoding. Use checked host serialization, explicit little-endian on disk. Shader invalid refs return diagnostic, not unchecked out-of-range access. WGSL spec [R13] governs ABI.

```rust
pub struct LiquidAmountNl(pub i128); // checked, nonnegative owner mass/volume
pub struct FluidSample { pub fraction: f32, pub velocity_mps: [f32;3], pub pressure_pa: Option<f32>, pub tick: u64, pub geometry_revision: Revision }
pub struct FluidStepReport { pub simulated_dt_s: f64, pub iterations: u32, pub divergence_linf: f64, pub mass_error_nl: i128, pub correction_nl: i128, pub completed: bool }
pub trait FluidEngine {
    fn prepare_displacement(&mut self, edit: &PreparedEdit, before: &dyn GeometrySnapshot, after_preview: &dyn GeometrySnapshot) -> Result<FluidReservation, FluidError>;
    fn step(&mut self, geom: Arc<dyn GeometrySnapshot>, dt_s: f64, budget: StepBudget) -> Result<FluidStepReport, FluidError>;
    fn sample(&self, point: WorldPoint) -> Query<FluidSample>;
    fn checkpoint(&self) -> Result<FluidCheckpoint, FluidError>;
}
```
FluidReservation commit/abort coordinated via transaction manager. Physical liquid amount nonnegative; signed external ledger entries distinct. Step budget is bounded work, not permission to report incomplete physical step as completed. Solver may stage continuation; snapshot not published mid-inconsistent flux update. GPU implementation async job handle and completion report; trait above synchronous conceptual contract, adapt actual runtime with `poll`/completion. Surface representation DTO separate from samples and authoritative checkpoint. Revision/time in all coupling queries. Errors include unsupported feature, stale geometry, closed reservoir no capacity, topology budget, nonconvergence, device loss, overflow. Recover with rollback/pending/degrade explicitly.

## Contract tests
Compile-time layout assertions, canonical byte golden files, WGSL parse and CPU/GPU roundtrip, property tests for mask ranks and negative coordinates, fuzz invalid tags/lengths, stale generation table race, query status propagation, edit prepare abort, two-subsystem atomicity, source/drain accounting, snapshot consistency under concurrency, generator reproducibility across worker count. Do not publish these ABI versions externally before R2/R4 review.
