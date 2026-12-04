"""Generate crisp 4x4 SSAA dark-obsidian Volti PNGs and compact multi-res ICO."""

from __future__ import annotations

import math
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "assets")


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else (hi if v > hi else v)


def smoothstep(edge0: float, edge1: float, x: float) -> float:
    t = clamp((x - edge0) / (edge1 - edge0))
    return t * t * (3.0 - 2.0 * t)


def sdf_squircle(px: float, py: float, half: float, r: float) -> float:
    qx = abs(px) - (half - r)
    qy = abs(py) - (half - r)
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def dist_seg(px: float, py: float, ax: float, ay: float, bx: float, by: float) -> float:
    vx, vy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    denom = vx * vx + vy * vy
    t = clamp((wx * vx + wy * vy) / denom) if denom > 0.0 else 0.0
    return math.hypot(wx - vx * t, wy - vy * t)


def blend_over(
    dr: float, dg: float, db: float, da: float,
    sr: float, sg: float, sb: float, sa: float,
) -> tuple[float, float, float, float]:
    oa = sa + da * (1.0 - sa)
    if oa <= 1e-6:
        return (0.0, 0.0, 0.0, 0.0)
    inv = 1.0 - sa
    return (
        (sr * sa + dr * da * inv) / oa,
        (sg * sa + dg * da * inv) / oa,
        (sb * sa + db * da * inv) / oa,
        oa,
    )


def sample_pixel(nx: float, ny: float, aa: float, v_r: float, dot_r: float) -> tuple[float, float, float, float]:
    half = 0.89
    corner_r = 0.22
    a = (-0.36, -0.34)
    b = (-0.04, 0.37)
    c = (0.21, -0.14)
    dot = (0.295, -0.395)

    d_box = sdf_squircle(nx, ny, half, corner_r)
    box_alpha = clamp(0.5 - d_box / aa)
    if box_alpha <= 0.0:
        return (0.0, 0.0, 0.0, 0.0)

    # Restrained deep charcoal-obsidian gradient (#181A20 top-left -> #0E0F14 bottom-right)
    diag = clamp((nx + ny + 1.8) / 3.6)
    r = 25.0 * (1.0 - diag) + 14.0 * diag
    g = 27.0 * (1.0 - diag) + 15.0 * diag
    bl = 33.0 * (1.0 - diag) + 20.0 * diag
    al = box_alpha

    # Whisper-subtle neutral top glass rim (zero gaudy blue halo)
    if -0.04 < d_box < 0.015:
        rim_width = max(0.011, aa * 1.1)
        rim_band = math.exp(-((d_box + rim_width * 0.5) / (rim_width * 0.45)) ** 2)
        top_weight = 0.03 + 0.12 * smoothstep(0.45, -0.95, ny)
        r, g, bl, al = blend_over(r, g, bl, al, 240.0, 243.0, 248.0, rim_band * top_weight * box_alpha)

    # Razor-crisp geometric off-white V
    dv = min(dist_seg(nx, ny, a[0], a[1], b[0], b[1]), dist_seg(nx, ny, b[0], b[1], c[0], c[1]))
    va = clamp(0.5 - (dv - v_r) / aa)
    if va > 0.0:
        r, g, bl, al = blend_over(r, g, bl, al, 243.0, 244.0, 246.0, va)

    # Restrained muted steel-blue floating dot (#8CA3BE with whisper subtle top sheen)
    dd = math.hypot(nx - dot[0], ny - dot[1])
    da = clamp(0.5 - (dd - dot_r) / aa)
    if da > 0.0:
        hi = clamp(1.0 - math.hypot(nx - (dot[0] - dot_r * 0.25), ny - (dot[1] - dot_r * 0.25)) / (dot_r * 1.45))
        dr = 132.0 + 18.0 * hi
        dg = 156.0 + 18.0 * hi
        db = 184.0 + 18.0 * hi
        r, g, bl, al = blend_over(r, g, bl, al, dr, dg, db, da)

    return (r * al, g * al, bl * al, al)  # premultiplied for SSAA filter accuracy


def render_icon_rgba(size: int) -> bytes:
    """Render an ultra-sharp 4x4 SSAA RGBA icon at `size`x`size`."""
    small_boost = 1.28 if size <= 24 else (1.12 if size <= 32 else 1.0)
    v_r = 0.052 * small_boost
    dot_r = 0.068 * small_boost
    aa = 0.70 / size
    ss = 4
    inv_ss = 1.0 / (ss * ss)
    offsets = [(i + 0.5) / ss - 0.5 for i in range(ss)]

    out = bytearray(size * size * 4)
    idx = 0
    for y in range(size):
        for x in range(size):
            # Fast bounding skip outside outer edge
            cx = (2.0 * (x + 0.5) / size) - 1.0
            cy = (2.0 * (y + 0.5) / size) - 1.0
            if sdf_squircle(cx, cy, 0.89, 0.22) > (3.0 / size):
                out[idx : idx + 4] = b"\x00\x00\x00\x00"
                idx += 4
                continue

            acc_r = acc_g = acc_b = acc_a = 0.0
            for oy in offsets:
                ny = (2.0 * (y + 0.5 + oy) / size) - 1.0
                for ox in offsets:
                    nx = (2.0 * (x + 0.5 + ox) / size) - 1.0
                    pr, pg, pb, pa = sample_pixel(nx, ny, aa, v_r, dot_r)
                    acc_r += pr
                    acc_g += pg
                    acc_b += pb
                    acc_a += pa

            a = acc_a * inv_ss
            if a <= 1e-5:
                out[idx : idx + 4] = b"\x00\x00\x00\x00"
            else:
                out[idx] = int(clamp((acc_r * inv_ss) / a, 0.0, 255.0) + 0.5)
                out[idx + 1] = int(clamp((acc_g * inv_ss) / a, 0.0, 255.0) + 0.5)
                out[idx + 2] = int(clamp((acc_b * inv_ss) / a, 0.0, 255.0) + 0.5)
                out[idx + 3] = int(clamp(a * 255.0, 0.0, 255.0) + 0.5)
            idx += 4
    return bytes(out)


def encode_png(width: int, height: int, rgba: bytes) -> bytes:
    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])

    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw), 9)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def write_ico(path: str, frames: list[tuple[int, bytes]]) -> None:
    count = len(frames)
    header = struct.pack("<HHH", 0, 1, count)
    offset = 6 + 16 * count
    entries = bytearray()
    blobs = bytearray()
    for size, png in frames:
        dim = 0 if size >= 256 else size
        entries.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png), offset))
        blobs.extend(png)
        offset += len(png)
    with open(path, "wb") as f:
        f.write(header)
        f.write(entries)
        f.write(blobs)


def main() -> None:
    os.makedirs(ASSETS, exist_ok=True)
    # Compact multi-resolution ICO frames (Windows crisp scaling without bloat)
    sizes = [16, 24, 32, 48, 256]
    frames: list[tuple[int, bytes]] = []
    png_256 = b""
    for sz in sizes:
        rgba = render_icon_rgba(sz)
        png = encode_png(sz, sz, rgba)
        frames.append((sz, png))
        if sz == 256:
            png_256 = png

    ico_path = os.path.join(ASSETS, "volti.ico")
    png_path = os.path.join(ASSETS, "volti-icon-256.png")
    write_ico(ico_path, frames)
    with open(png_path, "wb") as f:
        f.write(png_256)
    print(f"Generated {ico_path} ({os.path.getsize(ico_path)} B) and {png_path} ({len(png_256)} B)")


if __name__ == "__main__":
    main()
