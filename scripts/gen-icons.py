"""Generate ultra-crisp multi-resolution RGBA ICO and transparent PNG icons for Volti."""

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
    # Smooth Windows 11 rounded-square SDF in normalized [-1, 1] space
    qx = abs(px) - (half - r)
    qy = abs(py) - (half - r)
    out = math.hypot(max(qx, 0.0), max(qy, 0.0))
    ins = min(max(qx, qy), 0.0)
    return out + ins - r


def dist_seg(px: float, py: float, ax: float, ay: float, bx: float, by: float) -> float:
    vx = bx - ax
    vy = by - ay
    wx = px - ax
    wy = py - ay
    denom = vx * vx + vy * vy
    t = clamp((wx * vx + wy * vy) / denom) if denom > 0.0 else 0.0
    dx = wx - vx * t
    dy = wy - vy * t
    return math.hypot(dx, dy)


def blend_over(
    dst_r: float,
    dst_g: float,
    dst_b: float,
    dst_a: float,
    src_r: float,
    src_g: float,
    src_b: float,
    src_a: float,
) -> tuple[float, float, float, float]:
    out_a = src_a + dst_a * (1.0 - src_a)
    if out_a <= 1e-6:
        return (0.0, 0.0, 0.0, 0.0)
    out_r = (src_r * src_a + dst_r * dst_a * (1.0 - src_a)) / out_a
    out_g = (src_g * src_a + dst_g * dst_a * (1.0 - src_a)) / out_a
    out_b = (src_b * src_a + dst_b * dst_a * (1.0 - src_a)) / out_a
    return (out_r, out_g, out_b, out_a)


def render_icon_rgba(size: int) -> bytes:
    """Render an RGBA bitmap in pure analytical vector precision at `size`x`size`."""
    # Optical stroke compensation so 16x16 & 24x24 remain crisp & legible
    small_boost = 1.28 if size <= 24 else (1.12 if size <= 32 else 1.0)
    half = 0.89
    corner_r = 0.23
    aa = 1.65 / size

    # Normalized [-1, 1] coordinates matching the user's sleek A2/A3 V• proportions
    a = (-0.36, -0.34)
    b = (-0.04, 0.37)
    c = (0.21, -0.14)
    dot = (0.295, -0.395)

    v_radius = 0.052 * small_boost
    dot_radius = 0.068 * small_boost

    out = bytearray(size * size * 4)
    idx = 0
    for y in range(size):
        ny = (2.0 * (y + 0.5) / size) - 1.0
        for x in range(size):
            nx = (2.0 * (x + 0.5) / size) - 1.0

            d_box = sdf_squircle(nx, ny, half, corner_r)
            box_alpha = clamp(0.5 - d_box / aa)

            if box_alpha <= 0.0:
                out[idx : idx + 4] = b"\x00\x00\x00\x00"
                idx += 4
                continue

            # Dark frosted obsidian glass fill with cool diagonal translucency feel
            diag = clamp((nx + ny + 1.8) / 3.6)
            sheen_dist = math.hypot((nx * 0.72), (ny + 0.62) * 1.15)
            sheen = math.exp(-sheen_dist * sheen_dist * 2.4)

            base_r = 34.0 * (1.0 - diag) + 17.0 * diag + 24.0 * sheen
            base_g = 39.0 * (1.0 - diag) + 20.0 * diag + 31.0 * sheen
            base_b = 54.0 * (1.0 - diag) + 28.0 * diag + 46.0 * sheen
            r, g, bl, al = base_r, base_g, base_b, box_alpha * 0.96

            # Delicate specular glass rim highlight (stronger along top edge)
            if abs(d_box) < 0.055:
                rim_band = math.exp(-((d_box + 0.011) / 0.012) ** 2)
                top_weight = 0.10 + 0.24 * smoothstep(0.6, -0.9, ny)
                r, g, bl, al = blend_over(r, g, bl, al, 225.0, 236.0, 255.0, rim_band * top_weight * box_alpha)

            # Geometric V mark
            dv = min(dist_seg(nx, ny, a[0], a[1], b[0], b[1]), dist_seg(nx, ny, b[0], b[1], c[0], c[1]))
            va = clamp(0.5 - (dv - v_radius) / aa)
            if va > 0.0:
                v_grad = clamp((ny + 0.45) / 0.95)
                vr = 252.0 * (1.0 - v_grad) + 225.0 * v_grad
                vg = 253.0 * (1.0 - v_grad) + 232.0 * v_grad
                vb = 255.0 * (1.0 - v_grad) + 244.0 * v_grad
                r, g, bl, al = blend_over(r, g, bl, al, vr, vg, vb, va)

            # Mist-blue floating dot above V's right tip
            dd = math.hypot(nx - dot[0], ny - dot[1])
            da = clamp(0.5 - (dd - dot_radius) / aa)
            if da > 0.0:
                hi = clamp(1.0 - math.hypot(nx - (dot[0] - 0.025), ny - (dot[1] - 0.025)) / (dot_radius * 1.4))
                dr = 132.0 + 52.0 * hi
                dg = 168.0 + 46.0 * hi
                db = 212.0 + 34.0 * hi
                r, g, bl, al = blend_over(r, g, bl, al, dr, dg, db, da)

            out[idx] = int(clamp(r, 0.0, 255.0) + 0.5)
            out[idx + 1] = int(clamp(g, 0.0, 255.0) + 0.5)
            out[idx + 2] = int(clamp(bl, 0.0, 255.0) + 0.5)
            out[idx + 3] = int(clamp(al * 255.0, 0.0, 255.0) + 0.5)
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
    sizes = [16, 24, 32, 48, 64, 128, 256]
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
