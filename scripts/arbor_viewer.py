#!/usr/bin/env python3
"""Build a self-contained woodland comparison from the R02 and R03 exports."""

import argparse
import base64
import json
from pathlib import Path

import numpy as np
from arbor_crown_preview import records


def encode(recipe, graph):
    # Seven signed millimetre coordinates per line, including its diameter.
    lines = []
    for branch in graph["branches"]:
        points = branch["points"]
        for a, b in zip(points, points[1:]):
            lines.append([*a[:3], *b[:3], a[3] + b[3]])
    count = len(lines)
    for leaf in graph["foliage"]:
        centre, axis, length, width = np.array(leaf[1]), np.array(leaf[2]), leaf[4], leaf[5]
        half = axis * (length * 0.5)
        lines.append([*(centre - half), *(centre + half), width])
    data = np.rint(np.array(lines) * 1000)
    if not np.isfinite(data).all() or np.abs(data).max() > 32767:
        raise ValueError("Viewer requires signed 16-bit millimetre coordinates")
    return dict(seed=int(str(recipe["seed"]), 0), version=graph["version"], wood=count,
                branches=len(graph["branches"]), leaves=len(graph["foliage"]),
                height=round(graph["bounds"][1][1], 2),
                data=base64.b64encode(data.astype("<i2").tobytes()).decode("ascii"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("variants", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    (old_recipe, old), = records(args.baseline, 1, "woodland_oak")
    trees = [encode(old_recipe, old)]
    for recipe, graph in records(args.variants, 2):
        if any(recipe[k] != v for k, v in old_recipe.items() if k not in ("name", "seed")):
            raise ValueError("Expected the same physical recipe")
        trees.append(encode(recipe, graph))
    if len(trees) < 2 or trees[0]["seed"] != trees[1]["seed"]:
        raise ValueError("First R03 tree must match the R02 seed")
    page = Path(__file__).with_name("arbor_viewer.html").read_text()
    with args.output.open("x") as output:
        output.write(page.replace("__TREE_DATA__", json.dumps(trees)))


if __name__ == "__main__":
    main()
