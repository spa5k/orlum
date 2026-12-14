# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Run after gpu_render.py: python tools/art/install_gpu_render.py <render dir> assets/devices
Copy the ray-marched graphics card renders into assets/devices/shapes/gpu-<N>fan/ and write their device.json (picture,
light bar path and callout anchors). The Graphics card page uses the shape for the card's number of fans when the card
has no picture of its own; the category keeps its theme-tinted drawing for tiles and lists."""
import json, pathlib, shutil, sys

RENDER = pathlib.Path(sys.argv[1])
ASSETS = pathlib.Path(sys.argv[2])
meta = json.loads((RENDER / 'meta.json').read_text())
category = json.loads((ASSETS / 'categories/gpu/device.json').read_text(encoding='utf-8'))
for fans, m in meta.items():
    folder = ASSETS / f'shapes/gpu-{fans}fan'
    folder.mkdir(parents=True, exist_ok=True)
    for old in folder.glob('hero*'):
        old.unlink()
    variants = {}
    for theme in ('light', 'dark'):
        pngs = {}
        for scale in (1, 2, 4):
            name = f'hero-{theme}-{scale}x.png'
            shutil.copyfile(RENDER / f'gpu{fans}-{theme}-{scale}x.png', folder / name)
            pngs[f'{scale}x'] = name
        variants[theme] = {'png': pngs}
    callouts = [dict(c, anchor=m['anchors'][c['id']]) for c in category['callouts'] if c['id'] in m['anchors']]
    entry = {
        '$schema': '../../catalog.schema.json',
        'schema': 1,
        'id': f'shapes/gpu-{fans}fan',
        'display_name': 'Graphics card',
        'short_name': 'Graphics card',
        'kind': 'gpu',
        'fans': int(fans),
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
    print(folder, sorted(p.name for p in folder.iterdir()))
