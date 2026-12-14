# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Ray-marched 3/4-view motherboard render (signed distance fields + numpy), same look as gpu_render.py.

Usage: python board_render.py OUT_DIR [height_px]

World: x across the board, y through it (parts side = -y, toward the viewer), z up, mm; an ATX board standing as it
does in a case. Orthographic camera from the front left, a little above. Writes board-<theme>-<1x|2x|4x>.png
(transparent background) and meta.json with the four light headers on the right edge as anchors, 0..1 of the image box.
"""
import json, math, pathlib, sys

import numpy as np
from PIL import Image

F32 = np.float32
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path('render')
BASE_H = int(sys.argv[2]) if len(sys.argv) > 2 else 220  # 1x height in px


def norm(v):
    v = np.asarray(v, float)
    return v / np.linalg.norm(v)


UP = np.array([0.0, 0.0, 1.0])
CAM = norm([-0.42, -0.86, 0.3])  # camera sits front-left, a little above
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


HW, HH = 122.0, 152.0  # half width and height of the board
HEADERS = [130.0, 50.0, -30.0, -132.0]  # light headers on the right edge, top to bottom


class Board:
    def sdf(self, P, with_mat=False):
        x, y, z = P[:, 0], P[:, 1], P[:, 2]
        pcb = rbox(x, y, z, (0, 1, 0), (HW, 0.9, HH), 2)
        # Processor socket with its frame and lever.
        socket = rbox(x, y, z, (-8, -2.5, 72), (29, 2.5, 29), 1.5)
        socket = smax(socket, -rbox(x, y, z, (-8, -5, 72), (22, 2.2, 22), 1), 0.6)
        lever = rbox(x, y, z, (24, -2, 72), (1.2, 1.2, 26), 1)
        # VRM heatsinks in an L round the socket, with fins along their tops, and the I/O cover beside them.
        top = rbox(x, y, z, (-14, -9, 118), (50, 9, 11), 2)
        top = smax(top, -np.maximum(np.abs(np.mod(x, 5.0) - 2.5) - 1.2, np.maximum(-(y + 10), z - 129.5 + 6)), 0.4)
        side = rbox(x, y, z, (-62, -9, 66), (10, 9, 44), 2)
        io = rbox(x, y, z, (-98, -14, 86), (19, 14, 58), 3)
        io = smax(io, -rbox(x, y, z, (-98, -28.5, 86), (14, 1.2, 50), 1), 0.8)
        # Memory slots, the main power socket, the light headers.
        slots = np.full_like(x, 1e9)
        for sx in (48.0, 57.0, 66.0, 75.0):
            slots = np.minimum(slots, rbox(x, y, z, (sx, -3.5, 66), (2.2, 3.5, 64), 0.8))
        power = rbox(x, y, z, (112, -7, 40), (6, 7, 28), 1.2)
        heads = np.full_like(x, 1e9)
        for hz in HEADERS:
            heads = np.minimum(heads, rbox(x, y, z, (114, -3.2, hz), (4, 3.2, 3.6), 0.8))
        # Graphics slots with steel covers, M.2 covers, the chipset cover, the clock battery.
        pcie = np.full_like(x, 1e9)
        for pz in (-12.0, -84.0):
            pcie = np.minimum(pcie, rbox(x, y, z, (-34, -5.5, pz), (52, 5.5, 3.8), 1))
        m2 = np.full_like(x, 1e9)
        for mz in (-48.0, -118.0):
            m2 = np.minimum(m2, rbox(x, y, z, (-20, -3, mz), (60, 3, 11), 1.5))
        chipset = rbox(x, y, z, (78, -5, -88), (32, 5, 30), 2.5)
        battery = round2(np.hypot(x - 62, z + 34) - 9, np.abs(y + 1.4) - 1.4, 0.8)
        metal = np.minimum.reduce([top, side, m2, chipset, lever])
        plastic = np.minimum.reduce([socket, slots, power, pcie])
        d = np.minimum.reduce([pcb, metal, plastic, io, heads, battery])
        if not with_mat:
            return d
        # 0 board, 1 metal, 2 plastic, 3 cover, 4 header, 5 battery
        mat = np.zeros(d.shape, np.int8)
        e = 0.06
        mat[metal <= e] = 1
        mat[plastic <= e] = 2
        mat[io <= e] = 3
        mat[heads <= e] = 4
        mat[battery <= e] = 5
        return d, mat

    def extent(self, pad=6.0):
        pts = [project((sx, sy, sz)) for sx in (-HW - 2, HW + 2) for sy in (-30, 3) for sz in (-HH - 2, HH + 2)]
        us, vs = zip(*pts)
        return min(us) - pad, min(vs) - pad, max(us) + pad, max(vs) + pad


THEMES = {
    'dark': dict(alb=[0.035, 0.12, 0.03, 0.06, 0.5, 0.35, 0.3], amb=0.62, key=1.8, spec=0.75,
                 gloss=[16, 60, 20, 30, 20, 60, 50], rim=1.0),
    'light': dict(alb=[0.55, 0.5, 0.2, 0.62, 0.85, 0.6, 0.5], amb=0.55, key=1.25, spec=0.35,
                  gloss=[14, 50, 16, 24, 20, 50, 40], rim=0.25),
}
GOLD = np.array([1.0, 0.78, 0.38], F32)


def project(pt):
    p = np.asarray(pt, float)
    return float(p @ RIGHT), float(p @ DOWN)


def render(board, theme, px_per_mm, ext):
    sdf = board.sdf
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
    board = Board()
    ext = board.extent()
    umin, vmin, umax, vmax = ext
    aspect = (umax - umin) / (vmax - vmin)
    px_per_mm = BASE_H * 4 * 1.5 / (vmax - vmin)
    for theme in THEMES:
        big = render(board, theme, px_per_mm, ext)
        im = Image.fromarray((big * 255 + 0.5).astype(np.uint8), 'RGBA')
        for scale in (4, 2, 1):
            h = BASE_H * scale
            im.convert('RGBa').resize((round(h * aspect), h), Image.LANCZOS).convert('RGBA').save(
                OUT / f'board-{theme}-{scale}x.png', optimize=True)
        print(theme, 'done', flush=True)

    def n01(pt):
        u, v = project(pt)
        return [round((u - umin) / (umax - umin), 4), round((v - vmin) / (vmax - vmin), 4)]
    meta = {'aspect': round(aspect, 4), 'headers': [n01((118, -3.2, hz)) for hz in HEADERS]}
    (OUT / 'meta.json').write_text(json.dumps(meta, indent=1))
    print('ok')


if __name__ == '__main__':
    main()
