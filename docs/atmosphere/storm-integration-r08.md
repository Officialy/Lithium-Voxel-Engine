# Grounded storms, bounded transport and replay (R08)

This checkpoint advances the separate centimetre storm viewer. It combines
host-validated physical attachment, a richer lattice neighbourhood, asynchronous
acoustics, bounded cloud/surface lighting, an independently checked GPU field
prototype, and accepted-event/schedule persistence. The ordinary application
still uses its existing voxel density and sky renderer.

## Run the implemented paths

```sh
# Live window and real Kira output; initial preparation runs in Background work.
cargo run --release --locked -p lithium-render --example cm_storm_viewer
# Constrained floating Cubic26 discharge inside the cloud, without a ground contact.
cargo run --release --locked -p lithium-render --example cm_storm_viewer -- --intracloud
# Explicit device-free inspection clock.
cargo run --release --locked -p lithium-render --example cm_storm_viewer -- --silent
# Retained R07 event/image regression, with the new asynchronous query host.
cargo run --release --locked -p lithium-render --example cm_storm_viewer -- --r07
# Sequential same-owner capture and independent evidence checker.
cargo run --release --locked -p lithium-render --example cm_storm_viewer -- --capture out/storm-r08 --software
python3 scripts/atmosphere/check_storm_viewer.py out/storm-r08
# Field prototype against the binary64 reference; times include blocking readback.
cargo run --release --locked -p lithium-render --example storm_field_check -- --software
# Inventory only; the hardware acceptance command requires an exact discrete adapter.
cargo run --release --locked -p lithium-render --example cm_rtx_check -- --list
```

Controls remain Space to replay after retirement, T for the wall, M for unknown
geometry, B for the one-probe refusal fixture, R to reset, brackets for view range,
and F5 for surface recreation. Movement uses the existing viewer controls.
`--adapter "exact discrete Vulkan name"` pins a capture to that hardware and
refuses ambiguity or CPU fallback. It is not a live-window selector.

The Windows helper `scripts/atmosphere/check_storm_target.ps1` runs the named
adapter Q12 check, field comparison, actual AABB BLAS/TLAS ray-query fixture and
R08 capture/checker, retaining command results. Its optional interactive run
requires a human to judge resize/minimize/DPI/recovery and sound. A process exit
never certifies those observations or measures DAC/display latency.

## One accepted physical event

The default fixture uses `GroundedDischarge` with Cubic26 directions and the
immutable viewer snapshot. `ElectricalProfile` separately binds material 1 to
zero volts and materials 2–4 to insulating obstructions. No acoustic coefficient
is interpreted as conductivity. Every driven candidate is classified before the
random selection; uncertainty refuses the step rather than pruning its weight.

`lithium_render::cm_electrical` uses exact half-open voxel segment traversal and
an endpoint occupancy check. A positive-length entry creates a retained
`VoxelAttachment` with exact cell, entry-face axes and reconstructed surface
position. The electrical target and physical endpoint stay separate. A segment
which only touches a solid at its excluded endpoint is blocked; it does not
invent a contact. Simultaneous face entries may contain multiple nonzero axes.
The adapter requires a unique caller scene identity for each snapshot lineage.
Its profile owner/revision identify a registry-bound table that cannot change
during a borrowed query.

The 19³ inspection field begins at 10 cm, so its grounded bottom samples lie
inside the floor occupying 0–12 cm. Physical contact lies on the 12 cm surface.
The connected channel changes potential and is solved again; only convergence
of that complete graph permits the attachment-root return pulse. The field
operator is not remeshed at the exact subcell surface. Voxel obstructions do not
yet supply a full heterogeneous dielectric/induced-charge field model.

The richer direction scheme normalizes voltage drive by h, sqrt(2)h or sqrt(3)h.
It retains a cubic lattice and a conservative no-merger rule. Visual refinement
adds presentation detail independently; it never changes physical current paths
or acoustic source length. See [physical growth](physical-growth-r08.md) for the
frontier, error and numerical contracts.

The electrical adapter admits at most 262,144 classifications, 134,217,728
conservatively reserved tree probes, 512 probes per classification, and 256
retained distinct contact receipts by default. Exhaustion is an explicit
refusal. These are finite preparation limits, not a real-time growth promise.

The `--intracloud` mode runs the floating dipole with the same complete-segment
constraints and Cubic26 directions. It retains a converged accepted channel
without inventing a ground contact. Both physical modes record the actual
snapshot revision in their accepted-event provenance. The authored inspection
fixture still uses centimetre-scale geometry; these captures are not a
kilometre-scale atmospheric calibration.

## Runtime work and sound

`audio/worker.rs` retains one submitted query and one coalesced replacement. A
sleeping dispatcher submits into the shared Background lane; it performs no
geometry traversal itself. The dispatcher keeps Rayon's scheduler-token
allocation outside the frame/control poll. The poll only uses nonblocking
slot access and fixed-size target copies. Complete event, accepted-pose,
scene/snapshot, registry and acoustic-profile identity rejects stale results.

Initial preparation returns `Preparing`, then the explicit trigger is retried.
Once valid initial transfers exist, both media receive a fresh origin at least
500 ms beyond the current rendered-sample cursor. No preparation delay consumes
that lead. Initial unavailable paths have zero gain. Changed scene authority
mutes unverified transfers; validated later targets use the existing 50 ms ramp
and current source cursor. Pose admission remains at 20 Hz. A device epoch/rate
change still requires restarting this example.

Only explicit offline capture drains the lane synchronously before the next PCM
block. Live rendering never invokes that drain. Generated WAVs continue using
the selected B source/model/seeds, the existing resampler and real Kira mixer.
The native source remains 22.05 kHz/PCM16-equivalent; PCM24/48 kHz export does not
create new source bandwidth. This checkpoint makes no new listening verdict.
See [asynchronous acoustics](async-acoustics-r08.md) for ownership and tests.

## Plasma culling and cloud/surface light

The default plasma path uses a conservative per-physical-edge bound over its
refined segments. Rejected bounds skip expensive closest-point calculations in
canonical order. R07's infinite-support surface sum remains intact in that
mode. The tested culling fixture reduced closest-point evaluations from 317,952
to 928 with identical final bytes. This is a fixture work count, not a measured
whole-frame or RTX speedup.

The transport tier uses eight canonical physical-edge bins, a retained 16³
irradiance grid, 48 camera steps, eight incoming-extinction steps and 512 exact
Q12 voxel probes per secondary ray. All physical edge exposures enter a bin;
there is no silent energy/distance truncation. Bin powers are reduced once per
changed exposure. Pulse-only frames reuse voxel visibility; explicit camera
uploads conservatively refresh both visibility caches, including recovery after
a discarded encoder. Snapshot/resize/quality changes construct a new owner.

This authored cloud is an ellipsoidal density field with isotropic single
scattering and centre-aligned trilinear irradiance. Its pulse-driven light brightens
the depth-clipped channel image with a saturating overlay; it is not yet an independently lit weather cloud,
multiple scattering, or full attenuation of the existing background/plasma.
Surface flash now uses exact voxel visibility. Unknown, exhausted or invalid
secondary rays add no guessed light and set per-pixel uncertainty bits. Zero
exposure preserves baseline material bytes exactly.

See [bounded storm transport](../cm-storm-transport.md) for the CPU/GPU model,
wire layouts, hard limits and cache validity. The GPU fixture compares open,
blocked and unknown scenes with the independent CPU trace callback; colour
agreement is within two byte values and uncertainty words match exactly.

## GPU electrical prototype

`lithium_render::storm_field` snapshots the same SI problem as `FieldGrid`,
normalizes potentials/source/charge to a finite voltage scale and executes
weighted Jacobi in f32. It supports prescribed boundaries and one floating
equipotential group. The latter uses a bounded compensated serial face reduction
and a scatter dispatch; no floating or 64-bit atomics are required.

The prototype admits at most 32³ cells and 4,096 sweeps per blocking job, with
caller/device storage limits. Buffers and pipelines are retained for one
immutable problem. Each solve resets to the admitted initial state; commands are
submitted in chunks of at most 64 sweeps. Zero sweeps measures the quantized
initial state. Readback checks the **original binary64 SI equations**, fixed
boundary error and floating charge; a false convergence flag remains a valid
bounded result and cannot become a solved growth field.

The CPU still governs leader selection and final contact convergence. GPU field
results do not silently replace it. `storm_field_check` compares two 9³ problems
and one 19³ charged/floating problem with the CPU solution and records absolute
and scale-relative errors. Reported job wall time includes submissions/readback;
this is not a GPU timestamp benchmark or proof that this prototype is faster.

## Persistence and scheduling

`AcceptedEvent` stores the accepted graph, canonical pulse descriptions and roots,
source seed, stable lineage/serial key and four opaque host provenance words in a
checked version-one little-endian record. Loading reconstructs the graph directly
and validates topology/pulses/counts/budgets. It does not rerun floating-point
branching or authorize a world edit. The viewer's provenance identifies its
authored inspection fixture; a production host must bind its own persistent
world/material/model authority and validate staleness.

The viewer deliberately builds both render and sound preparation from the decoded
record. Capture exports `accepted-event.storm`; its checker independently compares
the stored graph fields with `channel.csv`. `StormSchedule` owns integer simulation
time, deterministic interval jitter and preparation seeds, monotonic serials and
bounded FIFO catch-up. Late polling retains original due times and an explicit
backlog flag; no queue grows and no event silently disappears.

The 14-second capture schedules two intents at 0 and 7 seconds, reusing the same
accepted template for its deterministic replay check. It saves and reloads the
80-byte schedule continuation immediately before the second intent. The replay
gets a distinct scheduled serial and fresh device origin. These are foundation
APIs and a coupled inspection fixture, not a production weather-cell ecology,
network transport, world-save integration or automatic storm charge evolution.
See [event records and schedules](event-records-r08.md).

## Hardware boundary

`cm_rtx_check --adapter NAME` requires a unique discrete Vulkan adapter exposing
experimental ray queries. It builds two procedural AABB primitives and a TLAS,
executes bounded ray queries and compares them with a binary64 slab oracle. The
software-only test is explicitly separate. A CPU adapter advertising the same
feature is not hardware-RT evidence. The storm transport still uses its exact
compute-Q12 backend; the ray-query fixture is a separate acceptance prototype.

Actual RTX build/update/trace timings, native Windows presentation and physical
sound/output latency must be measured on the target machine. Local software
Vulkan/Metal translation checks establish correctness/translation boundaries,
not those hardware measurements. The session's executed gates and current branch
commit are recorded in the [handoff](../atmosphere-next-steps.md).
