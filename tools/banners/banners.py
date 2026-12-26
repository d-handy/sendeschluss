"""Draws the banners for the README and the documents.

Needs Pillow only. Every run with the same Pillow version produces the same files.

    pip install pillow
    python3 tools/banners/banners.py
"""

from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
SCENES = ROOT / "assets/placeholders/world"
FONTS = ROOT / "assets/fonts"
OUTPUT = ROOT / "docs/images"

WIDTH = 1280
SCALE = 2  # The scenes are 640 pixels wide.
MARGIN = 56

# Colours from docs/design/interface.md.
SCREEN_EDGE = (0x05, 0x07, 0x0A)
CHROME = [(0xF6, 0xF9, 0xFC), (0xAE, 0xB9, 0xC6), (0x4A, 0x54, 0x62), (0x8E, 0x9A, 0xA8), (0xE3, 0xE9, 0xF0)]
PHOSPHOR = (0x4D, 0xFF, 0x9A)
AMBER = (0xFF, 0xB6, 0x27)
FLIMMER = (0xFF, 0x3D, 0xCB)
LASER = (0x5C, 0xE8, 0xFF)

# Title gradients from the main menu, top to bottom.
BLUE_CHROME = [(0xE4, 0xF0, 0xFF), (0x9C, 0xC2, 0xFF), (0x4A, 0x62, 0x9A)]
ORANGE_CHROME = [(0xFF, 0xA0, 0x48), (0xFF, 0xD0, 0x98), (0xFF, 0xFC, 0xF4)]


def font(name, size):
    return ImageFont.truetype(FONTS / name, size)


def gradient(size, colours, horizontal=False):
    strip = Image.new("RGB", (len(colours), 1) if horizontal else (1, len(colours)))
    strip.putdata(colours)
    # Resizing blends between pixel centres, so the box leaves out the flat outer halves.
    box = (0.5, 0, len(colours) - 0.5, 1) if horizontal else (0, 0.5, 1, len(colours) - 0.5)
    return strip.resize(size, Image.Resampling.BILINEAR, box=box)


def background(scene, top, height):
    """Cuts a strip from a scene, enlarges it without smoothing and darkens it behind the text."""
    crop = Image.open(SCENES / scene).convert("RGB").crop((0, top, WIDTH // SCALE, top + height // SCALE))
    picture = crop.resize((WIDTH, height), Image.Resampling.NEAREST)
    shade = gradient((WIDTH, height), [(245,) * 3, (215,) * 3, (80,) * 3, (10,) * 3], horizontal=True).convert("L")
    picture.paste(SCREEN_EDGE, mask=shade)
    return picture


def add_glow(picture, mask, colour, radius, strength):
    halo = mask.filter(ImageFilter.GaussianBlur(radius)).point(lambda value: min(255, int(value * strength)))
    light = Image.new("RGB", picture.size)
    light.paste(colour, mask=halo)
    return ImageChops.screen(picture, light)


def add_title(picture, position, text, size, colours):
    """Draws text with a gradient, coloured fringes and a neon glow. `position` is the left end of the baseline."""
    title_font = font("BarlowCondensed-BoldItalic.ttf", size)
    mask = Image.new("L", picture.size)
    ImageDraw.Draw(mask).text(position, text, font=title_font, fill=255, anchor="ls")
    picture = add_glow(picture, mask, FLIMMER, size / 9, 0.9)

    fringe = max(2, size // 50)
    picture.paste(FLIMMER, mask=ImageChops.offset(mask, -fringe, fringe // 2))
    picture.paste(LASER, mask=ImageChops.offset(mask, fringe // 2, 0))

    cap_height = -title_font.getbbox("H", anchor="ls")[1]
    fill = Image.new("RGB", picture.size)
    fill.paste(gradient((picture.width, cap_height + 4), colours), (0, position[1] - cap_height - 2))
    picture.paste(fill, mask=mask)
    return picture


def add_spaced_text(picture, position, text, size, colour, spacing):
    draw = ImageDraw.Draw(picture)
    label_font = font("BarlowCondensed-SemiBold.ttf", size)
    x, y = position
    for character in text:
        draw.text((x, y), character, font=label_font, fill=colour, anchor="ls")
        x += label_font.getlength(character) + spacing


def add_monitor_text(picture, position, text, size, colour):
    mask = Image.new("L", picture.size)
    ImageDraw.Draw(mask).text(position, text, font=font("VT323-Regular.ttf", size), fill=255, anchor="ls")
    picture = add_glow(picture, mask, colour, 6, 0.6)
    picture.paste(colour, mask=mask)
    return picture


def finish(picture):
    """Adds the scanlines of a monitor and a rounded chrome edge."""
    lines = Image.new("L", picture.size)
    draw = ImageDraw.Draw(lines)
    for y in range(0, picture.height, 4):
        draw.line((0, y, picture.width, y), fill=50)
    picture.paste(SCREEN_EDGE, mask=lines)

    # Drawn larger and reduced, because Pillow does not smooth the edges of shapes.
    def rounded(inset):
        size = (picture.width * 4, picture.height * 4)
        shape = Image.new("L", size)
        box = (inset * 4, inset * 4, size[0] - inset * 4 - 1, size[1] - inset * 4 - 1)
        ImageDraw.Draw(shape).rounded_rectangle(box, radius=(14 - inset) * 4, fill=255)
        return shape.resize(picture.size, Image.Resampling.LANCZOS)

    outer = rounded(0)
    result = gradient(picture.size, CHROME)
    result.paste(picture, mask=rounded(2))
    result.putalpha(outer)
    return result


def main_banner():
    picture = background("szene_nacht.png", 20, 440)
    add_spaced_text(picture, (MARGIN, 72), "ECHTZEIT-STRATEGIE · DEUTSCHLAND, SOMMER 1990", 24, AMBER, 4)
    picture = add_title(picture, (MARGIN, 212), "SENDE", 168, BLUE_CHROME)
    picture = add_title(picture, (MARGIN, 348), "SCHLUSS", 168, ORANGE_CHROME)
    text = "Der Feind greift an. Ein Arbeitskreis wurde gebildet."
    return finish(add_monitor_text(picture, (MARGIN, 400), text, 27, PHOSPHOR))


def document_banner(scene, top, title, line):
    picture = background(scene, top, 200)
    add_spaced_text(picture, (MARGIN, 52), "SENDESCHLUSS", 20, AMBER, 4)
    picture = add_title(picture, (MARGIN, 124), title, 84, BLUE_CHROME)
    return finish(add_monitor_text(picture, (MARGIN, 166), line, 25, PHOSPHOR))


def main():
    banners = {
        "banner.png": main_banner(),
        "banner-docs.png": document_banner(
            "szene_daemmerung.png", 50, "DOCUMENTATION", "Bitte ziehen Sie eine Nummer."
        ),
        "banner-concept.png": document_banner("szene_nacht.png", 10, "GAME CONCEPT", "In dreifacher Ausfertigung."),
        "banner-interface.png": document_banner(
            "szene_daemmerung.png", 150, "INTERFACE DESIGN", "Chromkanten, Neonröhren und Röhrenmonitore."
        ),
        "banner-assets.png": document_banner("szene_nacht.png", 170, "ASSET LIST", "Herkunft und Lizenz. Lückenlos."),
    }
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for name, picture in banners.items():
        picture.save(OUTPUT / name, optimize=True)


if __name__ == "__main__":
    main()
