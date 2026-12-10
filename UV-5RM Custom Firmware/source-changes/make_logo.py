"""Fit an image to the 160x128 screen on pure black; write raw RGB565 plus a preview.

  make_logo.py IMAGE OUT_PREFIX [--black-bg]

Writes OUT_PREFIX.rgb565 (40960 bytes, little-endian RGB565, rows top to bottom) and
OUT_PREFIX_preview.png (4x). The image keeps its shape; any leftover space is black.
--black-bg treats the pixel at (5, 5) as a flat dark background and stretches levels so
it becomes pure black. The skull logo was made with it (its background was (26,0,1)).
"""
import struct, sys
from PIL import Image

args = [a for a in sys.argv[1:] if a != "--black-bg"]
src, out_prefix = args
W, H = 160, 128

img = Image.open(src).convert("RGB")
print("source size", img.size)
if "--black-bg" in sys.argv:
    bg = img.getpixel((5, 5))
    print("background", bg)
    assert bg[0] < 255, "--black-bg needs a dark background"
    lut = [max(0, c - bg[0]) * 255 // (255 - bg[0]) for c in range(256)]
    img = img.point(lut * 3)

scale = min(W / img.width, H / img.height)
size = (round(img.width * scale), round(img.height * scale))
fit = img.resize(size, Image.LANCZOS)
canvas = Image.new("RGB", (W, H), (0, 0, 0))
canvas.paste(fit, ((W - size[0]) // 2, (H - size[1]) // 2))

raw = bytearray()
for y in range(H):
    for x in range(W):
        r, g, b = canvas.getpixel((x, y))
        raw += struct.pack("<H", (r >> 3) << 11 | (g >> 2) << 5 | b >> 3)
assert len(raw) == W * H * 2
open(out_prefix + ".rgb565", "wb").write(raw)
canvas.resize((W * 4, H * 4), Image.NEAREST).save(out_prefix + "_preview.png")
print("wrote", len(raw), "bytes; corners", canvas.getpixel((0, 0)), canvas.getpixel((W // 2, 20)))
