"""Generates the branded MSI dialog artwork (493 px wide bitmaps).

Run from packaging/assets: python make_installer_art.py
Outputs 24-bit BMPs into packaging/wix/assets/.
"""
import pathlib
import sys

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError as exc:  # pragma: no cover
    raise SystemExit("Pillow is required: pip install pillow") from exc

SCALE = 2
W, H = 493, 360
PANEL_W = 166
INK = (11, 15, 13)
INK_BOTTOM = (19, 28, 21)
CREAM = (245, 242, 232)
CREAM_EDGE = (236, 231, 217)
LIME = (214, 255, 107)
LIME_DIM = (132, 158, 74)
MINT = (110, 231, 168)
FAINT = (88, 99, 92)
TEXT = (233, 230, 219)
GRID = (39, 49, 41)
RULE = (221, 215, 200)

FONT_DIR = pathlib.Path(r"C:\Windows\Fonts")
HERE = pathlib.Path(__file__).resolve().parent
OUT_DIR = HERE.parent / "wix" / "assets"


def font(name, size):
    for candidate in (name, "segoeui.ttf", "arial.ttf"):
        p = FONT_DIR / candidate
        if p.exists():
            try:
                return ImageFont.truetype(str(p), int(size * SCALE))
            except OSError:
                continue
    return ImageFont.load_default()


def draw_tracked(draw, xy, text, fnt, fill, tracking=1.0):
    x, y = xy
    for ch in text:
        draw.text((x, y), ch, font=fnt, fill=fill)
        bbox = draw.textbbox((0, 0), ch, font=fnt)
        x += (bbox[2] - bbox[0]) + tracking * SCALE
    return x


def draw_eye(draw, cx, cy, r, ring, iris):
    # all coordinates are in final-pixel units; SCALE is applied here
    s = SCALE
    cx, cy, r = cx * s, cy * s, r * s
    draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=ring)
    inner = r * 0.68
    draw.ellipse((cx - inner, cy - inner, cx + inner, cy + inner), fill=(8, 12, 9))
    iris_r = r * 0.45
    draw.ellipse((cx - iris_r, cy - iris_r, cx + iris_r, cy + iris_r), fill=iris)
    pupil = iris_r * 0.46
    draw.ellipse((cx - pupil, cy - pupil, cx + pupil, cy + pupil), fill=(8, 12, 9))
    hx, hy, hr = cx - iris_r * 0.36, cy - iris_r * 0.42, iris_r * 0.24
    draw.ellipse((hx - hr, hy - hr, hx + hr, hy + hr), fill=(255, 255, 255))


def base_canvas(height, step=1, steps=3):
    w, h = W * SCALE, height * SCALE
    img = Image.new("RGB", (w, h), CREAM)
    draw = ImageDraw.Draw(img)

    # Vertical gradient on the left brand panel.
    for y in range(h):
        t = y / max(1, h - 1)
        col = tuple(int(INK[i] + (INK_BOTTOM[i] - INK[i]) * t) for i in range(3))
        draw.line([(0, y), (PANEL_W * SCALE, y)], fill=col)

    # Subtle technical grid on the dark panel.
    grid = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    gd = ImageDraw.Draw(grid)
    for gx in range(0, PANEL_W * SCALE, 16 * SCALE):
        gd.line([(gx, 0), (gx, h)], fill=(*GRID, 90), width=1)
    for gy in range(0, h, 16 * SCALE):
        gd.line([(0, gy), (PANEL_W * SCALE, gy)], fill=(*GRID, 90), width=1)
    img = Image.alpha_composite(img.convert("RGBA"), grid).convert("RGB")
    draw = ImageDraw.Draw(img)

    # Divider line between the carbon panel and the warm paper area.
    draw.line(
        [(PANEL_W * SCALE, 0), (PANEL_W * SCALE, h)],
        fill=(*LIME_DIM,),
        width=SCALE,
    )

    # Paper gradient on the right side.
    for x in range(PANEL_W * SCALE, w):
        t = (x - PANEL_W * SCALE) / max(1, w - PANEL_W * SCALE)
        col = tuple(int(CREAM[i] + (CREAM_EDGE[i] - CREAM[i]) * t) for i in range(3))
        draw.line([(x, 0), (x, h)], fill=col)

    # Three-eye mark + wordmark in the brand panel.
    cx = PANEL_W / 2.0
    cy = min(height * 0.34, 116.0)
    draw_eye(draw, cx - 35, cy + 5, 15.0, LIME_DIM, LIME)
    draw_eye(draw, cx, cy - 4, 21.0, LIME, LIME)
    draw_eye(draw, cx + 35, cy + 5, 15.0, LIME_DIM, MINT)

    f_word = font("bahnschrift.ttf", 28)
    f_tag = font("consola.ttf", 9)
    f_small = font("consola.ttf", 7)
    word = "MEM0"
    bbox = draw.textbbox((0, 0), word, font=f_word)
    tw = bbox[2] - bbox[0]
    draw.text((cx * SCALE - tw / 2, (cy + 46) * SCALE), word, font=f_word, fill=TEXT)
    tag = "MONITOR"
    f_tag2 = font("consola.ttf", 11)
    tb = draw.textbbox((0, 0), tag, font=f_tag2)
    tag_w = sum(
        (draw.textbbox((0, 0), ch, font=f_tag2)[2] - draw.textbbox((0, 0), ch, font=f_tag2)[0])
        + 3 * SCALE
        for ch in tag
    )
    draw_tracked(
        draw,
        ((cx * SCALE) - tag_w / 2, (cy + 88) * SCALE),
        tag,
        f_tag2,
        LIME_DIM,
        tracking=3.0,
    )

    # Panel footer labels.
    draw.line(
        [(24 * SCALE, (height - 64) * SCALE), ((PANEL_W - 24) * SCALE, (height - 64) * SCALE)],
        fill=(49, 63, 51),
        width=SCALE,
    )
    draw_tracked(
        draw,
        (24 * SCALE, (height - 52) * SCALE),
        "SELF-HOSTED",
        f_tag,
        (139, 151, 141),
        tracking=1.2,
    )
    draw_tracked(
        draw,
        (24 * SCALE, (height - 38) * SCALE),
        "OPEN SOURCE / MIT",
        f_small,
        (88, 99, 92),
        tracking=1.0,
    )

    # Decorative rings on the paper side (top-right corner).
    ring = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    rd = ImageDraw.Draw(ring)
    arc_cx, arc_cy = (W + 22) * SCALE, (60) * SCALE
    for radius, alpha, width_px in ((120, 30, 1), (86, 46, 1), (48, 58, 2)):
        rr = radius * SCALE
        rd.ellipse(
            (arc_cx - rr, arc_cy - rr, arc_cx + rr, arc_cy + rr),
            outline=(*LIME_DIM, alpha),
            width=width_px * SCALE,
        )
    img = Image.alpha_composite(img.convert("RGBA"), ring).convert("RGB")
    draw = ImageDraw.Draw(img)

    # Step indicator bars at the top right.
    if steps > 0:
        bar_w, gap = 14, 5
        total = steps * bar_w + (steps - 1) * gap
        start_x = (W - 26 - total) * SCALE
        y0 = 24 * SCALE
        for i in range(steps):
            x0 = start_x + i * (bar_w + gap) * SCALE
            color = LIME_DIM if i + 1 == step else (216, 210, 195)
            if i + 1 < step:
                color = (182, 174, 154)
            draw.rounded_rectangle(
                (x0, y0, x0 + bar_w * SCALE, y0 + 3 * SCALE),
                radius=2 * SCALE,
                fill=color,
            )

    return img


def finish(img, name, height):
    out = img.resize((W, height), Image.LANCZOS)
    path = OUT_DIR / name
    out.save(path, format="BMP")
    # Save a preview PNG next to the temp folder for visual checks.
    preview_dir = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else None
    if preview_dir:
        preview_dir.mkdir(parents=True, exist_ok=True)
        out.save(preview_dir / name.replace(".bmp", ".png"))
    print("wrote", path, path.stat().st_size, "bytes")


def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    finish(base_canvas(360, step=1, steps=3), "welcome_bg.bmp", 360)
    finish(base_canvas(360, step=2, steps=3), "progress_bg.bmp", 360)
    finish(base_canvas(360, step=3, steps=3), "finish_bg.bmp", 360)
    finish(base_canvas(360, step=1, steps=1), "maintenance_bg.bmp", 360)
    finish(base_canvas(312, step=1, steps=3), "dialog_bg.bmp", 312)

    # Header banner used by the shared error/fatal dialogs (493x58).
    w, h = 493 * SCALE, 58 * SCALE
    banner = Image.new("RGB", (w, h), INK)
    draw = ImageDraw.Draw(banner)
    for y in range(h):
        t = y / max(1, h - 1)
        col = tuple(int(INK[i] + (INK_BOTTOM[i] - INK[i]) * t) for i in range(3))
        draw.line([(0, y), (w, y)], fill=col)
    for gx in range(0, w, 18 * SCALE):
        draw.line([(gx, 0), (gx, h)], fill=(27, 36, 30), width=1)
    draw_eye(draw, 36, 28, 11.5, LIME_DIM, LIME)
    draw_eye(draw, 50, 24.5, 15.5, LIME, LIME)
    draw_eye(draw, 64, 28, 11.5, LIME_DIM, MINT)
    f_logo = font("bahnschrift.ttf", 21)
    draw.text((88 * SCALE, 14 * SCALE), "MEM0", font=f_logo, fill=TEXT)
    draw_tracked(draw, (155 * SCALE, 24 * SCALE), "MONITOR / SETUP", font("consola.ttf", 9), LIME_DIM, 1.5)
    banner = banner.resize((493, 58), Image.LANCZOS)
    path = OUT_DIR / "banner.bmp"
    banner.save(path, format="BMP")
    if len(sys.argv) > 1:
        banner.save(pathlib.Path(sys.argv[1]) / "banner.png")
    print("wrote", path, path.stat().st_size, "bytes")


if __name__ == "__main__":
    main()
