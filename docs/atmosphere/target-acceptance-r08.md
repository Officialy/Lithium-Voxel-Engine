# R08 Windows target acceptance

`scripts/atmosphere/check_storm_target.ps1` records concrete acceptance evidence
on one explicitly named discrete Vulkan adapter. It runs the independent Q12,
GPU field, BLAS/TLAS ray-query and integrated storm fixtures sequentially, then
checks the exported image/PCM evidence with Python.

Run it on Windows with PowerShell 7+, the repository's supported Rust toolchain,
Git and Python 3.11+. The Vulkan device must expose the features required by
each fixture; no software fallback is accepted. Keep the selected GPU exclusive
to this run. The output directory must be new or empty.

```powershell
pwsh -File scripts/atmosphere/check_storm_target.ps1 `
  -AdapterName "NVIDIA GeForce RTX 4090" `
  -OutputDirectory output/storm-target
```

Replace the example name with the exact adapter name. The inventory command is:

```powershell
cargo run --release --locked -p lithium-render --example cm_rtx_check -- --list
```

That inventory reports capabilities and explicitly has `executed: false`.
Only the separate acceptance command runs the BLAS/TLAS fixture. Every Cargo
invocation inside the script uses `--release --locked`.

| Stage | Evidence |
|---|---|
| Toolchain/source | Cargo, Rust and Python versions, Git revision and dirty state |
| Adapter inventory | One exact discrete Vulkan name; inventory is not ray-query execution |
| `cm_hardware_check` | Native Q12/SHADER_INT64 hit, surface-point and material parity |
| `storm_field_check --adapter` | Three normalized-f32 fixtures against binary64 CPU field authority |
| `cm_rtx_check --adapter` | Actual procedural-AABB BLAS/TLAS queries: eight rays, five hits, three misses and checked CPU parameter error |
| `cm_storm_viewer --capture --adapter` | R08 grounded/cloud fixture, one accepted camera/snapshot and rendered audio clock |
| `check_storm_viewer.py` | Independent topology/contact, sequential image, PCM, cursor, unknown-path silence and retirement checks |

The selected name is passed to every automated GPU process and checked again
against its reports. The ray-query stage requires `executed: true`, Vulkan,
`DiscreteGpu`, finite bounded CPU error and the declared fixture counts. Passing
it does not mean the storm cloud compositor uses that backend: its report keeps
`storm_transport_uses_this_backend: false`.

The script writes `target_acceptance.json`, separate raw stdout/stderr logs for
each process, `rtx_ray_query_report.json` on successful ray-query acceptance,
and the complete `capture-r08` output with `verification.json`. Its manifest
records exit codes, validation failures and SHA-256 artifact hashes. A failed
independent fixture does not discard evidence from the others; the dependent
Python check is skipped explicitly if capture fails. Any required failure gives
the script a nonzero exit code.

When evidence is written inside the checkout, only that initially empty output
subtree is excluded from the recorded Git status. Other source changes remain
visible; creating the evidence itself cannot make a clean source tree appear
dirty.

## Optional manual window and listening pass

Add `-Interactive` to launch the real audio/window viewer after automated checks
pass. The script creates `manual_acceptance.md` for observations about resizing,
minimization/recovery, DPI changes, acoustic scene changes and thunder quality.
The window must be closed before the script finishes recording its logs.
A failed interactive process also returns a nonzero script exit code while
preserving the separate automated-check result.

The live viewer chooses its normal display adapter; this mode cannot force the
adapter used by the automated fixtures. Record its observed selection and
monitor/audio setup in the notes. The manifest keeps the manual result
unassessed even when the process exits successfully. Neither automated capture
nor this listening checklist measures DAC latency or establishes RTX frame rate.

The script is a target-machine entry point. Local Linux/software-Vulkan evidence
does not stand in for running it on Windows and the named physical GPU.
