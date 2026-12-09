#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Makes vrturner's icons from the studio render in data/icons/source:
# cuts the arrow out of its light-grey background (neutral pixels connected
# to the border are background; edges fade by colourfulness; semi-transparent
# edge pixels are un-blended from the grey), keeps only the arrow, trims it to
# a square with a small margin and writes the hicolor sizes.
#
# Needs numpy, Pillow and scipy:  python3 tools/make_icons.py

import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, "..", "data", "icons", "source", "vrturner-render.png")
OUT = os.path.join(HERE, "..", "data", "icons", "hicolor")
SIZES = [16, 22, 24, 32, 48, 64, 128, 256, 512]
lo, hi, cut = 20.0, 55.0, 30.0  # chroma: fade range, and the background cut-off
GROW = 3                         # pixels of anti-aliased edge kept around the arrow

src = SRC
a = np.asarray(Image.open(src).convert("RGB")).astype(np.float32)
chroma = a.max(2) - a.min(2)
bglike = chroma < cut
lab, _ = ndimage.label(bglike)
edge = np.concatenate([lab[0], lab[-1], lab[:, 0], lab[:, -1]])
bg = np.isin(lab, [l for l in np.unique(edge) if l])
alpha = np.ones(chroma.shape, np.float32)
ramp = np.clip((chroma - lo) / (hi - lo), 0, 1)
alpha[bg] = ramp[bg]
# Background colour per pixel: a blurred copy of the background only.
bgcol = np.stack([ndimage.gaussian_filter(np.where(bg, a[..., c], 0), 25) /
                  np.maximum(ndimage.gaussian_filter(bg.astype(np.float32), 25), 1e-3) for c in range(3)], -1)
# Keep only the arrow: its largest solid part, grown by a few pixels for the
# anti-aliased edge. Drops the floor reflection and shadow specks around it.
solid, n = ndimage.label(alpha > 0.5)
if n:
    sizes = ndimage.sum(np.ones_like(alpha), solid, range(1, n + 1))
    keep = solid == (1 + int(np.argmax(sizes)))
    keep = ndimage.binary_fill_holes(keep)
    band = ndimage.binary_dilation(keep, iterations=GROW)
    alpha = np.where(band, alpha, 0)
    alpha = np.where(keep, np.maximum(alpha, 0), alpha)
A = alpha[..., None]
rgb = np.where(A > 0.02, (a - (1 - A) * bgcol) / np.maximum(A, 1e-3), a)
rgb = np.clip(rgb, 0, 255)
img = Image.fromarray(np.dstack([rgb, alpha * 255]).astype(np.uint8), "RGBA")
# Trim, then pad to a square with a small margin.
box = img.getchannel("A").point(lambda v: 255 if v > 8 else 0).getbbox()
img = img.crop(box)
side = int(max(img.size) * 1.06)
sq = Image.new("RGBA", (side, side), (0, 0, 0, 0))
sq.paste(img, ((side - img.width) // 2, (side - img.height) // 2))
for s in SIZES:
    d = os.path.join(OUT, f"{s}x{s}", "apps")
    os.makedirs(d, exist_ok=True)
    sq.resize((s, s), Image.LANCZOS).save(os.path.join(d, "vrturner.png"), optimize=True)
print(f"wrote {len(SIZES)} sizes to {os.path.normpath(OUT)}")
