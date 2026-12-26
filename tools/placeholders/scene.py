import math, random, json, sys, os
import numpy as np
from PIL import Image
from engine import Cam, Scene, Frame, vnoise, hashgrid
import models as M

OUT = sys.argv[1] if len(sys.argv) > 1 else "out"
VARIANT = os.environ.get("SCENE_VARIANT", "normal")
os.makedirs(OUT, exist_ok=True)
W, H, S = 640, 360, 16.0
cam = Cam(W, H, S, 50)
rng = random.Random(11)
sc = Scene()

ROAD = lambda x: 22.6 + 0.1 * x
FIELD = (25.0, 10.5)
PADS = [(3.0, 13.9, 9.2, 18.4), (10.7, 15.3, 14.5, 18.8), (2.4, 9.0, 7.6, 12.2), (9.2, 8.9, 14.0, 12.2), (14.0, 9.6, 16.4, 11.4)]
GHOST = (15.0, 13.0, 17.0, 15.0)

# ---- Kulisse ----
M.plattenbau(sc, 4.5, 28.2, 5.2, 2.0, 7, rng)
M.plattenbau(sc, 12.0, 29.4, 3.6, 1.8, 5, rng, ruined=False)
M.plattenbau(sc, 30.5, 30.2, 4.4, 2.0, 6, rng)
M.mast(sc, 27.0, 19.0)
for x in range(1, 40, 6):
    M.lamp(sc, x, ROAD(x) - 2.3)
M.guardrail(sc, 0, ROAD(0) + 2.05, 17, ROAD(17) + 2.05)
M.guardrail(sc, 21, ROAD(21) + 2.05, 40, ROAD(40) + 2.05)
M.guardrail(sc, 3, ROAD(3) - 2.05, 10, ROAD(10) - 2.05)
M.sign(sc, 15.5, ROAD(15.5) + 2.3)
M.wreck(sc, 9.0, ROAD(9) + 0.7, 0.5, (0.50, 0.20, 0.16))
M.wreck(sc, 36.0, ROAD(36) - 0.8, -0.3, (0.75, 0.72, 0.55))
for (cx, cy, n, r) in [(2.5, 3.5, 12, 2.6), (37, 5.5, 14, 3.0), (36.5, 17, 9, 2.4), (1.2, 20.3, 4, 1.1), (9.5, 20.8, 3, 0.9), (31, 3.2, 5, 1.5), (21, 3.0, 4, 1.4)]:
    for _ in range(n):
        a, d = rng.random() * 6.3, math.sqrt(rng.random()) * r
        M.tree(sc, cx + math.cos(a) * d, cy + math.sin(a) * d * 0.8, rng, k=rng.uniform(0.85, 1.25))
for _ in range(26):
    x, y = rng.uniform(0, 40), rng.uniform(0, 21)
    if any(a - 0.5 < x < c + 0.5 and b - 0.5 < y < d + 0.5 for a, b, c, d in PADS) or math.hypot(x - FIELD[0], y - FIELD[1]) < 6.5:
        continue
    (M.bush if rng.random() < 0.7 else M.rock)(sc, x, y, rng)

# ---- Flimmerfeld ----
M.crystals(sc, FIELD[0], FIELD[1], rng, big=True)
sc.light(FIELD[0], FIELD[1] - 0.5, 2.2, M.glow(M.MAG, 0.7), 7.5, "glow")
n = 0
while n < 54:
    a, d = rng.random() * 6.3, 1.4 + math.sqrt(rng.random()) * 4.2
    x, y = FIELD[0] + math.cos(a) * d, FIELD[1] + math.sin(a) * d * 0.85
    if math.hypot(x - 20.6, y - 10.2) < 1.5:
        continue
    M.crystals(sc, x, y, rng)
    n += 1
for a in range(5):
    sc.light(FIELD[0] + math.cos(a * 1.26) * 3.2, FIELD[1] + math.sin(a * 1.26) * 2.6, 0.8, M.glow(M.MAG, 0.45), 3.4, "glow")

# ---- Basis Blau ----
B, R = M.BLUE, M.RED
M.kommandantur(sc, 6.1, 16.2, B)
M.reaktor(sc, 12.6, 17.1, B)
M.kaserne(sc, 5.0, 10.6, B)
M.raffinerie(sc, 11.6, 10.6, B)
M.lamp(sc, 9.6, 13.2); M.lamp(sc, 2.2, 13.0); M.lamp(sc, 14.6, 14.6)

# ---- Einheiten ----
M.hamster(sc, 20.4, 10.2, 0.15, B, full=True)
M.hamster(sc, 15.2, 10.5, math.pi, B, full=False)
tanks = [(17.2, 20.2), (19.8, 18.4), (17.6, 16.6)]
target = (24.2, 23.2)
lens = None
for i, (x, y) in enumerate(tanks):
    aim = math.atan2(target[1] - y, target[0] - x)
    l = M.vielfrass(sc, x, y, 0.5, B, turret=aim)
    if i == 1:
        lens = l
for (x, y) in [(13.4, 14.2), (14.2, 13.7), (12.8, 13.4), (13.9, 12.9)]:
    M.soldier(sc, x, y, 0.6, B)
for (x, y) in [(20.6, 15.2), (21.4, 14.7)]:
    M.soldier(sc, x, y, 0.8, B, rocket=True)
M.spitzmaus(sc, target[0], target[1], 3.6, R)
M.spitzmaus(sc, 28.5, 24.6, 3.3, R)
M.vielfrass(sc, 32.5, ROAD(32.5) + 0.3, math.pi + 0.1, R, turret=3.6)
for (x, y) in [(22.2, 24.3), (22.9, 24.8), (26.0, 23.4)]:
    M.soldier(sc, x, y, 3.9, R)
sc.light(target[0], target[1], 0.8, (0.6, 0.95, 1.0), 2.6, "glow")


def ground(wx, wy):
    n1 = vnoise(wx * 0.22, wy * 0.22, 1)
    n2 = vnoise(wx * 0.9 + 40, wy * 0.9, 2)
    n3 = vnoise(wx * 2.6, wy * 2.6, 3)
    px = hashgrid(np.round(wx * S).astype(np.int64), np.round(wy * S * 0.766).astype(np.int64), 5)
    g = np.empty(wx.shape + (3,))
    a, b, c = np.array([0.26, 0.33, 0.21]), np.array([0.32, 0.37, 0.22]), np.array([0.37, 0.37, 0.23])
    t = np.clip((n1 - 0.3) / 0.4, 0, 1)[..., None]
    g[:] = a * (1 - t) + b * t
    g = np.where((n2 + (px - 0.5) * 0.16 > 0.66)[..., None], c, g)
    g = np.where(((n3 > 0.72) & (n2 < 0.5))[..., None], g * 0.86, g)
    g = g * np.where(px > 0.94, 1.16, np.where(px < 0.07, 0.84, 1.0))[..., None]
    # dirt track refinery -> field, with tread marks
    tr = (np.abs(wy - 10.35 - 0.25 * np.sin(wx * 0.5)) < 0.75) & (wx > 15.5) & (wx < 20.5)
    dirt = np.array([0.36, 0.29, 0.20]) * (0.9 + 0.2 * n3)[..., None]
    g = np.where(tr[..., None], dirt, g)
    tm = tr & (np.abs(np.abs(wy - 10.35 - 0.25 * np.sin(wx * 0.5)) - 0.42) < 0.09)
    g = np.where(tm[..., None], g * 0.72, g)
    # scorched violet ground under the Flimmer
    d = np.hypot(wx - FIELD[0], (wy - FIELD[1]) / 0.85)
    k = (np.clip(1 - d / 6.4, 0, 1) ** 0.7 * 0.72)[..., None]
    g = g * (1 - k) + np.array([0.20, 0.10, 0.22]) * k
    # concrete pads
    for (x0, y0, x1, y1) in PADS:
        m = (wx > x0) & (wx < x1) & (wy > y0) & (wy < y1) & (n3 * 0.5 + np.minimum(np.minimum(wx - x0, x1 - wx), np.minimum(wy - y0, y1 - wy)) > 0.22)
        conc = np.array([0.47, 0.48, 0.47]) * (0.92 + 0.14 * n2)[..., None]
        line = ((wx % 1.0) < 0.07) | ((wy % 1.0) < 0.09)
        conc = np.where(line[..., None], conc * 0.8, conc)
        g = np.where(m[..., None], conc, g)
    # Autobahn
    dist = (wy - ROAD(wx)) / 1.005
    along = wx * 1.005
    ad = np.abs(dist)
    asph = np.array([0.19, 0.20, 0.23]) * (0.88 + 0.26 * n3)[..., None]
    crack = (np.abs(vnoise(wx * 1.7, wy * 1.7, 9) - 0.5) < 0.014)
    asph = np.where(crack[..., None], asph * 0.55, asph)
    edge = (ad > 1.52) & (ad < 1.64)
    dash = (ad < 0.07) & ((along % 2.6) < 1.4)
    asph = np.where((edge | dash)[..., None], np.array([0.78, 0.78, 0.74]) * (0.8 + 0.3 * n2)[..., None], asph)
    broken = (n2 > 0.70) & (ad > 0.9)
    road = (ad < 1.85) & ~broken
    g = np.where(road[..., None], asph, g)
    sh = (ad >= 1.85) & (ad < 2.15)
    g = np.where(sh[..., None], np.array([0.36, 0.34, 0.29]) * (0.9 + 0.2 * n3)[..., None], g)
    # placement preview
    x0, y0, x1, y1 = GHOST
    m = (wx > x0) & (wx < x1) & (wy > y0) & (wy < y1)
    bad = m & (wx > 16.0) & (wy < 14.0)
    if VARIANT == 'ghost_ok':
        bad = m & False
    if VARIANT == 'ghost_bad':
        bad = m
    tint = np.where(bad[..., None], np.array([1.0, 0.33, 0.28]), np.array([0.30, 1.0, 0.60]))
    gl = ((wx % 1.0) < 0.08) | ((wy % 1.0) < 0.1)
    kk = np.where(gl, 0.85, 0.42)[..., None]
    g = np.where(m[..., None], g * (1 - kk) + tint * kk, g)
    em = np.where(m[..., None], tint * np.where(gl, 0.5, 0.14)[..., None], 0.0)
    return g, em


frame = Frame(sc, cam, ground)
print("tris", len(sc.T))

TIMES = {
    "morgen":    dict(sun_dir=(0.85, -0.30, 0.42), sun_col=(0.95, 0.80, 0.70), amb=(0.42, 0.45, 0.56), emis_k=0.45, lamp_k=0.2, glow_k=0.25),
    "mittag":    dict(sun_dir=(0.25, -0.50, 0.90), sun_col=(1.00, 0.97, 0.90), amb=(0.48, 0.50, 0.54), emis_k=0.35, lamp_k=0.0,  glow_k=0.15),
    "daemmerung": dict(sun_dir=(-0.85, -0.36, 0.36), sun_col=(1.0, 0.60, 0.42), amb=(0.43, 0.42, 0.60), emis_k=0.80, lamp_k=0.75, glow_k=0.7),
    "nacht":     dict(sun_dir=(-0.30, -0.50, 0.80), sun_col=(0.22, 0.30, 0.50), amb=(0.17, 0.20, 0.36), emis_k=1.0, lamp_k=1.15,  glow_k=0.8),
}


def P(x, y, z=0.0):
    sx, sy, _ = cam.proj(np.array([x, y, z], float))
    return int(round(float(sx))), int(round(float(sy)))


def line_px(a, b):
    (x0, y0), (x1, y1) = a, b
    n = max(abs(x1 - x0), abs(y1 - y0)) + 1
    return [(int(round(x0 + (x1 - x0) * i / (n - 1))), int(round(y0 + (y1 - y0) * i / (n - 1)))) for i in range(n)]


# laser beam as extra emissive (bloomed with everything else)
beam = np.zeros((H, W, 3))
a, b = P(*lens), P(target[0], target[1], 0.5)
for (x, y) in line_px(a, b):
    if 0 <= x < W and 0 <= y < H:
        beam[y, x] = (0.85, 1.0, 1.0)
        if y + 1 < H:
            beam[y + 1, x] = np.maximum(beam[y + 1, x], (0.2, 0.75, 0.9))
by, bx = b[1], b[0]
beam[by - 2:by + 3, bx - 2:bx + 3] = (1.0, 1.0, 1.0)


def overlays(im):
    px = im.load()
    def put(x, y, c):
        if 0 <= x < W and 0 <= y < H:
            px[x, y] = c
    G, DK, AM, RD = (77, 255, 154), (10, 14, 18), (255, 182, 39), (255, 90, 77)
    hp = [1.0, 0.62, 0.9]
    if VARIANT == 'sel_building':
        cx, cy = P(11.6, 10.6, 0.9)
        x0, x1, y0, y1 = cx - 38, cx + 38, cy - 30, cy + 26
        for k in range(7):
            for (ax, ay, dx, dy) in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1), (x1, y1, -1, -1)):
                put(ax + dx * k, ay, G); put(ax, ay + dy * k, G)
        for i in range(-26, 27):
            for j in (0, 1, 2, 3):
                edge = j in (0, 3) or abs(i) == 26
                put(cx + i, y0 - 6 + j, DK if edge else (G if (i + 25) / 50 <= 0.8 else DK))
    for (x, y), h in zip(tanks if VARIANT != 'sel_building' else [], hp):
        cx, cy = P(x, y, 0.4)
        x0, x1, y0, y1 = cx - 19, cx + 19, cy - 15, cy + 13
        for k in range(5):
            for (ax, ay, dx, dy) in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1), (x1, y1, -1, -1)):
                put(ax + dx * k, ay, G); put(ax, ay + dy * k, G)
        for i in range(-13, 14):
            for j in (0, 1, 2):
                edge = j in (0, 2) or abs(i) == 13
                put(cx + i, y0 - 5 + j, DK if edge else ((G if h > 0.7 else AM) if (i + 12) / 24 <= h else DK))
    # enemy under fire: health bar
    cx, cy = P(target[0], target[1], 0.5)
    for i in range(-10, 11):
        for j in (0, 1, 2):
            edge = j in (0, 2) or abs(i) == 10
            put(cx + i, cy - 13 + j, DK if edge else (RD if (i + 9) / 18 <= 0.25 else DK))
    # infantry dissolving into TV static
    r2 = random.Random(3)
    cx, cy = P(24.6, 24.6, 0.4)
    for _ in range(26):
        x, y = cx + r2.randint(-4, 4), cy + r2.randint(-7, 5)
        v = r2.choice([(245, 246, 248), (20, 22, 26), (150, 156, 164)])
        put(x, y, v); put(x + 1, y, v)
    for i in range(-7, 8):
        put(cx + i, cy - 1, (245, 246, 248))
    # move marker (chevrons) and rally flag
    cx, cy = P(22.5, 20.5)
    for k in range(4):
        put(cx - k, cy - k, G); put(cx + k, cy - k, G); put(cx - k, cy - k + 4, G); put(cx + k, cy - k + 4, G)
    return im


imgs = {}
for name, kw in TIMES.items():
    im = frame.shade(extra_em=beam if name in ("daemmerung", "nacht") else beam * 0.8, colors=112, bloom_k=0.55, **kw)
    imgs[name] = overlays(im)
    im.save(f"{OUT}/szene_{name}.png")

# time-of-day strip: four vertical slices of the same frame
strip = Image.new("RGB", (W, H))
for i, name in enumerate(["morgen", "mittag", "daemmerung", "nacht"]):
    strip.paste(imgs[name].crop((272, 0, 432, H)), (i * 160, 0))
strip.save(f"{OUT}/tageszeiten.png")
for name in ("daemmerung", "nacht", "mittag", "tageszeiten"):
    src = strip if name == "tageszeiten" else imgs[name]
    src.resize((W * 2, H * 2), Image.NEAREST).save(f"{OUT}/preview_{name}.png")
json.dump({"tanks": [P(x, y, 0.4) for x, y in tanks], "target": P(*target), "ghost": [P(GHOST[0], GHOST[3]), P(GHOST[2], GHOST[1])]}, open(f"{OUT}/anchors.json", "w"))
