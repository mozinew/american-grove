#!/usr/bin/env python3
"""Generate the deterministic 1024px American Grove app icon without external assets."""
import math
import struct
import zlib
from pathlib import Path

SIZE = 1024


def inside_poly(x, y, points):
    inside = False
    j = len(points) - 1
    for i, (xi, yi) in enumerate(points):
        xj, yj = points[j]
        if ((yi > y) != (yj > y)) and (x < (xj - xi) * (y - yi) / ((yj - yi) or 1e-9) + xi):
            inside = not inside
        j = i
    return inside


def segment_distance(px, py, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    if dx == 0 and dy == 0:
        return math.hypot(px - ax, py - ay)
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - (ax + t * dx), py - (ay + t * dy))


def rounded_rect_alpha(x, y, left, top, right, bottom, radius):
    cx, cy = (left + right) / 2, (top + bottom) / 2
    hx, hy = (right - left) / 2 - radius, (bottom - top) / 2 - radius
    qx, qy = abs(x - cx) - hx, abs(y - cy) - hy
    dist = math.hypot(max(qx, 0), max(qy, 0)) + min(max(qx, qy), 0) - radius
    return max(0.0, min(1.0, 0.5 - dist))


def blend(pixel, color, alpha):
    if alpha <= 0:
        return pixel
    a = alpha
    return tuple(int(round(pixel[i] * (1 - a) + color[i] * a)) for i in range(3))


def render():
    rows = []
    left_page = [(484, 398), (384, 345), (236, 368), (218, 660), (378, 635), (484, 704)]
    right_page = [(540, 398), (640, 345), (788, 368), (806, 660), (646, 635), (540, 704)]
    for y in range(SIZE):
        row = bytearray()
        for x in range(SIZE):
            alpha = rounded_rect_alpha(x, y, 34, 34, 990, 990, 220)
            if alpha <= 0:
                row.extend((0, 0, 0, 0))
                continue
            t = y / SIZE
            base = (int(25 + 20 * t), int(74 + 37 * t), int(48 + 18 * t))
            # Quiet topographic rings add depth without competing with the emblem.
            ring = abs(math.hypot(x - 512, y - 555) - 330)
            if ring < 2:
                base = blend(base, (247, 247, 245), 0.055)
            ring2 = abs(math.hypot(x - 512, y - 555) - 390)
            if ring2 < 1.5:
                base = blend(base, (247, 247, 245), 0.035)
            # Warm coral sun.
            sun_dist = math.hypot(x - 742, y - 276) - 68
            sun_alpha = max(0.0, min(1.0, 0.5 - sun_dist))
            base = blend(base, (224, 109, 83), sun_alpha)
            # Soft oval shadow under the book.
            if ((x - 512) / 330) ** 2 + ((y - 770) / 48) ** 2 < 1:
                base = blend(base, (11, 34, 23), 0.24)
            # Two cream page planes.
            if inside_poly(x, y, left_page) or inside_poly(x, y, right_page):
                base = (247, 244, 234)
                # Paper shading near the outer folds.
                shade = min(1.0, abs(x - 512) / 300) * 0.06
                base = blend(base, (196, 190, 164), shade)
            # Ink strokes on the pages.
            for offset in range(4):
                yy = 444 + offset * 44
                spread = 160 - offset * 14
                if segment_distance(x, y, 512 - spread, yy + 40, 512 - 56, yy + 8) < 6:
                    base = blend(base, (46, 111, 64), 0.72)
                if segment_distance(x, y, 512 + 56, yy + 8, 512 + spread, yy + 40) < 6:
                    base = blend(base, (46, 111, 64), 0.72)
            # Book spine and coral ribbon bookmark.
            if segment_distance(x, y, 512, 390, 512, 708) < 5:
                base = (31, 83, 53)
            if 528 <= x <= 566 and 522 <= y <= 754:
                base = (224, 109, 83)
            if 528 <= x <= 566 and y > 730 + abs(x - 547) * 0.65:
                # Transparent cutout becomes page colour only outside the page;
                # keep the ribbon notch a dark forest accent instead.
                if y < 754:
                    base = (31, 83, 53)
            # Small sprout above the gutter: stem plus two leaves.
            if segment_distance(x, y, 512, 388, 512, 316) < 7:
                base = (247, 244, 234)
            if ((x - 476) / 38) ** 2 + ((y - 300 + (x - 476) * 0.45) / 17) ** 2 < 1:
                base = (159, 203, 151)
            if ((x - 548) / 38) ** 2 + ((y - 300 - (x - 548) * 0.45) / 17) ** 2 < 1:
                base = (247, 244, 234)
            row.extend((*base, int(round(alpha * 255))))
        rows.append(b"\x00" + bytes(row))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")


if __name__ == "__main__":
    output = Path(__file__).resolve().parent.parent / "src-tauri" / "icons" / "source.png"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(render())
    print(output)
