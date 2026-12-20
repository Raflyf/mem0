"""Builds the multi-resolution Windows icon and PNG mark for Mem0 Monitor.

Pure standard library so it can be regenerated anywhere Python 3 runs.
Render sizes: 16, 20, 24, 32, 40, 48, 64, 128, 256 px.
"""
import pathlib
import struct
import zlib

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
SS = 4  # supersampling factor for analytic shapes

BG_TOP = (10, 14, 12)
BG_BOTTOM = (19, 27, 20)
BORDER = (48, 68, 47)
LIME = (214, 255, 107)
MINT = (110, 231, 168)
DIM = (132, 158, 74)
LENS = (9, 13, 10)


def clamp(v, lo, hi):
    return lo if v < lo else hi if v > hi else v


def smooth(edge0, edge1, x):
    t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def rounded_rect_sdf(x, y, cx, cy, hw, hh, r):
    dx = abs(x - cx) - (hw - r)
    dy = abs(y - cy) - (hh - r)
    ox = max(dx, 0.0)
    oy = max(dy, 0.0)
    return (ox * ox + oy * oy) ** 0.5 + min(max(dx, dy), 0.0) - r


def blend(dst, src, a):
    if a <= 0.0:
        return dst
    if a >= 1.0:
        return src
    return (
        dst[0] + (src[0] - dst[0]) * a,
        dst[1] + (src[1] - dst[1]) * a,
        dst[2] + (src[2] - dst[2]) * a,
    )


EYES = [
    (0.270, 0.535, 0.158, DIM, LIME),
    (0.500, 0.480, 0.208, LIME, LIME),
    (0.730, 0.535, 0.158, DIM, MINT),
]


def render(size):
    """Returns RGBA bytes for one square icon size."""
    out = bytearray(size * size * 4)
    n = size * SS
    inv = 1.0 / n
    aa = 1.35 * inv  # edge softness in normalized units
    rows = [[(0.0, 0.0, 0.0, 0.0)] * n for _ in range(n)]

    for py in range(n):
        y = (py + 0.5) * inv
        for px in range(n):
            x = (px + 0.5) * inv
            # rounded square plate
            d_plate = rounded_rect_sdf(x, y, 0.5, 0.5, 0.445, 0.445, 0.205)
            plate_cov = 1.0 - smooth(-aa, aa, d_plate)
            if plate_cov <= 0.0:
                continue
            t = (y - 0.055) / 0.89
            bg = (
                BG_TOP[0] + (BG_BOTTOM[0] - BG_TOP[0]) * t,
                BG_TOP[1] + (BG_BOTTOM[1] - BG_TOP[1]) * t,
                BG_TOP[2] + (BG_BOTTOM[2] - BG_TOP[2]) * t,
            )
            # faint lime glow behind the three lenses
            glow = max(0.0, 1.0 - ((x - 0.5) ** 2 + (y - 0.5) ** 2) ** 0.5 / 0.52)
            glow = glow * glow * 0.075
            col = (
                bg[0] + (LIME[0] - bg[0]) * glow,
                bg[1] + (LIME[1] - bg[1]) * glow,
                bg[2] + (LIME[2] - bg[2]) * glow,
            )
            # hairline inner border
            d_inner = abs(d_plate + 0.028) - 0.012
            border_cov = (1.0 - smooth(-aa, aa, d_inner)) * plate_cov
            col = blend(col, BORDER, border_cov * 0.9)
            # three-eye instrument mark
            for idx, (cx, cy, r, ring, iris) in enumerate(EYES):
                d = ((x - cx) ** 2 + (y - cy) ** 2) ** 0.5
                if d > r + aa:
                    continue
                # soft halo
                halo = max(0.0, 1.0 - (d - r) / 0.10)
                if d > r:
                    col = blend(col, ring, halo * halo * 0.16)
                    continue
                # lens body
                lens_cov = 1.0 - smooth(r - aa, r + aa, d)
                col = blend(col, ring, lens_cov)
                inner_r = r - 0.050
                inner_cov = 1.0 - smooth(inner_r - aa, inner_r + aa, d)
                col = blend(col, LENS, inner_cov)
                # iris disc
                iris_r = r * 0.44
                iris_cov = 1.0 - smooth(iris_r - aa, iris_r + aa, d)
                col = blend(col, iris, iris_cov * 0.95)
                # dark pupil
                pupil_r = iris_r * 0.46
                pupil_cov = 1.0 - smooth(pupil_r - aa, pupil_r + aa, d)
                col = blend(col, LENS, pupil_cov)
                # highlight
                hx, hy = cx - iris_r * 0.38, cy - iris_r * 0.42
                hd = ((x - hx) ** 2 + (y - hy) ** 2) ** 0.5
                hcov = 1.0 - smooth(iris_r * 0.24 - aa, iris_r * 0.24 + aa, hd)
                col = blend(col, (255, 255, 255), hcov * 0.85)
            rows[py][px] = (col[0], col[1], col[2], plate_cov)

    # box-filter downsample
    inv_ss2 = 1.0 / (SS * SS)
    for y in range(size):
        for x in range(size):
            r = g = b = a = 0.0
            for sy in range(SS):
                row = rows[y * SS + sy]
                for sx in range(SS):
                    pr, pg, pb, pa = row[x * SS + sx]
                    # premultiply to keep edges clean
                    r += pr * pa
                    g += pg * pa
                    b += pb * pa
                    a += pa
            a *= inv_ss2
            idx = (y * size + x) * 4
            if a > 0.0001:
                out[idx] = int(clamp(r * inv_ss2 / a + 0.5, 0, 255))
                out[idx + 1] = int(clamp(g * inv_ss2 / a + 0.5, 0, 255))
                out[idx + 2] = int(clamp(b * inv_ss2 / a + 0.5, 0, 255))
            out[idx + 3] = int(clamp(a * 255.0 + 0.5, 0, 255))
    return bytes(out)


def png_chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def encode_png(size, rgba):
    raw = bytearray()
    stride = size * 4
    for y in range(size):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + png_chunk(b"IEND", b"")
    )


def dib_entry(size, rgba):
    """32-bit BGRA DIB with XOR bitmap + AND mask for classic ICO readers."""
    header = struct.pack(
        "<IIIHHIIIIII",
        40,
        size,
        size * 2,
        1,
        32,
        0,  # BI_RGB
        size * size * 4,
        2835,
        2835,
        0,
        0,
    )
    xor = bytearray()
    for y in range(size - 1, -1, -1):
        row = rgba[y * size * 4 : (y + 1) * size * 4]
        for x in range(size):
            r, g, b, a = row[x * 4 : x * 4 + 4]
            xor.extend((b, g, r, a))
    mask_row = ((size + 31) // 32) * 4
    and_mask = b"\x00" * (mask_row * size)
    return header + bytes(xor) + and_mask


def build_ico(images):
    count = len(images)
    header = struct.pack("<HHH", 0, 1, count)
    offset = 6 + 16 * count
    entries = bytearray()
    payload = bytearray()
    for size, rgba in images:
        if size >= 256:
            blob = encode_png(size, rgba)
        else:
            blob = dib_entry(size, rgba)
        dim = 0 if size >= 256 else size
        entries.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset))
        payload.extend(blob)
        offset += len(blob)
    return header + bytes(entries) + bytes(payload)


def main():
    here = pathlib.Path(__file__).resolve().parent
    rendered = [(s, render(s)) for s in SIZES]
    ico = build_ico(rendered)
    (here / "mem0.ico").write_bytes(ico)
    big = dict(rendered)[256]
    (here / "mem0.png").write_bytes(encode_png(256, big))
    print(f"wrote {here / 'mem0.ico'} ({len(ico)} bytes, {len(SIZES)} sizes)")
    print(f"wrote {here / 'mem0.png'}")


if __name__ == "__main__":
    main()
