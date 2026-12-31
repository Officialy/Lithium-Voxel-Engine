# First physical RTX 3070 Ti runs · 15 December 2026

The initial physical checks used revision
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

### Two repeat suites

Two more complete suites ran back to back at revision bb09b88 with
order seeds 2821 (the default, `0xB05`) and 2822, after the user
reported the GPU free:

```powershell
python -B scripts/cm_b05_bench.py --hardware "NVIDIA GeForce RTX 3070 Ti" --compare-leaf --order-seed 2821 --out D:\Lithium-Build\b05-leaf-rtx-ctl-2821 --notes "<conditions below>"
```

Conditions, read once with `nvidia-smi` before and after each suite,
plus Windows counters before the first:

- Clocks were not locked: the default boost, with maxima 2100 MHz
  graphics and 9501 MHz memory, under the 290 W limit. The GPU was in
  P0 throughout.
- Before the first suite the GPU was at 690 MHz, 80 W and 54 °C. It
  was 21–24% busy from open desktop applications: NVIDIA Broadcast
  microphone effects, browsers, Discord and Spotify. The CPU (Ryzen 9
  3900X, AMD High Performance plan) was 8–12% busy.
- After the suites the GPU was at 1935–1950 MHz, 114–117 W and
  60–61 °C. No throttle reason was active at the start.
- No game, recording or encoding ran. The host was not idle, so these
  runs still do not meet the controlled-host condition.

Every run reproduced the three pinned checksums. Pooled over 9,000
batches per scene and traversal, in milliseconds (mean / p99):

| Scene | Start | Seed 2821 wall | Seed 2821 device | Seed 2822 wall | Seed 2822 device |
|---|---|---:|---:|---:|---:|
| Checkerboard | Root | 1.118 / 2.128 | 0.910 / 1.839 | 1.147 / 2.248 | 0.930 / 1.893 |
| Checkerboard | Leaf | 0.975 / 1.893 | 0.773 / 1.475 | 0.998 / 2.009 | 0.776 / 1.480 |
| Random layers | Root | 0.225 / 0.817 | 0.052 / 0.058 | 0.248 / 1.027 | 0.064 / 0.096 |
| Random layers | Leaf | 0.220 / 0.807 | 0.060 / 0.101 | 0.245 / 1.014 | 0.063 / 0.099 |
| Sparse band | Root | 1.305 / 2.406 | 1.089 / 2.087 | 1.340 / 2.498 | 1.105 / 2.082 |
| Sparse band | Leaf | 1.134 / 2.178 | 0.934 / 1.890 | 1.166 / 2.224 | 0.953 / 1.900 |

Pooled leaf-over-root change, and the range of the five per-round
ratios, for all three suites:

| Scene | Metric | First suite | Seed 2821 | Seed 2822 |
|---|---|---:|---:|---:|
| Checkerboard | Wall | −11.62% (0.83–0.92) | −12.77% (0.85–0.89) | −13.07% (0.85–0.89) |
| Checkerboard | Device | −14.66% (0.84–0.87) | −15.08% (0.84–0.86) | −16.50% (0.83–0.85) |
| Random layers | Wall | +5.30% (0.94–1.20) | −2.11% (0.86–1.10) | −1.25% (0.84–1.30) |
| Random layers | Device | −0.20% (0.94–1.08) | +14.84% (0.93–1.83) | −1.27% (0.66–1.61) |
| Sparse band | Wall | −14.53% (0.79–0.89) | −13.04% (0.85–0.90) | −12.96% (0.86–0.88) |
| Sparse band | Device | −16.23% (0.80–0.86) | −14.19% (0.84–0.89) | −13.72% (0.86–0.87) |

Leaf reuse shortened checkerboard and sparse device time by 14–17%
in all 15 rounds of the three suites. Random-layer batches take about
0.05 ms of device time, and run-to-run state dominates them. Most runs
of either traversal have medians of 0.046–0.050 ms. Two root and two
leaf runs of seed 2822 stay near 0.069–0.078 ms throughout. The 2821
outlier ratio 1.83 comes from run 1, the suite's first process, which
started at idle clocks and averaged 0.099 ms. No random-layer
difference between the traversals is resolved. Root traversal stays
the default.

Register use, spills and active lanes are still not captured. Nsight
Compute 2026.2 is installed, but it profiles CUDA kernels, not these
Vulkan compute shaders. A Vulkan shader profile needs a tool such as
Nsight Graphics, which is not installed here.

## B03 tree and forest

The B03 and B04 runs below checked CPU results at full budget and
exhaustion at one probe below the GPU count. Those two checks alone
could miss an undercount. The [current check](1cm-b03.md#native-parity)
also requires the CPU to resolve at the reported count. The timing
tables retain their original [upper medians](1cm-b01.md#device-timing).

`cm_b03 --hardware "NVIDIA GeForce RTX 3070 Ti"` and its `--forest`
form reproduced the lavapipe records, probe totals and one-probe-short
budgets exactly: 60,198 records across eight uploads for the tree, and
45,144 records at both anchors for the forest. Two forest timing runs
gave a median of 2.21 ms of device time for all 45,144 rays, with
per-pitch times ordered by each set's longest ray rather than by total
probes. See [B03 RTX forest timing](1cm-b03.md#rtx-forest-timing).

With the compact export added, the tree's twelve uploads and the
forest's shared and compact uploads gave identical records with the
probe totals lavapipe gave before (1,655,513 and 4,548,254), and the
two forest forms timed within 0.8% of each other in the same rounds.

## B04 and B01 timing

`cm_b04 --hardware` and `--city --hardware` gave identical records
across every export form at both anchors, with matching probe counts and
one-probe-short budgets: 56,436 records and 1,142,087 probes for the
test building, 45,150 and 1,631,511 for the city. All rays of the city
took a 0.28 ms device median on either the 18.9 MB shared or the
0.35 MB compact upload. `cm_b01 --time` passed its parity checks and
timed all 15,048 orbit rays at a 0.106 ms median. See
[B04 results](1cm-b04.md#results) and [B01 device timing](1cm-b01.md#device-timing).
Each was one run with unlocked clocks and desktop applications open.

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

- Clocks and power limits were left at their existing settings.
- The B05 repeat suites are recorded above. B01 and B04 each have
  one timing run per scene.
