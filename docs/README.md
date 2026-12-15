# Lithium documentation

The project overview, build commands and controls are in the root
[README.md](../README.md), and every command line flag is in [CLI.md](CLI.md).
This page lists the rest.

| Document | Read it when |
|---|---|
| [../ARCHITECTURE.md](../ARCHITECTURE.md) | You are changing the design: data layouts, traversal, streaming, rendering, extension points, performance targets |
| [systems/README.md](systems/README.md) | You want one system explained: every system has a high-level page and a maths page, listed there |
| [systems/extending.md](systems/extending.md) | You are building a game on Lithium: content packs, registries, the public API by crate, the example mod |
| [GLOSSARY.md](GLOSSARY.md) | A term such as brick, clipmap, light pages or the command path is not defined where you met it |
| [CODEMAP.md](CODEMAP.md) | You need to find code: module map, call flows, GPU memory layout, tests, invariants |
| [STANDARDS.md](STANDARDS.md) | You are about to change something: what "done" means for a feature, fix, performance change, removal or refactor |
| [WORLD_SEED.md](WORLD_SEED.md) | You need to reproduce a world, check the reference seed, or run the standard benchmark cameras |
| [../CONTRIBUTING.md](../CONTRIBUTING.md) | You want to send a change: how to build, test and open a pull request |
| [../AGENTS.md](../AGENTS.md) | You are about to commit: code rules, verification commands, determinism, shader and Metal compatibility rules |

## Centimetre hard fork

See [R0 preparation and import status](1cm-fork-preparation.md), the [design charter](project-bible/architecture/00-charter.md), and the [delivery roadmap](project-bible/planning/16-roadmap.md). The project bible describes proposed changes; the existing system documentation describes the current engine.

Implemented CPU candidates: [coordinates](1cm-coordinate-foundation.md),
[physical units](1cm-units-and-scale.md), [leaf codec](1cm-leaf-codec.md),
[leaf sharing](1cm-leaf-store.md), [Tree64 geometry](1cm-tree.md) and
[exact ray traversal](1cm-ray-traversal.md). The
[CPU review checkpoint](1cm-review-checkpoint.md) records that stage's
validation. The next implemented slice adds
[bounded snapshot export and GPU queries](1cm-gpu-snapshot.md); the active
runtime migration gates remain open. Its
[GPU checkpoint](1cm-gpu-checkpoint.md) records the executed parity,
malformed-input and visible-fixture evidence.
The next implemented slice adds an explicitly quantized
[perspective camera and exact Q12 GPU traversal](1cm-perspective.md).
Its [executed checkpoint](1cm-perspective-checkpoint.md) records local and
hosted validation. The [GPU frame contract](1cm-gpu-frame.md) describes
reusable Q12 recording and diagnostic textures that stay on the GPU,
separate from the application's frame loop. The
[frame source audit](1cm-frame-next-slice.md) records the ownership and
integration decisions behind that slice. Current work, pending checks and
the next session's concrete tasks live in
[next steps and session handoff](1cm-next-steps.md).

Run the [interactive centimetre viewer](1cm-viewer.md) to explore the
checked fixture. Press V for materials and L for directional light,
edit a bar and inspect missing-data and budget states.
The optional [indexed mode](1cm-viewer.md#indexed-materials) moves
palette lookup to presentation. The [paired viewer benchmark](1cm-palette-bench.md)
compares static, moving and palette-changing frames at two output sizes.
The [surface-position contract](1cm-surface.md) covers the optional
point output and the exact checks performed by the frame preview.
The [material preview](1cm-materials.md) applies two unlit tables to
one trace and verifies registry and image ownership. The same guide
includes the opt-in discrete Vulkan surface and material check.
The [B05 correctness fixture](1cm-b05.md) checks checkerboard, random
and sparse rays with both root traversal and last-leaf reuse. It covers
probe exhaustion, default binding limits and optional full-region crossings.
The [B05 trace benchmark](1cm-b05-bench.md) can compare those pipelines
in paired runs and record device timestamps where available.
The [B01/B09 fixture](1cm-b01.md) builds the full 120 × 120 m layered
plane near the origin and at the world edge. It checks orbit cameras
against a plane oracle and exposed-face counts. It also defines the
separate native Int64 V2 query for windows of up to 24 roots per axis.
[B03 stage 1](1cm-b03.md) builds one thin-leaved tree at two anchors,
checks ground-walk rays against a brute-force walk of its membership
function and requires identical V1 and wide GPU records.
[B04](1cm-b04.md) builds brick buildings with
repeated windows and a 64 m city of eight blocks, and checks codec
diversity, export reuse and street-level rays the same way.
[Reusable wide rendering](1cm-wide-render.md) adds a wide batch, surface
pass and camera, and renders every B01 orbit view at both anchors.
The [B01/B09 checkpoint](1cm-b01-checkpoint.md) records the local,
CPU Vulkan and hosted results. The [RTX checkpoint](1cm-rtx-checkpoint.md)
records the first physical RTX 3070 Ti correctness runs and the B05
last-leaf comparison.

## Procedural trees

[R05 botanical GPU captures and streaming](arbor-r05.md) documents version 3, camera checks and independent region generation.
[R06 mixed stands](arbor-r06.md) covers neighbour growth, branch edits, terrain composition, distance bands and cache replay.
[R07 woodland](arbor-r07.md) covers tiled planting, the 16,386-tree growth audit, coordinate bakes, the trail crop and exact ray checks.

[Whole-tree centimetre bake](arbor-bake.md) covers the native CPU snapshot, shared export, validation and measured cost.

[Standalone arbor generator](arbor-generator.md) documents the implemented
Rust oak/coast-redwood graph generator, six physical specimen recipes,
10,000-recipe catalogue expansion, CPU previews and bounded native 1 cm crops.
It remains independent of the live terrain stage and centimetre world importer.

[Woodland oak crown study](arbor-crowns.md) covers the shared clipping defect,
fixed-seed comparisons and offline 3D viewer.

[Centimetre tree coverage](arbor-coverage.md) records the version 2 woody
overlap policy, native before/after fixtures and isolated foliage support audit.

[Realistic oak and redwood generation](research/procedural-trees.md) compares
procedural approaches, audits the existing tree code, and proposes a
metre-space branch graph, six specimen fixtures and bounded 1 cm voxelization.
It records the original research and the later growth models still to assess.
