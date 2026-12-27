"""Shapes, colours and the GLB export that the model scripts share. Lengths are map cells, with +Z up."""

from __future__ import annotations

import math
from collections.abc import Callable
from pathlib import Path
from typing import Literal, NamedTuple

import bmesh
import bpy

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
    "concrete": Paint((0.58, 0.59, 0.57)),
    "concrete_dark": Paint((0.42, 0.43, 0.42)),
    "paving": Paint((0.49, 0.49, 0.45)),
    "brick": Paint((0.58, 0.34, 0.25)),
    "sand": Paint((0.63, 0.57, 0.41)),
    "plaster": Paint((0.66, 0.67, 0.65)),
    "white": Paint((0.80, 0.82, 0.82)),
    "red": Paint((0.85, 0.22, 0.18)),
    "wall_olive": Paint((0.50, 0.53, 0.44)),
    "roof_olive": Paint((0.33, 0.36, 0.30)),
    "wall_metal": Paint((0.52, 0.54, 0.55)),
    "roof_metal": Paint((0.36, 0.40, 0.44)),
    "crane": Paint((1.0, 0.71, 0.15)),
    "window": Paint((0.96, 0.66, 0.26), glow=0.3),
    "window_blue": Paint((0.30, 0.72, 0.80), glow=0.3),
    "flimmer": Paint((1.0, 0.24, 0.80), glow=0.7),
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


def write_models(builders: list[Callable[[], None]], output: Path) -> None:
    """Writes one GLB file per builder, named after the function."""
    output.mkdir(parents=True, exist_ok=True)
    for build in builders:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        build()
        path = output / f"{build.__name__}.glb"
        bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", export_animations=False)
        print(f"wrote {path}")
