# Placeholder renderer

Pure-Python software renderer for the pixel-art placeholders: the battle scene, unit and building sprites,
character busts and the crops for interface states. It needs only `numpy` and `Pillow` (no Blender, no GPU).
Every run produces the same files.

## Run

```bash
pip install numpy pillow
python3 scene.py out        # battle scene at four times of day (640 x 360) and the time-of-day strip
python3 sprites.py out      # unit sprites, Vielfrass turnaround, build-tile pictures, Flimmer effect
python3 portraits.py out    # five characters x four expressions, 96 x 96
python3 states.py out       # crops: valid and invalid building site, selected building
```

`scene.py` also writes `preview_*.png` (2x enlargements) and `anchors.json`; they are not kept in `assets/`.
The files in `assets/placeholders/` are the output of these four commands, sorted into folders.

## Files

- `engine.py`: orthographic camera (50 degree pitch, north up), z-buffer rasteriser, flat shading, planar shadows,
  point lights, bloom, object outlines, ordered dithering and palette reduction.
- `models.py`: low-poly models of the five units, five buildings and the scenery.
- `scene.py`: the example battle scene, its ground texture, the four lighting setups and the in-world markers.
  `SCENE_VARIANT=ghost_ok|ghost_bad|sel_building` switches the placement preview or selects the refinery.
- `sprites.py`: single-object renders on neutral ground.
- `portraits.py`: bust models and expressions.
- `states.py`: runs the scene variants and crops them.

## Limits

- The game concept plans placeholders generated through Blender. These scripts stand in for that during the
  design phase. They do not export meshes; the dimensions in `models.py` can serve as a reference.
- Display the output at an integer scale with nearest-neighbour filtering.
