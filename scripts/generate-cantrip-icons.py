#!/usr/bin/env python3
"""Generates Cantrip's macOS .icns app icon and menu bar template PNGs.

Uses pure Python stdlib (zlib + struct) + /usr/bin/iconutil. Zero external deps.
Geometry comes from Cantrip's geometric 8-block `C` mark on a 32x32 grid:
  (10,4), (16,4), (22,4), (4,10), (4,16), (10,24), (16,24), (22,24) [each 4x4]
(adjusted symmetrically to (x,y) on the 32x32 grid).
"""

from __future__ import annotations

import math
import shutil
import struct
import subprocess
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ICONS_DIR = ROOT / "assets/icons"

# Exact 8 blocks from archive/cantrip-v2 favicon.svg on 32x32 grid: (x, y, w, h)
C_BLOCKS = [
    (10, 4, 4, 4),
    (16, 4, 4, 4),
    (22, 4, 4, 4),
    (4, 10, 4, 4),
    (4, 16, 4, 4),
    (10, 24, 4, 4),
    (16, 24, 4, 4),
    (22, 24, 4, 4),
]

ICONSET_SPECS = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
]


def write_png(path: Path, width: int, height: int, rgba: bytearray) -> None:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        start = y * stride
        raw.extend(rgba[start : start + stride])

    compressed = zlib.compress(bytes(raw), level=9)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", compressed) + chunk(b"IEND", b"")
    path.write_bytes(png)


def rounded_rect_sdf(px: float, py: float, cx: float, cy: float, half: float, r: float) -> float:
    dx = abs(px - cx) - (half - r)
    dy = abs(py - cy) - (half - r)
    ax = max(dx, 0.0)
    ay = max(dy, 0.0)
    return math.hypot(ax, ay) + min(max(dx, dy), 0.0) - r


def squircle_sdf(px: float, py: float, cx: float, cy: float, half: float, power: float = 4.5) -> float:
    """Smooth continuous-corner superellipse SDF normalized to pixel units."""
    nx = abs(px - cx) / half
    ny = abs(py - cy) / half
    # p-norm gives Apple-like continuous curvature without sharp radius transitions
    dist_norm = (nx**power + ny**power) ** (1.0 / power) - 1.0
    return dist_norm * half


def render_app_icon(size: int) -> bytearray:
    buf = bytearray(size * size * 4)
    # Use 2x supersampling on large sizes, 4x on <= 128px for fast, crisp AA
    ss = 4 if size <= 128 else 2
    cx = size * 0.5
    cy = size * 0.5
    half_body = size * 0.415  # ~83% macOS icon grid
    # Center the 32x32 SVG content (bounding box x: 4..26 => center 15, y: 4..28 => center 16)
    mark_scale = (size * 0.48) / 24.0
    mark_cx = cx - 15.0 * mark_scale
    mark_cy = cy - 16.0 * mark_scale
    block_r = 0.45 * mark_scale

    # Colors
    top_r, top_g, top_b = 0x16, 0x19, 0x23
    bot_r, bot_g, bot_b = 0x0E, 0x10, 0x17
    rim_r, rim_g, rim_b = 0x2D, 0x34, 0x4A
    blk_top = (0x8F, 0xB4, 0xFF)
    blk_bot = (0x6B, 0x94, 0xF2)

    rim_width = max(1.0, size * 0.012)
    aa_px = 1.0

    for y in range(size):
        # Skip far outside bounding box quickly? No, loop checks squircle cleanly.
        t_bg = y / max(1, size - 1)
        bg_r = top_r + (bot_r - top_r) * t_bg
        bg_g = top_g + (bot_g - top_g) * t_bg
        bg_b = top_b + (bot_b - top_b) * t_bg

        for x in range(size):
            acc_r = acc_g = acc_b = acc_a = 0.0
            for sy in range(ss):
                py = y + (sy + 0.5) / ss
                for sx in range(ss):
                    px = x + (sx + 0.5) / ss
                    d_body = squircle_sdf(px, py, cx, cy, half_body)
                    cov_body = max(0.0, min(1.0, 0.5 - d_body / aa_px))
                    if cov_body <= 0.0:
                        continue

                    # Subtle rim highlight along inner edge
                    if -rim_width - 1.0 < d_body <= 0.5:
                        rim_blend = max(0.0, min(1.0, 1.0 - abs(d_body + rim_width * 0.5) / (rim_width * 0.65)))
                        sr = bg_r * (1.0 - 0.85 * rim_blend) + rim_r * (0.85 * rim_blend)
                        sg = bg_g * (1.0 - 0.85 * rim_blend) + rim_g * (0.85 * rim_blend)
                        sb = bg_b * (1.0 - 0.85 * rim_blend) + rim_b * (0.85 * rim_blend)
                    else:
                        sr, sg, sb = bg_r, bg_g, bg_b

                    # Check 8 Cantrip blocks
                    blk_cov = 0.0
                    blk_t = 0.5
                    for bx, by, bw, bh in C_BLOCKS:
                        bcx = mark_cx + (bx + bw * 0.5) * mark_scale
                        bcy = mark_cy + (by + bh * 0.5) * mark_scale
                        bhalf = (bw * 0.5) * mark_scale
                        d_blk = rounded_rect_sdf(px, py, bcx, bcy, bhalf, block_r)
                        c = max(0.0, min(1.0, 0.5 - d_blk / aa_px))
                        if c > blk_cov:
                            blk_cov = c
                            blk_t = max(0.0, min(1.0, (py - (bcy - bhalf)) / max(1e-6, 2.0 * bhalf)))

                    if blk_cov > 0.0:
                        fr = blk_top[0] + (blk_bot[0] - blk_top[0]) * blk_t
                        fg = blk_top[1] + (blk_bot[1] - blk_top[1]) * blk_t
                        fb = blk_top[2] + (blk_bot[2] - blk_top[2]) * blk_t
                        sr = sr * (1.0 - blk_cov) + fr * blk_cov
                        sg = sg * (1.0 - blk_cov) + fg * blk_cov
                        sb = sb * (1.0 - blk_cov) + fb * blk_cov

                    acc_r += sr * cov_body
                    acc_g += sg * cov_body
                    acc_b += sb * cov_body
                    acc_a += cov_body

            inv = 1.0 / (ss * ss)
            a_avg = acc_a * inv
            idx = (y * size + x) * 4
            if a_avg > 1e-4:
                buf[idx] = max(0, min(255, int(round(acc_r * inv / a_avg))))
                buf[idx + 1] = max(0, min(255, int(round(acc_g * inv / a_avg))))
                buf[idx + 2] = max(0, min(255, int(round(acc_b * inv / a_avg))))
                buf[idx + 3] = max(0, min(255, int(round(a_avg * 255.0))))
    return buf


def render_menubar_icon(recording: bool) -> bytearray:
    """36x36 monochrome template RGBA PNG (#000000 with AA alpha)."""
    size = 36
    ss = 4
    buf = bytearray(size * size * 4)
    # Mark bounding box in SVG is x:[4..26] (w=22, center=15), y:[4..28] (h=24, center=16)
    scale = 26.0 / 24.0
    ox = size * 0.5 - 15.0 * scale
    oy = size * 0.5 - 16.0 * scale
    block_r = 0.45 * scale
    dot_cx = ox + 17.0 * scale
    dot_cy = oy + 16.0 * scale
    dot_r = 3.2 * scale

    for y in range(size):
        for x in range(size):
            cov_sum = 0.0
            for sy in range(ss):
                py = y + (sy + 0.5) / ss
                for sx in range(ss):
                    px = x + (sx + 0.5) / ss
                    cmax = 0.0
                    for bx, by, bw, bh in C_BLOCKS:
                        bcx = ox + (bx + bw * 0.5) * scale
                        bcy = oy + (by + bh * 0.5) * scale
                        bhalf = (bw * 0.5) * scale
                        d = rounded_rect_sdf(px, py, bcx, bcy, bhalf, block_r)
                        c = max(0.0, min(1.0, 0.5 - d))
                        if c > cmax:
                            cmax = c
                    if recording:
                        d_dot = math.hypot(px - dot_cx, py - dot_cy) - dot_r
                        c_dot = max(0.0, min(1.0, 0.5 - d_dot))
                        if c_dot > cmax:
                            cmax = c_dot
                    cov_sum += cmax
            alpha = cov_sum / (ss * ss)
            idx = (y * size + x) * 4
            buf[idx] = 0
            buf[idx + 1] = 0
            buf[idx + 2] = 0
            buf[idx + 3] = max(0, min(255, int(round(alpha * 255.0))))
    return buf


def main() -> None:
    ICONS_DIR.mkdir(parents=True, exist_ok=True)
    write_png(ICONS_DIR / "cantrip-menubar-idle@2x.png", 36, 36, render_menubar_icon(False))
    write_png(ICONS_DIR / "cantrip-menubar-recording@2x.png", 36, 36, render_menubar_icon(True))

    iconset = ROOT / "target/cantrip.iconset"
    if iconset.exists():
        shutil.rmtree(iconset)
    iconset.mkdir(parents=True, exist_ok=True)

    rendered_cache: dict[int, bytearray] = {}
    for fname, px in ICONSET_SPECS:
        if px not in rendered_cache:
            rendered_cache[px] = render_app_icon(px)
        write_png(iconset / fname, px, px, rendered_cache[px])

    preview = ROOT / "target/cantrip-icon-preview.png"
    write_png(preview, 256, 256, rendered_cache[256])

    icns_out = ICONS_DIR / "cantrip-app.icns"
    subprocess.run(
        ["/usr/bin/iconutil", "-c", "icns", str(iconset), "-o", str(icns_out)],
        check=True,
    )
    print(f"Generated {icns_out} ({icns_out.stat().st_size} bytes)")
    print(f"Generated {ICONS_DIR / 'cantrip-menubar-idle@2x.png'}")
    print(f"Generated {ICONS_DIR / 'cantrip-menubar-recording@2x.png'}")
    print(f"Preview at {preview}")


if __name__ == "__main__":
    main()
