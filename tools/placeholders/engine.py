"""Small software renderer: orthographic pitched camera, z-buffer, flat shading,
planar shadows, point lights, bloom, object outlines, palette quantisation."""
import math
import numpy as np
from PIL import Image


class Cam:
    def __init__(self, W, H, S, pitch_deg, ox=0.0, oy=0.0, oz=0.0):
        self.W, self.H, self.S = W, H, S
        p = math.radians(pitch_deg)
        self.sp, self.cp = math.sin(p), math.cos(p)
        self.ox, self.oy, self.oz = ox, oy, oz

    def proj(self, P):
        x = (P[..., 0] - self.ox) * self.S
        yy = P[..., 1] - self.oy
        zz = P[..., 2] - self.oz
        y = self.H - (yy * self.sp + zz * self.cp) * self.S
        d = yy * self.cp - zz * self.sp
        return x, y, d

    def unproj(self, sx, sy, d):
        a = (self.H - sy) / self.S
        wy = a * self.sp + d * self.cp
        wz = a * self.cp - d * self.sp
        return sx / self.S + self.ox, wy + self.oy, wz + self.oz


class Scene:
    def __init__(self):
        self.T, self.C, self.E, self.O = [], [], [], []
        self.lights = []  # (x, y, z, (r,g,b), radius, kind)
        self._oid = 0

    def new_obj(self):
        self._oid += 1
        return self._oid

    def add(self, verts, faces, col, emis=(0, 0, 0), oid=None, rot=0.0, pos=(0, 0, 0)):
        """verts: (n,3) local, convex mesh; faces: lists of vertex indices."""
        V = np.asarray(verts, float)
        c, s = math.cos(rot), math.sin(rot)
        R = np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])
        V = V @ R.T + np.asarray(pos, float)
        cen = V.mean(axis=0)
        if oid is None:
            oid = self.new_obj()
        for f in faces:
            for k in range(1, len(f) - 1):
                tri = np.array([V[f[0]], V[f[k]], V[f[k + 1]]])
                n = np.cross(tri[1] - tri[0], tri[2] - tri[0])
                if np.dot(n, tri.mean(axis=0) - cen) < 0:
                    tri = tri[[0, 2, 1]]
                self.T.append(tri)
                self.C.append(col)
                self.E.append(emis)
                self.O.append(oid)
        return oid

    def light(self, x, y, z, col, r, kind="lamp"):
        self.lights.append((x, y, z, col, r, kind))


# ---------- primitives (local coordinates) ----------
BOXF = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]


def box(sx, sy, sz, dx=0.0, dy=0.0, dz=0.0, r=0.0):
    hx, hy = sx / 2, sy / 2
    v = np.array([[-hx, -hy, 0], [hx, -hy, 0], [hx, hy, 0], [-hx, hy, 0],
                  [-hx, -hy, sz], [hx, -hy, sz], [hx, hy, sz], [-hx, hy, sz]], float)
    if r:
        c, s = math.cos(r), math.sin(r)
        v = v @ np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]]).T
    return v + np.array([dx, dy, dz]), BOXF


def frustum(rb, rt, h, n=8, dx=0.0, dy=0.0, dz=0.0, apex=(0, 0), phase=0.0):
    rt = max(rt, 1e-3)
    a = [phase + 2 * math.pi * i / n for i in range(n)]
    bot = [[rb * math.cos(t), rb * math.sin(t), 0] for t in a]
    top = [[apex[0] + rt * math.cos(t), apex[1] + rt * math.sin(t), h] for t in a]
    v = np.array(bot + top, float) + np.array([dx, dy, dz])
    faces = [list(range(n)), list(range(n, 2 * n))]
    for i in range(n):
        j = (i + 1) % n
        faces.append([i, j, n + j, n + i])
    return v, faces


def sphere(rx, ry, rz, nlat=5, nlon=8, dx=0.0, dy=0.0, dz=0.0):
    v, faces = [], []
    for i in range(nlat + 1):
        th = math.pi * i / nlat
        for j in range(nlon):
            ph = 2 * math.pi * j / nlon
            v.append([rx * math.sin(th) * math.cos(ph), ry * math.sin(th) * math.sin(ph), rz * math.cos(th)])
    for i in range(nlat):
        for j in range(nlon):
            a, b = i * nlon + j, i * nlon + (j + 1) % nlon
            c, d = (i + 1) * nlon + (j + 1) % nlon, (i + 1) * nlon + j
            faces.append([a, b, c, d])
    return np.array(v, float) + np.array([dx, dy, dz]), faces


def extrude(poly, z0, z1, dx=0.0, dy=0.0):
    n = len(poly)
    v = [[x, y, z0] for x, y in poly] + [[x, y, z1] for x, y in poly]
    faces = [list(range(n)), list(range(n, 2 * n))]
    for i in range(n):
        j = (i + 1) % n
        faces.append([i, j, n + j, n + i])
    return np.array(v, float) + np.array([dx, dy, 0]), faces


def gable(sx, sy, h, dx=0.0, dy=0.0, dz=0.0):
    hx, hy = sx / 2, sy / 2
    v = np.array([[-hx, -hy, 0], [hx, -hy, 0], [hx, hy, 0], [-hx, hy, 0], [-hx, 0, h], [hx, 0, h]], float)
    faces = [[0, 1, 2, 3], [0, 1, 5, 4], [2, 3, 4, 5], [0, 3, 4], [1, 2, 5]]
    return v + np.array([dx, dy, dz]), faces


def seg(p0, p1, t):
    p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
    d = np.abs(p1 - p0)
    ax = int(np.argmax(d))
    others = [i for i in range(3) if i != ax]
    v = []
    for p in (p0, p1):
        for sa, sb in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            q = p.copy()
            q[others[0]] += sa * t
            q[others[1]] += sb * t
            v.append(q)
    return np.array(v), BOXF


# ---------- rasteriser ----------
def raster(cam, T, depth, tid):
    W, H = cam.W, cam.H
    sx, sy, dd = cam.proj(T)
    for i in range(len(T)):
        x, y, d = sx[i], sy[i], dd[i]
        area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0])
        if abs(area) < 1e-7:
            continue
        x0, x1 = max(int(math.floor(x.min())), 0), min(int(math.ceil(x.max())), W)
        y0, y1 = max(int(math.floor(y.min())), 0), min(int(math.ceil(y.max())), H)
        if x0 >= x1 or y0 >= y1:
            continue
        PX, PY = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
        w0 = ((x[1] - PX) * (y[2] - PY) - (x[2] - PX) * (y[1] - PY)) / area
        w1 = ((x[2] - PX) * (y[0] - PY) - (x[0] - PX) * (y[2] - PY)) / area
        w2 = 1 - w0 - w1
        m = (w0 >= 0) & (w1 >= 0) & (w2 >= 0)
        if not m.any():
            continue
        dz = w0 * d[0] + w1 * d[1] + w2 * d[2]
        sub = depth[y0:y1, x0:x1]
        m &= dz < sub
        sub[m] = dz[m]
        tid[y0:y1, x0:x1][m] = i


def shadow_mask(cam, T, L):
    """Project every triangle onto z=0 along the sun direction and fill it."""
    W, H = cam.W, cam.H
    mask = np.zeros((H, W), bool)
    P = T.copy()
    k = P[..., 2:3] / L[2]
    P = P - L * k
    P[..., 2] = 0
    sx, sy, _ = cam.proj(P)
    for i in range(len(T)):
        x, y = sx[i], sy[i]
        area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0])
        if abs(area) < 1e-7:
            continue
        x0, x1 = max(int(math.floor(x.min())), 0), min(int(math.ceil(x.max())), W)
        y0, y1 = max(int(math.floor(y.min())), 0), min(int(math.ceil(y.max())), H)
        if x0 >= x1 or y0 >= y1:
            continue
        PX, PY = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
        w0 = ((x[1] - PX) * (y[2] - PY) - (x[2] - PX) * (y[1] - PY)) / area
        w1 = ((x[2] - PX) * (y[0] - PY) - (x[0] - PX) * (y[2] - PY)) / area
        w2 = 1 - w0 - w1
        mask[y0:y1, x0:x1] |= (w0 >= 0) & (w1 >= 0) & (w2 >= 0)
    return mask


def blur(a, sigma):
    r = int(sigma * 3)
    k = np.exp(-0.5 * (np.arange(-r, r + 1) / sigma) ** 2)
    k /= k.sum()
    pad = np.pad(a, ((r, r), (0, 0), (0, 0)), mode="edge")
    a = sum(k[i] * pad[i:i + a.shape[0]] for i in range(2 * r + 1))
    pad = np.pad(a, ((0, 0), (r, r), (0, 0)), mode="edge")
    return sum(k[i] * pad[:, i:i + a.shape[1]] for i in range(2 * r + 1))


BAYER = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]], float) / 16 - 0.5


class Frame:
    """Geometry buffers for one camera, reusable across lighting setups."""

    def __init__(self, scene, cam, ground_fn=None, bg=(0, 0, 0)):
        self.scene, self.cam = scene, cam
        W, H = cam.W, cam.H
        self.T = np.array(scene.T)
        self.C = np.array(scene.C, float)
        self.E = np.array(scene.E, float)
        self.O = np.array(scene.O, int)
        n = np.cross(self.T[:, 1] - self.T[:, 0], self.T[:, 2] - self.T[:, 0])
        self.N = n / (np.linalg.norm(n, axis=1, keepdims=True) + 1e-12)
        PX, PY = np.meshgrid(np.arange(W) + 0.5, np.arange(H) + 0.5)
        self.PX, self.PY = PX, PY
        self.has_ground = ground_fn is not None
        if self.has_ground:
            gy = (H - PY) / cam.S / cam.sp
            self.depth = gy * cam.cp
        else:
            self.depth = np.full((H, W), 1e9)
        self.tid = np.full((H, W), -1, int)
        raster(cam, self.T, self.depth, self.tid)
        self.wx, self.wy, self.wz = cam.unproj(PX, PY, self.depth)
        self.isobj = self.tid >= 0
        t = np.where(self.isobj, self.tid, 0)
        self.col = self.C[t]
        self.em = np.where(self.isobj[..., None], self.E[t], 0.0)
        self.nrm = self.N[t]
        self.oid = np.where(self.isobj, self.O[t], 0)
        if self.has_ground:
            g, ge = ground_fn(self.wx, self.wy)
            self.col = np.where(self.isobj[..., None], self.col, g)
            self.em = np.where(self.isobj[..., None], self.em, ge)
            self.nrm = np.where(self.isobj[..., None], self.nrm, np.array([0, 0, 1.0]))
        self.bg = np.array(bg, float)
        # outline: pixel whose neighbour belongs to another object lying further away
        d, o = self.depth, self.oid
        edge = np.zeros((H, W), bool)
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
            od = np.roll(o, (dy, dx), (0, 1))
            ddp = np.roll(d, (dy, dx), (0, 1))
            edge |= (od != o) & (ddp > d + 1e-4) & (o > 0)
        edge[0, :] = edge[-1, :] = False
        edge[:, 0] = edge[:, -1] = False
        self.edge = edge

    def shade(self, sun_dir, sun_col, amb, emis_k=1.0, lamp_k=0.0, glow_k=1.0, extra_em=None,
              bloom=2.6, bloom_k=0.9, colors=56, shadow_k=0.55, outline=0.5, dither=10):
        cam, sc = self.cam, self.scene
        L = np.array(sun_dir, float)
        L /= np.linalg.norm(L)
        ndl = np.clip((self.nrm * L).sum(-1), 0, 1)
        sun = np.array(sun_col, float)
        lit = np.array(amb, float) + sun * ndl[..., None]
        if self.has_ground:
            sh = shadow_mask(cam, self.T, L) & ~self.isobj
            lit = np.where(sh[..., None], np.array(amb, float) + sun * ndl[..., None] * (1 - shadow_k), lit)
        # ambient occlusion feel near the ground on walls
        ao = np.where(self.isobj, 0.78 + 0.22 * np.clip(self.wz / 0.8, 0, 1), 1.0)
        lit = lit * ao[..., None]
        for (x, y, z, c, r, kind) in sc.lights:
            k = lamp_k if kind == "lamp" else glow_k
            if k <= 0:
                continue
            dx, dy, dz = x - self.wx, y - self.wy, z - self.wz
            dist = np.sqrt(dx * dx + dy * dy + dz * dz) + 1e-6
            fall = np.clip(1 - dist / r, 0, 1) ** 2
            nd = (self.nrm[..., 0] * dx + self.nrm[..., 1] * dy + self.nrm[..., 2] * dz) / dist
            lit = lit + np.array(c, float) * (k * fall * (0.35 + 0.65 * np.clip(nd, 0, 1)))[..., None]
        img = self.col * lit
        em = self.em * emis_k
        if extra_em is not None:
            em = em + extra_em
        img = img * np.where(self.edge, outline, 1.0)[..., None]
        img = img + em
        if not self.has_ground:
            img = np.where(self.isobj[..., None], img, self.bg)
        if bloom_k > 0:
            img = img + blur(em, bloom) * bloom_k + blur(em, bloom * 3) * bloom_k * 0.35
        img = np.clip(img, 0, 1)
        H, W = img.shape[:2]
        b = np.tile(BAYER, (H // 4 + 1, W // 4 + 1))[:H, :W]
        img = np.clip(img + b[..., None] * (dither / 255), 0, 1)
        im = Image.fromarray((img * 255).astype(np.uint8), "RGB")
        if colors:
            im = im.quantize(colors=colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).convert("RGB")
        return im


def hashgrid(ix, iy, seed=0):
    h = (ix * 374761393 + iy * 668265263 + seed * 1442695041) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((h ^ (h >> 16)) & 0xFFFF) / 65535.0


def vnoise(x, y, seed=0):
    ix, iy = np.floor(x).astype(np.int64), np.floor(y).astype(np.int64)
    fx, fy = x - ix, y - iy
    fx, fy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
    a, b = hashgrid(ix, iy, seed), hashgrid(ix + 1, iy, seed)
    c, d = hashgrid(ix, iy + 1, seed), hashgrid(ix + 1, iy + 1, seed)
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy
