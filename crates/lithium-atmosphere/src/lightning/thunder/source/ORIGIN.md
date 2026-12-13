# Procedural thunder source attribution

This directory adapts **Thoralf-M/thunder-synth**, version 0.1.0, commit
`55f605981cdc27d81b5740acc9ada133715eaab5`:

https://github.com/Thoralf-M/thunder-synth/tree/55f605981cdc27d81b5740acc9ada133715eaab5

The upstream work is licensed under **Apache-2.0**. The complete upstream license
is retained as `LICENSE-APACHE-2.0`. No upstream NOTICE file was present. The
Apache license applies to the adapted implementation in this directory; these
files are not represented as entirely original Lithium synthesis code.

Included source families are bands, clap statistics, common DSP, clap, roll and
faint crackle. Rain, WAV serialization, thread-spawning convenience APIs and
upstream examples are omitted. Public upstream numerical and tuning commentary
is retained as attribution/context, not independent Lithium verification.

Lithium modifications introduce typed errors, fallible vector reservations,
cumulative capacity admission and aggregate iteration caps for stochastic event
loops. Tiny filter-definition buffers are fixed arrays; the percentile sort is
allocation-free. The public source API returns native 22,050 Hz mono floats
equivalent to the original soft-limited, truncating PCM16 output. Source constants,
waveform arithmetic and random draw order are preserved for admitted renders.
Cross-platform transcendental bit identity is not promised.

`allocated_bytes` sums actual reserved vector payload capacities over an entire
render without release credits. It conservatively bounds live vector payload
bytes, excluding fixed stack/static data and allocator bookkeeping. Every request
is checked before reservation and actual capacity is checked afterward. A failed
reservation, exhausted budget or non-finite result publishes no usable source.
