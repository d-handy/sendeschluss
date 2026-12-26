import math, random, sys, os
import numpy as np
from PIL import Image
from engine import Cam, Scene, Frame, vnoise, hashgrid
import models as M
OUT = sys.argv[1]
NOON = dict(sun_dir=(0.45, -0.55, 0.8), sun_col=(1.0, 0.97, 0.9), amb=(0.48, 0.5, 0.54), emis_k=0.4, lamp_k=0, glow_k=0.1, bloom_k=0.3)

def grass(S):
    def g(wx, wy):
        n = vnoise(wx * 0.9 + 7, wy * 0.9, 2)
        px = hashgrid(np.round(wx * S).astype(np.int64), np.round(wy * S * 0.766).astype(np.int64), 5)
        c = np.where((n > 0.6)[..., None], np.array([0.36, 0.37, 0.23]), np.array([0.29, 0.35, 0.21]))
        c = c * np.where(px > 0.93, 1.15, np.where(px < 0.07, 0.85, 1.0))[..., None]
        return c, np.zeros_like(c)
    return g

def concrete(S):
    def g(wx, wy):
        n = vnoise(wx * 0.9 + 7, wy * 0.9, 2)
        c = np.array([0.45, 0.46, 0.45]) * (0.92 + 0.14 * n)[..., None]
        line = ((wx % 1.0) < 0.08) | ((wy % 1.0) < 0.1)
        c = np.where(line[..., None], c * 0.8, c)
        return c, np.zeros_like(c)
    return g

def shot(build, W, H, S, cx, cy, ground, colors=40, **kw):
    sc = Scene(); build(sc)
    cam = Cam(W, H, S, 50, ox=-cx, oy=-cy)
    k = dict(NOON); k.update(kw)
    return Frame(sc, cam, ground(S)).shade(colors=colors, **k)

B, R = M.BLUE, M.RED
units = {
    "hamster": lambda sc: M.hamster(sc, 0, 0, 0.45, B, full=True),
    "wehrpflichtiger": lambda sc: [M.soldier(sc, -0.5, 0.1, 0.5, B), M.soldier(sc, 0.4, -0.2, 0.5, B), M.soldier(sc, 0.1, 0.55, 0.5, B)],
    "raketentrupp": lambda sc: [M.soldier(sc, -0.35, 0.0, 0.5, B, rocket=True), M.soldier(sc, 0.45, 0.25, 0.5, B, rocket=True)],
    "spitzmaus": lambda sc: M.spitzmaus(sc, 0, 0, 0.45, B),
    "vielfrass": lambda sc: M.vielfrass(sc, 0, 0, 0.45, B, turret=0.8),
}
for name, b in units.items():
    shot(b, 64, 48, 16, 2.0, 1.45, grass).save(f"{OUT}/einheit_{name}.png")

# eight facings of the Vielfraß in both team colours
strip = Image.new("RGB", (8 * 48, 2 * 40))
for row, team in enumerate((B, R)):
    for i in range(8):
        a = i * math.pi / 4
        im = shot(lambda sc: M.vielfrass(sc, 0, 0, a, team), 48, 40, 16, 1.5, 1.2, grass)
        strip.paste(im, (i * 48, row * 40))
strip.save(f"{OUT}/drehung_vielfrass.png")

bld = {"kommandantur": (M.kommandantur, 3.6, 2.2), "reaktor": (M.reaktor, 3.2, 1.9), "raffinerie": (M.raffinerie, 3.2, 1.9), "kaserne": (M.kaserne, 3.2, 2.1), "werk": (M.werk, 3.2, 2.0)}
for name, (fn, cx, cy) in bld.items():
    shot(lambda sc: fn(sc, 0, 0, B), 64, 48, 10, cx, cy, concrete, colors=32).save(f"{OUT}/kachel_{name}.png")
# unit cameos for build tiles
for name, b in units.items():
    shot(b, 64, 48, 20, 1.6, 1.25, grass, colors=32).save(f"{OUT}/kachel_{name}.png")

# effects
def fx_flimmer(sc):
    rng = random.Random(4)
    M.crystals(sc, 0, 0.3, rng, big=True)
    for (x, y) in [(-1.6, -0.2), (1.5, 0.1), (-0.9, -0.9), (1.0, -0.8), (-1.9, 0.9), (2.0, 1.0)]:
        M.crystals(sc, x, y, rng)
    sc.light(0, 0, 2, M.glow(M.MAG, 0.8), 6, "glow")
shot(fx_flimmer, 96, 72, 16, 3.0, 1.1, grass, colors=48, sun_dir=(-0.3, -0.5, 0.8), sun_col=(0.22, 0.3, 0.5), amb=(0.17, 0.2, 0.36), emis_k=1.0, glow_k=0.9, bloom_k=0.6).save(f"{OUT}/fx_flimmer.png")
