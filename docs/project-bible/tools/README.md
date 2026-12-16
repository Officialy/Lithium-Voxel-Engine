# 19 · Runnable reference tools

These dependency-free Python 3 utilities illustrate the discrete design and derived estimates, not production Lithium code. They are deliberately small, independent reference oracles suitable for porting into Rust unit tests. Run from archive root:

```sh
python tools/reference_oracle.py
python tools/scaling_model.py --output evidence/scaling-model.csv
```

`reference_oracle.py` tests floor splits, 64-bit mask ranks, canonical palette encoding, exact shared-face aperture, open-component connectivity, integer amount splits and atomic displacement. The tiny pressure projection test verifies a two-cell sign convention. It is not a full fluid solver or GPU test. `scaling_model.py` calculates raw density, clipmap reach, idealized surface payload and projected LOD distances, not actual allocator usage or performance. The included `evidence/reference-oracle.log` is the result of running the standalone Python oracle during bible creation, not Lithium/VoxelFluids test results. The CSV model is derived from explicit assumptions. Use tools as transparent baseline and extend with actual engine differential tests.
