# GPU frame checkpoint — 12 December 2026

## Implementation boundary

The isolated centimetre backend now has reusable Q12 query storage and a
GPU diagnostic-image pass. The existing exact tracer and 48-byte `CmHit`
record are unchanged. Tracing, conversion and a later GPU texture copy can
be recorded in one encoder; ordinary recording has no CPU result readback
or completion wait. The [contract](1cm-gpu-frame.md) describes ownership,
active ranges, limits, display policy and caller submission order.

The `cm_frame_preview` example has executed three two-view submissions
through retained buffers/textures and captured the final GPU-composed
image. Every one of its 153,600 final hits matched the identical exact CPU
ray, and every color/status pixel matched the host diagnostic mapping.
The earlier orthographic and perspective images remain byte-identical.

This work continues from `69158df`, whose preceding perspective
implementation/checkpoint remains in [the prior evidence](1cm-perspective-checkpoint.md).
Implementation: [`e8206d7`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e8206d7474a98f4131c09a1d987af7e76e37ba31),
source tree `a82f517c3457df4c0406edc78c1d1913b7842e8f`. The full local
gate and [hosted run 48907846491](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48907846491)
passed. The hosted run completed at 01:02:55 UTC on 12 December 2026;
both completed job logs identify that exact checkout. The subsequent
close-out changes only this evidence and the next-steps handoff, not the
validated implementation.

## Executed local checks

| Check | Actual outcome |
|---|---|
| `scripts/check.sh` | Passed: formatting, workspace/all-target Clippy with warnings denied, 1,704 workspace tests passed / 0 failed / 87 ignored, then the separate default-pack check |
| `cargo check --locked -p lithium-render --lib` | Passed |
| `cargo check --locked -p lithium-render --examples` | Passed |
| `cargo test --locked -p lithium-render cm_gpu:: -- --nocapture` | 21 passed, 0 failed; GPU execution was excluded from this targeted host run and performed separately |
| Standalone `scripts/cm_foundation.rs` test binary | 61 passed, 0 failed; standalone scripts formatting passed |
| Explicit ignored `cm_gpu::gpu_tests` filter | 9 passed, 0 failed; existing parity and all three new frame suites passed on the first execution |
| `scripts/metal_check.py` | 55 translation/pattern jobs passed; the new diagnostic shader uses the MSL 2.0 baseline |
| `cm_frame_preview` on forced CPU software Vulkan | Passed; final 153,600 exact CPU hit comparisons and 153,600 color/status comparisons |
| Previous two captures | Both SHA-256 values unchanged |

The 11 new host tests cover batch count/capacity/byte/dispatch admission,
u32 indexing, diagnostic bounds, literal status/color/face/alpha goldens,
malformed metadata, and Naga validation/layout/constant agreement.
The host test command does not select a graphics adapter. The workspace
total spans 83 test summaries. The final default-pack check repeats one
workspace test; it is not an additional unique test. The nine centimetre
GPU suites were explicitly executed separately; the 87 ignored workspace
tests include other hardware/performance diagnostics that were not run.

### GPU ownership, mapping and reuse acceptance

| New suite | Reusable trace records | Color/status pixel pairs | Observed behavior |
|---|---:|---:|---|
| Diagnostic mapping / queued palettes | — | 633 | 29 semantic fixture records, all status classes, malformed/unknown records, initial/single/multiple faces, alpha, rejected active counts, immutable palette replacement and retained resized targets |
| Active prefix / growth | 330 | 459 | Counts 65 → 7 → 129; inactive capacity tail preserved; rejected updates leave usable state; explicit growth invalidates packets and requires diagnostic rebinding |
| Independent uploads / receipts | 52 | 52 | Distinct same-metadata uploads, multiple batches in one submission, dropped source owners, all six query statuses, and changed-window packet invalidation |
| Total | 382 | 1,144 | Every listed result/pixel compared, including sequential submissions without intermediate completion waits |

The ownership suite separately evaluates 36 established synchronous-path
reference packets: 32 pass the existing exact CPU comparison helper and
four verify malformed-ray rejection. The new reusable path must match
those reference records byte for byte. These are not added again to the
382 reusable trace records or presented as 36 valid CPU rays.

The existing six GPU suites also passed: 10,873 strict CPU/GPU ray cases,
5,164 material lookups, all leaf codecs, and the existing malformed-ray /
corrupted-snapshot fixtures. Their trace shaders and numerical comparisons
are unchanged by this slice. The only existing test-helper change exposes
the Q12 comparison function to the new sibling test module.

## Hosted verification

The push workflow checked implementation commit `e8206d7474a98f4131c09a1d987af7e76e37ba31`.
Both completed job logs were inspected; every workflow step passed.

| Job | Executed result |
|---|---|
| [Standalone, job `150415288574`](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48907846491/job/150415288574) | Passed: 61 foundation tests and both existing synthetic microbenchmarks |
| [Integrated, job `150415290478`](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48907846491/job/150415290478) | Passed: formatting, Clippy, 1,704 workspace tests / 0 failed / 87 ignored, separate default-pack repeat, 9 software-Vulkan suites, all three captures and 55 Metal translation/pattern jobs |

The integrated log contains the same 83 workspace summaries and separate
default-pack repeat as the local run. The new GPU suites report 382 trace
records and 1,144 color/status pairs. The final frame capture reports
153,600 exact CPU hit comparisons and color/status matches. Its printed
SHA-256 and the prior perspective SHA-256 exactly match the local values
below; the pinned orthographic SHA-256 check also passed. Thus all three
captures match across the two executed software-device environments.

The hosted runner used Ubuntu 26.04.1 and Rust/Cargo 1.100.1. GPU execution
selected CPU llvmpipe with LLVM 22.1.2 and Mesa
`26.2.4-1ubuntu1~26.04.1`; the three reported device limits match the local
values below. No workspace compiler or Clippy warnings occurred. The log
also contains a Naga installation PATH reminder (the next command sets
that PATH) and an existing checkout-action Node.js deprecation warning;
neither prevented its following checks from passing.

## Executed image evidence

The new PNG is read from a GPU-composed texture. CPU code compares the
captured results; it does not replace the image with host-shaded pixels.
The capture contains two 320×240 perspective views of the same immutable
fixture used in the prior milestone: a 160 cm frame, 1/2/4 cm wide bars,
and a 200×200×8 cm base. Both views use a nominal 550 cm finite range,
60-degree horizontal FOV and a per-ray allowance of 8,192 probes.

| View | Miss / frame / 1 cm / 2 cm / 4 cm / base pixels | Maximum probes |
|---|---|---|
| Left | 49,487 / 17,136 / 624 / 660 / 719 / 8,174 | 271 |
| Right | 46,196 / 19,542 / 618 / 804 / 1,228 / 8,412 | 347 |

The inputs use the same split origins and explicit Q12 quantization as
[the perspective capture](1cm-perspective-checkpoint.md). The fixture's
eight roots, 120 branches, 1,668 child references and 756 leaf occurrences
pack into 69,552 bytes. Its integer scale and bar widths are checked by
the shared CPU fixture before creating the software device.

| Capture | Dimensions | SHA-256 |
|---|---|---|
| `Lithium_1cm_GPU_Frame_Preview.png` | 640×240; 18,598 bytes | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| Prior perspective regression | 640×240 | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| Prior orthographic regression | 480×360 | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

The new colors are an explicitly documented integer diagnostic policy.
They are not a physical-lighting improvement claim. The earlier images
retain their original host shading, and the extracted camera, parity and
shading helpers preserve their previous numerical behavior.

## Environment and practical limits

Rust and Cargo were both 1.100.1. The local example selected Vulkan
**DeviceType::Cpu** before requesting a
device: llvmpipe / LLVM 19.1.7, Mesa `25.0.7-2+deb13u1`. It requested no
optional GPU features. Reported limits were 134,217,728 bytes per storage
binding, 268,435,456 bytes per buffer and 65,535 workgroups per dispatch
dimension. The isolated lavapipe ICD environment was used; no hardware GPU
was selected.

This establishes real shader execution on a software device and Metal
translation compatibility checks. It does not establish target-device
performance, Apple GPU runtime behavior or Windows surface interaction.
The application's primary renderer remains the legacy 16-cells/metre
path. Interactive input, presentation, shared surface reconstruction for
lighting, streaming and the runtime scale migration remain separate work.

The completed session and the next implementation's acceptance criteria
are recorded in the [session handoff](1cm-next-steps.md). The existing
pull request remains in draft while the runtime migration is unfinished.
