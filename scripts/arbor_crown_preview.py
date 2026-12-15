#!/usr/bin/env python3
"""Render fixed-scale crown comparisons from arbor_export directories."""

import argparse
import csv
import json
import math
from pathlib import Path
import tomllib

import numpy as np
from PIL import Image, ImageDraw

from arbor_preview import camera, font, graph_image, heading, INK, MUTED


def records(directory, version, name=None):
    manifest = tomllib.loads((directory / "recipes.toml").read_text())
    with (directory / "summary.csv").open(newline="") as source:
        rows = list(csv.DictReader(source))
    if manifest["version"] != version or not 1 <= len(rows) <= 12:
        raise ValueError("Expected a matching catalogue of up to twelve specimens")
    for index, (recipe, row) in enumerate(zip(manifest["specimen"], rows, strict=True)):
        if name and recipe["name"] != name:
            continue
        graph = json.loads((directory / f"{index:03}.tree.json").read_text())
        seed = int(str(recipe["seed"]), 0)
        if not (recipe["name"] == row["name"] and graph["hash"] == row["asset_hash"]
                and graph["version"] == version and recipe["habit"] == "woodland"
                and graph["species"] == "PedunculateOak"
                and int(graph["seed"]) == seed == int(row["seed"])):
            raise ValueError("Mismatched woodland export")
        yield recipe, graph


def diagnostic(recipe, graph):
    h, base, w = (recipe[key] for key in ("height_m", "crown_base_m", "crown_width_m"))
    tips = np.array([b["points"][-1][:3] for b in graph["branches"]
                     if b["order"] >= 2 and not b["dead"]])
    radii = np.linalg.norm((tips - [0, (h + base) / 2, 0]) / [w / 2, (h - base) / 2, w / 2], axis=1)
    return dict(hash=graph["hash"], live_higher_order_tips=len(tips),
                beyond_old_ellipsoid=int((radii > 1).sum()), median=float(np.median(radii)),
                p95=float(np.quantile(radii, 0.95)))


def sheet(out, suffix, title, subtitle, panels, columns, zoom=False):
    bounds = np.array([graph["bounds"] for graph, *_ in panels])
    lo, hi = bounds[:, 0].min(axis=0), bounds[:, 1].max(axis=0)
    if zoom:
        lo[1] = 10  # Same crown crop in metres on both versions.
    width, height = 760, 810
    image = Image.new("RGB", (columns * width, 140 + height * (len(panels) // columns)),
                      (249, 250, 247))
    heading(image, title, subtitle)
    draw = ImageDraw.Draw(image)
    for i, (graph, label, bare, rotation) in enumerate(panels):
        x, y = width * (i % columns) + 20, 135 + height * (i // columns)
        draw.text((x + 10, y), label, font=font(25, True), fill=INK)
        view = graph_image(graph, (width - 40, 700), bare, rotation=rotation, bounds=(lo, hi))
        image.paste(view, (x, y + 42))
        caption = (f"Seed {graph['seed']}    /    {len(graph['branches']):,} branches"
                   f"    /    {len(graph['foliage']):,} leaves")
        draw.text((x + 10, y + 753), caption, font=font(20), fill=MUTED)
    image.save(out / f"Lithium_Trees_R03_Woodland_{suffix}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("current", type=Path)
    parser.add_argument("--variants", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    (old_recipe, old), = records(args.baseline, 1, "woodland_oak")
    (recipe, new), = records(args.current, 2, "woodland_oak")
    if recipe != old_recipe:
        raise ValueError("Comparison requires identical recipes and seeds")
    args.out.mkdir(parents=True, exist_ok=True)
    graphs = [("R02", old), ("R03", new)]
    modes = [(False, "Foliage"), (True, "Bare branches")]
    sheet(args.out, "Comparison", "Woodland oak   /   Where the branches end",
          "Same recipe, camera and scale   ·   Crown detail above 10 m   ·   Generated branch geometry",
          [(g, f"{rev}   /   {mode}", bare, camera(0.0)) for rev, g in graphs
           for bare, mode in modes], 2, True)
    sheet(args.out, "Views", "Woodland oak   /   Three directions",
          "The same tree in 120° steps   ·   Foliage above and bare branches below",
          [(new, f"{mode}   /   {i * 120}°", bare, camera(azimuth=0.62 + i * math.tau / 3))
           for bare, mode in modes for i in range(3)], 3)
    sheet(args.out, "Top", "Woodland oak   /   From above",
          "Branch groups and openings seen from directly above",
          [(new, mode, bare, camera(math.pi / 2)) for bare, mode in modes], 2)
    if args.variants:
        variants = list(records(args.variants, 2))
        def physical(r):
            return {k: v for k, v in r.items() if k not in ("seed", "name")}
        if any(physical(r) != physical(recipe) for r, _ in variants):
            raise ValueError("Only name and seed may vary")
        columns = next(n for n in (3, 2, 1) if len(variants) % n == 0)
        sheet(args.out, "Seeds", "Woodland oak   /   Seed variation",
              "Same physical targets and scale   ·   Only the seed varies",
              [(g, f"Seed {g['seed']}", False, camera()) for _, g in variants], columns)
    report = {rev: diagnostic(recipe, g) for rev, g in graphs}
    (args.out / "crown-diagnostics.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
