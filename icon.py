"""Draws assets/icon.png and icon.ico: a drawer of bins seen from above."""
from PIL import Image, ImageDraw
S = 1024
im = Image.new("RGBA", (S, S))
d = ImageDraw.Draw(im)
d.rounded_rectangle((32, 32, 992, 992), 190, "#2f4f3a")
d.rounded_rectangle((132, 150, 892, 820), 56, "#1f3527")
for box, c in [((166, 184, 418, 520), "#c4843c"), ((446, 184, 858, 336), "#f3efe6"), ((446, 364, 638, 520), "#5d838f"), ((666, 364, 858, 786), "#b05f4a"), ((166, 548, 638, 786), "#6b8f5e")]:
    d.rounded_rectangle(box, 34, c)
d.rounded_rectangle((372, 868, 652, 924), 28, "#f3efe6")
im = im.resize((256, 256), Image.LANCZOS)
im.save("assets/icon.png")
im.save("assets/icon.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
