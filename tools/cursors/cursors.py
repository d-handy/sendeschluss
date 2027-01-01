"""Draws the mouse cursors of the game and writes them as PNG files.

Needs Pillow only. Every run with the same Pillow version produces the same files.

    pip install pillow
    python3 tools/cursors/cursors.py
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "assets/cursors"

GRID_SIZE = 16
# The pixels of the cursors are as large as those of the world on a screen with 1920 × 1080 pixels.
SCALE = 2

# Colours from docs/design/interface.md.
SCREEN_EDGE = (0x05, 0x07, 0x0A)
TEXT = (0xE6, 0xEC, 0xF3)
PHOSPHOR = (0x4D, 0xFF, 0x9A)
FLIMMER = (0xFF, 0x3D, 0xCB)
RED = (0xFF, 0x5A, 0x4D)

# Each picture leaves the first row and column free for its outline. Except for the pointer, which has its tip in the
# second row and column, all of them have their middle in the eighth.
POINTER = """
.#
.##
.###
.####
.#####
.######
.#######
.########
.#####
.##.##
.#..##
.....##
.....##
"""
MOVE = """
.......#
......###
.....#####
....#######
......###
......###
......###
......###
......###
.
.
..###########
..###########
"""
ATTACK = """
......###
......###
......###
......###
.
.####.....####
.####..#..####
.####.....####
.
......###
......###
......###
......###
"""
HARVEST = """
.......#
.......#
......###
......###
.....#####
.....#####
....#######
....#######
...#########
.
.
..###########
..###########
"""
IMPOSSIBLE = """
.#############
.#############
.##.......####
.##......#####
.##.....###.##
.##....###..##
.##...###...##
.##..###....##
.##.###.....##
.#####......##
.####.......##
.#############
.#############
"""

CURSORS = {
    "pointer": (POINTER, TEXT),
    "move": (MOVE, PHOSPHOR),
    "attack": (ATTACK, RED),
    "harvest": (HARVEST, FLIMMER),
    "impossible": (IMPOSSIBLE, RED),
}


def _draw(picture: str, colour: tuple[int, int, int]) -> Image.Image:
    shape = Image.new("L", (GRID_SIZE, GRID_SIZE))
    for y, row in enumerate(picture.strip("\n").splitlines(), start=1):
        for x, character in enumerate(row):
            if character == "#":
                shape.putpixel((x, y), 255)
    cursor = Image.new("RGBA", shape.size)
    # The dark outline keeps the cursor visible on bright ground.
    cursor.paste((*SCREEN_EDGE, 255), mask=shape.filter(ImageFilter.MaxFilter(3)))
    cursor.paste((*colour, 255), mask=shape)
    return cursor.resize((GRID_SIZE * SCALE, GRID_SIZE * SCALE), Image.Resampling.NEAREST)


def main() -> None:
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for name, (picture, colour) in CURSORS.items():
        _draw(picture, colour).save(OUTPUT / f"{name}.png")


if __name__ == "__main__":
    main()
