#!/usr/bin/env python3
"""Draws the app icon from the deck's web/public/icon.svg (three rounded lines on a dark square) as PNGs, with no
image library: the iOS icon (full bleed, iOS rounds the corners) and Android's launcher icons (rounded, as the SVG).
Run from apps/mobile: python3 scripts/make-icons.py"""
import struct, zlib, os

BG = (0x09, 0x0e, 0x12)
LINES = [((16, 40), (48, 40), (0x3c, 0x8e, 0xe0)), ((20, 30), (44, 30), (0x86, 0x8d, 0x95)), ((24, 20), (40, 20), (0x41, 0x49, 0x51))]
WIDTH = 4.0  # stroke width in the SVG's 64-unit box

def inside_rounded(x, y, r):
    cx = min(max(x, r), 64 - r); cy = min(max(y, r), 64 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r

def colour_at(x, y, corner):
    if corner and not inside_rounded(x, y, corner):
        return None
    for (x1, y1), (x2, _), c in LINES:
        px = min(max(x, x1), x2)
        if (x - px) ** 2 + (y - y1) ** 2 <= (WIDTH / 2) ** 2:
            return c
    return BG

def draw(size, corner, path, ss=4):
    rows = []
    for j in range(size):
        row = bytearray([0])
        for i in range(size):
            acc = [0, 0, 0, 0]
            for sj in range(ss):
                for si in range(ss):
                    x = (i + (si + 0.5) / ss) * 64 / size; y = (j + (sj + 0.5) / ss) * 64 / size
                    c = colour_at(x, y, corner)
                    if c:
                        acc[0] += c[0]; acc[1] += c[1]; acc[2] += c[2]; acc[3] += 255
            n = ss * ss; a = acc[3] / 255
            row += bytes([int(acc[0] / a) if a else 0, int(acc[1] / a) if a else 0, int(acc[2] / a) if a else 0, acc[3] // n])
        rows.append(bytes(row))
    def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "wb").write(png)

draw(1024, 0, "iosApp/iosApp/Assets.xcassets/AppIcon.appiconset/AppIcon-1024.png", ss=2)
for name, size in [("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)]:
    draw(size, 14, f"androidApp/src/main/res/mipmap-{name}/ic_launcher.png")
