# Window-local surface positions for Q12 hits

The isolated `lithium_render::cm_gpu::CmSurfacePass` records the existing Q12
trace and one additional compute pass. It reconstructs points from the
packets that actually traversed the exported window, including the camera's
explicit [direction quantization](1cm-perspective.md). Regenerating a ray
from inverse projection can select a different direction. The legacy
lighting and G-buffer consumers remain separate.

This addresses G-04, G-07 and R-01 of the [charter](project-bible/architecture/00-charter.md).
The [ray cases](project-bible/validation/test-catalog.csv) motivating the
tests include RAY-002, 005–007, 010, 012, 013 and 015. The target R4
benchmark and migration gates remain open.

## Numerical contract

Each point is local to the integer window in the returned `Q12TraceReceipt`.
For each axis, use packet cell `c`, fraction `f`, displacement `d`, and
the trace's exact half-open parameter `n/k = t_num/t_den`.

```text
origin_ticks = 4096*c + f
travel_ticks = sign(d) * floor((abs(d)*n + floor(k/2)) / k)
point_ticks  = origin_ticks + travel_ticks
```

Ties round in the direction of travel. Each component differs from the
exact rational intersection by at most half a tick (1/8192 cm). An entry
axis lies exactly on its plane. A secondary coordinate can round onto a
neighbouring plane or even the upper window bound. Use the original
48-byte `CmHit` for cell ownership, entry faces, probes and exact time.
Never floor the rounded point to recover occupancy or infer extra faces.

The CPU reference uses signed 64-bit products. The native shader widens
`abs(d)` and `n` to `u64` before multiplication, adds `floor(k/2)` and
divides in `u64`. The checked bounds `abs(d) <= 2^22` and
`0 <= n < k <= 2^22` keep the biased product below `2^44`. The quotient
fits the original magnitude, so the shader narrows it to `i32` and
restores the direction sign. This calculation uses no floating point,
64-bit atomics or changes to the storage layout.

## Device selection

The frame preview requests `wgpu::Features::SHADER_INT64` when the CPU
Vulkan adapter advertises it. For other callers, add the supported bit
to the device descriptor's required features before requesting the device.

```rust,ignore
descriptor.required_features |= adapter.features() & wgpu::Features::SHADER_INT64;
```

`CmSurfacePass::new` checks the features **enabled on the device** once
at creation. With the feature enabled it compiles `cm_surface_int64.wgsl`
and the common `cm_surface.wgsl` together. `surface_shader_source()`
returns this native module. If the feature is absent or disabled,
`cm_surface_fallback.wgsl` supplies the arithmetic instead. Each module
contains only one implementation, so a baseline validator never sees
64-bit types. A native shader compilation failure is reported to the
caller. The viewer requests `SHADER_INT64` when available. The
[Q12 tracer](1cm-perspective.md#exact-arithmetic-and-bounds) uses the
same device feature to select its crossing arithmetic even in diagnostics.

The compatibility shader uses three base-512 digits per axis, processing
the vector from its highest digit down. Start with zero quotient and
remainder. For each digit `a`, compute

```text
v = 512*r + a*n
q = 512*q + floor(v/k)
r = v mod k
```

After each step `prefix*n == q*k + r` and `0 <= r < k`. The carry can
exceed 511. Addition propagates it across digits. For valid packets
`abs(d) <= 2^22` and `0 <= n < k <= 2^22`. Consequently
`v <= 1023*(2^22 - 1) < 2^32`. The final rounding step adds one when
`2*r >= k`, then applies the sign. This requires only baseline WGSL
integer operations. The shader checks numeric bounds before absolute
value, multiplication or division on a hit.

## Interpretation and provenance

Each 32-byte `CmSurfacePoint` consists of two 16-byte rows. The first
contains three signed Q12 coordinates and a raw status word. The second
contains three signed face components and a material word. Use
`point.kind()` for classification and `point.position()` for an optional
coordinate. Zero is a valid hit location.

| Result | Position | Entry signs and material |
|---|---|---|
| Initial hit | Exact start, including a negative crossing from a plane at time zero | Zero faces, retain material |
| Single face | Rounded intersection | One signed unit axis, retain material |
| Edge or corner | Rounded intersection | Retain two or three signs without selecting or averaging a normal |
| Miss, pending, exhausted budget, invalid snapshot, invalid ray | None | Preserve each raw status, zero all other words |
| Unknown status or malformed numeric hit input | None | Preserve unknown status or mark rejected hit as `u32::MAX`, zero the payload |

V1 non-air IDs are 1–255. Interpret a material only in the registry
identified by `receipt.registry()`. Require the matching immutable upload
(`receipt.belongs_to(&upload)`) and window before interpreting a capture.
Equal revisions, matching registry keys or identical point bytes cannot
establish upload identity. No mapping to legacy materials is implicit.
The host helper `surface_point(ray, hit)` assumes a matched pair. Its
numeric checks cannot authenticate a trace or establish residency.

## Recording and reuse

```rust,ignore
let mut points = CmSurfacePass::new(device, &batch)?;
let mut encoder = device.create_command_encoder(&Default::default());
let receipt = points.write_and_record(&mut batch, queue, &mut encoder, &packets)?;
// Consume points.points_buffer() and batch.hits_buffer() in queue order.
let submission = queue.submit([encoder.finish()]);
```

Both recording methods include the trace. A private second pass reads
the exact ray and hit bindings in the same encoder. It writes every
active point, including failures. Retain the receipt with the submission
for a capture. It conveys source identity only. Copy both active prefixes
before reuse if historical contents are needed.

- Changed packets use `write_and_record`. Same-window geometry or registry
  changes use `batch.rebind_snapshot` and `points.record_uploaded`.
  A changed window requires new packets.
- Rebind the point pass after switching batches, changing the active count
  or growing storage. Stale bindings fail before any upload. Shrinking
  retains the allocation and excludes inactive records from all bindings.
  Rebind downstream consumers if the output allocation changes.
- Palette changes only affect the diagnostic image. With unchanged geometry
  and packets retain both hits and points. Submit before reusing either
  owner. Simultaneous views require separate batches and point passes.

Output reserves 32 bytes per slot in addition to the two 48-byte query
buffers. At 320×240 this adds 2,457,600 bytes per view. A changed trace
adds one dispatch of `ceil(N/64)` workgroups, without additional host
packets, readback or completion waits. The [window viewer](1cm-viewer.md)
reconstructs points on demand for unlit materials. The
[frame preview](1cm-gpu-frame.md) checks both views at final capture.

## Reproduce

```sh
cargo test --locked -p lithium-render --lib cm_gpu::surface
# With an isolated CPU Vulkan ICD
cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::surface -- --ignored --nocapture --test-threads=1
# Require a CPU Vulkan adapter exposing SHADER_INT64
LITHIUM_CM_TEST_INT64=1 cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::surface -- --ignored --nocapture --test-threads=1
cargo run --locked --release -p lithium-render --example cm_frame_preview -- target/cm-surface.png
```

The first Vulkan run exercises the compatibility path. Setting
`LITHIUM_CM_TEST_INT64` in the test process requires native execution
and fails device creation on unsupported adapters. The frame preview
selects automatically and prints the enabled feature. Hosted CI requires
both parity runs and a native frame capture.

`WideSurfacePass` applies this contract to native wide traces of up to
12,288 cm per axis. See [reusable wide rendering](1cm-wide-render.md).

The GPU tests compare the same rays to the CPU tree query, verify every
output word against the host reference, then check the signed rational
residual and exact face planes independently. See the [session handoff](1cm-next-steps.md)
for executed checks, hardware limits and the next milestone.
