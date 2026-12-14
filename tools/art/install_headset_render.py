# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) Orlum contributors
"""Run after headset_render.py: python tools/art/install_headset_render.py <render dir> assets/devices
Copy the ray-marched headset renders into assets/devices/shapes/headset-gaming/ and write its device.json (picture, light ring
path and callout anchors). The Headset page uses this shape when the headset has no picture of its own; the category
keeps its theme-tinted drawing for tiles and lists."""
import json, pathlib, shutil, sys

RENDER = pathlib.Path(sys.argv[1])
ASSETS = pathlib.Path(sys.argv[2])
meta = json.loads((RENDER / 'meta.json').read_text())
folder = ASSETS / 'shapes/headset-gaming'
folder.mkdir(parents=True, exist_ok=True)
entry = {
    '$schema': '../../catalog.schema.json',
    'schema': 1,
    'id': 'shapes/headset-gaming',
    'display_name': 'Headset',
    'short_name': 'Headset',
    'kind': 'headset',
    'images': {},
}

for old in folder.glob('hero*'):
    old.unlink()
variants = {}
for theme in ('light', 'dark'):
    pngs = {}
    for scale in (1, 2, 4):
        name = f'hero-{theme}-{scale}x.png'
        shutil.copyfile(RENDER / f'headset-{theme}-{scale}x.png', folder / name)
        pngs[f'{scale}x'] = name
    variants[theme] = {'png': pngs}
entry['images']['hero'] = {'aspect': meta['aspect'], 'tint': 'none', **variants}
entry['zones'] = [{'zone': '*', 'layout': {'type': 'path', 'points': meta['zone'], 'closed': True}}]
anchors = meta['anchors']
entry['callouts'] = [
    {'id': 'battery', 'label': 'Battery', 'anchor': anchors['battery'], 'side': 'left', 'binds': 'battery.level'},
    {'id': 'mic', 'label': 'Microphone', 'anchor': anchors['mic'], 'side': 'bottom', 'binds': 'mic.mute'},
]
entry['license'] = {
    'spdx': 'CC0-1.0',
    'author': 'Orlum contributors',
    'source': 'original, rendered for Orlum from a procedural 3D model',
    'notes': 'Generic 3/4-view render with light and dark variants; no vendor art. A product entry can replace it with '
             'a photo and its own callout anchors.',
}
(folder / 'device.json').write_text(json.dumps(entry, indent=2) + '\n', encoding='utf-8')
print(folder, sorted(p.name for p in folder.iterdir()))
