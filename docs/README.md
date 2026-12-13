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

## Experimental atmosphere and lightning

The independent `lithium-atmosphere` crate provides
[CPU reference models and a laboratory](systems/atmosphere.md), with
[numerical contracts](systems/atmosphere-math.md) for medium transport,
electrical branching, stable visual refinement, pulse propagation and distributed procedural thunder.
It does not yet replace the active clouds or connect to live audio/world
simulation. The [R0.2 specification](atmosphere/specification-r0.2.md) records
the broader proposed design. Executed checks and the next implementation slice
are recorded in the [atmosphere handoff](atmosphere-next-steps.md).
The user preferred B in the [R03 listening comparison](atmosphere/thunder-audition-r03.md).
The [R04 prepared Rust path](atmosphere/thunder-prepared-r04.md) preserves that
source with bounded synthesis, caching, fixed-listener propagation and a
caller-buffer renderer. New variants await listening feedback; no active audio
host adapter is installed.

The [R05 graph and scheduling path](atmosphere/thunder-graph-r05.md) derives
bounded spatial sound regions from the physical channel and current pulses,
then schedules prepared events against an explicit integer device epoch. Its
completed owners remain retained until control-side reclamation. The generated
strike example exercises that whole CPU path; live device publication remains
an integration step.
