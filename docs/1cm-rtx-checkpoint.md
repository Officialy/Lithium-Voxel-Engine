# First physical RTX 3070 Ti runs · 15 December 2026

All runs used revision
[86494ac](https://github.com/Officialy/Lithium-Voxel-Engine/commit/86494ac1bfe4b79d0732ba814ab58a6578fcc234)
on `hard-fork/1cm-foundation` with a clean working tree, from a fresh
PowerShell with both Vulkan driver variables removed and
`CARGO_TARGET_DIR=D:\Lithium-Build`. This record and the
[handoff](1cm-next-steps.md) follow in a documentation-only commit.
Captures, CSVs and logs stay outside Git.

| Item | Value |
|---|---|
| Adapter | NVIDIA GeForce RTX 3070 Ti, `DiscreteGpu`, PCI `0000:2d:00.0` |
| Backend and driver | Vulkan, NVIDIA 621.47 |
| Device features | `SHADER_INT64` enabled; timestamp queries inside encoders |
| Limits used | 134,217,728-byte storage binding, 268,435,456-byte buffer, 65,535 workgroups per dimension, subgroup size 32 |
| Host load | Shared, with the user's agreement: NVIDIA Broadcast for a microphone, TeamSpeak, Stremio open, an `nvcontainer` encoder session at 18–19%, and 7–50% GPU use before the runs. Default clocks and power settings |

## Correctness

| Check | Command | Result |
|---|---|---|
| Native Q12 and material fixture | `cm_hardware_check "NVIDIA GeForce RTX 3070 Ti"` | 4,941 results and surface records matched the CPU, with 1,752 hits and 5,256 component products beyond u32. 9,882 color/status pairs matched across two tables |
| B01/B09 wide parity | `cm_b01 --hardware "NVIDIA GeForce RTX 3070 Ti"` | 15,053 exact and 15,053 one-probe-short pairs at both anchors. Probe totals 18,870, 30,150, 91,304 and 17, maxima 6, 9, 25 and 4 |
| B01/B09 wide preview | `cm_b01 --preview D:\Lithium-Build\b01-rtx --hardware "NVIDIA GeForce RTX 3070 Ti"` | 24 views, 541,728 pixels. Records, points, material and diagnostic images identical at both anchors and equal to the CPU references. Probe totals 675,892, 1,084,094 and 3,284,560 |

All commands ran the release examples. The B01/B09 runs took 2.1 s
and 21.8 s of wall time, including fixture construction and CPU
verification. These are not timings of the renderer.

The RTX and Mesa lavapipe material sheets were byte-identical for all
three radii. The diagnostic sheets were identical at 10 and 50 m. At
2 m one pixel of view 5 differed. A scratch probe outside the
repository printed the camera packets on both platforms with the
example's own camera code. `f32::atan2(-3, -4)` returned `0xc01fe0bb`
on Windows and `0xc01fe0bc` on Linux. That changed 51,199 of the
67,716 view-5 packets across the three radii. The other 21 views had
bit-identical packets and bit-identical images on both devices. Each
device matched its own platform's CPU references exactly, so the
difference comes from the host camera math, not from either GPU.

### Exact orbit lens

Revision [5f65a90](https://github.com/Officialy/Lithium-Voxel-Engine/commit/5f65a90)
builds every B01 view from an exact
[`RationalLens`](../crates/lithium-render/src/cm_camera/lens.rs) with a
33/43 half-FOV tangent. Its packets hash to `0x5667df38adf01389`
on Windows, under WSL and in the RTX run. On the RTX, `cm_b01 --hardware`
again matched 15,053 exact and 15,053 one-probe-short pairs, with
probe totals 18,870, 30,150, 91,276 and 17. The preview again matched
all 541,728 pixels, with probe totals 675,888, 1,084,104 and
3,284,535. All six material and diagnostic images were byte-identical
to the lavapipe images. On the 5f65a90 build, both runs exited with
code 0 on the same shared host. A pre-commit build, whose code differed
only in where the digest constant was declared, gave the same results
in 2.4 s and 20.9 s of wall time.

## B05 last-leaf comparison

```powershell
python -B scripts/cm_b05_bench.py --hardware "NVIDIA GeForce RTX 3070 Ti" --compare-leaf --out D:\Lithium-Build\b05-leaf-rtx --notes "<host load above>"
```

The runner built release at the clean revision, then ran 30 fresh
processes in its randomized order: five root/leaf pairs per scene,
300 warmup and 1,800 measured batches each. Every run verified 5,120
records against the CPU before warmup and reproduced the pinned
checksums `ed74fd3a1f2e0140`, `bca1ae4e6f0754f6` and
`951b9148387fb51c`. The suite took 2.4 minutes.

Pooled over 9,000 batches per scene and traversal, in milliseconds:

| Scene | Start | Wall mean | Wall p99 | Device mean | Device p99 |
|---|---|---:|---:|---:|---:|
| Checkerboard | Root | 1.100 | 3.144 | 0.884 | 2.631 |
| Checkerboard | Leaf | 0.972 | 2.702 | 0.755 | 1.909 |
| Random layers | Root | 0.228 | 0.950 | 0.066 | 0.106 |
| Random layers | Leaf | 0.240 | 1.003 | 0.066 | 0.104 |
| Sparse band | Root | 1.273 | 3.453 | 1.050 | 2.925 |
| Sparse band | Leaf | 1.088 | 3.098 | 0.880 | 2.530 |

Leaf-over-root ratios of the per-run means, by round:

| Scene | Metric | 1 | 2 | 3 | 4 | 5 | Pooled change |
|---|---|---:|---:|---:|---:|---:|---:|
| Checkerboard | Wall | 0.8280 | 0.9151 | 0.8841 | 0.8826 | 0.9161 | −11.62% |
| Checkerboard | Device | 0.8380 | 0.8661 | 0.8471 | 0.8612 | 0.8550 | −14.66% |
| Random layers | Wall | 1.0131 | 1.0439 | 0.9353 | 1.1144 | 1.1951 | +5.30% |
| Random layers | Device | 0.9397 | 1.0760 | 0.9770 | 0.9793 | 1.0269 | −0.20% |
| Sparse band | Wall | 0.7893 | 0.8781 | 0.8628 | 0.8921 | 0.8551 | −14.53% |
| Sparse band | Device | 0.7957 | 0.8392 | 0.8529 | 0.8571 | 0.8448 | −16.23% |

Last-leaf reuse shortened the coherent checkerboard and sparse scenes
in every round on both measures. It gave no gain on random layers,
where each ray leaves its leaf after a few probes: device time was
unchanged and wall time rose in four of five rounds. Keep root
traversal the default and leaf reuse opt-in, as the
[software comparison](1cm-leaf-cache-checkpoint.md) concluded. This
was one suite on a shared host. Register use, spills and active lanes
were not captured.

## Native Windows viewer

With the user's agreement, the release `cm_viewer` ran on the user's
desktop on the same revision, in both modes, driven through desktop
control. Both runs reported
`NVIDIA GeForce RTX 3070 Ti (DiscreteGpu, Vulkan), driver NVIDIA 621.47, surface Bgra8Unorm`
and `Q12 surface SHADER_INT64 enabled: true`. Both exited with code 0
from the window's close button.

| Check | Raw | `--indexed` |
|---|---|---|
| Startup diagnostics at 320×240, 410 cm | Frame, three bars and base | Same |
| T twice | Green 4 cm bar removed, then restored | Not repeated |
| V, L, P | Unlit materials, directional light, palette 2 | Same images |
| M twice, B twice | Yellow unknown checker and back; orange probe stripes and back | Not repeated |
| F5 | `Recreated surface with Bgra8Unorm`, image retained | Same |
| `]` past containment | Title and console report the rejection at 610 cm on axis 0; last image kept; accepted range 560 cm | Not repeated |
| Held `=`, W, Left, E; then R | Narrower view, movement, turn and rise; R restores pose, FOV and 410 cm | Not repeated |
| Click, mouse move, Escape | Capture, look, release | Not repeated |
| Maximize, restore | Internal 480×257 at the cap, then 320×240 | Same |
| Minimize, restore | Same process and image | Not repeated |

When the raw window first appeared, its title already showed capture.
Something had clicked inside it, most likely the user. The first
automated pointer moves were consumed as look input until Escape and
R. The viewer behaved as documented.

The user then tested focus loss by hand and reported that it passed.
This was not observed through desktop control.

The user later ran a 56d4881 build of both modes and moved each window
between monitors with different Windows scale settings. They reported
that both passed. Both consoles showed the RTX, `Bgra8Unorm` and
`Q12 surface SHADER_INT64 enabled: true`, with no rejection or error
lines. This was not observed through desktop control.

## Not run

- No clock locking, power limit or repeated hardware suite was used.
