"""Generate the ProxySwitch application icon.

Usage:
    python scripts/generate_icon.py

Requires Pillow. The generated assets/app.ico is checked in, so running this
script is optional and only needed when changing the artwork.
"""

from pathlib import Path

from PIL import Image, ImageDraw


ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
SIZE = 1024


def rounded_mask(size: int, radius: int) -> Image.Image:
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=255)
    return mask


def make_icon() -> Image.Image:
    # A soft indigo gradient gives the icon depth while remaining legible at 16 px.
    base = Image.new("RGB", (SIZE, SIZE))
    pixels = base.load()
    start = (99, 102, 241)       # indigo-500
    end = (55, 48, 163)          # indigo-800
    for y in range(SIZE):
        for x in range(SIZE):
            t = (x + y) / (2 * (SIZE - 1))
            pixels[x, y] = tuple(
                round(start[channel] * (1 - t) + end[channel] * t) for channel in range(3)
            )

    # Subtle top-left glow.
    glow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((-360, -500, 820, 540), fill=(255, 255, 255, 34))
    base = Image.alpha_composite(base.convert("RGBA"), glow)

    # Two opposing arrows: the familiar "switch" motif.
    draw = ImageDraw.Draw(base)
    white = (255, 255, 255, 255)
    stroke = 96
    left, right = 238, 786
    top_y, bottom_y = 394, 630
    head = 142

    # Top arrow, pointing right.
    draw.line((left, top_y, right - 18, top_y), fill=white, width=stroke)
    draw.line((right - head, top_y - head, right, top_y), fill=white, width=stroke)
    draw.line((right - head, top_y + head, right, top_y), fill=white, width=stroke)
    # Bottom arrow, pointing left.
    draw.line((right, bottom_y, left + 18, bottom_y), fill=white, width=stroke)
    draw.line((left + head, bottom_y - head, left, bottom_y), fill=white, width=stroke)
    draw.line((left + head, bottom_y + head, left, bottom_y), fill=white, width=stroke)

    # Round the joins and caps so the arrows stay smooth when downsampled.
    for cx, cy in (
        (left, top_y),
        (right, bottom_y),
        (right - head, top_y - head),
        (right - head, top_y + head),
        (left + head, bottom_y - head),
        (left + head, bottom_y + head),
    ):
        r = stroke / 2
        draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=white)
    draw.ellipse((right - 48, top_y - 48, right + 48, top_y + 48), fill=white)
    draw.ellipse((left - 48, bottom_y - 48, left + 48, bottom_y + 48), fill=white)

    icon = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    icon.paste(base, mask=rounded_mask(SIZE, 220))
    return icon


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)
    icon = make_icon()
    icon.save(ASSETS / "app.png")
    icon.save(
        ASSETS / "app.ico",
        format="ICO",
        sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    print(f"wrote {ASSETS / 'app.ico'}")


if __name__ == "__main__":
    main()
