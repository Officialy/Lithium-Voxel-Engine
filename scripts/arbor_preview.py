#!/usr/bin/env python3
"""Render exported arbor graphs and real centimetre crops with Pillow + NumPy.

Usage: python3 scripts/arbor_preview.py EXPORT_DIRECTORY [--out DIRECTORY]
The whole-tree images are CPU graph previews, not Lithium renderer captures.
Centimetre panels draw the occupied cells from the exported crop bytes.
"""

import argparse
import csv
import json
import math
from pathlib import Path
import struct

import numpy as np
from PIL import Image, ImageDraw, ImageFont

BACKGROUND = (237, 241, 237)
INK = (30, 48, 41)
MUTED = (84, 105, 92)
PALETTE = np.array(
    [(0, 0, 0), (191, 143, 86), (105, 70, 46), (70, 123, 57), (45, 108, 73)]
)


def font(size, bold=False):
    suffix = "-Bold" if bold else ""
    path = Path(f"/usr/share/fonts/truetype/dejavu/DejaVuSans{suffix}.ttf")
    if path.exists():
        return ImageFont.truetype(str(path), size)
    return ImageFont.load_default(size=size)


def camera(elevation=0.15, azimuth=0.62):
    right = np.array([math.cos(azimuth), 0, -math.sin(azimuth)])
    view = np.array(
        [math.sin(azimuth) * math.cos(elevation), math.sin(elevation),
         math.cos(azimuth) * math.cos(elevation)]
    )
    up = np.cross(view, right)
    return np.array([right, up, view])


def fit(projected, width, height, padding=15):
    low, high = projected[:, :2].min(axis=0), projected[:, :2].max(axis=0)
    scale = min((width - 2 * padding) / max(high[0] - low[0], 0.01),
                (height - 2 * padding) / max(high[1] - low[1], 0.01))
    offset = np.array([width / 2 - scale * (low[0] + high[0]) / 2,
                       height - padding + scale * low[1]])
    return scale, offset


def to_screen(points, scale, offset):
    return points[..., :2] * [scale, -scale] + offset


def graph_image(graph, size, bare=False, *, rotation=None, bounds=None):
    """Painter-sorted tapered wood and physical leaf/spray envelopes."""
    width, height = size
    supersample = 2
    width, height = width * supersample, height * supersample
    if rotation is None:
        rotation = camera()
    low, high = np.array(graph["bounds"] if bounds is None else bounds)
    corners = np.array([[x, y, z] for x in [low[0], high[0]]
                        for y in [low[1], high[1]] for z in [low[2], high[2]]])
    scale, offset = fit(corners @ rotation.T, width, height, 24)
    image = Image.new("RGB", (width, height), BACKGROUND)
    draw = ImageDraw.Draw(image)
    floor = to_screen(np.array([[low[0], 0, 0], [high[0], 0, 0]]) @ rotation.T,
                      scale, offset)
    draw.line([tuple(p) for p in floor], fill=(194, 207, 195), width=2)
    shapes = []
    for branch in graph["branches"]:
        points = np.array(branch["points"])
        projected = points[:, :3] @ rotation.T
        screen = to_screen(projected, scale, offset)
        for i in range(len(points) - 1):
            a, b = screen[i], screen[i + 1]
            delta = b - a
            norm = max(float(np.linalg.norm(delta)), 1e-12)
            perpendicular = np.array([-delta[1], delta[0]]) / norm
            r0, r1 = points[i:i + 2, 3] * scale
            polygon = [a + perpendicular * r0, b + perpendicular * r1,
                       b - perpendicular * r1, a - perpendicular * r0]
            colour = (102, 77, 55) if not branch["dead"] else (139, 129, 107)
            shapes.append((float(projected[i:i + 2, 2].mean()),
                           [tuple(p) for p in polygon], colour))
    if not bare and graph["foliage"]:
        leaves = graph["foliage"]
        centres = np.array([leaf[1] for leaf in leaves]) @ rotation.T
        axes = np.array([leaf[2] for leaf in leaves]) @ rotation.T
        sides = np.array([leaf[3] for leaf in leaves]) @ rotation.T
        # These envelopes preserve recorded physical size. The detailed needle
        # mask is visible in the native voxel panels rather than a solid proxy.
        oak_outline = np.array([[-.5, 0], [-.33, .25], [-.27, .42], [-.13, .29],
                                [-.06, .5], [.08, .34], [.21, .4], [.5, 0],
                                [.21, -.4], [.08, -.34], [-.06, -.5],
                                [-.13, -.29], [-.27, -.42], [-.33, -.25]])
        spray_outline = np.array([[-.5, 0], [-.4, .38], [-.1, .5], [.3, .32],
                                  [.5, 0], [.3, -.32], [-.1, -.5], [-.4, -.38]])
        for index, leaf in enumerate(leaves):
            outline = oak_outline if leaf[0] == 0 else spray_outline
            polygon = (centres[index] + outline[:, 0, None] * axes[index] * leaf[4]
                       + outline[:, 1, None] * sides[index] * leaf[5])
            shade = leaf[8]
            base = np.array([65, 111, 49]) if leaf[0] == 0 else np.array([37, 91, 62])
            colour = tuple((base + shade * np.array([2, 3, 1])).clip(0, 255).astype(int))
            shapes.append((float(centres[index, 2]),
                           [tuple(p) for p in to_screen(polygon, scale, offset)], colour))
    for _, polygon, colour in sorted(shapes, key=lambda entry: entry[0]):
        draw.polygon(polygon, fill=colour)
    return image.resize(size, Image.Resampling.LANCZOS)


def read_crop(path):
    data = path.read_bytes()
    if len(data) < 48 or data[:8] != b"LTCMVOX\0":
        raise ValueError(f"invalid crop header: {path}")
    version = struct.unpack_from("<I", data, 8)[0]
    if version not in (1, 2, 3):
        raise ValueError(f"unsupported voxelizer version {version}")
    dimensions = struct.unpack_from("<III", data, 36)
    if len(data) != 48 + math.prod(dimensions):
        raise ValueError(f"wrong crop length: {path}")
    if max(dimensions) > 128 or min(dimensions) == 0:
        raise ValueError(f"unsupported preview crop dimensions: {dimensions}")
    cells = np.frombuffer(data, dtype=np.uint8, offset=48)
    if np.any(cells > 4):
        raise ValueError(f"unknown semantic material class: {path}")
    return cells.reshape(dimensions[::-1]).transpose(2, 1, 0)


def voxel_image(cells, size):
    width, height = size
    ss = 2
    rotation = camera(0.42)
    dimensions = np.array(cells.shape)
    corners = np.array([[x, y, z] for x in [0, dimensions[0]]
                        for y in [0, dimensions[1]] for z in [0, dimensions[2]]])
    scale, offset = fit(corners @ rotation.T, width * ss, height * ss, 12)
    occupied = cells != 0
    faces = []
    # The view has positive x/y/z components. Only these three face directions
    # can be seen, and neighbour culling removes the internal faces exactly.
    for axis in range(3):
        neighbour = np.zeros_like(occupied)
        current_slice, next_slice = [slice(None)] * 3, [slice(None)] * 3
        current_slice[axis], next_slice[axis] = slice(None, -1), slice(1, None)
        neighbour[tuple(current_slice)] = occupied[tuple(next_slice)]
        coordinates = np.argwhere(occupied & ~neighbour)
        offsets = np.zeros((4, 3))
        offsets[:, axis] = 1
        remaining = [i for i in range(3) if i != axis]
        offsets[:, remaining] = [[0, 0], [1, 0], [1, 1], [0, 1]]
        polygons = (coordinates[:, None, :] + offsets) @ rotation.T
        screen = to_screen(polygons, scale, offset)
        materials = cells[tuple(coordinates.T)]
        colours = (PALETTE[materials] * [0.80, 1.13, 0.96][axis]).clip(0, 255).astype(int)
        for polygon, projected, colour in zip(screen, polygons, colours):
            faces.append((float(projected[:, 2].mean()),
                          [tuple(p) for p in polygon], tuple(colour)))
    image = Image.new("RGB", (width * ss, height * ss), BACKGROUND)
    draw = ImageDraw.Draw(image)
    for _, polygon, colour in sorted(faces, key=lambda entry: entry[0]):
        draw.polygon(polygon, fill=colour)
    return image.resize(size, Image.Resampling.LANCZOS)


def heading(image, title, subtitle):
    draw = ImageDraw.Draw(image)
    draw.text((38, 28), title, font=font(35, True), fill=INK)
    draw.text((40, 78), subtitle, font=font(20), fill=MUTED)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--revision", default="R03", choices=["R01", "R02", "R03"])
    options = parser.parse_args()
    out = options.out or options.directory
    out.mkdir(parents=True, exist_ok=True)
    with (options.directory / "summary.csv").open(newline="") as source:
        rows = list(csv.DictReader(source))
    if not 1 <= len(rows) <= 12:
        raise ValueError("preview expects 1 to 12 specimens; export the 10,000 set as a manifest")
    columns = min(3, len(rows))
    row_count = math.ceil(len(rows) / columns)
    overview = Image.new("RGB", (columns * 720, 140 + row_count * 830), (249, 250, 247))
    skeletons = Image.new("RGB", overview.size, (249, 250, 247))
    details = Image.new("RGB", (columns * 720, 140 + row_count * 590), (249, 250, 247))
    heading(overview, f"LITHIUM / Procedural trees {options.revision}",
            "Generated Rust assets · whole-tree graph previews · individual panel scales")
    heading(skeletons, f"LITHIUM / Branch architecture {options.revision}",
            "The same generated assets with foliage hidden · connected parent-child structure")
    heading(details, "LITHIUM / Native 1 cm detail",
            "Occupied cells from the CPU voxel sampler · wood junctions + attached foliage")
    for index, row in enumerate(rows):
        prefix = row["file"]
        graph = json.loads((options.directory / f"{prefix}.tree.json").read_text())
        x, y = (index % columns) * 720, 140 + (index // columns) * 830
        panel = graph_image(graph, (680, 650))
        overview.paste(panel, (x + 20, y + 72))
        skeletons.paste(graph_image(graph, (680, 650), bare=True), (x + 20, y + 72))
        title = row["name"].replace("_", " ").title()
        label = "10 cm oak leaves" if graph["species"] == "PedunculateOak" else "20 mm needles on 14–24 cm sprays"
        for canvas in [overview, skeletons]:
            draw = ImageDraw.Draw(canvas)
            draw.text((x + 28, y + 10), title, font=font(24, True), fill=INK)
            draw.text((x + 28, y + 44),
                      f"{float(row['height_m']):.1f} m tall · DBH {float(row['dbh_m']):.2f} m · seed {row['seed']}",
                      font=font(18), fill=MUTED)
            draw.text((x + 28, y + 740),
                      f"{int(row['branches']):,} branches · {int(row['foliage']):,} foliage records",
                      font=font(18, True), fill=INK)
            draw.text((x + 28, y + 771), label + " · physical dimensions", font=font(17), fill=MUTED)
        y = 140 + (index // columns) * 590
        draw = ImageDraw.Draw(details)
        draw.text((x + 28, y + 10), title, font=font(24, True), fill=INK)
        for offset, kind in enumerate(["junction", "foliage"]):
            cells = read_crop(options.directory / f"{prefix}.{kind}.cmvox")
            panel = voxel_image(cells, (338, 390))
            details.paste(panel, (x + 18 + offset * 346, y + 56))
            label = "Wood junction" if kind == "junction" else "Foliage / twig detail"
            draw.text((x + 24 + offset * 346, y + 463), label, font=font(19, True), fill=INK)
            draw.text((x + 24 + offset * 346, y + 495),
                      f"{np.count_nonzero(cells):,} occupied cells", font=font(17), fill=MUTED)
        draw.text((x + 28, y + 540),
                  f"Each crop: {cells.shape[0]} cm cube · minimum leaf thickness: 1 cell",
                  font=font(16), fill=MUTED)
        print(f"rendered {row['name']}", flush=True)
    overview.save(out / f"Lithium_Trees_{options.revision}_Overview.png")
    skeletons.save(out / f"Lithium_Trees_{options.revision}_Skeletons.png")
    details.save(out / f"Lithium_Trees_{options.revision}_1cm_Details.png")


if __name__ == "__main__":
    main()
