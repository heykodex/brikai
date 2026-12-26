#!/usr/bin/env python3
"""Draws the installer artwork from src/brik-logo.png, so the pictures can be rebuilt instead of edited by hand.

    python3 src-tauri/installer/make_art.py

Writes header.bmp and sidebar.bmp (Windows setup wizard) and dmg-background.png (macOS disk image).
The Windows pictures must be 24-bit BMP files with no transparency, which is what Pillow writes for RGB images.
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont, ImageOps

HERE = Path(__file__).resolve().parent
LOGO = Image.open(HERE.parent.parent / "src" / "components" / "brik-logo.png").convert("RGB")
FONTS = Path("/usr/share/fonts/opentype/inter")


def font(name: str, size: int) -> ImageFont.FreeTypeFont:
    for f in (FONTS / name, Path("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")):
        if f.exists():
            return ImageFont.truetype(str(f), size)
    return ImageFont.load_default()


def logo(size: int, on_white: bool) -> Image.Image:
    img = LOGO.resize((size, size), Image.LANCZOS)
    return ImageOps.invert(img) if on_white else img


def text_w(d: ImageDraw.ImageDraw, s: str, f) -> int:
    return int(d.textlength(s, font=f))


# Header: sits on the white strip at the top of each wizard page. 150 x 57.
h = Image.new("RGB", (150, 57), "white")
h.paste(logo(41, True), (150 - 41 - 8, 8))
h.save(HERE / "header.bmp")

# Sidebar: the tall picture on the Welcome and Finish pages. 164 x 314.
s = Image.new("RGB", (164, 314), "black")
d = ImageDraw.Draw(s)
s.paste(logo(92, False), (36, 44))
title, small = font("Inter-SemiBold.otf", 22), font("Inter-Regular.otf", 11)
d.text(((164 - text_w(d, "Brik AI", title)) // 2, 152), "Brik AI", font=title, fill="white")
for i, line in enumerate(["Your AI developer", "for Roblox Studio."]):
    d.text(((164 - text_w(d, line, small)) // 2, 188 + i * 16), line, font=small, fill="#a3a3a3")
d.line([(40, 276), (124, 276)], fill="#262626")
foot = font("Inter-Regular.otf", 10)
d.text(((164 - text_w(d, "Free. Your key, your PC.", foot)) // 2, 286), "Free. Your key, your PC.", font=foot, fill="#737373")
s.save(HERE / "sidebar.bmp")

# Disk image: 660 x 400, with the app on the left and the Applications folder on the right.
W, H = 660, 400
b = Image.new("RGB", (W, H), "black")
d = ImageDraw.Draw(b)
b.paste(logo(44, False), (W // 2 - 22, 36))
head, body = font("Inter-SemiBold.otf", 22), font("Inter-Regular.otf", 13)
t = "Drag Brik AI into Applications"
d.text(((W - text_w(d, t, head)) // 2, 96), t, font=head, fill="white")
t2 = "Then open it and paste your API key."
d.text(((W - text_w(d, t2, body)) // 2, 130), t2, font=body, fill="#a3a3a3")
# An arrow between the two icon positions (170,250) and (490,250).
y = 250
d.line([(250, y), (410, y)], fill="#525252", width=3)
d.polygon([(410, y - 10), (410, y + 10), (428, y)], fill="#525252")
b.save(HERE / "dmg-background.png")
print("wrote", *(p.name for p in sorted(HERE.glob("*.bmp"))), "dmg-background.png")
