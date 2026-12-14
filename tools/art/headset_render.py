# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Ray-marched 3/4-view headset render (signed distance fields + numpy), same look as mouse_render.py.

Usage: python headset_render.py OUT_DIR [height_px]

World: x across (left ear cup at -x), y front/back (front = -y), z up, mm. Orthographic camera from the front left, so
the microphone and the left ear cup's light ring face the viewer. Writes headset-<theme>-<1x|2x|4x>.png (transparent
background) and meta.json with callout anchors and the light ring as a closed path, 0..1 of the image box. The ring is
rendered neutral: the app draws the live light colour over it along that path.
"""
import json, math, pathlib, sys

import numpy as np
from PIL import Image

F32 = np.float32
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path('render')
BASE_H = int(sys.argv[2]) if len(sys.argv) > 2 else 240  # 1x height in px


def norm(v):
    v = np.asarray(v, float)
    return v / np.linalg.norm(v)


UP = np.array([0.0, 0.0, 1.0])
CAM = norm([-0.66, -0.7, 0.3])  # camera sits front-left, a little above
FWD = -CAM
RIGHT = norm(np.cross(FWD, UP))
DOWN = np.cross(FWD, RIGHT)
if DOWN[2] > 0:
    DOWN = -DOWN
KEY = norm(CAM * 0.7 + UP * 1.0 - RIGHT * 0.45)
RIM = norm(-CAM * 0.8 + UP * 0.5 + RIGHT * 0.6)


def smax(a, b, k):
    h = np.clip(0.5 - 0.5 * (b - a) / k, 0, 1)
    return a * h + b * (1 - h) + k * h * (1 - h)


def smin(a, b, k):
    return -smax(-a, -b, k)


def round2(a, b, r):
    """Rounded intersection of two half-space distances."""
    return np.hypot(np.maximum(a + r, 0), np.maximum(b + r, 0)) + np.minimum(np.maximum(a + r, b + r), 0) - r


def cup_x(x, y, z, cx, cz, ry, rz, hx, r):
    ell = (np.hypot(y / ry, (z - cz) / rz) - 1) * min(ry, rz)
    return round2(ell, np.abs(x - cx) - hx, r)


def capsule(x, y, z, a, b, r):
    a, b = np.asarray(a, float), np.asarray(b, float)
    ab = b - a
    t = np.clip(((x - a[0]) * ab[0] + (y - a[1]) * ab[1] + (z - a[2]) * ab[2]) / ab.dot(ab), 0, 1)
    return np.sqrt((x - a[0] - t * ab[0]) ** 2 + (y - a[1] - t * ab[1]) ** 2 + (z - a[2] - t * ab[2]) ** 2) - r


CZ = 62.0          # ear cup centre height
BAND_C = 132.0     # headband arc centre height
MIC = [(-93, -22, 42), (-92, -50, 28), (-78, -80, 20), (-58, -96, 22)]
MUTE = (-96.5, 26.0, 50.0)


def sdf(P, with_mat=False):
    x, y, z = P[:, 0], P[:, 1], P[:, 2]
    ax = np.abs(x)
    # Ear cups (mirrored): shell, cushion, yoke.
    shell = cup_x(ax, y, z, 85, CZ, 36, 46, 10, 7)
    plate = cup_x(ax, y, z, 95.5, CZ, 27, 35, 1.2, 1.0)
    shell = smin(shell, plate, 1.5)
    cushion = cup_x(ax, y, z, 66, CZ, 38, 48, 9.5, 8.5)
    hole = cup_x(ax, y, z, 55, CZ, 20, 28, 7, 5)
    cushion = smax(cushion, -hole, 3)
    ell = np.hypot(y, (z - CZ) * 36 / 46)
    ring = np.hypot(ell - 30.5, ax - 96.4) - 2.0
    yoke = smax(np.hypot(np.hypot(y, z - CZ) - 53, ax - 85) - 3.4, CZ + 6 - z, 2)
    stem = capsule(ax, y, z, (85, 0, 112), (88, 0, BAND_C + 2), 4.2)
    # Headband: flat arc over the top, with a padded underside.
    rho = np.hypot(x, z - BAND_C)
    band = round2(np.abs(rho - 90) - 3.2, np.abs(y) - 17, 2.8)
    band = smax(band, BAND_C - z, 1.5)
    pad = round2(np.abs(rho - 82) - 4.5, np.abs(y) - 13, 4)
    pad = smax(pad, (BAND_C + 18) - z, 4)
    pad = smax(pad, np.abs(x) - 62, 6)
    # Mic boom on the left cup, mute button on its back.
    boom = np.full_like(x, 1e9)
    for a, b in zip(MIC[:-1], MIC[1:]):
        boom = np.minimum(boom, capsule(x, y, z, a, b, 2.6))
    tip = np.sqrt((x - MIC[-1][0]) ** 2 + (y - MIC[-1][1]) ** 2 + (z - MIC[-1][2]) ** 2) - 6.4
    mic = smin(boom, tip, 1.5)
    mute = round2(np.hypot(y - MUTE[1], z - MUTE[2]) - 5.2, np.abs(x - MUTE[0]) - 1.6, 1.2)
    d = np.minimum.reduce([shell, cushion, ring, yoke, stem, band, pad, mic, mute])
    d = smin(d, smin(yoke, stem, 3), 0.01)
    if not with_mat:
        return d
    # 0 shell, 1 band metal, 2 cushion, 3 rubber, 4 key, 5 light
    mat = np.zeros(d.shape, np.int8)
    e = 0.06
    mat[np.minimum(band, np.minimum(yoke, stem)) <= e] = 1
    mat[np.minimum(cushion, pad) <= e] = 2
    mat[mic <= e] = 3
    mat[mute <= e] = 4
    mat[ring <= e] = 5
    return d, mat


THEMES = {
    'dark': dict(alb=[0.03, 0.09, 0.022, 0.016, 0.06, 0.6], amb=0.62, key=1.8, spec=0.75, gloss=[30, 70, 6, 8, 44, 20], rim=1.0),
    'light': dict(alb=[0.6, 0.55, 0.28, 0.12, 0.5, 0.85], amb=0.55, key=1.25, spec=0.35, gloss=[24, 60, 6, 8, 36, 20], rim=0.25),
}


def project(pt):
    p = np.asarray(pt, float)
    return float(p @ RIGHT), float(p @ DOWN)


def extent(pad=8.0):
    pts = [project((sx * 100, sy * 52, sz)) for sx in (-1, 1) for sy in (-1, 1) for sz in (10, 228)]
    pts += [project(p) for p in MIC]
    us, vs = zip(*pts)
    return min(us) - pad, min(vs) - pad, max(us) + pad, max(vs) + pad


def render(theme, px_per_mm, ext):
    umin, vmin, umax, vmax = ext
    W, H = int(round((umax - umin) * px_per_mm)), int(round((vmax - vmin) * px_per_mm))
    U, V = np.meshgrid(umin + (np.arange(W) + 0.5) / px_per_mm, vmin + (np.arange(H) + 0.5) / px_per_mm)
    U, V = U.ravel().astype(F32), V.ravel().astype(F32)
    ro = (U[:, None] * RIGHT + V[:, None] * DOWN - FWD * 320).astype(F32)
    rd = FWD.astype(F32)
    n = ro.shape[0]
    t = np.zeros(n, F32)
    hit = np.zeros(n, bool)
    active = np.arange(n)
    for _ in range(260):
        if active.size == 0:
            break
        p = ro[active] + t[active, None] * rd
        d = sdf(p)
        t[active] += d * 0.75
        done = d < 0.01
        hit[active[done]] = True
        active = active[~(done | (t[active] > 700))]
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
    for _ in range(56):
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
    rgba[idx, :3] = col
    rgba[idx, 3] = 1
    img = rgba.reshape(H, W, 4)
    c = img[..., :3]
    c = c / (1 + 0.25 * c)
    c = np.where(c <= 0.0031308, 12.92 * c, 1.055 * np.power(np.clip(c, 0.0031308, None), 1 / 2.4) - 0.055)
    img[..., :3] = np.clip(c, 0, 1)
    return img


def ring_points(n=28):
    """The left cup's light ring (the one facing the viewer)."""
    return [(-96.6, 30.5 * math.cos(a), CZ + 30.5 * 46 / 36 * math.sin(a)) for a in np.linspace(0, 2 * math.pi, n, endpoint=False)]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    ext = extent()
    umin, vmin, umax, vmax = ext
    aspect = (umax - umin) / (vmax - vmin)
    px_per_mm = BASE_H * 4 * 1.5 / (vmax - vmin)
    for theme in THEMES:
        big = render(theme, px_per_mm, ext)
        im = Image.fromarray((big * 255 + 0.5).astype(np.uint8), 'RGBA')
        for scale in (4, 2, 1):
            h = BASE_H * scale
            im.convert('RGBa').resize((round(h * aspect), h), Image.LANCZOS).convert('RGBA').save(OUT / f'headset-{theme}-{scale}x.png', optimize=True)
        print(theme, 'done', flush=True)

    def n01(pt):
        u, v = project(pt)
        return [round((u - umin) / (umax - umin), 4), round((v - vmin) / (vmax - vmin), 4)]
    meta = {
        'aspect': round(aspect, 4),
        'anchors': {
            'mic': n01(MIC[-1]),
            'mute': n01(MUTE),
            'battery': n01((-97, 4, CZ - 30)),
            'sound': n01((-30, 0, BAND_C + 93)),
        },
        'zone': [n01(p) for p in ring_points()],
    }
    (OUT / 'meta.json').write_text(json.dumps(meta, indent=1))
    print('ok')


if __name__ == '__main__':
    main()
