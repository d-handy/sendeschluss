import math, sys, os
import numpy as np
from PIL import Image
from engine import Cam, Scene, Frame, box, frustum, sphere, seg

OUT = sys.argv[1]
GOLD = (1.0, 0.78, 0.28); DARK = (0.08, 0.08, 0.10); WHITE = (0.92, 0.92, 0.90)

EXPR = {
    "neutral":   dict(bi=0.00, bo=0.00, mouth="flat", lid=0.0),
    "streng":    dict(bi=-0.09, bo=0.05, mouth="frown", lid=0.04),
    "zufrieden": dict(bi=0.04, bo=0.02, mouth="smile", lid=0.02),
    "spricht":   dict(bi=0.05, bo=0.03, mouth="open", lid=0.0),
}


class Bust:
    def __init__(self, sc, rot, skin, cloth, hair, wide=2.4, jaw=1.0, lip=(0.45, 0.2, 0.2)):
        self.sc, self.rot, self.o = sc, rot, sc.new_obj()
        self.skin, self.cloth, self.hair, self.wide, self.jaw, self.lip = skin, cloth, hair, wide, jaw, lip
        self.lidcol = None

    def a(self, mesh, col, em=(0, 0, 0)):
        self.sc.add(mesh[0], mesh[1], col, em, oid=self.o, rot=self.rot)

    def dk(self, c, k=0.8):
        return tuple(v * k for v in c)

    def body(self, uniform=True):
        w, c, s = self.wide, self.cloth, self.skin
        if not uniform:
            self.a(sphere(w, 1.0, 1.2, nlat=8, nlon=16, dz=0.7), c)
            self.a(box(w * 1.6, 1.7, 0.9, dz=-0.3), c)
            self.a(frustum(0.5, 0.45, 1.0, n=10, dz=1.6), self.dk(s, 0.9))
            return
        self.a(sphere(w, 1.0, 1.2, nlat=8, nlon=16, dz=0.7), c)
        self.a(box(w * 1.6, 1.7, 0.9, dz=-0.3), c)
        for sx in (-1, 1):
            self.a(box(0.95, 0.55, 0.1, dx=sx * w * 0.62, dy=-0.05, dz=1.58), self.dk(c, 0.7))
            self.a(box(0.7, 0.08, 0.1, dx=sx * 1.05, dy=-0.9, dz=0.8), self.dk(c, 0.72))
            self.a(box(0.1, 0.08, 0.1, dx=sx * 1.05, dy=-0.93, dz=0.68), GOLD)
        self.a(frustum(0.5, 0.45, 1.0, n=10, dz=1.6), self.dk(s, 0.9))
        self.a(frustum(0.66, 0.58, 0.42, n=10, dz=1.5), self.dk(c, 0.8))
        self.a(box(0.5, 0.2, 0.66, dy=-0.9, dz=0.88), WHITE)
        self.a(box(0.2, 0.22, 0.62, dy=-0.94, dz=0.86), DARK)
        self.a(box(0.26, 0.22, 0.16, dy=-0.94, dz=1.42), DARK)
        for z in (0.2, 0.5):
            self.a(box(0.12, 0.08, 0.12, dy=-1.02, dz=z), GOLD)

    def head(self, e, gaze=0.0):
        s, j = self.skin, self.jaw
        self.a(frustum(0.66 * j, 0.95 * j, 0.95, n=12, dy=-0.08, dz=2.58, apex=(0, 0.08)), s)
        self.a(sphere(0.5 * j, 0.5, 0.26, nlat=4, nlon=10, dy=-0.24, dz=2.62), s)
        self.a(sphere(0.96 * j, 1.0, 0.96, nlat=9, nlon=16, dz=3.72), s)
        for sx in (-1, 1):
            self.a(box(0.14, 0.3, 0.46, dx=sx * 0.97 * j, dy=0.08, dz=3.25), self.dk(s, 0.85))
            self.a(box(0.34, 0.1, 0.17, dx=sx * 0.37, dy=-0.9, dz=3.56), WHITE)
            self.a(box(0.13, 0.12, 0.15, dx=sx * 0.37 + gaze, dy=-0.93, dz=3.58), DARK)
            self.a(box(0.38, 0.16, 0.06 + e["lid"], dx=sx * 0.37, dy=-0.92, dz=3.72 - e["lid"]), self.lidcol or self.dk(s, 0.78))
            self.a(seg((sx * 0.13, -1.0, 3.86 + e["bi"]), (sx * 0.62, -0.9, 3.87 + e["bo"]), 0.05), self.hair)
        self.a(seg((0, -0.98, 3.72), (0, -1.3, 3.22), 0.09), self.dk(s, 1.04))
        self.a(box(0.3, 0.24, 0.15, dy=-1.16, dz=3.12), self.dk(s, 0.9))
        m, L = e["mouth"], self.lip
        if m == "flat":
            self.a(seg((-0.26, -0.84, 2.88), (0.26, -0.84, 2.88), 0.045), L)
        elif m == "smile":
            for sx in (-1, 1):
                self.a(seg((0, -0.86, 2.84), (sx * 0.32, -0.8, 2.95), 0.045), L)
        elif m == "frown":
            for sx in (-1, 1):
                self.a(seg((0, -0.86, 2.92), (sx * 0.3, -0.8, 2.82), 0.045), L)
        elif m == "grin":
            self.a(box(0.66, 0.1, 0.2, dy=-0.84, dz=2.78), DARK)
            self.a(box(0.58, 0.12, 0.12, dy=-0.85, dz=2.82), WHITE)
            for sx in (-1, 1):
                self.a(seg((sx * 0.3, -0.84, 2.96), (sx * 0.42, -0.8, 3.04), 0.04), L)
        else:
            self.a(box(0.36, 0.1, 0.24, dy=-0.84, dz=2.72), DARK)
            self.a(box(0.3, 0.12, 0.07, dy=-0.85, dz=2.89), WHITE)
            self.a(seg((-0.2, -0.86, 2.99), (0.2, -0.86, 2.99), 0.04), L)

    def cap(self, crown, band, braid=None, r=1.08, badge=GOLD):
        self.a(frustum(r, r, 0.4, n=14, dz=4.18), band)
        self.a(frustum(r, r * 1.32, 0.45, n=14, dz=4.58), crown)
        self.a(frustum(r * 1.32, r * 1.1, 0.12, n=14, dz=5.03), self.dk(crown, 1.1))
        self.a(box(1.6 * r, 0.75, 0.1, dy=-1.15 * r, dz=4.16), DARK)
        if braid:
            self.a(box(1.3 * r, 0.1, 0.1, dy=-1.05 * r, dz=4.28), braid, tuple(v * 0.3 for v in braid))
        self.a(box(0.3, 0.1, 0.3, dy=-1.22 * r, dz=4.66), badge, tuple(v * 0.3 for v in badge))


def kniffka(sc, e):
    b = Bust(sc, 0.0, (0.86, 0.66, 0.52), (0.38, 0.42, 0.35), (0.35, 0.30, 0.25), wide=2.5, jaw=1.08)
    b.body(); b.head(e)
    b.a(sphere(0.62, 0.4, 0.22, nlat=4, nlon=8, dy=-0.36, dz=2.46), (0.84, 0.64, 0.50))      # double chin
    b.cap((0.40, 0.44, 0.37), (0.16, 0.18, 0.16))
    b.a(sphere(0.46, 0.16, 0.15, nlat=4, nlon=8, dy=-0.92, dz=3.02), (0.30, 0.24, 0.18))     # moustache
    for sx in (-1, 1):
        b.a(box(0.52, 0.05, 0.36, dx=sx * 0.38, dy=-1.02, dz=3.48), DARK)
        b.a(box(0.4, 0.06, 0.24, dx=sx * 0.38, dy=-1.04, dz=3.54), (0.72, 0.86, 0.92), (0.1, 0.14, 0.16))
        b.a(box(0.1, 0.07, 0.1, dx=sx * 0.38, dy=-1.06, dz=3.6), DARK)
        b.a(box(0.3, 0.6, 0.5, dx=sx * 0.95, dy=0.3, dz=3.5), (0.42, 0.38, 0.33))                 # side hair
        for k in range(3):
            b.a(box(0.5, 0.1, 0.06, dx=sx * 1.55, dy=-0.3, dz=1.7 + k * 0.0 - 0.0), (0.8, 0.82, 0.84))
    b.a(box(0.2, 0.05, 0.05, dy=-1.03, dz=3.64), DARK)


def blitz(sc, e):
    b = Bust(sc, 0.2, (0.93, 0.73, 0.62), (0.36, 0.41, 0.40), (0.14, 0.10, 0.10), wide=2.1, jaw=0.9, lip=(0.85, 0.16, 0.36))
    b.a(sphere(1.1, 1.05, 1.0, nlat=7, nlon=14, dy=0.28, dz=3.62), b.hair)                    # hair back
    for sx in (-1, 1):
        b.a(sphere(0.3, 0.6, 0.8, nlat=5, nlon=8, dx=sx * 0.9, dy=0.15, dz=3.25), b.hair)                      # bob
        b.a(box(0.1, 0.1, 0.16, dx=sx * 0.98, dy=-0.2, dz=3.05), GOLD, (0.3, 0.24, 0.08))
        b.a(box(0.26, 0.08, 0.34, dx=sx * 0.3, dy=-0.6, dz=1.58), (1.0, 0.24, 0.80), (0.3, 0.07, 0.24))
    b.body(); b.head(e, gaze=-0.03)
    b.a(box(1.5, 0.3, 0.22, dy=-0.78, dz=4.12), b.hair)                                         # fringe
    b.a(frustum(1.0, 1.02, 0.2, n=14, dz=4.3), (0.25, 0.05, 0.09))
    b.a(sphere(1.22, 1.12, 0.42, nlat=5, nlon=14, dx=0.22, dz=4.62), (0.62, 0.10, 0.20))       # beret
    b.a(sphere(0.6, 0.6, 0.3, nlat=4, nlon=10, dx=0.75, dy=0.1, dz=4.5), (0.56, 0.09, 0.18))
    b.a(box(0.26, 0.1, 0.28, dx=-0.5, dy=-0.98, dz=4.32), GOLD, (0.4, 0.3, 0.1))
    if e["mouth"] != "open":
        b.a(sphere(0.2, 0.07, 0.06, nlat=3, nlon=8, dy=-0.86, dz=2.83), b.lip)


def stahl(sc, e):
    b = Bust(sc, -0.22, (0.80, 0.62, 0.50), (0.27, 0.30, 0.30), (0.75, 0.76, 0.78), wide=2.95, jaw=1.12)
    b.body(); b.head(e, gaze=0.03)
    b.a(box(1.6, 0.95, 0.5, dy=-0.3, dz=2.56), b.skin)                                       # square jaw
    b.cap((0.30, 0.33, 0.33), (0.55, 0.10, 0.10), braid=GOLD, r=1.2)
    b.a(box(0.16, 0.1, 0.14, dy=-1.5, dz=4.74), WHITE)                                           # ring binder on the badge
    b.a(seg((0.5, -0.86, 3.3), (0.72, -0.72, 2.9), 0.03), (0.95, 0.72, 0.66))                     # scar
    for sx in (-1, 1):
        b.a(box(0.3, 0.7, 0.55, dx=sx * 1.03, dy=0.3, dz=3.45), b.hair)
        b.a(box(1.15, 0.95, 0.18, dx=sx * 2.05, dy=-0.2, dz=1.66), GOLD, (0.3, 0.22, 0.06))
        for k in range(4):
            b.a(box(0.1, 0.1, 0.3, dx=sx * (1.62 + k * 0.28), dy=-0.68, dz=1.4), GOLD, (0.3, 0.22, 0.06))
        b.a(box(0.28, 0.08, 0.36, dx=sx * 0.32, dy=-0.6, dz=1.56), (0.8, 0.12, 0.12))
        b.a(box(0.12, 0.09, 0.2, dx=sx * 0.32, dy=-0.62, dz=1.64), GOLD)
    cols = [(0.85, 0.2, 0.2), GOLD, (0.2, 0.4, 0.9), WHITE, (0.2, 0.7, 0.4), (0.85, 0.2, 0.2), WHITE, GOLD]
    for i, c in enumerate(cols):
        b.a(box(0.3, 0.1, 0.17, dx=-1.75 + (i % 4) * 0.34, dy=-0.78, dz=1.12 - (i // 4) * 0.22), c)
    b.a(sphere(0.18, 0.1, 0.18, nlat=4, nlon=8, dx=-1.1, dy=-0.95, dz=0.5), GOLD, (0.3, 0.22, 0.06))



def moderator(sc, e):
    e = dict(e)
    e["mouth"] = {"flat": "smile", "frown": "smile", "smile": "grin", "open": "open"}[e["mouth"]]
    b = Bust(sc, 0.12, (0.80, 0.80, 0.80), (0.15, 0.15, 0.17), (0.10, 0.10, 0.11), wide=2.4, jaw=1.0, lip=(0.3, 0.3, 0.3))
    b.body(uniform=False); b.head(e)
    b.a(box(0.9, 0.2, 0.9, dy=-0.9, dz=0.75), WHITE)                                            # shirt
    for sx in (-1, 1):
        b.a(box(0.5, 0.16, 1.0, dx=sx * 0.62, dy=-0.95, dz=0.7, r=sx * 0.0), (0.24, 0.24, 0.27))    # lapels
        b.a(frustum(0.06, 0.2, 0.34, n=4, dx=sx * 0.2, dy=-1.02, dz=1.42, apex=(sx * 0.16, 0)), DARK)  # bow tie
    b.a(box(0.14, 0.14, 0.16, dy=-1.04, dz=1.52), (0.3, 0.3, 0.33))
    b.a(frustum(0.66, 0.58, 0.3, n=10, dz=1.55), WHITE)
    b.a(sphere(1.0, 1.04, 0.62, nlat=5, nlon=14, dy=0.06, dz=4.2), b.hair)                       # slick hair
    b.a(box(1.7, 0.5, 0.3, dy=-0.62, dz=4.2), b.hair)
    b.a(seg((-0.35, -0.9, 4.42), (-0.3, 0.4, 4.78), 0.03), (0.6, 0.6, 0.62))                       # parting
    for sx in (-1, 1):
        b.a(box(0.2, 0.7, 0.6, dx=sx * 0.95, dy=0.25, dz=3.55), b.hair)
    b.a(box(0.24, 0.24, 0.5, dx=1.5, dy=-1.0, dz=1.0), (0.7, 0.72, 0.75))                         # microphone
    b.a(sphere(0.24, 0.24, 0.3, nlat=4, nlon=8, dx=1.5, dy=-1.0, dz=1.7), (0.45, 0.46, 0.48))


def stella(sc, e):
    CH = (0.78, 0.83, 0.90); MG = (1.0, 0.24, 0.80); CY = (0.36, 0.91, 1.0)
    b = Bust(sc, -0.16, (0.95, 0.76, 0.68), CH, (0.2, 0.12, 0.3), wide=2.2, jaw=0.9, lip=MG)
    b.lidcol = (0.2, 0.75, 0.95)
    b.a(sphere(1.16, 1.15, 1.22, nlat=8, nlon=16, dy=0.32, dz=3.72), CH)                             # chrome veil
    for sx in (-1, 1):
        b.a(box(0.5, 1.0, 1.9, dx=sx * 1.05, dy=0.35, dz=1.7), CH)
        b.a(frustum(1.0, 0.1, 0.9, n=4, dx=sx * 1.9, dy=-0.1, dz=1.45, apex=(sx * 0.5, 0), phase=0.785), CH)  # shoulder spikes
        b.a(frustum(0.16, 0.02, 0.4, n=3, dx=sx * 1.0, dy=-0.25, dz=2.7), CY, tuple(v * 0.7 for v in CY))     # earrings
    b.body(uniform=False); b.head(e, gaze=0.03)
    b.a(box(1.9, 0.3, 0.16, dy=-0.82, dz=4.1), MG, tuple(v * 0.75 for v in MG))                   # neon band
    b.a(box(0.3, 0.12, 0.3, dy=-1.0, dz=4.04), WHITE, (0.5, 0.5, 0.5))
    b.a(frustum(0.72, 0.66, 0.16, n=12, dz=1.62), CY, tuple(v * 0.75 for v in CY))                # neon collar
    b.a(frustum(0.2, 0.9, 0.9, n=3, dy=-0.55, dz=0.75, phase=-1.5708), (0.12, 0.10, 0.18))       # dark V insert
    if e["mouth"] != "open":
        b.a(sphere(0.2, 0.07, 0.06, nlat=3, nlon=8, dy=-0.86, dz=2.83), MG, (0.3, 0.07, 0.24))


def backdrop(tint, W=96, H=96, bars=False):
    yy, xx = np.mgrid[0:H, 0:W] / float(H)
    base = np.array(tint) * 0.10 + np.array([0.02, 0.02, 0.04])
    g = base[None, None, :] * (0.6 + 1.2 * yy[..., None])
    halo = np.clip(1 - np.hypot(xx - 0.5, (yy - 0.36) * 1.1) / 0.5, 0, 1) ** 1.5
    g = g + np.array(tint)[None, None, :] * halo[..., None] * 0.34
    band = ((yy * H).astype(int) % 12 == 0)
    if bars:
        pal = np.array([[0.9, 0.9, 0.9], [1.0, 0.71, 0.15], [0.36, 0.91, 1.0], [0.30, 1.0, 0.6], [1.0, 0.24, 0.8], [1.0, 0.35, 0.3]])
        g = g + pal[(xx * 6).astype(int).clip(0, 5)] * 0.16 * (yy[..., None] < 0.62)
    return g * np.where(band, 1.5, 1.0)[..., None]


CHARS = {
    "kniffka": (kniffka, (1.0, 0.71, 0.15), (0.35, 0.75, 1.0)),
    "blitz":   (blitz,   (1.0, 0.24, 0.80), (0.25, 0.9, 1.0)),
    "stahl":   (stahl,   (0.70, 0.80, 0.95), (1.0, 0.62, 0.2)),
    "moderator": (moderator, (0.86, 0.90, 0.94), (0.30, 1.0, 0.6)),
    "stella":  (stella,  (0.36, 0.91, 1.0), (1.0, 0.24, 0.80)),
}
for name, (fn, tint, rim) in CHARS.items():
    for ex, e in EXPR.items():
        sc = Scene(); fn(sc, e)
        sc.light(5.0, -2.0, 4.6, tuple(v * 1.5 for v in rim), 11.0, "glow")
        sc.light(-5.5, -2.5, 2.0, tuple(v * 0.5 for v in tint), 11.0, "glow")
        cam = Cam(96, 96, 24, 0, ox=-96 / 24 / 2, oy=0, oz=1.28)
        km = 0.12 if name == 'stella' else 0.38
        key = tuple((1 - km) * 0.95 + km * t for t in tint)
        amb = tuple(0.16 * t + 0.10 for t in tint)
        im = Frame(sc, cam, None, bg=backdrop(tint, bars=(name == 'moderator'))).shade(sun_dir=(-0.5, -0.75, 0.5), sun_col=key, amb=amb, emis_k=1, glow_k=1,
                                                          bloom_k=0.0, colors=28, dither=22, outline=0.4)
        im.save(f"{OUT}/p_{name}_{ex}.png")
