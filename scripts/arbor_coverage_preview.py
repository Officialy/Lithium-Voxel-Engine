#!/usr/bin/env python3
"""Compare native crop bytes produced by the same arbor_support diagnostic.

Usage: python3 scripts/arbor_coverage_preview.py BASELINE UPDATED --out DIRECTORY
Both inputs must be completed arbor_support output directories. These are CPU
voxel projections, not engine screenshots or illustrations of imagined data.
"""

import argparse
import csv
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from arbor_preview import BACKGROUND, INK, MUTED, PALETTE, font, read_crop


def rows(path):
    with path.open(newline="") as source:
        return list(csv.DictReader(source))


def projection(cells, scale=9):
    # Wood wins a vertical projection just as it wins the primitive union.
    solid = np.where(cells == 0, 255, cells).min(axis=1)
    solid[solid == 255] = 0
    colours = PALETTE[solid].astype(np.uint8)
    colours[solid == 0] = BACKGROUND
    pixels = Image.fromarray(colours.transpose(1, 0, 2)[::-1])
    pixels = pixels.resize((pixels.width * scale, pixels.height * scale), Image.Resampling.NEAREST)
    draw = ImageDraw.Draw(pixels)
    for x in range(0, pixels.width, scale):
        draw.line((x, 0, x, pixels.height), fill=(212, 221, 212))
    for y in range(0, pixels.height, scale):
        draw.line((0, y, pixels.width, y), fill=(212, 221, 212))
    return pixels


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("updated", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    before = rows(options.baseline / "fixtures.csv")
    after = rows(options.updated / "fixtures.csv")
    if len(before) != 4 or [r["file"] for r in before] != [r["file"] for r in after]:
        raise ValueError("expected the same four twig fixtures on both revisions")
    if [r["asset_hash"] for r in before] != [r["asset_hash"] for r in after]:
        raise ValueError("before/after physical geometry must match")
    width, row_height = 1360, 610
    result = Image.new("RGB", (width, 200 + len(before) * row_height), (249, 250, 247))
    draw = ImageDraw.Draw(result)
    draw.text((35, 24), "LITHIUM / Fine branch coverage R02", font=font(34, True), fill=INK)
    draw.text((35, 78), "Same physical 4 mm diameter twigs · each grid square is 1 cm · top projection", font=font(20), fill=MUTED)
    draw.text((35, 123), "R01: sample at cell centres", font=font(24, True), fill=INK)
    draw.text((715, 123), "R02: include cells touched by wood", font=font(24, True), fill=INK)
    for row, (old, new) in enumerate(zip(before, after)):
        top = 180 + row * row_height
        species = "Oak leaf" if old["file"].startswith("oak") else "Redwood spray"
        placement = "axis between sample planes" if "between" in old["file"] else "axis shifted up 5 mm"
        for column, (directory, data) in enumerate(((options.baseline, old), (options.updated, new))):
            left = 35 + column * 680
            draw.text((left, top), f"{species} · {placement}", font=font(20, True), fill=INK)
            image = projection(read_crop(directory / f"{data['file']}.cmvox"))
            result.paste(image, (left + 35, top + 44))
            count = int(data["wood_components_6"])
            noun = "component" if count == 1 else "components"
            draw.text((left, top + 512), f"{count:,} wood {noun} (shared faces)", font=font(20, True), fill=INK)
            draw.text((left, top + 544), f"{int(data['supported_foliage_cells_26']):,} / {int(data['foliage_cells']):,} foliage cells linked to wood", font=font(19), fill=MUTED)
        draw.line((35, top + 590, width - 35, top + 590), fill=(203, 215, 204), width=2)
    options.out.mkdir(parents=True, exist_ok=True)
    result.save(options.out / "Lithium_Trees_R02_Coverage_Comparison.png")


if __name__ == "__main__":
    main()
