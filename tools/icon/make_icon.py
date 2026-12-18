"""Draws BoardIt's app icon in the family style of ClipIt, PixelIt and BoxIt: a rounded square
with a diagonal gradient and a white pixel glyph, here a chip with pins (a board).

    python tools/icon/make_icon.py app/src-tauri/icons/app-icon.png
    cd app && npx tauri icon src-tauri/icons/app-icon.png   # then delete icons/android, icons/ios
    python tools/icon/make_icon.py --installer app/src-tauri/installer
"""

import sys

from PIL import Image, ImageDraw

SIZE = 1024
# Raspberry red, light at the top left.
TOP, BOTTOM = (236, 72, 112), (170, 22, 76)

# The glyph on a 7×7 grid: a chip with pins on all four sides and a dot in the middle.
GLYPH = [
    ".X.X.X.",
    "XXXXXXX",
    ".X...X.",
    "XX.X.XX",
    ".X...X.",
    "XXXXXXX",
    ".X.X.X.",
]


def draw(size: int = SIZE) -> Image.Image:
    s = size / SIZE
    margin, radius = round(40 * s), round(190 * s)
    box = size - 2 * margin
    grad = Image.new("RGB", (box, box))
    px = grad.load()
    for y in range(box):
        for x in range(box):
            k = (x + y) / (2 * (box - 1))
            px[x, y] = tuple(round(a + (b - a) * k) for a, b in zip(TOP, BOTTOM))
    mask = Image.new("L", (box, box), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, box - 1, box - 1), radius, fill=255)
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    img.paste(grad, (margin, margin), mask)

    d = ImageDraw.Draw(img)
    pitch, block = 92 * s, 80 * s
    n = len(GLYPH)
    x0 = (size - (n * pitch - (pitch - block))) / 2
    for r, row in enumerate(GLYPH):
        for c, ch in enumerate(row):
            if ch == "X":
                x, y = x0 + c * pitch, x0 + r * pitch
                d.rounded_rectangle((x, y, x + block, y + block), 10 * s, fill="white")
    return img




def installer_art(out_dir: str) -> None:
    """Pictures for the Windows installers, drawn from the same icon and colours.

    NSIS: sidebar 164×314 (welcome and finish pages) and header 150×57.
    WiX (MSI): dialog 493×312, of which only the left 164 px are free of text, and banner
    493×58, whose left part carries the text.
    """
    from pathlib import Path

    from PIL import ImageFont

    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)

    def gradient(w: int, h: int) -> Image.Image:
        g = Image.new("RGB", (w, h))
        px = g.load()
        for y in range(h):
            for x in range(w):
                k = (x / max(w - 1, 1) + y / max(h - 1, 1)) / 2
                px[x, y] = tuple(round(a + (b - a) * k) for a, b in zip(TOP, BOTTOM))
        return g

    def font(size: int):
        for name in ("segoeuib.ttf", "arialbd.ttf", "DejaVuSans-Bold.ttf"):
            try:
                return ImageFont.truetype(name, size)
            except OSError:
                pass
        return ImageFont.load_default()

    icon = draw()

    # NSIS sidebar: the gradient, the glyph large and the name under it.
    side = gradient(164, 314)
    mark = icon.resize((112, 112), Image.LANCZOS)
    side.paste(mark, (26, 70), mark)
    d = ImageDraw.Draw(side)
    f = font(24)
    w = d.textlength("BoardIt", font=f)
    d.text(((164 - w) / 2, 200), "BoardIt", font=f, fill="white")
    side.save(out / "nsis-sidebar.bmp")

    # NSIS header: white, the icon at the right edge.
    head = Image.new("RGB", (150, 57), "white")
    mark = icon.resize((48, 48), Image.LANCZOS)
    head.paste(mark, (150 - 48 - 6, 4), mark)
    head.save(out / "nsis-header.bmp")

    # WiX dialog: a gradient band on the left, white where the text goes.
    dialog = Image.new("RGB", (493, 312), "white")
    dialog.paste(side, (0, 0))
    dialog.save(out / "wix-dialog.bmp")

    # WiX banner: white with the icon at the right.
    banner = Image.new("RGB", (493, 58), "white")
    mark = icon.resize((48, 48), Image.LANCZOS)
    banner.paste(mark, (493 - 48 - 8, 5), mark)
    banner.save(out / "wix-banner.bmp")


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--installer":
        installer_art(sys.argv[2])
    else:
        draw().save(sys.argv[1] if len(sys.argv) > 1 else "app-icon.png")
