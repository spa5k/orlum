# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Run after mouse_render.py: python tools/art/install_mouse_render.py <render dir> assets/devices
Copy the ray-marched mouse renders into assets/devices/shapes/mouse-<kind>/ and write their device.json."""
import json, pathlib, sys

import numpy as np
from PIL import Image


def install(src, dst):
    """Copy a render, fading the see-through shadow out before the image edge (cut off, it shows as a grey box)."""
    px = np.asarray(Image.open(src).convert('RGBA')).astype(np.float32)
    h, w = px.shape[:2]
    y, x = np.mgrid[0:h, 0:w]
    to_edge = np.minimum(np.minimum(x, w - 1 - x), np.minimum(y, h - 1 - y)) / (0.12 * min(w, h))
    ramp = np.clip(to_edge, 0, 1)
    ramp = ramp * ramp * (3 - 2 * ramp)
    alpha = px[..., 3]
    px[..., 3] = np.where(alpha < 200, alpha * ramp, alpha)
    Image.fromarray(np.round(px).astype(np.uint8), 'RGBA').save(dst, optimize=True)


RENDER = pathlib.Path(sys.argv[1])
ASSETS = pathlib.Path(sys.argv[2])
meta = json.loads((RENDER / 'meta.json').read_text())
templates = {
    'gaming': ASSETS / 'categories/mouse/device.json',
    'basic': ASSETS / 'shapes/mouse-basic/device.json',
    'mmo': ASSETS / 'shapes/mouse-mmo/device.json',
}
for kind, tpl in templates.items():
    src = json.loads(tpl.read_text(encoding='utf-8'))
    m = meta[kind]
    folder = ASSETS / f'shapes/mouse-{kind}'
    folder.mkdir(parents=True, exist_ok=True)
    for old in folder.glob('hero*'):
        old.unlink()
    variants = {}
    for theme in ('light', 'dark'):
        pngs = {}
        for scale in (1, 2, 4):
            name = f'hero-{theme}-{scale}x.png'
            install(RENDER / f'{kind}-{theme}-{scale}x.png', folder / name)
            pngs[f'{scale}x'] = name
        variants[theme] = {'png': pngs}
    callouts = []
    for c in src['callouts']:
        if c['id'] in m['anchors']:
            c = dict(c, anchor=m['anchors'][c['id']])
            callouts.append(c)
    missing = set(m['anchors']) - {c['id'] for c in callouts}
    assert not missing, (kind, missing)
    entry = {
        '$schema': '../../catalog.schema.json',
        'schema': 1,
        'id': f'shapes/mouse-{kind}',
        'display_name': 'Mouse',
        'short_name': 'Mouse',
        'kind': 'mouse',
        'images': {'hero': {'aspect': m['aspect'], 'tint': 'none', **variants}},
        'zones': [{'zone': '*', 'layout': {'type': 'path', 'points': m['zone'], 'closed': False}}],
        'callouts': callouts,
        'license': {
            'spdx': 'CC0-1.0',
            'author': 'Orlum contributors',
            'source': 'original, rendered for Orlum from a procedural 3D model',
            'notes': 'Generic 3/4-view render with light and dark variants; no vendor art. A product entry can replace '
                     'it with a photo and its own callout anchors.',
        },
    }
    (folder / 'device.json').write_text(json.dumps(entry, indent=2) + '\n', encoding='utf-8')
    print(kind, folder, sorted(p.name for p in folder.iterdir()))
