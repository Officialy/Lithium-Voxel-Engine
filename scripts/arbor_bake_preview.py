"""Inspect trusted arbor_bake R04 and R05 files with NumPy and Pillow. No geometry proxy."""
import argparse
import struct
from pathlib import Path

import numpy as np
from PIL import Image

HEADER = struct.Struct("<8sIIQ32s3q3q3I4I")
INDEX = np.arange(512)
DEPTH = np.arange(1, 9, dtype=np.int32)[:, None, None] * 8


def decode(data, offset):
    version, tag, aux = struct.unpack_from("<BBH", data, offset)
    if version != 1:
        raise ValueError("unknown leaf version")
    if tag == 0:
        return np.full(512, aux, np.uint8)
    if tag == 4:
        return np.frombuffer(data, np.uint8, 512, offset + 4)
    if tag == 5:
        cells = np.full(512, data[offset + 4], np.uint8)
        pairs = np.frombuffer(data, "<u2", 2 * aux, offset + 8)
        cells[pairs[::2]] = pairs[1::2]
        return cells
    bits = {1: 1, 2: 2, 3: 4}[tag]
    palette = np.frombuffer(data, np.uint8, aux, offset + 4)
    stream = np.frombuffer(data, np.uint8, 64 * bits, offset + 4 + (aux + 3) // 4 * 4)
    return palette[(stream[INDEX * bits // 8] >> (INDEX * bits % 8)) & ((1 << bits) - 1)]


def blocks(data, header):
    nx, ny, _, roots, branches, children, leaves = header[-7:]
    branch = HEADER.size + roots * 5
    child = branch + branches * 13
    pos = child + children * 5
    offsets = []
    for _ in range(leaves):
        offsets.append(pos + 2)
        pos += 2 + struct.unpack_from("<H", data, pos)[0]
    if data[pos:] != b"COMPLETE":
        raise ValueError("incomplete export")

    def visit(at, x, y, z, size):
        tag, idx = struct.unpack_from("<BI", data, at)
        if tag == 0:
            if idx:
                yield x, y, z, size, idx
        elif tag == 2 and size == 8:
            yield x, y, z, size, decode(data, offsets[idx]).reshape(8, 8, 8)
        elif tag == 1 and size > 8:
            default, mask, first = struct.unpack_from("<BQI", data, branch + idx * 13)
            step = size // 4
            for i in range(64):
                a, b, c = x + i % 4 * step, y + i // 4 % 4 * step, z + i // 16 * step
                if mask & (1 << i):
                    yield from visit(child + first * 5, a, b, c, step)
                    first += 1
                elif default:
                    yield a, b, c, step, default
        else:
            raise ValueError("bad tree reference")

    for i in range(roots):
        yield from visit(HEADER.size + i * 5, i % nx * 512, i // nx % ny * 512,
                         i // (nx * ny) * 512, 512)


def shade(buf):
    # Orthographic +Z view. Screen-space shadows from nearer samples above left.
    ys, xs = np.where(buf > 0)
    buf = buf[ys.min():ys.max()+1, xs.min():xs.max()+1][::-1]
    z = (buf // 8).astype(np.float32)
    light = 1.12 + 0.30 * (z / z.max() - 0.5)
    for radius in (1, 3, 9, 27, 81):
        light[radius:, radius:] -= 0.115 * np.clip(
            (z[:-radius, :-radius] - z[radius:, radius:]) / radius, 0, 1)
    colors = np.array([[0, 0, 0], [198, 152, 97], [122, 81, 54],
                       [114, 153, 59], [56, 122, 88]], np.uint8)
    rgba = np.empty((*z.shape, 4), np.uint8)
    rgba[:, :, :3] = colors[buf % 8] * light[:, :, None]
    rgba[:, :, 3] = (z > 0) * 255
    return Image.fromarray(rgba)


def project(path, crops, top=False):
    data = path.read_bytes()
    h = HEADER.unpack_from(data)
    if h[:3] not in ((b"LTARB04\0", 2, 2), (b"LTARB04\0", 3, 3)) or h[4] != bytes([164]) * 32:
        raise ValueError("unsupported arbor export")
    nx, ny, nz, roots = h[11:15]
    if nx * ny * nz != roots or not 0 < roots <= 512:
        raise ValueError("invalid root grid")
    checks = []
    for crop in crops:
        raw = crop.read_bytes()
        magic, version, *dims = struct.unpack_from("<8sI3q3I", raw)
        if magic != b"LTCMVOX\0" or version != h[2]:
            raise ValueError("unsupported crop")
        start = [dims[i] + h[5+i] - h[8+i] for i in range(3)]
        expected = np.frombuffer(raw, np.uint8, offset=48).reshape(dims[3:][::-1])
        checks.append((start, expected, np.zeros_like(expected)))
    front = np.zeros(((nz if top else ny) * 512, nx * 512), np.int32)
    counts = np.zeros(5, np.int64)
    for x, y, z, s, cells in blocks(data, h):
        row, depth = (z, y) if top else (y, z)
        view = front[row:row+s, x:x+s]
        if isinstance(cells, int):
            counts[cells] += s**3
            np.maximum(view, (depth+s)*8 + cells, out=view)
        else:
            counts += np.bincount(cells.ravel(), minlength=5)
            projected = cells.swapaxes(0, 1) if top else cells
            values = np.where(projected, depth*8 + DEPTH + projected, 0)
            np.maximum(view, values.max(axis=0), out=view)
        for (a, b, c), _, dest in checks:
            if (a-s < x < a+dest.shape[2] and b-s < y < b+dest.shape[1]
                    and c-s < z < c+dest.shape[0]):
                offset = (z-c, y-b, x-a)
                target = tuple(slice(max(0, d), d+s) for d in offset)
                source = tuple(slice(max(0, -d), n-d) for d, n in zip(offset, dest.shape))
                dest[target] = cells if isinstance(cells, int) else cells[source]
    for crop, (_, expected, actual) in zip(crops, checks):
        if not np.array_equal(actual, expected):
            raise ValueError(f"mismatched crop {crop}")
    print(path.stem, f"hash={h[3]:016x}", "occupied", counts[1:].sum(),
          "class_counts", counts[1:].tolist(), "matched_crop_cells",
          sum(expected.size for _, expected, _ in checks),
          "visible_foliage_pixels", np.count_nonzero(front % 8 >= 3))
    return shade(front)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("asset", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("crops", nargs="*", type=Path)
    parser.add_argument("--top", action="store_true", help="look down from +Y")
    args = parser.parse_args()
    project(args.asset, args.crops, args.top).save(args.output)
