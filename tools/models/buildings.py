"""Builds the placeholder models of the five buildings and writes one GLB file for each.

Shapes and base colours follow `tools/placeholders/models.py`. Lengths are map cells. The origin is the centre of the
cells that the building covers, +Y points north and +Z up. The export turns +Z into +Y, as glTF demands. The camera
looks from the south, so windows, gates and team colours are on that side.

A slab shows the covered cells. Nothing may reach beyond it, because units drive past there.

    blender --background --factory-startup --python-exit-code 1 --python tools/models/buildings.py
"""

from __future__ import annotations

import math
import sys
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

# Blender does not add the folder of the script to the search path.
sys.path.insert(0, str(Path(__file__).resolve().parent))

from shapes import Point, Solid, add_object, beam, block, prism, write_models

OUTPUT = Path(__file__).resolve().parents[2] / "assets/models/buildings"

SLAB_HEIGHT = 0.08
# Panes and doors lie this far behind the front of their wall.
REVEAL = 0.07
FACADE_DEPTH = 0.09


class Opening(NamedTuple):
    """A window or a door in a facade. `x` is its centre, and `z` its lower edge above the ground."""

    x: float
    width: float
    z: float
    height: float
    material: str


def slab(width: float, depth: float) -> list[Solid]:
    """Covers all cells of the building with concrete. Lighter plates make the size of a cell visible."""
    plates = [
        block("paving", (0.90, 0.90, 0.02), x=column + 0.5 - width / 2, y=row + 0.5 - depth / 2, z=SLAB_HEIGHT)
        for column in range(int(width))
        for row in range(int(depth))
        if (column + row) % 2 == 0
    ]
    return [block("concrete_dark", (width, depth, SLAB_HEIGHT)), *plates]


def tapered(material: str, size: Point, inset: float, x: float = 0.0, y: float = 0.0, z: float = 0.0) -> Solid:
    """A block whose walls lean inwards. The top is smaller by the inset on every side."""

    def outline(margin: float, height: float) -> list[Point]:
        across, along = size[0] / 2 - margin, size[1] / 2 - margin
        corners = [(-across, -along), (across, -along), (across, along), (-across, along)]
        return [(x + dx, y + dy, height) for dx, dy in corners]

    return prism(material, outline(0.0, z), outline(inset, z + size[2]))


def parapet(material: str, width: float, depth: float, x: float, y: float, z: float) -> list[Solid]:
    """A low wall around a flat roof. From above, its shadow separates the roof from the walls."""
    thickness, height = 0.12, 0.14
    walls = []
    for side in (-1, 1):
        walls += [
            block(material, (width, thickness, height), x=x, y=y + side * (depth - thickness) / 2, z=z),
            block(material, (thickness, depth, height), x=x + side * (width - thickness) / 2, y=y, z=z),
        ]
    return walls


def facade(
    material: str, size: tuple[float, float], x: float, front: float, z: float, openings: list[Opening]
) -> list[Solid]:
    """A wall with real openings that looks to the south, given by its width and height.

    `front` is the y of its surface. The building behind it has to start at `front + FACADE_DEPTH`.
    """
    width, height = size

    def wall(west: float, east: float, bottom: float, top: float) -> list[Solid]:
        if east - west < 1e-6 or top - bottom < 1e-6:
            return []
        middle = (west + east) / 2
        return [block(material, (east - west, FACADE_DEPTH, top - bottom), middle, front + FACADE_DEPTH / 2, bottom)]

    solids = []
    done = x - width / 2
    for opening in sorted(openings):
        west, east = opening.x - opening.width / 2, opening.x + opening.width / 2
        top = opening.z + opening.height
        solids += wall(done, west, z, z + height)
        solids += wall(west, east, z, opening.z)
        solids += wall(west, east, top, z + height)
        pane = (opening.width, FACADE_DEPTH - REVEAL, opening.height)
        solids.append(block(opening.material, pane, opening.x, front + (REVEAL + FACADE_DEPTH) / 2, opening.z))
        if opening.material in ("window", "glass"):
            bar = (0.05, 0.03, opening.height)
            solids.append(block("concrete_dark", bar, opening.x, front + REVEAL - 0.015, opening.z))
        done = east
    return solids + wall(done, x + width / 2, z, z + height)


def windows(lit: list[float], dark: list[float], size: tuple[float, float], z: float) -> list[Opening]:
    """Equal windows, given by the x of their centres."""
    width, height = size
    return [
        Opening(x, width, z, height, material) for material, row in (("window", lit), ("glass", dark)) for x in row
    ]


def door(x: float, width: float, height: float) -> Opening:
    return Opening(x, width, SLAB_HEIGHT, height, "rubber")


def facing_south(solid: Solid, degrees: float, pivot: Point) -> Solid:
    """Tilts a solid around the pivot, so that its top turns towards the camera."""
    cos, sin = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    points = []
    for x, y, z in solid.points:
        north, up = y - pivot[1], z - pivot[2]
        points.append((x, pivot[1] + north * cos - up * sin, pivot[2] + north * sin + up * cos))
    return Solid(solid.material, points, solid.faces)


def hazard_stripes(width: float, x: float, y: float, z: float) -> list[Solid]:
    """A bar in yellow and black along the front."""
    count = 6
    step = width / count
    return [
        block("crane" if i % 2 == 0 else "rubber", (step, 0.08, 0.10), x=x + (i + 0.5) * step - width / 2, y=y, z=z)
        for i in range(count)
    ]


def barrel(material: str, x: float, y: float) -> Solid:
    return turned(material, [(0.13, SLAB_HEIGHT), (0.13, SLAB_HEIGHT + 0.34)], x, y, segments=8)


def turned(material: str, outline: list[tuple[float, float]], x: float, y: float, segments: int = 12) -> Solid:
    """Turns an outline, given as (radius, z), around the vertical axis through (x, y)."""
    points: list[Point] = []
    for radius, z in outline:
        for segment in range(segments):
            angle = 2 * math.pi * (segment + 0.5) / segments
            points.append((x + radius * math.cos(angle), y + radius * math.sin(angle), z))
    last = (len(outline) - 1) * segments
    faces = [list(range(segments)), list(range(last, last + segments))]
    for ring in range(0, last, segments):
        for segment in range(segments):
            following = (segment + 1) % segments
            faces.append(
                [ring + segment, ring + following, ring + segments + following, ring + segments + segment]
            )
    return Solid(material, points, faces)


def dome(radius: float, height: float, z: float) -> list[tuple[float, float]]:
    """Outline of a dome that stands on the height z."""
    angles = [math.radians(degrees) for degrees in (0, 20, 40, 60, 80)]
    return [(radius * math.cos(angle), z + height * math.sin(angle)) for angle in angles]


def kommandantur() -> None:
    dish = (1.15, 0.30, 2.10)
    dish_outline = [(0.14, 2.02), (0.60, 2.18), (0.95, 2.50), (0.86, 2.52), (0.55, 2.28), (0.12, 2.14)]
    buttresses = [-2.15, -0.45, 0.95, 2.15]
    solids = [
        *slab(5.0, 3.0),
        # A bunker with leaning walls carries a tower in the west and a dish in the east.
        tapered("concrete", (4.7, 2.5, 1.10), 0.16, y=0.15, z=SLAB_HEIGHT),
        *parapet("plaster", 4.38, 2.18, 0.0, 0.15, 1.18),
        tapered("plaster", (1.9, 1.7, 0.92), 0.07, x=-1.15, y=0.25, z=1.18),
        block("concrete_dark", (2.1, 1.9, 0.14), x=-1.15, y=0.25, z=2.48),
        *parapet("plaster", 2.1, 1.9, -1.15, 0.25, 2.62),
        # The control room is glazed all around and stands back under its roof.
        block("window_blue", (1.62, 1.56, 0.38), x=-1.15, y=0.25, z=2.10),
        *(block("concrete_dark", (0.07, 1.62, 0.38), x=x, y=0.25, z=2.10) for x in (-1.92, -1.54, -1.15, -0.76, -0.38)),
        block("team", (1.20, 1.00, 0.05), x=-1.15, y=0.25, z=2.62),
        block("steel", (0.07, 0.07, 0.95), x=-1.95, y=0.95, z=2.62),
        block("red", (0.12, 0.12, 0.12), x=-1.95, y=0.95, z=3.57),
        # Buttresses divide the front.
        *(tapered("concrete_dark", (0.26, 0.34, 1.0), 0.06, x=x, y=-1.12, z=SLAB_HEIGHT) for x in buttresses),
        block("concrete", (4.30, 0.30, 0.86), y=-0.90, z=SLAB_HEIGHT),
        *facade(
            "concrete",
            (4.30, 0.86),
            0.0,
            -1.14,
            SLAB_HEIGHT,
            [*windows([-1.75, -0.85, 1.75], [-1.30, 1.30], (0.30, 0.34), 0.42), door(0.25, 0.80, 0.66)],
        ),
        block("team", (1.14, 0.16, 0.16), x=0.25, y=-1.20, z=0.78),
        # Dish
        turned("concrete_dark", [(0.42, 1.18), (0.30, 1.50)], dish[0], dish[1], segments=8),
        block("steel", (0.20, 0.20, 0.55), x=dish[0], y=dish[1], z=1.50),
        facing_south(turned("white", dish_outline, dish[0], dish[1]), 35, dish),
        facing_south(block("steel", (0.08, 0.08, 0.55), x=dish[0], y=dish[1], z=2.10), 35, dish),
        facing_south(block("red", (0.18, 0.18, 0.14), x=dish[0], y=dish[1], z=2.62), 35, dish),
        # Flag at the entrance
        block("steel", (0.09, 0.09, 2.60), x=1.62, y=-1.32, z=SLAB_HEIGHT),
        block("team", (0.74, 0.07, 0.48), x=2.02, y=-1.32, z=2.18),
    ]
    # Sandbags beside the entrance
    for x in (-0.60, 1.10):
        solids.append(tapered("sand", (0.55, 0.26, 0.26), 0.05, x=x, y=-1.36, z=SLAB_HEIGHT))
    add_object("building", solids)


def reaktor() -> None:
    centre = (-0.32, 0.18)
    chimney = (1.05, 0.95)
    solids = [
        *slab(3.0, 3.0),
        turned("concrete_dark", [(1.12, SLAB_HEIGHT), (1.12, 0.55)], *centre),
        turned("window_blue", [(1.02, 0.55), (1.02, 0.68)], *centre),
        turned("white", [(1.06, 0.68), *dome(1.06, 1.20, 1.00)], *centre),
        turned("concrete", [(0.28, 2.16), (0.24, 2.34)], *centre, segments=8),
        turned("red", [(0.12, 2.34), (0.10, 2.46)], *centre, segments=8),
        turned("team", [(1.09, 0.86), (1.09, 1.04)], *centre),
        # The chimney widens at the foot.
        turned("concrete", [(0.40, SLAB_HEIGHT), (0.27, 1.00), (0.22, 3.00)], *chimney, segments=8),
        turned("red", [(0.27, 2.62), (0.27, 2.90)], *chimney, segments=8),
        turned("red", [(0.28, 1.95), (0.28, 2.20)], *chimney, segments=8),
        turned("rubber", [(0.17, 3.00), (0.17, 3.03)], *chimney, segments=8),
        # Turbine hall in front
        block("concrete", (1.55, 0.76, 0.62), x=0.62, y=-0.905, z=SLAB_HEIGHT),
        *parapet("plaster", 1.55, 0.85, 0.62, -0.95, 0.70),
        block("team", (1.00, 0.45, 0.05), x=0.62, y=-0.95, z=0.70),
        *facade(
            "concrete",
            (1.55, 0.62),
            0.62,
            -1.375,
            SLAB_HEIGHT,
            [*windows([0.10], [0.50], (0.28, 0.30), 0.28), door(1.05, 0.38, 0.46)],
        ),
        # Transformers
        *(block("roof_metal", (0.34, 0.40, 0.36), x=x, y=-1.12, z=SLAB_HEIGHT) for x in (-1.15, -0.65)),
        *(block("window_blue", (0.10, 0.10, 0.16), x=x, y=-1.12, z=0.44) for x in (-1.15, -0.65)),
        block("steel", (0.18, 0.50, 0.18), x=0.62, y=-0.42, z=0.42),
    ]
    add_object("building", solids)


def raffinerie() -> None:
    solids = [
        *slab(4.0, 3.0),
        block("concrete", (2.55, 1.45, 0.42), x=-0.65, y=0.62, z=SLAB_HEIGHT),
        # Pump house
        block("brick", (1.55, 0.63, 0.58), x=-1.05, y=-0.635, z=SLAB_HEIGHT),
        *parapet("concrete", 1.55, 0.72, -1.05, -0.68, 0.66),
        block("team", (1.10, 0.34, 0.05), x=-1.05, y=-0.68, z=0.66),
        *facade(
            "brick",
            (1.55, 0.58),
            -1.05,
            -1.04,
            SLAB_HEIGHT,
            [*windows([-1.10], [-1.52], (0.28, 0.28), 0.28), door(-0.62, 0.30, 0.44)],
        ),
        # The Hamsters unload into the glowing funnel under the roof.
        block("concrete_dark", (1.55, 2.30, 0.16), x=1.08, y=-0.05, z=SLAB_HEIGHT),
        *hazard_stripes(1.50, 1.08, -1.22, 0.10),
        tapered("steel", (1.15, 0.80, 0.42), -0.10, x=1.08, y=-0.62, z=0.24),
        block("flimmer", (1.05, 0.70, 0.06), x=1.08, y=-0.62, z=0.64),
        *(block("roof_metal", (0.12, 0.12, 1.40), x=x, y=-0.02, z=0.24) for x in (0.42, 1.74)),
        block("team", (1.55, 0.14, 0.24), x=1.08, y=-0.06, z=1.52),
        prism(
            "wall_metal",
            [(x, y, z) for x, y, z in ((0.30, 0.0, 1.62), (1.86, 0.0, 1.62), (1.86, 1.15, 1.90), (0.30, 1.15, 1.90))],
            [(x, y, z) for x, y, z in ((0.30, 0.0, 1.74), (1.86, 0.0, 1.74), (1.86, 1.15, 2.02), (0.30, 1.15, 2.02))],
        ),
        block("wall_metal", (1.56, 1.05, 1.50), x=1.08, y=0.62, z=0.24),
        *(block("roof_metal", (0.40, 0.40, 0.26), x=x, y=0.60, z=1.84) for x in (0.72, 1.44)),
        # Column with a burning flare
        turned("steel", [(0.17, 0.50), (0.13, 2.60)], 0.02, 1.12, segments=8),
        turned("lamp", [(0.10, 2.60), (0.15, 2.72), (0.03, 2.98)], 0.02, 1.12, segments=8),
        # Pipe from the tanks to the funnel
        beam("flimmer", (-1.40, -0.10, 0.62), (0.62, -0.10, 0.62), 0.16),
    ]
    for x in (-1.38, -0.30):
        solids += [
            turned("concrete_dark", [(0.58, 0.50), (0.58, 0.60)], x, 0.62, segments=8),
            turned("white", [(0.52, 0.60), *dome(0.52, 0.34, 1.80)], x, 0.62, segments=10),
            turned("flimmer", [(0.55, 1.02), (0.55, 1.20)], x, 0.62, segments=10),
            block("flimmer", (0.14, 0.30, 0.14), x=x, y=0.02, z=0.62),
        ]
    solids += [barrel(material, x, y) for material, x, y in (("crane", -1.78, -1.28), ("red", -1.46, -1.32))]
    add_object("building", solids)


def kaserne() -> None:
    # Seen from the west: (y, z)
    gable = [(-0.86, 0.82), (0.86, 0.82), (0.86, 0.90), (0.0, 1.56), (-0.86, 0.90)]
    solids = [
        *slab(5.0, 2.0),
        block("concrete_dark", (4.5, 1.60, 0.12), y=0.04, z=SLAB_HEIGHT),
        block("brick", (4.4, 1.35, 0.64), y=0.085, z=0.20),
        prism("roof_olive", [(-2.34, y + 0.08, z) for y, z in gable], [(2.34, y + 0.08, z) for y, z in gable]),
        block("olive_light", (4.72, 0.16, 0.08), y=0.08, z=1.52),
        *facade(
            "brick",
            (4.4, 0.64),
            0.0,
            -0.68,
            0.20,
            windows([-1.94, -1.04, 1.04, 1.49], [-1.49, 1.94], (0.30, 0.30), 0.32),
        ),
        # Porch with its own roof across the ridge
        block("plaster", (0.90, 0.41, 0.80), y=-0.575, z=SLAB_HEIGHT),
        *facade("plaster", (0.90, 0.80), 0.0, -0.87, SLAB_HEIGHT, [door(0.0, 0.40, 0.58)]),
        prism(
            "team",
            [(x, -0.94, z) for x, z in ((-0.56, 0.84), (0.56, 0.84), (0.0, 1.24))],
            [(x, 0.00, z) for x, z in ((-0.56, 0.84), (0.56, 0.84), (0.0, 1.24))],
        ),
        *(block("lamp", (0.10, 0.10, 0.12), x=x, y=-0.87, z=0.60) for x in (-0.32, 0.32)),
        *(block("brick", (0.26, 0.26, 0.62), x=x, y=0.42, z=1.16) for x in (-1.72, 1.72)),
        *(block("concrete_dark", (0.32, 0.32, 0.08), x=x, y=0.42, z=1.78) for x in (-1.72, 1.72)),
        *(tapered("sand", (0.60, 0.22, 0.24), 0.05, x=x, y=-0.86, z=SLAB_HEIGHT) for x in (-0.85, 0.85)),
    ]
    for x in (-1.50, 1.50):
        # Dormers break up the long roof.
        solids += [
            block("plaster", (0.62, 0.41, 0.42), x=x, y=-0.195, z=0.98),
            *facade("plaster", (0.62, 0.42), x, -0.49, 0.98, windows([x], [], (0.38, 0.28), 1.06)),
            block("roof_olive", (0.74, 0.58, 0.08), x=x, y=-0.24, z=1.40),
        ]
    add_object("building", solids)


def instandsetzungswerk() -> None:
    hall_x, hall_width = -0.70, 3.40
    gate_x = -1.45
    solids = [
        *slab(5.0, 3.0),
        block("wall_metal", (hall_width, 2.21, 1.12), x=hall_x, y=0.295, z=SLAB_HEIGHT),
        *facade(
            "wall_metal",
            (hall_width, 1.12),
            hall_x,
            -0.90,
            SLAB_HEIGHT,
            [
                Opening(gate_x, 1.38, SLAB_HEIGHT, 0.84, "window"),
                *windows([-0.22, 0.66], [0.22], (0.32, 0.36), 0.46),
            ],
        ),
        # The gate is half open. Something stands in the light behind it.
        block("roof_metal", (1.38, 0.04, 0.42), x=gate_x, y=-0.86, z=0.50),
        block("rubber", (0.74, 0.03, 0.24), x=gate_x + 0.12, y=-0.845, z=SLAB_HEIGHT),
        *hazard_stripes(1.62, gate_x, -0.92, 0.94),
        block("paving", (1.38, 0.50, 0.03), x=gate_x, y=-1.24, z=SLAB_HEIGHT),
        # Workshop with a flat roof
        block("brick", (1.10, 1.41, 0.70), x=1.52, y=0.695, z=SLAB_HEIGHT),
        *parapet("concrete", 1.10, 1.50, 1.52, 0.65, 0.78),
        block("team", (0.70, 1.05, 0.05), x=1.52, y=0.65, z=0.78),
        *facade("brick", (1.10, 0.70), 1.52, -0.10, SLAB_HEIGHT, [door(1.36, 0.36, 0.48)]),
        # Slewing crane over the yard
        tapered("concrete_dark", (0.56, 0.56, 0.20), 0.05, x=2.05, y=-0.95, z=SLAB_HEIGHT),
        block("crane", (0.22, 0.22, 2.30), x=2.05, y=-0.95, z=0.28),
        block("crane", (2.05, 0.18, 0.18), x=1.35, y=-0.95, z=2.50),
        block("rubber", (0.32, 0.30, 0.30), x=2.26, y=-0.95, z=2.44),
        beam("crane", (2.02, -0.95, 1.95), (1.35, -0.95, 2.55), 0.12),
        block("rubber", (0.06, 0.06, 1.20), x=0.55, y=-0.95, z=1.32),
        block("steel", (0.46, 0.34, 0.26), x=0.55, y=-0.95, z=1.08),
        # Tyres and barrels
        turned("rubber", [(0.20, SLAB_HEIGHT), (0.20, 0.34)], 0.95, -1.22, segments=8),
        turned("rubber", [(0.20, SLAB_HEIGHT), (0.20, 0.22)], 1.38, -1.26, segments=8),
        barrel("red", -2.30, -1.28),
    ]
    # The sawtooth roof turns its skylights to the south, where the camera sees them. Only some are lit.
    panes = [-1.20, -0.40, 0.40, 1.20]
    for south, lit in ((-0.94, (-1.20, 0.40)), (0.24, (1.20,))):
        dark = [hall_x + pane for pane in panes if pane not in lit]
        skylights = windows([hall_x + pane for pane in lit], dark, (0.66, 0.36), 1.36)
        steep = south + FACADE_DEPTH
        tooth = [(steep, 1.20), (south + 1.17, 1.20), (steep, 1.86)]
        solids += [
            prism(
                "roof_metal",
                [(hall_x - hall_width / 2, y, z) for y, z in tooth],
                [(hall_x + hall_width / 2, y, z) for y, z in tooth],
            ),
            *facade("roof_metal", (hall_width, 0.64), hall_x, south, 1.20, skylights),
        ]
    solids.append(block("team", (hall_width + 0.10, 0.12, 0.16), x=hall_x, y=-0.94, z=1.12))
    add_object("building", solids)


BUILDINGS: list[Callable[[], None]] = [kommandantur, reaktor, raffinerie, kaserne, instandsetzungswerk]


if __name__ == "__main__":
    write_models(BUILDINGS, OUTPUT)
