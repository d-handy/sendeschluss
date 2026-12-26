"""Renders the scene variants for UI states and crops the relevant 96 x 72 regions."""
import os, subprocess, sys, tempfile
from PIL import Image

OUT = sys.argv[1] if len(sys.argv) > 1 else "out"
os.makedirs(OUT, exist_ok=True)
HERE = os.path.dirname(os.path.abspath(__file__))
CROPS = {"ghost_ok": ("zust_bau_ok", (200, 146, 296, 218)), "ghost_bad": ("zust_bau_bad", (200, 146, 296, 218)),
         "sel_building": ("zust_gebaeude", (130, 170, 226, 242))}
for variant, (name, box) in CROPS.items():
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([sys.executable, os.path.join(HERE, "scene.py"), tmp], check=True, env=dict(os.environ, SCENE_VARIANT=variant), stdout=subprocess.DEVNULL)
        Image.open(os.path.join(tmp, "szene_daemmerung.png")).crop(box).save(os.path.join(OUT, name + ".png"))
