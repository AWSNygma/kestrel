#!/usr/bin/env python3
"""Render the Kestrel app icon (1024x1024 PNG) with no third-party libraries."""
import math, struct, sys, zlib

N = 1024
out = sys.argv[1] if len(sys.argv) > 1 else "assets/icon_1024.png"

def clamp(x, a=0.0, b=1.0):
    return max(a, min(b, x))

def rounded_rect_sd(x, y, cx, cy, hw, hh, r):
    qx, qy = abs(x - cx) - hw + r, abs(y - cy) - hh + r
    return math.hypot(max(qx, 0), max(qy, 0)) + min(max(qx, qy), 0) - r

def seg_dist(px, py, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    t = clamp(((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy))
    return math.hypot(px - ax - t * dx, py - ay - t * dy)

# A rising-and-falling activity line across the icon.
pts = [(170, 690), (300, 640), (390, 700), (480, 470), (560, 560), (650, 330), (740, 450), (850, 380)]
bars = [(250, 760, 70), (370, 760, 130), (490, 760, 210), (610, 760, 160), (730, 760, 260)]

rows = []
for y in range(N):
    row = bytearray([0])
    for x in range(N):
        sd = rounded_rect_sd(x + 0.5, y + 0.5, 512, 512, 412, 412, 185)
        a_bg = clamp(0.5 - sd)
        if a_bg <= 0:
            row += b"\x00\x00\x00\x00"
            continue
        t = y / N
        r, g, b = 22 + 14 * (1 - t), 30 + 22 * (1 - t), 46 + 40 * (1 - t)
        # Bars (subtle)
        for bx, base, h in bars:
            if bx - 34 <= x <= bx + 34 and base - h <= y <= base:
                r, g, b = r * 0.6 + 60 * 0.4, g * 0.6 + 90 * 0.4, b * 0.6 + 130 * 0.4
        # Line with glow
        d = min(seg_dist(x, y, *pts[i], *pts[i + 1]) for i in range(len(pts) - 1))
        glow = clamp(1 - d / 60) ** 2 * 0.35
        core = clamp(1 - (d - 16) / 2.5)
        lr, lg, lb = 90, 200, 255
        r, g, b = r + (lr - r) * glow, g + (lg - g) * glow, b + (lb - b) * glow
        r, g, b = r + (lr - r) * core, g + (lg - g) * core, b + (lb - b) * core
        # End dot
        dd = math.hypot(x - pts[-1][0], y - pts[-1][1])
        dot = clamp(1 - (dd - 34) / 2.5)
        r, g, b = r + (255 - r) * dot, g + (220 - g) * dot, b + (120 - b) * dot
        row += bytes([int(clamp(r, 0, 255)), int(clamp(g, 0, 255)), int(clamp(b, 0, 255)), int(a_bg * 255)])
    rows.append(bytes(row))

def chunk(tag, data):
    c = struct.pack(">I", len(data)) + tag + data
    return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")
open(out, "wb").write(png)
print("wrote", out)
