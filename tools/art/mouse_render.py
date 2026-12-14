# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Ray-marched 3/4-view mouse renders (signed distance fields + numpy).

Usage: python mouse_render.py OUT_DIR [height_px]

World: x across (negative = thumb/left side), y along (negative = front), z up, mm. Orthographic camera with the
same yaw/elevation as the earlier SVG art so callouts stay put. For each shape (gaming, basic, mmo) writes
<shape>-<theme>-<1x|2x|4x>.png (transparent background, soft contact shadow) and meta.json with callout anchors
and the light-zone path as 0..1 of the image box.
"""
import json, math, pathlib, sys

import numpy as np
from PIL import Image

OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path('render')
BASE_H = int(sys.argv[2]) if len(sys.argv) > 2 else 260  # 1x height in px
YAW, EL = math.radians(-40), math.radians(46)
F32 = np.float32

# Camera basis matching the old projection: screen x = right, screen y = down.
RIGHT = np.array([math.cos(YAW), -math.sin(YAW), 0.0])
DOWN = np.array([math.sin(YAW) * math.sin(EL), math.cos(YAW) * math.sin(EL), -math.cos(EL)])
FWD = np.cross(RIGHT, DOWN)
if FWD[2] > 0:
    FWD = -FWD
FWD /= np.linalg.norm(FWD)
UP = np.array([0.0, 0.0, 1.0])


def norm(v):
    return v / np.linalg.norm(v)


KEY = norm(-FWD * 0.55 + UP * 1.0 - RIGHT * 0.55)
RIM = norm(FWD * 0.9 + UP * 0.45 + RIGHT * 0.5)


def smax(a, b, k):
    h = np.clip(0.5 - 0.5 * (b - a) / k, 0, 1)
    return a * h + b * (1 - h) + k * h * (1 - h)


def smin(a, b, k):
    return -smax(-a, -b, k)


def round_box(px, py, pz, bx, by, bz, r):
    qx, qy, qz = np.abs(px) - bx + r, np.abs(py) - by + r, np.abs(pz) - bz + r
    out = np.sqrt(np.maximum(qx, 0) ** 2 + np.maximum(qy, 0) ** 2 + np.maximum(qz, 0) ** 2)
    return out + np.minimum(np.maximum(qx, np.maximum(qy, qz)), 0) - r


class Shape:
    def __init__(self, kind):
        self.kind = kind
        self.L = 56.0 if kind == 'basic' else 62.0
        self.W = 31.0 if kind == 'basic' else 33.0
        self.top = 35.0 if kind == 'basic' else 38.0
        self.wall = 17.0 if kind == 'mmo' else 10.0
        self.flare = 0.04 if kind == 'basic' else 0.10
        self.wheel_y = -0.68 * self.L
        self.dpi_y = -24.0
        self.split0 = -16.0 if kind != 'basic' else -12.0

    # --- scalar helpers usable on numpy arrays ---
    def half_w(self, y):
        t = np.clip(y / self.L, -1, 1)
        return self.W * (1 + self.flare * t)

    def side_scale(self, z):
        """Narrower toward the base: the sides flare out as they rise."""
        return 0.86 + 0.14 * np.clip(z / (self.wall * 0.9), 0, 1) ** 0.7

    def waist(self, x, y):
        if self.kind == 'basic':
            return 1.0
        return 1 - 0.07 * np.exp(-((y + 4) / 20) ** 2) * (x < 0)

    def wall_x(self, y, z):
        """x of the left wall at (y, z)."""
        return -float(self.half_w(y) * self.side_scale(z) * self.waist(-1.0, y))

    def height(self, x, y):
        w = self.half_w(y)
        u = np.clip(np.abs(x) / w, 0, 1)
        prof = np.maximum(0, 1 - ((y - 0.22 * self.L) / (self.L + 18)) ** 2) ** 0.55
        return self.wall + (self.top - self.wall) * prof * np.sqrt(np.maximum(0, 1 - u ** 2.2))

    def split(self, x):
        return self.split0 + 6 * (x / self.W) ** 2

    def logo(self, n=13):
        xs = np.linspace(-17, 17, n)
        ys = 0.55 * self.L + 0.012 * xs ** 2
        return np.stack([xs, ys, self.height(xs, ys) + 0.15], 1)

    def side_keys(self):
        """(cx, cy, cz, hx, hy, hz) for each side button on the left wall."""
        keys = []
        if self.kind == 'gaming':
            for y0, y1 in ((-30, -14), (-11, 5)):
                yc = (y0 + y1) / 2
                keys.append((self.wall_x(yc, 7.2) + 0.5, yc, 7.2, 1.6, (y1 - y0) / 2, 2.1))
        if self.kind == 'mmo':
            for row in range(3):
                for col in range(4):
                    yc = -27.0 + col * 11.0
                    zc = 14.2 - row * 5.0
                    keys.append((self.wall_x(yc, zc) + 0.4, yc, zc, 1.5, 4.9, 2.2))
        return keys

    # --- the distance field ---
    def body(self, x, y, z):
        w = self.half_w(y) * self.side_scale(z) * self.waist(x, y)
        p = 2.6
        f = (np.abs(x) / w) ** p + (np.abs(y) / self.L) ** p
        d_foot = (f ** (1 / p) - 1) * np.minimum(w, self.L) * 0.95
        d_top = (z - self.height(x, y)) * 0.62
        d = smax(d_foot, d_top, 5.0)
        d = smax(d, 0.6 - z, 1.2)  # flat base, softly rounded
        return d

    def sdf(self, P, with_mat=False):
        x, y, z = P[:, 0], P[:, 1], P[:, 2]
        d = self.body(x, y, z)
        H = self.height(x, y)
        near_top = (H - 1.0) - z
        # Seam between the buttons and between buttons and shell.
        centre = np.maximum(np.abs(x) - 0.32, y - self.split(0.0))
        across = np.abs(y - self.split(x)) - 0.32
        w_here = self.half_w(y) * self.waist(x, y)
        edge = np.maximum(np.abs(np.abs(x) - 0.86 * w_here) - 0.3, y - self.split(x))
        groove = np.maximum(np.minimum(np.minimum(centre, across), edge), near_top)
        d = np.maximum(d, -groove)
        # Wheel slot and wheel.
        wy, wz = self.wheel_y, float(self.height(0.0, self.wheel_y))
        slot = np.maximum(round_box(x, y - wy, z - wz, 4.4, 8.5, 6.0, 2.2), (wz - 5.5) - z)
        d = np.maximum(d, -slot)
        ang = np.arctan2(z - (wz - 2.2), y - wy)
        r = 6.6 + 0.22 * np.sin(ang * 26)
        wheel = np.maximum(np.hypot(y - wy, z - (wz - 2.2)) - r, np.abs(x) - 3.0)
        wheel = smax(wheel, np.abs(x) - 3.0, 0.8)
        d = np.minimum(d, wheel)
        parts = [wheel]
        # DPI button behind the wheel.
        if self.kind != 'basic':
            dz = float(self.height(0.0, self.dpi_y))
            dpi = round_box(x, y - self.dpi_y, z - dz, 2.6, 3.8, 1.0, 0.9)
            d = np.minimum(d, dpi)
            parts.append(dpi)
        else:
            dpi = None
        # Side buttons.
        keys = None
        for cx, cy, cz, hx, hy, hz in self.side_keys():
            k = round_box(x - cx, y - cy, z - cz, hx, hy, hz, min(hz, 1.4))
            keys = k if keys is None else np.minimum(keys, k)
        if keys is not None:
            d = np.minimum(d, keys)
        # Light strip: a thin diffuser on the back of the dome.
        pts = self.logo()
        strip = np.full_like(d, 1e9)
        for a, b in zip(pts[:-1], pts[1:]):
            ab = b - a
            t = np.clip(((x - a[0]) * ab[0] + (y - a[1]) * ab[1] + (z - a[2]) * ab[2]) / ab.dot(ab), 0, 1)
            strip = np.minimum(strip, np.sqrt((x - a[0] - t * ab[0]) ** 2 + (y - a[1] - t * ab[1]) ** 2 + (z - a[2] - t * ab[2]) ** 2) - 1.25)
        d = np.minimum(d, strip)
        if not with_mat:
            return d
        # Materials: 0 shell, 1 buttons, 2 grip, 3 wheel/rubber, 4 key, 5 diffuser.
        mat = np.zeros(d.shape, np.int8)
        top_area = (z > H - 2.0) & (y < self.split(x)) & (np.abs(x) < 0.86 * self.half_w(y) * self.waist(x, y))
        mat[top_area] = 1
        mat[(z < 3.2)] = 2
        if self.kind != 'basic':
            grip = (z > 3.0) & (z < self.wall * 0.92) & (np.abs(y) < self.L * 0.62) & (z < H - 2.5)
            mat[grip] = 2
        mat[wheel <= 0.05] = 3
        if dpi is not None:
            mat[dpi <= 0.05] = 4
        if keys is not None:
            mat[keys <= 0.05] = 4
        mat[strip <= 0.05] = 5
        return d, mat


THEMES = {
    # albedo per material, then ambient/key strength, specular, rim
    'dark': dict(alb=[0.035, 0.045, 0.02, 0.015, 0.06, 0.55], amb=0.6, key=1.8, spec=0.7, gloss=[26, 50, 10, 8, 44, 20], rim=1.0),
    'light': dict(alb=[0.62, 0.70, 0.30, 0.12, 0.55, 0.85], amb=0.55, key=1.25, spec=0.35, gloss=[24, 40, 10, 8, 36, 20], rim=0.25),
}


def render(shape, theme, px_per_mm, extent):
    """extent = (umin, vmin, umax, vmax) in screen mm. Returns RGBA float image."""
    umin, vmin, umax, vmax = extent
    W = int(round((umax - umin) * px_per_mm))
    Hh = int(round((vmax - vmin) * px_per_mm))
    us = umin + (np.arange(W) + 0.5) / px_per_mm
    vs = vmin + (np.arange(Hh) + 0.5) / px_per_mm
    U, V = np.meshgrid(us, vs)
    U, V = U.ravel().astype(F32), V.ravel().astype(F32)
    ro = (U[:, None] * RIGHT + V[:, None] * DOWN - FWD * 120).astype(F32)
    rd = FWD.astype(F32)
    n = ro.shape[0]
    t = np.zeros(n, F32)
    hit = np.zeros(n, bool)
    active = np.arange(n)
    for _ in range(220):
        if active.size == 0:
            break
        p = ro[active] + t[active, None] * rd
        d = shape.sdf(p)
        t[active] += d * 0.7
        done = d < 0.004
        hit[active[done]] = True
        far = t[active] > 260
        active = active[~(done | far)]
    rgba = np.zeros((n, 4), F32)
    th = THEMES[theme]
    idx = np.nonzero(hit)[0]
    if idx.size:
        p = ro[idx] + t[idx, None] * rd
        e = 0.04
        nrm = np.stack([
            shape.sdf(p + [e, 0, 0]) - shape.sdf(p - [e, 0, 0]),
            shape.sdf(p + [0, e, 0]) - shape.sdf(p - [0, e, 0]),
            shape.sdf(p + [0, 0, e]) - shape.sdf(p - [0, 0, e]),
        ], 1)
        nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-9
        _, mat = shape.sdf(p, with_mat=True)
        # Ambient occlusion.
        ao = np.ones(idx.size, F32)
        for i, h in enumerate((0.25, 0.7, 1.4, 2.6, 4.2)):
            ao -= (h - shape.sdf(p + nrm * h)) * (0.55 / (i + 1)) / h * 0.5
        ao = np.clip(ao, 0.15, 1)
        # Soft shadow toward the key light.
        sh = np.ones(idx.size, F32)
        ts = np.full(idx.size, 0.3, F32)
        origin = p + nrm * 0.05
        for _ in range(48):
            dd = shape.sdf(origin + ts[:, None] * KEY)
            sh = np.minimum(sh, np.clip(8 * dd / ts, 0, 1))
            ts += np.clip(dd, 0.2, 4)
        alb = np.array(th['alb'], F32)[mat]
        gloss = np.array(th['gloss'], F32)[mat]
        ndl = np.clip(nrm @ KEY, 0, 1)
        sky = 0.5 + 0.5 * nrm[:, 2]
        hv = norm(KEY - FWD)
        spec = np.clip(nrm @ hv, 0, 1) ** gloss * (gloss / 40) * th['spec']
        fres = (1 - np.clip(-(nrm @ FWD), 0, 1)) ** 3
        rim = np.clip(nrm @ RIM, 0, 1) ** 2 * th['rim']
        col = alb * (th['amb'] * sky * ao + th['key'] * ndl * sh) + spec * sh + (fres * 0.12 + rim * 0.18) * ao
        col = np.where(mat == 5, alb * (0.75 + 0.25 * ndl) * ao + 0.06, col)
        rgba[idx, :3] = col[:, None]
        rgba[idx, 3] = 1
    # Ground: soft contact shadow where rays miss the mouse.
    miss = np.nonzero(~hit)[0]
    tg = -ro[miss, 2] / rd[2]
    g = ro[miss] + tg[:, None] * rd
    g[:, 2] = 0.8
    dg = np.maximum(shape.sdf(g), 0)
    shade = 0.42 * np.exp(-dg / 3.2) + 0.18 * np.exp(-dg / 10)
    rgba[miss, 3] = shade
    img = rgba.reshape(Hh, W, 4)
    # Linear → sRGB with a gentle shoulder.
    c = img[..., :3]
    c = c / (1 + 0.25 * c)
    c = np.where(c <= 0.0031308, 12.92 * c, 1.055 * np.power(np.clip(c, 0.0031308, None), 1 / 2.4) - 0.055)
    img[..., :3] = np.clip(c, 0, 1)
    return img


def project(pt):
    p = np.asarray(pt, float)
    return float(p @ RIGHT), float(p @ DOWN)


def extent_for(shape, pad=6.0):
    pts = []
    for y in np.linspace(-shape.L, shape.L, 60):
        w = float(shape.half_w(y))
        for x in np.linspace(-w * 1.05, w * 1.05, 20):
            for z in (0.0, float(shape.height(np.clip(x, -w, w), y)) + 1):
                pts.append(project((x, y, z)))
    us, vs = zip(*pts)
    return min(us) - pad, min(vs) - pad, max(us) + pad, max(vs) + pad


def anchors_for(shape):
    def top(x, y, lift=0.6):
        return (x, y, float(shape.height(x, y)) + lift)
    a = {
        'wheel': top(0, shape.wheel_y - 1, 1.5),
        'left': top(-14, -0.62 * shape.L),
        'right': top(15, -0.58 * shape.L),
    }
    if shape.kind != 'basic':
        a['dpi'] = top(0, shape.dpi_y, 1.2)
    if shape.kind == 'gaming':
        for name, (y0, y1) in (('forward', (-30, -14)), ('back', (-11, 5))):
            yc = (y0 + y1) / 2
            a[name] = (shape.wall_x(yc, 7.2) - 1.0, yc, 7.2)
    if shape.kind == 'mmo':
        a['side-grid'] = (shape.wall_x(-10.5, 9.2) - 1.2, -10.5, 9.2)
    return a


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    meta = {}
    for kind in ('gaming', 'basic', 'mmo'):
        shape = Shape(kind)
        ext = extent_for(shape)
        umin, vmin, umax, vmax = ext
        aspect = (umax - umin) / (vmax - vmin)
        top_h = BASE_H * 4
        ss = 1.5
        px_per_mm = top_h * ss / (vmax - vmin)
        for theme in THEMES:
            big = render(shape, theme, px_per_mm, ext)
            im = Image.fromarray((big * 255 + 0.5).astype(np.uint8), 'RGBA')
            for scale in (4, 2, 1):
                h = BASE_H * scale
                w = round(h * aspect)
                out = im.convert('RGBa').resize((w, h), Image.LANCZOS).convert('RGBA')
                out.save(OUT / f'{kind}-{theme}-{scale}x.png', optimize=True)
            print(kind, theme, 'done', flush=True)

        def norm01(pt):
            u, v = project(pt)
            return [round((u - umin) / (umax - umin), 4), round((v - vmin) / (vmax - vmin), 4)]
        meta[kind] = {
            'aspect': round(aspect, 4),
            'anchors': {k: norm01(v) for k, v in anchors_for(shape).items()},
            'zone': [norm01(p) for p in shape.logo()[::3]],
        }
    (OUT / 'meta.json').write_text(json.dumps(meta, indent=1))
    print('ok')


if __name__ == '__main__':
    main()
