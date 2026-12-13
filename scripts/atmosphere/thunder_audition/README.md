# Thunder listening experiments

Offline experiments, separate from the Rust workspace and runtime audio path.
The R02 Rust source failed the user's listening test. These candidates are not
accepted replacements and no perceptual quality score is inferred from tests.

See [the audition checkpoint](../../../docs/atmosphere/thunder-audition-r03.md)
for provenance, limitations, outputs and full reproduction commands.

| File | Responsibility |
|---|---|
| `prototype.py` | Original authored channel, compact shock sources and an event-level diffuse body |
| `test_prototype.py` | Nine interval-measure and input-admission regression tests |
| `check_captures.py` | Verify generated prototype PCM, delayed onset and tail support |
| `render_texture_reference.rs` | Render seeds from a separately fetched, pinned Apache-2.0 Rust source |
| `build_audition.py` | Assemble explicitly labelled A/B/C files and preserve the recording unchanged |

Python requires NumPy and SciPy. The Rust driver requires the external
`thunder_synth` rlib described in the checkpoint. No dependency is added to
Lithium, and no recording or third-party implementation is checked in here.
Write generated WAVs, reports, build products and logs outside the repository.
