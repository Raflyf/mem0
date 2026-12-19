"""Generates the 256x256 PNG-compressed Windows icon used by the MSI and shortcuts."""
import pathlib
import struct
import zlib

SIZE = 256


def inside_rounded(x, y, x0, y0, w, h, r):
    x1, y1 = x0 + w, y0 + h
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def render():
    raw = bytearray()
    bg = (15, 23, 42)
    ring = (56, 189, 248)
    eye = (125, 211, 252)
    eyes = [(76.0, 128.0, 20.0), (128.0, 128.0, 26.0), (180.0, 128.0, 20.0)]
    for y in range(SIZE):
        raw.append(0)  # PNG filter: None
        for x in range(SIZE):
            px, py = x + 0.5, y + 0.5
            if not inside_rounded(px, py, 8.0, 8.0, 240.0, 240.0, 56.0):
                raw.extend((0, 0, 0, 0))
                continue
            color = bg
            for cx, cy, r in eyes:
                d = ((px - cx) ** 2 + (py - cy) ** 2) ** 0.5
                if d <= r:
                    color = eye if d <= r - 7.0 else ring
            raw.extend((*color, 255))
    return bytes(raw)


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def png(width, height, raw_scanlines):
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw_scanlines, 9))
        + chunk(b"IEND", b"")
    )


def main():
    here = pathlib.Path(__file__).resolve().parent
    image = png(SIZE, SIZE, render())
    ico = struct.pack("<HHH", 0, 1, 1)
    ico += struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(image), 22)
    ico += image
    out = here / "mem0.ico"
    out.write_bytes(ico)
    (here / "mem0.png").write_bytes(image)
    print("wrote", out, len(ico), "bytes")


if __name__ == "__main__":
    main()
