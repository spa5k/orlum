# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Run after board_render.py: python tools/art/install_board_render.py <render dir> assets/devices
Copy the ray-marched motherboard renders into assets/devices/shapes/motherboard-atx/ and write its device.json. The
Cooling & lights page shows it for a motherboard (just the picture: the strips are drawn under it); the category keeps
its theme-tinted drawing for tiles and lists."""
import json, pathlib, shutil, sys

RENDER = pathlib.Path(sys.argv[1])
ASSETS = pathlib.Path(sys.argv[2])
meta = json.loads((RENDER / 'meta.json').read_text())
folder = ASSETS / 'shapes/motherboard-atx'
folder.mkdir(parents=True, exist_ok=True)
for old in folder.glob('hero*'):
    old.unlink()
variants = {}
for theme in ('light', 'dark'):
    pngs = {}
    for scale in (1, 2, 4):
        name = f'hero-{theme}-{scale}x.png'
        shutil.copyfile(RENDER / f'board-{theme}-{scale}x.png', folder / name)
        pngs[f'{scale}x'] = name
    variants[theme] = {'png': pngs}
entry = {
    '$schema': '../../catalog.schema.json',
    'schema': 1,
    'id': 'shapes/motherboard-atx',
    'display_name': 'Motherboard',
    'short_name': 'Motherboard',
    'kind': 'motherboard',
    'images': {'hero': {'aspect': meta['aspect'], 'tint': 'none', **variants}},
    'license': {
        'spdx': 'CC0-1.0',
        'author': 'Orlum contributors',
        'source': 'original, rendered for Orlum from a procedural 3D model',
        'notes': 'Generic ATX board 3/4-view render with light and dark variants; no vendor art.',
    },
}
(folder / 'device.json').write_text(json.dumps(entry, indent=2) + '\n', encoding='utf-8')
print(folder, sorted(p.name for p in folder.iterdir()))
