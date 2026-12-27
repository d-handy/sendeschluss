"""Builds the placeholder models of the five units and writes one GLB file for each.

Sizes and base colours follow `tools/placeholders/models.py`. Lengths are map cells. A unit stands on the origin and
looks along +X, with +Z up. The export turns +Z into +Y, as glTF demands.

Parts that identify a unit are at least 0.06 cells thick, which is two pixels at 32 pixels per cell.

    blender --background --factory-startup --python-exit-code 1 --python tools/models/units.py
"""

from __future__ import annotations

import math
from collections.abc import Callable
from pathlib import Path
from typing import Literal, NamedTuple

import bmesh
import bpy

OUTPUT = Path(__file__).resolve().parents[2] / "assets/models/units"

Point = tuple[float, float, float]


class Solid(NamedTuple):
    """A closed body of one material."""

    material: str
    points: list[Point]
    faces: list[list[int]]


class Paint(NamedTuple):
    """sRGB colour and the share of it that the surface emits."""

    colour: Point
    glow: float = 0.0


# The game finds the surfaces it recolours by name: `team` for the side, `load` for the cheeks of a full Hamster.
PAINTS = {
    "olive": Paint((0.43, 0.48, 0.33)),
    "olive_dark": Paint((0.29, 0.33, 0.23)),
    "olive_light": Paint((0.55, 0.60, 0.42)),
    "helmet": Paint((0.22, 0.27, 0.18)),
    "rubber": Paint((0.12, 0.13, 0.12)),
    "steel": Paint((0.62, 0.67, 0.72)),
    "glass": Paint((0.10, 0.14, 0.20)),
    "skin": Paint((0.80, 0.60, 0.45)),
    "lamp": Paint((1.0, 0.90, 0.62), glow=0.5),
    "laser": Paint((0.36, 0.91, 1.0), glow=0.9),
    "warhead": Paint((1.0, 0.71, 0.15), glow=0.4),
    "load": Paint((0.45, 0.50, 0.55)),
    "team": Paint((0.10, 0.34, 0.95), glow=0.22),
}


def prism(material: str, base: list[Point], top: list[Point]) -> Solid:
    """Connects two outlines with the same number of points."""
    count = len(base)
    sides = [[i, (i + 1) % count, count + (i + 1) % count, count + i] for i in range(count)]
    return Solid(material, base + top, [list(range(count)), list(range(count, 2 * count)), *sides])


def profile(material: str, outline: list[tuple[float, float]], width: float, y: float = 0.0) -> Solid:
    """Extrudes a side view, given as (x, z), across the width of the vehicle."""
    left, right = y - width / 2, y + width / 2
    return prism(material, [(x, left, z) for x, z in outline], [(x, right, z) for x, z in outline])


def block(material: str, size: Point, x: float = 0.0, y: float = 0.0, z: float = 0.0) -> Solid:
    """A cuboid around (x, y) that stands on the height z."""
    length, width, height = size
    front, back = x + length / 2, x - length / 2
    return profile(material, [(back, z), (front, z), (front, z + height), (back, z + height)], width, y)


def cylinder(
    material: str,
    radius: float,
    length: float,
    centre: Point,
    axis: Literal["x", "y", "z"],
    end_radius: float | None = None,
) -> Solid:
    """An eight-sided cylinder that lies on a flat side, or a cone if the end towards +axis has its own radius."""

    def ring(ring_radius: float, along: float) -> list[Point]:
        # The flat sides, not the corners, are one radius from the centre, so that wheels touch the ground.
        reach = ring_radius / math.cos(math.pi / 8)
        points = []
        for i in range(8):
            angle = math.pi / 8 + i * math.pi / 4
            u, v = reach * math.cos(angle), reach * math.sin(angle)
            x, y, z = {"x": (along, u, v), "y": (u, along, v), "z": (u, v, along)}[axis]
            points.append((centre[0] + x, centre[1] + y, centre[2] + z))
        return points

    return prism(
        material,
        ring(radius, -length / 2),
        ring(radius if end_radius is None else end_radius, length / 2),
    )


def beam(material: str, start: Point, end: Point, thickness: float) -> Solid:
    """A square bar between two points that differ mainly in x."""
    half = thickness / 2
    corners = [(-half, -half), (half, -half), (half, half), (-half, half)]
    return prism(
        material,
        [(start[0], start[1] + y, start[2] + z) for y, z in corners],
        [(end[0], end[1] + y, end[2] + z) for y, z in corners],
    )


def ellipsoid(material: str, radii: Point, rings: int = 5, segments: int = 8) -> Solid:
    points: list[Point] = [(0.0, 0.0, -radii[2])]
    for ring in range(1, rings):
        polar = math.pi * ring / rings
        for segment in range(segments):
            turn = 2 * math.pi * segment / segments
            across = math.sin(polar)
            points.append(
                (radii[0] * across * math.cos(turn), radii[1] * across * math.sin(turn), -radii[2] * math.cos(polar))
            )
    points.append((0.0, 0.0, radii[2]))

    def index(ring: int, segment: int) -> int:
        return 1 + (ring - 1) * segments + segment % segments

    faces = []
    for segment in range(segments):
        faces.append([0, index(1, segment + 1), index(1, segment)])
        faces.append([len(points) - 1, index(rings - 1, segment), index(rings - 1, segment + 1)])
        for ring in range(1, rings - 1):
            faces.append(
                [
                    index(ring, segment),
                    index(ring, segment + 1),
                    index(ring + 1, segment + 1),
                    index(ring + 1, segment),
                ]
            )
    return Solid(material, points, faces)


def material(name: str) -> bpy.types.Material:
    if name in bpy.data.materials:
        return bpy.data.materials[name]
    paint = PAINTS[name]
    linear = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in paint.colour]
    created = bpy.data.materials.new(name)
    created.use_nodes = True
    nodes = created.node_tree.nodes
    nodes.clear()
    surface = nodes.new("ShaderNodeBsdfPrincipled")
    surface.inputs["Base Color"].default_value = (*linear, 1.0)
    surface.inputs["Roughness"].default_value = 1.0
    surface.inputs["Emission Color"].default_value = (*linear, 1.0)
    surface.inputs["Emission Strength"].default_value = paint.glow
    output = nodes.new("ShaderNodeOutputMaterial")
    created.node_tree.links.new(surface.outputs["BSDF"], output.inputs["Surface"])
    return created


def add_object(name: str, solids: list[Solid], pivot: Point = (0.0, 0.0, 0.0)) -> None:
    """Joins the solids into one object. Their points are relative to the pivot, around which the game turns it."""
    materials = list(dict.fromkeys(solid.material for solid in solids))
    points: list[Point] = []
    faces: list[list[int]] = []
    slots: list[int] = []
    for solid in solids:
        faces += [[len(points) + corner for corner in face] for face in solid.faces]
        slots += [materials.index(solid.material)] * len(solid.faces)
        points += solid.points

    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(points, [], faces)
    for used in materials:
        mesh.materials.append(material(used))
    for polygon, slot in zip(mesh.polygons, slots, strict=True):
        polygon.material_index = slot
    outward = bmesh.new()
    outward.from_mesh(mesh)
    bmesh.ops.recalc_face_normals(outward, faces=outward.faces)
    outward.to_mesh(mesh)
    outward.free()

    created = bpy.data.objects.new(name, mesh)
    created.location = pivot
    bpy.context.scene.collection.objects.link(created)


def add_wheels(columns: dict[str, float], y: float, radius: float, width: float) -> None:
    for column, x in columns.items():
        for side, wheel_y in (("left", y), ("right", -y)):
            add_object(
                f"wheel_{column}_{side}",
                [
                    cylinder("rubber", radius, width, (0.0, 0.0, 0.0), "y"),
                    # A bar instead of a round hub, so that one can see the wheel turn.
                    block("olive_light", (1.5 * radius, width + 0.04, 0.07), z=-0.035),
                ],
                pivot=(x, wheel_y, radius),
            )


def vielfrass() -> None:
    track = [(-0.72, 0.0), (0.72, 0.0), (0.92, 0.18), (0.80, 0.36), (-0.80, 0.36), (-0.92, 0.18)]
    hull = [(-0.85, 0.14), (0.62, 0.14), (0.86, 0.32), (0.52, 0.54), (-0.85, 0.54)]
    road_wheels = [-0.57, -0.19, 0.19, 0.57]
    skirts = [-0.50, 0.0, 0.50]
    hull_solids = [
        profile("olive", hull, 0.80),
        block("team", (0.36, 0.76, 0.06), x=-0.65, z=0.54),
        *(block("rubber", (0.06, 0.56, 0.06), x=-0.86, z=z) for z in (0.20, 0.31, 0.42)),
    ]
    for side in (1, -1):
        hull_solids += [
            profile("rubber", track, 0.26, side * 0.50),
            block("olive_dark", (1.6, 0.34, 0.08), y=side * 0.52, z=0.36),
            *(cylinder("steel", 0.12, 0.06, (x, side * 0.63, 0.14), "y") for x in road_wheels),
            *(block("olive", (0.44, 0.06, 0.18), x=x, y=side * 0.67, z=0.24) for x in skirts),
            block("olive_light", (0.42, 0.24, 0.12), x=-0.52, y=side * 0.55, z=0.44),
            block("lamp", (0.08, 0.14, 0.10), x=0.74, y=side * 0.52, z=0.44),
        ]
    add_object("hull", hull_solids)

    turret = [(-0.41, 0.0), (0.45, 0.0), (0.45, 0.10), (0.22, 0.28), (-0.36, 0.28)]
    add_object(
        "turret",
        [
            profile("olive_light", turret, 0.66),
            block("olive_dark", (0.14, 0.50, 0.16), x=-0.45, z=0.06),
            block("team", (0.26, 0.40, 0.06), x=-0.18, z=0.28),
            cylinder("olive_dark", 0.10, 0.10, (0.08, 0.16, 0.32), "z"),
            block("olive_dark", (0.36, 0.22, 0.20), x=0.58, z=0.0),
            block("olive_dark", (0.62, 0.12, 0.12), x=1.01, z=0.04),
            *(block("steel", (0.06, 0.24, 0.24), x=x, z=-0.02) for x in (0.86, 1.00, 1.14)),
            block("laser", (0.12, 0.20, 0.20), x=1.36, z=0.0),
        ],
        pivot=(-0.08, 0.0, 0.56),
    )


def spitzmaus() -> None:
    outline = [(-0.70, -0.36), (0.20, -0.36), (0.90, -0.05), (0.90, 0.05), (0.20, 0.36), (-0.70, 0.36)]
    cabin = [(-0.42, 0.50), (0.16, 0.50), (-0.02, 0.70), (-0.38, 0.70)]
    windscreen = [(0.100, 0.537), (0.130, 0.563), (0.031, 0.673), (0.001, 0.647)]
    add_object(
        "hull",
        [
            prism(
                "olive_light",
                [(x, y, 0.16) for x, y in outline],
                [(0.9 * x, 0.85 * y, 0.50) for x, y in outline],
            ),
            block("rubber", (0.12, 0.14, 0.12), x=0.89, z=0.26),
            *(block("lamp", (0.10, 0.10, 0.08), x=0.42, y=y, z=0.46) for y in (-0.16, 0.16)),
            profile("olive", cabin, 0.52),
            profile("glass", windscreen, 0.40),
            block("glass", (0.28, 0.55, 0.07), x=-0.17, z=0.56),
            block("team", (0.19, 0.50, 0.05), x=-0.53, z=0.50),
            cylinder("olive_dark", 0.13, 0.06, (-0.20, 0.0, 0.73), "z"),
            block("rubber", (0.20, 0.12, 0.10), x=-0.14, z=0.76),
            block("rubber", (0.40, 0.07, 0.07), x=0.16, z=0.78),
            block("olive_dark", (0.12, 0.10, 0.10), x=-0.12, y=0.11, z=0.76),
            cylinder("rubber", 0.16, 0.12, (-0.72, 0.0, 0.35), "x"),
            cylinder("olive_light", 0.07, 0.16, (-0.72, 0.0, 0.35), "x"),
            block("rubber", (0.05, 0.05, 0.50), x=-0.58, y=0.28, z=0.50),
        ],
    )
    add_wheels({"front": 0.34, "rear": -0.42}, y=0.38, radius=0.17, width=0.14)


def hamster() -> None:
    hull = [(-1.0, 0.18), (1.0, 0.18), (1.0, 0.50), (0.92, 0.68), (-0.90, 0.68), (-1.0, 0.55)]
    cab = [(0.385, 0.68), (0.935, 0.68), (0.935, 0.82), (0.80, 1.04), (0.385, 1.04)]
    windscreen = [(0.92, 0.84), (0.95, 0.85), (0.83, 1.04), (0.80, 1.03)]
    tank = [(-0.84, 0.68), (0.30, 0.68), (0.22, 0.88), (-0.72, 0.88)]
    intake = [(0.95, 0.10), (1.36, 0.04), (1.36, 0.12), (0.95, 0.26)]
    tooth = [(1.30, 0.03), (1.50, 0.03), (1.30, 0.15)]
    wheels = {"front": 0.70, "middle": 0.0, "rear": -0.70}
    solids = [
        profile("olive", hull, 0.92),
        profile("olive_dark", tank, 0.74),
        *(cylinder("olive_light", 0.13, 0.08, (x, 0.0, 0.90), "z") for x in (-0.52, -0.12)),
        cylinder("rubber", 0.06, 0.36, (-0.90, 0.30, 0.82), "z"),
        profile("olive_light", cab, 0.84),
        profile("glass", windscreen, 0.70),
        block("glass", (0.05, 0.50, 0.09), x=0.38, z=0.91),
        block("team", (0.36, 0.60, 0.05), x=0.59, z=1.04),
        profile("steel", intake, 1.10),
        cylinder("rubber", 0.09, 1.0, (1.14, 0.0, 0.27), "y"),
        *(profile("steel", tooth, 0.12, y) for y in (-0.48, -0.24, 0.0, 0.24, 0.48)),
    ]
    for side in (1, -1):
        solids += [
            # The headlamps are the eyes of the Hamster.
            cylinder("rubber", 0.13, 0.08, (0.95, side * 0.27, 0.74), "x"),
            cylinder("lamp", 0.09, 0.08, (1.00, side * 0.27, 0.74), "x"),
            beam("steel", (0.36, side * 0.42, 0.94), (-0.20, side * 0.27, 0.90), 0.09),
            *(block("olive_dark", (0.48, 0.18, 0.06), x=x, y=side * 0.51, z=0.42) for x in wheels.values()),
            block("olive_light", (0.34, 0.08, 0.15), x=-0.35, y=side * 0.48, z=0.50),
        ]
    add_object("hull", solids)
    # Full cheeks on both sides of the cab, wider than the hull.
    for side, y in (("left", 0.50), ("right", -0.50)):
        add_object(f"cheek_{side}", [ellipsoid("load", (0.36, 0.28, 0.30))], pivot=(0.56, y, 0.86))
    add_wheels(wheels, y=0.50, radius=0.20, width=0.16)


def soldier(left_hand: Point, right_hand: Point, gear: list[Solid]) -> None:
    corners = [(math.cos(math.pi * i / 3), math.sin(math.pi * i / 3)) for i in range(6)]
    arms = []
    for shoulder, hand in (((0.0, 0.19, 0.56), left_hand), ((0.0, -0.19, 0.56), right_hand)):
        x, y, z = hand
        arms += [beam("olive", shoulder, hand, 0.09), block("skin", (0.08, 0.08, 0.08), x=x, y=y, z=z - 0.04)]
    add_object(
        "body",
        [
            block("olive_light", (0.22, 0.30, 0.32), z=0.32),
            block("rubber", (0.24, 0.32, 0.06), z=0.35),
            block("team", (0.12, 0.26, 0.24), x=-0.17, z=0.36),
            # Visible from every direction, unlike the backpack.
            *(block("team", (0.20, 0.10, 0.05), y=y, z=0.63) for y in (-0.15, 0.15)),
            block("skin", (0.18, 0.16, 0.09), x=0.03, z=0.63),
            prism(
                "helmet",
                [(0.14 * x, 0.14 * y, 0.70) for x, y in corners],
                [(0.14 * x, 0.14 * y, 0.74) for x, y in corners],
            ),
            prism(
                "helmet",
                [(0.11 * x, 0.11 * y, 0.74) for x, y in corners],
                [(0.06 * x, 0.06 * y, 0.83) for x, y in corners],
            ),
            *arms,
            *gear,
        ],
    )
    for side, y in (("left", 0.07), ("right", -0.07)):
        add_object(
            f"leg_{side}",
            [
                block("olive_dark", (0.13, 0.11, 0.24), z=-0.24),
                block("rubber", (0.19, 0.12, 0.10), x=0.02, z=-0.32),
            ],
            pivot=(0.0, y, 0.32),
        )


def wehrpflichtiger() -> None:
    soldier(
        left_hand=(0.13, 0.17, 0.46),
        right_hand=(0.27, 0.09, 0.46),
        gear=[
            block("rubber", (0.32, 0.07, 0.09), x=0.14, y=0.14, z=0.43),
            block("rubber", (0.18, 0.06, 0.06), x=0.37, y=0.14, z=0.46),
            block("rubber", (0.07, 0.06, 0.12), x=0.20, y=0.14, z=0.33),
        ],
    )


def raketentrupp() -> None:
    gear = [
        cylinder("rubber", 0.065, 0.72, (0.10, 0.21, 0.66), "x"),
        cylinder("rubber", 0.10, 0.10, (-0.27, 0.21, 0.66), "x", end_radius=0.065),
        block("rubber", (0.06, 0.06, 0.14), x=0.20, y=0.21, z=0.48),
        block("steel", (0.08, 0.07, 0.09), x=0.20, y=0.12, z=0.69),
        cylinder("warhead", 0.085, 0.10, (0.48, 0.21, 0.66), "x"),
        cylinder("warhead", 0.085, 0.10, (0.58, 0.21, 0.66), "x", end_radius=0.03),
    ]
    # The spare rockets hang beside the backpack, so that its team colour stays visible.
    for x in (-0.14, -0.25):
        gear += [
            cylinder("olive_dark", 0.05, 0.34, (x, -0.19, 0.51), "z"),
            cylinder("warhead", 0.05, 0.10, (x, -0.19, 0.73), "z", end_radius=0.02),
        ]
    soldier(left_hand=(0.20, 0.21, 0.52), right_hand=(0.27, 0.12, 0.60), gear=gear)


UNITS: list[Callable[[], None]] = [hamster, wehrpflichtiger, raketentrupp, spitzmaus, vielfrass]


def main() -> None:
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for build in UNITS:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        build()
        path = OUTPUT / f"{build.__name__}.glb"
        bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", export_animations=False)
        print(f"wrote {path}")


if __name__ == "__main__":
    main()
