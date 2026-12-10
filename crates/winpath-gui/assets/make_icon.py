"""Renders the app icon: `icon.ico` (embedded into the exe) and `icon.png`.

    python make_icon.py        (needs Pillow)

A rounded blue tile with three PATH entries, each with a status dot, the
same visual language as the app itself.
"""

import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
S = 1024  # master canvas size


def lerp(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def hex_rgb(h):
    return tuple(int(h[i : i + 2], 16) for i in (1, 3, 5))


def render(size):
    # Draw at 4x the master size for smooth edges, then downsample.
    k = 4 if size <= 64 else 2
    n = S * k // 2 if size > 64 else S
    scale = n / S
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))

    # Tile: diagonal gradient inside a rounded square.
    inset, radius = 56 * scale, 232 * scale
    grad = Image.new("RGBA", (n, n))
    top, bottom = hex_rgb("#38bdf8"), hex_rgb("#2563eb")
    px = grad.load()
    for y in range(n):
        for x in range(n):
            t = min(1.0, max(0.0, (x * 0.35 + y) / (n * 1.35)))
            px[x, y] = lerp(top, bottom, t) + (255,)
    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (inset, inset, n - inset, n - inset), radius, fill=255
    )
    img.paste(grad, (0, 0), mask)

    d = ImageDraw.Draw(img)
    # Three entries: status dot + bar. Small sizes get chunkier shapes.
    small = size <= 24
    rows = (330, 512, 694) if not small else (310, 512, 714)
    bar_h = (96 if not small else 132) * scale
    dot_r = (58 if not small else 74) * scale
    dot_x = (300 if not small else 296) * scale
    bar_x = (404 if not small else 420) * scale
    ends = (764, 700, 764) if not small else (780, 700, 780)
    dots = ("#4ade80", "#fbbf24", "#4ade80")
    for cy, end, color in zip(rows, ends, dots):
        cy *= scale
        d.ellipse(
            (dot_x - dot_r, cy - dot_r, dot_x + dot_r, cy + dot_r), fill=hex_rgb(color)
        )
        d.rounded_rectangle(
            (bar_x, cy - bar_h / 2, end * scale, cy + bar_h / 2),
            bar_h / 2,
            fill=(255, 255, 255, 245),
        )
    return img.resize((size, size), Image.LANCZOS)


def dib(img):
    """32-bit BMP icon entry: BITMAPINFOHEADER + bottom-up BGRA + AND mask."""
    w, h = img.size
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = []
    data = img.tobytes()
    for y in reversed(range(h)):
        row = data[y * w * 4 : (y + 1) * w * 4]
        rows.append(
            b"".join(
                bytes((row[i + 2], row[i + 1], row[i], row[i + 3]))
                for i in range(0, len(row), 4)
            )
        )
    mask = bytes(((w + 31) // 32) * 4 * h)
    return header + b"".join(rows) + mask


def write_ico(path, images):
    # Small sizes as BMP (best compatibility), 256 as PNG (compact).
    entries = []
    for img in images:
        if img.width >= 256:
            buf = io.BytesIO()
            img.save(buf, "PNG", optimize=True)
            entries.append((img.width, buf.getvalue()))
        else:
            entries.append((img.width, dib(img)))
    out = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    for w, blob in entries:
        b = 0 if w >= 256 else w
        out += struct.pack("<BBBBHHII", b, b, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    path.write_bytes(out + b"".join(blob for _, blob in entries))


if __name__ == "__main__":
    sizes = [16, 20, 24, 32, 40, 48, 64, 256]
    write_ico(HERE / "icon.ico", [render(s) for s in sizes])
    render(512).save(HERE / "icon.png", optimize=True)
    print("ok")
