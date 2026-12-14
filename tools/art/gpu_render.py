# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Ray-marched 3/4-view graphics card render (signed distance fields + numpy), same look as headset_render.py.

Usage: python gpu_render.py OUT_DIR [height_px]

World: x along the card (bracket at -x), y through it (fan side = -y, toward the viewer), z up, mm. Orthographic camera
from the front left, a little above, so the fans, the top edge with its light bar and the bracket show. Draws a 2-fan
and a 3-fan card. Writes gpu<N>-<theme>-<1x|2x|4x>.png (transparent background) and meta.json with callout anchors and
the light bar as an open path, 0..1 of the image box. The bar is rendered neutral: the app draws the live light colour
over it along that path.
"""
import json, math, pathlib, sys

import numpy as np
from PIL import Image

F32 = np.float32
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path('render')
BASE_H = int(sys.argv[2]) if len(sys.argv) > 2 else 180  # 1x height in px


def norm(v):
    v = np.asarray(v, float)
    return v / np.linalg.norm(v)


UP = np.array([0.0, 0.0, 1.0])
CAM = norm([-0.38, -0.88, 0.36])  # camera sits front-left, a little above
FWD = -CAM
RIGHT = norm(np.cross(FWD, UP))
DOWN = np.cross(FWD, RIGHT)
if DOWN[2] > 0:
    DOWN = -DOWN
KEY = norm(CAM * 0.6 + UP * 1.0 - RIGHT * 0.5)
RIM = norm(-CAM * 0.8 + UP * 0.5 + RIGHT * 0.6)


def smax(a, b, k):
    h = np.clip(0.5 - 0.5 * (b - a) / k, 0, 1)
    return a * h + b * (1 - h) + k * h * (1 - h)


def smin(a, b, k):
    return -smax(-a, -b, k)


def round2(a, b, r):
    """Rounded intersection of two half-space distances."""
    return np.hypot(np.maximum(a + r, 0), np.maximum(b + r, 0)) + np.minimum(np.maximum(a + r, b + r), 0) - r


def rbox(x, y, z, c, h, r):
    qx, qy, qz = np.abs(x - c[0]) - h[0] + r, np.abs(y - c[1]) - h[1] + r, np.abs(z - c[2]) - h[2] + r
    out = np.sqrt(np.maximum(qx, 0) ** 2 + np.maximum(qy, 0) ** 2 + np.maximum(qz, 0) ** 2)
    return out + np.minimum(np.maximum(qx, np.maximum(qy, qz)), 0) - r


R_FAN = 46.0     # fan opening radius
HALF_H = 56.0    # half the card's height
FRONT = -22.0    # fan-side face
BLADES = 9


class Card:
    def __init__(self, fans):
        self.fans = fans
        self.half_l = 150.0 if fans == 3 else 122.0
        step = 97.0 if fans == 3 else 120.0
        self.fx = [step * (i - (fans - 1) / 2) for i in range(fans)]

    def sdf(self, P, with_mat=False):
        x, y, z = P[:, 0], P[:, 1], P[:, 2]
        L = self.half_l
        # Nearest fan centre for each point (fans repeat along x).
        fx = np.full_like(x, self.fx[0])
        for c in self.fx[1:]:
            fx = np.where(np.abs(x - c) < np.abs(x - fx), c, fx)
        dx = x - fx
        r = np.hypot(dx, z)
        # Shroud: a rounded shell with a round opening per fan and a shallow chamfer line along the top.
        shroud = rbox(x, y, z, (0, -13, 0), (L, 9, HALF_H), 5)
        shroud = smax(shroud, -(r - R_FAN), 1.2)
        groove = np.hypot(y - FRONT, z + HALF_H - 9) - 1.1
        shroud = smax(shroud, -groove, 0.6)
        # Heatsink fins behind the fans, seen through the openings and along the top edge.
        fin_box = rbox(x, y, z, (0, 6, 0), (L - 6, 10, HALF_H - 4), 1)
        fins = np.maximum(fin_box, np.abs(np.mod(x, 3.6) - 1.8) - 0.45)
        base = rbox(x, y, z, (0, 16, 0), (L - 6, 1.5, HALF_H - 4), 0.6)
        # Backplate, bracket, PCIe fingers, power socket.
        back = rbox(x, y, z, (0, 20, 0), (L, 1.4, HALF_H + 1), 1.2)
        bracket = rbox(x, y, z, (-L - 4, -1, 4), (1.1, 23, HALF_H + 8), 0.5)
        tab = rbox(x, y, z, (-L - 9, -1, HALF_H + 10.5), (6, 23, 1.1), 0.5)
        fingers = rbox(x, y, z, (-L + 70, 8, -HALF_H - 5), (44, 0.9, 5), 0.3)
        socket = rbox(x, y, z, (L - 60, 8, HALF_H + 3), (11, 6, 3.5), 1)
        # Fans: bezel ring, hub and curved, pitched blades.
        ring = round2(np.abs(r - (R_FAN - 1.5)) - 1.6, np.abs(y - (FRONT + 2.5)) - 2.5, 0.8)
        hub = round2(r - 15, np.abs(y - (FRONT + 6)) - 5, 2.5)
        th = np.arctan2(z, dx) + 0.02 * r
        seg = 2 * math.pi / BLADES
        a = np.mod(th, seg) - seg / 2
        across = r * np.abs(a) - (2.5 + 0.11 * r)
        yc = FRONT + 7 + a * r * 0.28
        blade = round2(across * 0.6, np.abs(y - yc) - 1.0, 0.5)
        blade = np.maximum(blade, np.maximum(r - (R_FAN - 3.5), 13 - r))
        # Light bar along the fan side, above the openings.
        light = rbox(x, y, z, (0, FRONT - 0.3, HALF_H - 5), (L - 24, 0.9, 1.3), 0.6)
        metal = np.minimum.reduce([fins, base, back, bracket, tab, socket])
        d = np.minimum.reduce([shroud, metal, fingers, ring, hub, blade, light])
        if not with_mat:
            return d
        # 0 shroud, 1 metal, 2 blades, 3 hub, 4 ring, 5 light, 6 gold
        mat = np.zeros(d.shape, np.int8)
        e = 0.06
        mat[metal <= e] = 1
        mat[blade <= e] = 2
        mat[hub <= e] = 3
        mat[ring <= e] = 4
        mat[light <= e] = 5
        mat[fingers <= e] = 6
        return d, mat

    def extent(self, pad=6.0):
        L = self.half_l
        pts = [project((sx, sy, sz)) for sx in (-L - 16, L) for sy in (-24, 23) for sz in (-HALF_H - 11, HALF_H + 12)]
        us, vs = zip(*pts)
        return min(us) - pad, min(vs) - pad, max(us) + pad, max(vs) + pad

    def bar_points(self, n=14):
        L = self.half_l
        return [(x, FRONT - 1.2, HALF_H - 5) for x in np.linspace(-L + 24, L - 24, n)]


THEMES = {
    'dark': dict(alb=[0.045, 0.1, 0.022, 0.06, 0.03, 0.6, 0.3], amb=0.62, key=1.8, spec=0.75,
                 gloss=[28, 60, 10, 40, 20, 20, 50], rim=1.0),
    'light': dict(alb=[0.6, 0.5, 0.16, 0.5, 0.3, 0.85, 0.5], amb=0.55, key=1.25, spec=0.35,
                  gloss=[24, 50, 8, 36, 16, 20, 40], rim=0.25),
}
GOLD = np.array([1.0, 0.78, 0.38], F32)


def project(pt):
    p = np.asarray(pt, float)
    return float(p @ RIGHT), float(p @ DOWN)


def render(card, theme, px_per_mm, ext):
    sdf = card.sdf
    umin, vmin, umax, vmax = ext
    W, H = int(round((umax - umin) * px_per_mm)), int(round((vmax - vmin) * px_per_mm))
    U, V = np.meshgrid(umin + (np.arange(W) + 0.5) / px_per_mm, vmin + (np.arange(H) + 0.5) / px_per_mm)
    U, V = U.ravel().astype(F32), V.ravel().astype(F32)
    ro = (U[:, None] * RIGHT + V[:, None] * DOWN - FWD * 400).astype(F32)
    rd = FWD.astype(F32)
    n = ro.shape[0]
    t = np.zeros(n, F32)
    hit = np.zeros(n, bool)
    active = np.arange(n)
    for _ in range(320):
        if active.size == 0:
            break
        p = ro[active] + t[active, None] * rd
        d = sdf(p)
        t[active] += d * 0.7
        done = d < 0.01
        hit[active[done]] = True
        active = active[~(done | (t[active] > 900))]
    rgba = np.zeros((n, 4), F32)
    th = THEMES[theme]
    idx = np.nonzero(hit)[0]
    p = ro[idx] + t[idx, None] * rd
    e = 0.05
    nrm = np.stack([sdf(p + [e, 0, 0]) - sdf(p - [e, 0, 0]), sdf(p + [0, e, 0]) - sdf(p - [0, e, 0]),
                    sdf(p + [0, 0, e]) - sdf(p - [0, 0, e])], 1)
    nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-9
    _, mat = sdf(p, with_mat=True)
    ao = np.ones(idx.size, F32)
    for i, h in enumerate((0.4, 1.2, 2.5, 4.5, 8.0)):
        ao -= (h - sdf(p + nrm * h)) * (0.55 / (i + 1)) / h * 0.5
    ao = np.clip(ao, 0.15, 1)
    sh = np.ones(idx.size, F32)
    ts = np.full(idx.size, 0.5, F32)
    origin = p + nrm * 0.1
    for _ in range(64):
        dd = sdf(origin + ts[:, None] * KEY)
        sh = np.minimum(sh, np.clip(8 * dd / ts, 0, 1))
        ts += np.clip(dd, 0.3, 6)
    alb = np.array(th['alb'], F32)[mat]
    gloss = np.array(th['gloss'], F32)[mat]
    ndl = np.clip(nrm @ KEY, 0, 1)
    sky = 0.5 + 0.5 * nrm[:, 2]
    hv = norm(KEY - FWD)
    spec = np.clip(nrm @ hv, 0, 1) ** gloss * (gloss / 40) * th['spec']
    fres = (1 - np.clip(-(nrm @ FWD), 0, 1)) ** 3
    rim = np.clip(nrm @ RIM, 0, 1) ** 2 * th['rim']
    lum = alb * (th['amb'] * sky * ao + th['key'] * ndl * sh) + spec * sh + (fres * 0.12 + rim * 0.18) * ao
    col = np.repeat(lum[:, None], 3, 1)
    light = mat == 5
    col[light] = (alb[light] * (0.75 + 0.25 * ndl[light]) * ao[light] + 0.06)[:, None]
    gold = mat == 6
    col[gold] = col[gold] * GOLD
    rgba[idx, :3] = col
    rgba[idx, 3] = 1
    img = rgba.reshape(H, W, 4)
    c = img[..., :3]
    c = c / (1 + 0.25 * c)
    c = np.where(c <= 0.0031308, 12.92 * c, 1.055 * np.power(np.clip(c, 0.0031308, None), 1 / 2.4) - 0.055)
    img[..., :3] = np.clip(c, 0, 1)
    return img


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    meta = {}
    for fans in (2, 3):
        card = Card(fans)
        ext = card.extent()
        umin, vmin, umax, vmax = ext
        aspect = (umax - umin) / (vmax - vmin)
        px_per_mm = BASE_H * 4 * 1.5 / (vmax - vmin)
        for theme in THEMES:
            big = render(card, theme, px_per_mm, ext)
            im = Image.fromarray((big * 255 + 0.5).astype(np.uint8), 'RGBA')
            for scale in (4, 2, 1):
                h = BASE_H * scale
                im.convert('RGBa').resize((round(h * aspect), h), Image.LANCZOS).convert('RGBA').save(
                    OUT / f'gpu{fans}-{theme}-{scale}x.png', optimize=True)
            print(fans, theme, 'done', flush=True)

        def n01(pt):
            u, v = project(pt)
            return [round((u - umin) / (umax - umin), 4), round((v - vmin) / (vmax - vmin), 4)]
        meta[str(fans)] = {
            'aspect': round(aspect, 4),
            'anchors': {
                'fans': n01((card.fx[-1], FRONT, 0)),
                'temperature': n01((card.fx[0], FRONT, 0)),
            },
            'zone': [n01(p) for p in card.bar_points()],
        }
    (OUT / 'meta.json').write_text(json.dumps(meta, indent=1))
    print('ok')


if __name__ == '__main__':
    main()
