# Thunder R03: listening candidates, not an accepted source

## Acceptance boundary

The user rejected the R02 capture: **"it still sounds nothing like thunder"**.
R02's signal-integrity and spectral checks remain useful numerical evidence;
they do not establish recognizable thunder. Its source must not be described
as perceptually accepted or production ready.

This checkpoint adds offline experiments under
[`scripts/atmosphere/thunder_audition`](../../scripts/atmosphere/thunder_audition/README.md).
It does not change `ThunderPlan`, its kernel, the electrical graph, Vulkan code,
or the application's audio path. No new Cargo dependency is added. The Rust
workspace executable source remains at implementation `cbdb381`; this audition
work starts from documentation checkpoint `46fcebf0bbd02ae396a79ff47b7f20e424f8570a`.

The current session cannot receive audio input. Files were decoded and checked,
but no agent listening assessment was performed. The user's next listening
assessment is the acceptance gate. A/B use peak normalization; the recording is
unchanged. They are not equal-loudness matched and this is not a controlled
perceptual experiment.

## Comparison files

| Candidate | Construction | Duration | Status |
|---|---|---:|---|
| `Thunder_A_Channel_Shocks.wav` | Original authored multi-kilometre channel, compact coherent shocks, three unequal pulses and one event-level diffuse body | 14.5 s | Fully procedural, offline Python experiment |
| `Thunder_B_Procedural_Texture.wav` | Original arrangement of outputs from an external Apache-2.0 Rust synthesizer | 8.3 s | Fully procedural source; no channel geometry |
| `Thunder_C_Real_Recording.wav` | Unchanged BigSoundBank recording 3115 | 17.1955208333 s | Genuine recorded reference, not synthesized |
| `Thunder_A2_Intracloud_Shocks.wav` | Original extended cloud-channel fixture using A's construction | 15.6 s | Additional procedural comparison |

A and A2 are 48 kHz stereo PCM24. B starts as 22,050 Hz mono PCM16 and is
resampled to 48 kHz PCM24, duplicated equally to both channels and arranged as
one clap followed by two rolls. This conversion adds no original bandwidth,
precision or spatial information. C preserves its original mono 48 kHz PCM24
bytes, including its original level. No recorded audio is used in A, A2 or B.

### Why try different event structures

The existing R02 source attaches a long noise envelope to each acoustic patch.
Its compact laboratory has a limited spread of direct arrival times. The
working diagnosis is that these choices obscure the sharply structured attack
and uneven sequence of arrivals needed for a convincing event. This is an
inference from the construction and the user's rejection, not a conclusion
from hearing the files.

[Fineberg, Walters and Reiss (2022)](https://arxiv.org/pdf/2204.08026) combine
separate onset, rumble and delayed components and evaluate realism through
listening. Their results support testing event construction and listener
judgment rather than accepting an FFT balance as proof of realism.
[Bestard et al. (2023)](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2023JD038714)
describe strong variation in acoustic source power along lightning channels.
These papers motivate the experiments; they do not validate their parameters.

### A: original channel experiment

Authored tortuous paths are integrated in physical subsegments no longer than
2 m: 5,580 for the close fixture and 8,916 for the cloud fixture. The code
deposits each segment's pressure measure across the interval between its
endpoint arrival times, with fractional sample-bin overlap. Density is computed
before clipping, so pressure outside the capture is discarded without
renormalizing the part inside. Degenerate points use fractional-delay taps.

Distance groups share compact N-wave-like kernels and retain channel coherence
across three irregular source pulses. Authored spatial strength, an empirical
distance exponent, distance-band filtering and three quiet delayed afterimages
shape the result. The designed variants additionally use one diffuse noise body
whose envelope follows the aggregate channel-arrival energy proxy. Diagnostic
`*_shock.wav` captures omit that diffuse body.

This is not a calibrated pressure solver, a solved electrical channel, or a
voxel/atmospheric acoustic simulation. The physical delay is retained in reports;
leading silence is trimmed solely for audition so the first arrival is about
0.45 s into each file. Close capture support was extended to 14.5 s so the final
diffuse response decays before the ending fade.

The code admits complete acoustic counts before allocating entries, with caps
of 16,000 segments and 20 seconds of capture. NumPy arrays, filter state and FFT
temporary storage are not a production byte budget. There is no callback or
real-time performance claim.

### B: external Rust texture reference

Source: [Thoralf-M/thunder-synth](https://github.com/Thoralf-M/thunder-synth),
commit `55f605981cdc27d81b5740acc9ada133715eaab5`, version 0.1.0,
[Apache-2.0](https://github.com/Thoralf-M/thunder-synth/blob/55f605981cdc27d81b5740acc9ada133715eaab5/LICENSE).
Its [official documentation](https://docs.rs/thunder-synth/0.1.0/thunder_synth/)
describes a noise/filter model with parameters based on recorded thunder.
It generates waveforms procedurally and does not play recordings in its output.
Upstream quality claims have not been independently validated here.

Only the small original rendering driver and arrangement script are included in
Lithium. The external implementation is fetched and built separately. The
arrangement uses clap seed 42 at 0.45 s, roll seed 7 at 2.45 s, and roll seed
1234 at 4.94 s, at relative gains 1.0, 0.32 and 0.15 before one constant final
gain. It does not model lightning geometry or propagation.

### C: recorded reference and provenance

[BigSoundBank thunder 4, recording 3115](https://bigsoundbank.com/thunder-4-s3115.html)
is credited to Joseph SARDIN & Axeline T. and explicitly released under
[CC0-1.0](https://bigsoundbank.com/licenses.html). It is described by the
recordists as an isolated thunderclap without rain. The public WAV download was
retrieved on 13 December 2026, without login or payment. C is byte-for-byte that
download, with SHA-256:

```text
97c045a16f104b89b3c50e012f349e3ab5c92e31b02b40f9bdd6aef510bf9895
```

The optional shorter recorded reference is
[BigSoundBank thunder 2, recording 3113](https://bigsoundbank.com/thunder-2-s3113.html),
by the same authors under the same license, 5.0299166667 seconds. Its SHA-256 is
`88b9cc1944d63662da3989114683ac616b0e93480d8b5fe4547fca7f52de17c2`.
Neither recording is checked into the Git repository.

## Reproduce

Run from the repository root. Captured Python dependencies were NumPy 2.3.5
and SciPy 1.17.0; the Rust driver was compiled using Rust 1.95.0. Audio hashes
describe this host and dependency set, not cross-platform bitwise guarantees.

```sh
audition_root="$(mktemp -d)"
python3 scripts/atmosphere/thunder_audition/prototype.py --seed 29 --output "$audition_root/channel"
python3 -m unittest discover -s scripts/atmosphere/thunder_audition -p test_prototype.py -v
python3 scripts/atmosphere/thunder_audition/check_captures.py "$audition_root/channel"

git clone https://github.com/Thoralf-M/thunder-synth "$audition_root/thunder-synth"
git -C "$audition_root/thunder-synth" checkout --detach 55f605981cdc27d81b5740acc9ada133715eaab5
rustc --edition 2024 --crate-name thunder_synth --crate-type rlib -O "$audition_root/thunder-synth/src/lib.rs" -o "$audition_root/libthunder_synth.rlib"
rustc --edition 2024 -O scripts/atmosphere/thunder_audition/render_texture_reference.rs --extern "thunder_synth=$audition_root/libthunder_synth.rlib" -o "$audition_root/render_texture_reference"
"$audition_root/render_texture_reference" "$audition_root/textures"
mkdir -p "$audition_root/recordings"
```

Download recording 3115 from its public source page into the recordings folder
as `bigsoundbank_3115_thunder_4.wav`, verify its hash above, then assemble:

```sh
python3 scripts/atmosphere/thunder_audition/build_audition.py --physical "$audition_root/channel" --textures "$audition_root/textures" --real "$audition_root/recordings" --output "$audition_root/comparison"
```

`audition_manifest.json` records formats, durations, hashes, arrangement gains,
external revision and the unchanged-recording assertion. Generated media,
provenance, reports and checks belong with the capture package, not in Git.

## Verification and next acceptance

Nine independent numerical/admission tests pass. The four original procedural
captures pass PCM24, finite level, delayed onset and completed-tail checks. The
builder preserves C's original bytes and does not mix C into either procedural
candidate. Repository formatting, strict Clippy, workspace tests and default
content-pack checks are recorded in the handoff. These gates establish numerical
and file correctness, not perceptual realism.

First ask whether A or B provides a usable source character when compared with
the real reference. If neither does, a recorded-source hybrid is the practical
next experiment: use licensed recorded material for timbre, with deterministic
variation and geometry-dependent timing/filtering. That is a proposed fallback,
not an implemented simulation. Do not present the real recording as a procedural
success or promote either experiment without listening acceptance.

After accepting a source model, implement its bounded worker preparation in
Rust, retain source identity independent of visual detail, and add moving-listener
propagation plus a bounded allocation-free mixer. Only then connect the source
to the viewer and test target-device scheduling and sound output.
