import math, random
from engine import box, frustum, sphere, extrude, gable, seg

OLIVE = (0.43, 0.48, 0.33); OLIVE_D = (0.29, 0.33, 0.23); OLIVE_L = (0.55, 0.60, 0.42)
DARK = (0.12, 0.13, 0.12); CONC = (0.58, 0.59, 0.57); CONC_D = (0.42, 0.43, 0.42); STEEL = (0.62, 0.67, 0.72)
BLUE = (0.10, 0.34, 0.95); RED = (0.92, 0.20, 0.16); MAG = (1.0, 0.24, 0.80); CYAN = (0.36, 0.91, 1.0)
AMBER = (1.0, 0.71, 0.15); GLASS = (0.10, 0.14, 0.20); WHITE = (0.92, 0.93, 0.92)


def glow(c, k):
    return tuple(v * k for v in c)


def vielfrass(sc, x, y, a, team, turret=None):
    o = sc.new_obj(); P = (x, y, 0); t = a if turret is None else turret
    for sy in (-0.52, 0.52):
        sc.add(*box(1.85, 0.3, 0.36, dy=sy), DARK, oid=o, rot=a, pos=P)
        sc.add(*box(1.6, 0.34, 0.08, dy=sy, dz=0.36), OLIVE_D, oid=o, rot=a, pos=P)
    sc.add(*box(1.7, 0.8, 0.4, dz=0.14), OLIVE, oid=o, rot=a, pos=P)
    sc.add(*box(0.5, 0.8, 0.06, dx=-0.58, dz=0.54), team, glow(team, 0.22), oid=o, rot=a, pos=P)
    sc.add(*box(0.3, 0.5, 0.1, dx=0.62, dz=0.54), OLIVE_D, oid=o, rot=a, pos=P)
    # turret rotates on its own
    rel = t - a
    c, s = math.cos(rel), math.sin(rel)
    def tp(dx, dy):
        return (-0.08 + dx * c - dy * s, dx * s + dy * c)
    tx, ty = tp(0, 0)
    sc.add(*box(0.82, 0.66, 0.28, dx=tx, dy=ty, dz=0.56, r=rel), OLIVE_L, oid=o, rot=a, pos=P)
    tx, ty = tp(-0.2, 0)
    sc.add(*box(0.26, 0.4, 0.06, dx=tx, dy=ty, dz=0.84, r=rel), team, glow(team, 0.22), oid=o, rot=a, pos=P)
    tx, ty = tp(0.85, 0)
    sc.add(*box(0.95, 0.14, 0.14, dx=tx, dy=ty, dz=0.63, r=rel), OLIVE_D, oid=o, rot=a, pos=P)
    tx, ty = tp(1.36, 0)
    sc.add(*box(0.12, 0.2, 0.2, dx=tx, dy=ty, dz=0.60, r=rel), CYAN, glow(CYAN, 0.9), oid=o, rot=a, pos=P)
    # world position of the lens, for laser beams
    wx = x + math.cos(a) * (-0.08) + math.cos(t) * 1.42
    wy = y + math.sin(a) * (-0.08) + math.sin(t) * 1.42
    return (wx, wy, 0.7)


def spitzmaus(sc, x, y, a, team):
    o = sc.new_obj(); P = (x, y, 0)
    for dx in (-0.42, 0.34):
        for dy in (-0.38, 0.38):
            sc.add(*box(0.34, 0.14, 0.34, dx=dx, dy=dy), DARK, oid=o, rot=a, pos=P)
    poly = [(-0.7, -0.36), (0.25, -0.36), (0.85, 0.0), (0.25, 0.36), (-0.7, 0.36)]
    sc.add(*extrude(poly, 0.16, 0.5), OLIVE_L, oid=o, rot=a, pos=P)
    sc.add(*box(0.5, 0.56, 0.2, dx=-0.18, dz=0.5), OLIVE, oid=o, rot=a, pos=P)
    sc.add(*box(0.28, 0.5, 0.05, dx=-0.5, dz=0.5), team, glow(team, 0.22), oid=o, rot=a, pos=P)
    sc.add(*box(0.5, 0.07, 0.07, dx=0.2, dz=0.72), DARK, oid=o, rot=a, pos=P)


def hamster(sc, x, y, a, team, full=True):
    o = sc.new_obj(); P = (x, y, 0)
    for dx in (-0.7, 0.0, 0.7):
        for dy in (-0.5, 0.5):
            sc.add(*box(0.4, 0.16, 0.4, dx=dx, dy=dy), DARK, oid=o, rot=a, pos=P)
    sc.add(*box(2.0, 0.92, 0.5, dz=0.18), OLIVE, oid=o, rot=a, pos=P)
    sc.add(*box(0.55, 0.84, 0.36, dx=0.66, dz=0.68), OLIVE_L, oid=o, rot=a, pos=P)
    sc.add(*box(0.1, 0.7, 0.2, dx=0.92, dz=0.76), GLASS, oid=o, rot=a, pos=P)
    sc.add(*box(0.4, 0.6, 0.05, dx=0.64, dz=1.04), team, glow(team, 0.22), oid=o, rot=a, pos=P)
    cheek = MAG if full else (0.45, 0.5, 0.55)
    for dy in (-0.3, 0.3):
        sc.add(*sphere(0.42, 0.36, 0.4, dx=-0.38, dy=dy, dz=0.98), cheek, glow(MAG, 0.5) if full else (0, 0, 0), oid=o, rot=a, pos=P)
    sc.add(*box(0.5, 1.1, 0.14, dx=1.2, dz=0.1), STEEL, oid=o, rot=a, pos=P)
    if full:
        sc.light(x, y, 1.2, glow(MAG, 0.5), 2.2, "glow")


def soldier(sc, x, y, a, team, rocket=False):
    o = sc.new_obj(); P = (x, y, 0)
    sc.add(*box(0.2, 0.2, 0.32), OLIVE_D, oid=o, rot=a, pos=P)
    sc.add(*box(0.26, 0.3, 0.32, dz=0.32), OLIVE, oid=o, rot=a, pos=P)
    sc.add(*box(0.1, 0.24, 0.2, dx=-0.16, dz=0.36), team, glow(team, 0.22), oid=o, rot=a, pos=P)
    sc.add(*box(0.2, 0.2, 0.17, dz=0.64), (0.22, 0.27, 0.18), oid=o, rot=a, pos=P)
    if rocket:
        sc.add(*box(0.72, 0.1, 0.1, dx=0.1, dy=0.2, dz=0.6), DARK, oid=o, rot=a, pos=P)
        sc.add(*box(0.12, 0.14, 0.14, dx=0.5, dy=0.2, dz=0.58), AMBER, glow(AMBER, 0.4), oid=o, rot=a, pos=P)
    else:
        sc.add(*box(0.4, 0.07, 0.07, dx=0.22, dy=0.14, dz=0.44), DARK, oid=o, rot=a, pos=P)


def tree(sc, x, y, rng, k=1.0):
    o = sc.new_obj()
    g = rng.choice([(0.16, 0.30, 0.20), (0.19, 0.34, 0.21), (0.14, 0.26, 0.19), (0.22, 0.36, 0.20)])
    sc.add(*box(0.14, 0.14, 0.45 * k), (0.25, 0.19, 0.13), oid=o, pos=(x, y, 0))
    ph = rng.random() * 3
    sc.add(*frustum(0.62 * k, 0.0, 1.0 * k, n=6, phase=ph), g, oid=o, pos=(x, y, 0.35 * k))
    sc.add(*frustum(0.46 * k, 0.0, 0.85 * k, n=6, phase=ph + 0.5), tuple(v * 1.12 for v in g), oid=o, pos=(x, y, 0.95 * k))


def bush(sc, x, y, rng):
    g = rng.choice([(0.24, 0.36, 0.20), (0.30, 0.38, 0.20), (0.36, 0.36, 0.22)])
    sc.add(*sphere(0.34, 0.3, 0.26, nlat=3, nlon=6), g, pos=(x, y, 0.1))


def rock(sc, x, y, rng):
    s = 0.25 + rng.random() * 0.3
    sc.add(*frustum(s, s * 0.35, s * 0.9, n=5, phase=rng.random() * 3, apex=(rng.uniform(-0.1, 0.1), 0)),
           (0.44, 0.45, 0.46), pos=(x, y, 0))


def lamp(sc, x, y, col=(1.0, 0.70, 0.34)):
    o = sc.new_obj()
    sc.add(*box(0.12, 0.12, 2.3), (0.32, 0.34, 0.37), oid=o, pos=(x, y, 0))
    sc.add(*box(0.6, 0.2, 0.1, dx=0.24, dz=2.3), (0.32, 0.34, 0.37), oid=o, pos=(x, y, 0))
    sc.add(*box(0.32, 0.2, 0.07, dx=0.38, dz=2.23), col, glow(col, 0.95), oid=o, pos=(x, y, 0))
    sc.light(x + 0.4, y - 0.3, 2.0, glow(col, 2.0), 5.4, "lamp")


def crystals(sc, x, y, rng, big=False):
    o = sc.new_obj()
    n = 5 if big else rng.choice([2, 2, 3])
    for i in range(n):
        if big:
            h = [4.3, 3.0, 2.4, 1.9, 1.5][i]; r = [0.62, 0.5, 0.42, 0.4, 0.36][i]
            ang = i * 1.4; dd = 0 if i == 0 else 0.75
        else:
            h = rng.uniform(0.45, 1.25); r = rng.uniform(0.13, 0.22); ang = rng.random() * 6.3; dd = rng.uniform(0, 0.3)
        c = rng.choice([(1.0, 0.24, 0.80), (0.86, 0.14, 0.66), (1.0, 0.50, 0.88)])
        lean = (rng.uniform(-0.25, 0.25) * h * 0.4, rng.uniform(-0.2, 0.2) * h * 0.3)
        sc.add(*frustum(r, r * 0.12, h, n=4, phase=rng.random() * 3, apex=lean), c, glow(c, 0.38),
               oid=o, pos=(x + math.cos(ang) * dd, y + math.sin(ang) * dd, 0))


def plattenbau(sc, x, y, w, d, floors, rng, ruined=True):
    o = sc.new_obj(); fh = 0.75; h = floors * fh
    sc.add(*box(w, d, h), (0.50, 0.51, 0.50), oid=o, pos=(x, y, 0))
    cols = int(w / 0.75)
    for f in range(floors):
        sc.add(*box(w + 0.04, 0.05, 0.1, dy=-d / 2, dz=f * fh), (0.38, 0.39, 0.39), oid=o, pos=(x, y, 0))
        for cix in range(cols):
            wx = -w / 2 + 0.4 + cix * (w - 0.8) / max(cols - 1, 1)
            r = rng.random()
            if r < 0.10:
                c, e = CYAN, glow(CYAN, 0.8)
            elif r < 0.16:
                c, e = AMBER, glow(AMBER, 0.6)
            else:
                c, e = GLASS, (0, 0, 0)
            sc.add(*box(0.36, 0.06, 0.38, dx=wx, dy=-d / 2, dz=f * fh + 0.22), c, e, oid=o, pos=(x, y, 0))
    if ruined:
        sc.add(*box(w * 0.4, d * 1.02, fh * 1.4, dx=w * 0.3, dz=h - fh * 1.4 + 0.02), (0.2, 0.2, 0.21), oid=o, pos=(x, y, 0))
    sc.add(*box(0.5, 0.5, 0.5, dx=-w * 0.25, dz=h), CONC_D, oid=o, pos=(x, y, 0))


def mast(sc, x, y, h=9.0):
    o = sc.new_obj(); rb, rt = 0.75, 0.1
    def ring(z):
        r = rb + (rt - rb) * z / h
        return [(x - r, y - r, z), (x + r, y - r, z), (x + r, y + r, z), (x - r, y + r, z)]
    levels = [0, 1.5, 3.0, 4.5, 6.0, 7.5, h]
    for i in range(len(levels) - 1):
        a, b = ring(levels[i]), ring(levels[i + 1])
        c = WHITE if i % 2 else (0.85, 0.22, 0.18)
        for k in range(4):
            sc.add(*seg(a[k], b[k], 0.07), c, oid=o)
            sc.add(*seg(b[k], b[(k + 1) % 4], 0.05), c, oid=o)
            sc.add(*seg(a[k], b[(k + 1) % 4], 0.04), c, oid=o)
    sc.add(*box(0.12, 0.12, 1.4), STEEL, oid=o, pos=(x, y, h))
    for z in (h + 1.4, 6.0, 3.0):
        sc.add(*box(0.22, 0.22, 0.2), RED, glow(RED, 1.0), oid=o, pos=(x, y, z))
    sc.add(*frustum(0.12, 0.5, 0.3, n=8), WHITE, oid=o, pos=(x - 0.5, y - 0.5, 5.2))
    sc.light(x, y, h + 1.2, glow(RED, 0.5), 3.0, "glow")


def kommandantur(sc, x, y, team):
    o = sc.new_obj(); P = (x, y, 0)
    sc.add(*box(5.2, 3.2, 1.6), CONC, oid=o, pos=P)
    sc.add(*box(2.4, 2.2, 1.0, dx=-1.2, dy=0.3, dz=1.6), (0.66, 0.67, 0.65), oid=o, pos=P)
    sc.add(*box(5.26, 0.08, 0.26, dy=-1.6, dz=1.12), team, glow(team, 0.2), oid=o, pos=P)
    for i in range(7):
        sc.add(*box(0.4, 0.07, 0.42, dx=-2.2 + i * 0.72, dy=-1.6, dz=0.42), AMBER, glow(AMBER, 0.55), oid=o, pos=P)
    for i in range(3):
        sc.add(*box(0.4, 0.07, 0.36, dx=-1.9 + i * 0.7, dy=0.3 - 1.1, dz=2.0), CYAN, glow(CYAN, 0.5), oid=o, pos=P)
    sc.add(*box(0.14, 0.14, 0.5, dx=1.5, dy=0.2, dz=1.6), STEEL, oid=o, pos=P)
    sc.add(*frustum(0.18, 0.85, 0.4, n=10, dx=1.5, dy=0.2, dz=2.05), (0.86, 0.88, 0.9), oid=o, pos=P)
    sc.add(*box(0.1, 0.1, 2.4, dx=2.3, dy=-1.2, dz=1.6), STEEL, oid=o, pos=P)
    sc.add(*box(0.8, 0.06, 0.45, dx=2.75, dy=-1.2, dz=3.5), team, glow(team, 0.22), oid=o, pos=P)
    sc.add(*box(0.8, 0.5, 0.3, dx=0.2, dy=1.0, dz=1.6), CONC_D, oid=o, pos=P)


def reaktor(sc, x, y, team):
    o = sc.new_obj(); P = (x, y, 0)
    sc.add(*box(2.8, 2.6, 0.8), CONC, oid=o, pos=P)
    sc.add(*sphere(1.05, 1.05, 1.0, nlat=6, nlon=10, dz=0.8), (0.78, 0.80, 0.80), oid=o, pos=P)
    sc.add(*box(2.86, 0.08, 0.2, dy=-1.3, dz=0.5), team, glow(team, 0.2), oid=o, pos=P)
    sc.add(*frustum(0.3, 0.22, 2.0, n=8, dx=1.0, dy=0.85, dz=0.8), (0.7, 0.71, 0.7), oid=o, pos=P)
    sc.add(*frustum(0.25, 0.24, 0.3, n=8, dx=1.0, dy=0.85, dz=2.3), RED, oid=o, pos=P)
    sc.add(*box(0.26, 0.07, 0.26, dx=0.95, dy=-1.3, dz=0.14), WHITE, oid=o, pos=P)
    sc.add(*box(0.5, 0.07, 0.24, dx=-0.9, dy=-1.3, dz=0.12), AMBER, glow(AMBER, 0.5), oid=o, pos=P)
    sc.light(x, y - 1.6, 0.8, glow(AMBER, 0.35), 2.4, "lamp")


def raffinerie(sc, x, y, team):
    o = sc.new_obj(); P = (x, y, 0)
    sc.add(*box(3.8, 2.4, 1.0), CONC, oid=o, pos=P)
    sc.add(*box(3.86, 0.08, 0.2, dy=-1.2, dz=0.62), team, glow(team, 0.2), oid=o, pos=P)
    for dx in (-1.15, 0.1):
        sc.add(*frustum(0.55, 0.55, 1.5, n=10, dx=dx, dy=0.3, dz=1.0), (0.72, 0.74, 0.73), oid=o, pos=P)
        sc.add(*frustum(0.57, 0.57, 0.18, n=10, dx=dx, dy=0.3, dz=1.7), MAG, glow(MAG, 0.7), oid=o, pos=P)
    sc.add(*box(1.0, 0.9, 0.7, dx=1.3, dy=0.4, dz=1.0), CONC_D, oid=o, pos=P)
    sc.add(*box(2.6, 0.12, 0.12, dx=-0.2, dy=-0.7, dz=1.0), MAG, glow(MAG, 0.7), oid=o, pos=P)
    sc.add(*box(0.9, 0.07, 0.6, dx=1.2, dy=-1.2, dz=0.0), DARK, oid=o, pos=P)
    sc.light(x - 0.5, y, 2.4, glow(MAG, 0.5), 3.2, "glow")


def kaserne(sc, x, y, team):
    o = sc.new_obj(); P = (x, y, 0)
    sc.add(*box(4.6, 2.2, 0.9), (0.50, 0.53, 0.44), oid=o, pos=P)
    sc.add(*gable(4.8, 2.4, 0.7, dz=0.9), (0.33, 0.36, 0.30), oid=o, pos=P)
    sc.add(*box(4.66, 0.08, 0.16, dy=-1.1, dz=0.72), team, glow(team, 0.2), oid=o, pos=P)
    for i in range(5):
        if i == 2:
            sc.add(*box(0.5, 0.07, 0.6, dx=0, dy=-1.1), DARK, oid=o, pos=P)
        else:
            sc.add(*box(0.4, 0.07, 0.3, dx=-1.8 + i * 0.9, dy=-1.1, dz=0.3), AMBER, glow(AMBER, 0.5), oid=o, pos=P)


def werk(sc, x, y, team):
    o = sc.new_obj(); P = (x, y, 0)
    sc.add(*box(4.4, 2.8, 1.3), (0.52, 0.54, 0.55), oid=o, pos=P)
    for i in range(3):
        sc.add(*gable(1.4, 2.8, 0.5, dx=-1.46 + i * 1.46, dz=1.3), (0.36, 0.40, 0.44), oid=o, pos=P)
    sc.add(*box(4.46, 0.08, 0.2, dy=-1.4, dz=1.0), team, glow(team, 0.2), oid=o, pos=P)
    sc.add(*box(1.6, 0.07, 0.85, dx=-0.9, dy=-1.4), DARK, oid=o, pos=P)
    sc.add(*box(0.9, 0.07, 0.3, dx=1.2, dy=-1.4, dz=0.4), AMBER, glow(AMBER, 0.5), oid=o, pos=P)
    sc.add(*box(0.16, 0.16, 2.6, dx=2.5, dy=-0.6), AMBER, oid=o, pos=P)
    sc.add(*box(1.8, 0.14, 0.14, dx=1.8, dy=-0.6, dz=2.6), AMBER, oid=o, pos=P)


def guardrail(sc, x0, y0, x1, y1):
    o = sc.new_obj()
    n = int(abs(x1 - x0) / 1.5)
    for i in range(n + 1):
        t = i / max(n, 1)
        sc.add(*box(0.1, 0.1, 0.4), STEEL, oid=o, pos=(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, 0))
    sc.add(*seg((x0, y0, 0.38), (x1, y1, 0.38), 0.07), (0.72, 0.75, 0.78), oid=o)


def sign(sc, x, y):
    o = sc.new_obj()
    for dx in (-1.3, 1.3):
        sc.add(*box(0.12, 0.12, 2.2), STEEL, oid=o, pos=(x + dx, y, 0))
    sc.add(*box(3.0, 0.1, 1.0, dz=1.6), (0.10, 0.28, 0.72), oid=o, pos=(x, y, 0))
    sc.add(*box(2.0, 0.05, 0.12, dx=-0.3, dy=-0.06, dz=2.2), WHITE, oid=o, pos=(x, y, 0))
    sc.add(*box(1.4, 0.05, 0.12, dx=-0.6, dy=-0.06, dz=1.9), WHITE, oid=o, pos=(x, y, 0))


def wreck(sc, x, y, a, col):
    o = sc.new_obj(); P = (x, y, 0)
    sc.add(*box(1.1, 0.5, 0.28, dz=0.05), col, oid=o, rot=a, pos=P)
    sc.add(*box(0.55, 0.46, 0.2, dx=-0.08, dz=0.33), tuple(v * 0.7 for v in col), oid=o, rot=a, pos=P)
