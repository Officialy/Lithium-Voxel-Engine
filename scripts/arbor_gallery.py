"""Build a standalone matched-seed R04 and R05 gallery from arbor_export directories."""
import argparse
import base64
import json
from pathlib import Path

import numpy as np


def encode(graph):
    segments = []
    for branch in graph["branches"]:
        for a, b in zip(branch["points"], branch["points"][1:]):
            segments.append([*a[:3], *b[:3], a[3] + b[3]])
    wood = len(segments)
    for leaf in graph["foliage"]:
        centre = np.asarray(leaf[1])
        delta = np.asarray(leaf[2]) * leaf[4] * 0.5
        segments.append([*(centre - delta), *(centre + delta), leaf[5]])
    ticks = np.rint(np.asarray(segments) * 200)
    if not np.isfinite(ticks).all() or np.abs(ticks).max() > 32767:
        raise ValueError("gallery coordinates exceed signed 5 mm range")
    return dict(wood=wood, branches=len(graph["branches"]), count=len(segments),
                data=base64.b64encode(ticks.astype("<i2").tobytes()).decode("ascii"))


def pair(old, new):
    a, b = (json.loads(p.read_text()) for p in (old, new))
    if (a["version"], b["version"]) != (2, 3) or any(
            a[k] != b[k] for k in ("species", "name", "seed")):
        raise ValueError("expected version 2 and 3 graphs with matching seeds")
    lo, hi = np.asarray([a["bounds"], b["bounds"]]).transpose(1, 0, 2)
    lo, hi = lo.min(axis=0), hi.max(axis=0)
    return dict(name=b["name"].replace("_", " ").capitalize(), seed=b["seed"],
                height=float(hi[1]), span=float(max(hi[0]-lo[0], hi[2]-lo[2])),
                oak=b["species"] == "PedunculateOak", trees=[encode(a), encode(b)])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baseline", "current", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pairs = [pair(args.baseline / f"{i:03}.tree.json", args.current / f"{i:03}.tree.json")
             for i in range(6)]
    template = Path(__file__).with_suffix(".html").read_text()
    with args.output.open("x", encoding="utf8") as out:
        out.write(template.replace("__PAIRS__", json.dumps(pairs).replace("<", r"\u003c")))
