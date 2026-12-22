"""Soranix for Android: the app icon and the start screen, made from icons/icon-512.png.
Run from mobile/: python3 make-icons.py (needs Pillow). Writes into android/app/src/main/res."""
import os
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
RES = os.path.join(HERE, 'android', 'app', 'src', 'main', 'res')
LOGO = Image.open(os.path.join(HERE, '..', 'icons', 'icon-512.png')).convert('RGBA')
BACK = (12, 28, 38, 255)   # the player's dark blue (values/colors_sx.xml)
DENS = {'mdpi': 1, 'hdpi': 1.5, 'xhdpi': 2, 'xxhdpi': 3, 'xxxhdpi': 4}

def logo(size):
    return LOGO.resize((size, size), Image.LANCZOS)

def on_back(w, h, logo_size, round_=False, radius=0):
    img = Image.new('RGBA', (w, h), (0, 0, 0, 0) if (round_ or radius) else BACK)
    if round_ or radius:
        m = Image.new('L', (w, h), 0)
        d = ImageDraw.Draw(m)
        if round_: d.ellipse((0, 0, w - 1, h - 1), fill=255)
        else: d.rounded_rectangle((0, 0, w - 1, h - 1), radius=radius, fill=255)
        img.paste(Image.new('RGBA', (w, h), BACK), (0, 0), m)
    l = logo(logo_size)
    img.alpha_composite(l, ((w - logo_size) // 2, (h - logo_size) // 2))
    return img

for name, k in DENS.items():
    d = os.path.join(RES, f'mipmap-{name}')
    os.makedirs(d, exist_ok=True)
    s = round(48 * k)
    on_back(s, s, round(s * 0.78), radius=round(s * 0.18)).save(os.path.join(d, 'ic_launcher.png'))
    on_back(s, s, round(s * 0.70), round_=True).save(os.path.join(d, 'ic_launcher_round.png'))
    # adaptive icon: 108 dp, the logo inside the 66 dp middle that every phone's mask keeps
    f = round(108 * k)
    fg = Image.new('RGBA', (f, f), (0, 0, 0, 0))
    ls = round(f * 0.58)
    fg.alpha_composite(logo(ls), ((f - ls) // 2, (f - ls) // 2))
    fg.save(os.path.join(d, 'ic_launcher_foreground.png'))

# the start screen (older Androids show splash.png; 12 and later draw the icon on the colour)
for root, dirs, files in os.walk(RES):
    for fn in files:
        if fn == 'splash.png':
            p = os.path.join(root, fn)
            w, h = Image.open(p).size
            on_back(w, h, round(min(w, h) * 0.32)).convert('RGB').save(p)
print('icons and start screen written')

# the notification's small icon: Android draws it in one colour, so just the lightning bolt
src = LOGO.resize((256, 256), Image.LANCZOS)
px = src.load()
bolt = Image.new('RGBA', src.size, (0, 0, 0, 0))
bp = bolt.load()
for y in range(src.size[1]):
    for x in range(src.size[0]):
        r, g, b, a = px[x, y]
        if a > 128 and g > 150 and r < 140:
            bp[x, y] = (255, 255, 255, 255)
box = bolt.getbbox()
bolt = bolt.crop(box)
side = max(bolt.size)
sq = Image.new('RGBA', (side, side), (0, 0, 0, 0))
sq.alpha_composite(bolt, ((side - bolt.size[0]) // 2, (side - bolt.size[1]) // 2))
for name, k in DENS.items():
    d = os.path.join(RES, f'drawable-{name}')
    os.makedirs(d, exist_ok=True)
    s = round(24 * k)
    out = Image.new('RGBA', (s, s), (0, 0, 0, 0))
    inner = round(s * 0.9)
    out.alpha_composite(sq.resize((inner, inner), Image.LANCZOS), ((s - inner) // 2, (s - inner) // 2))
    out.save(os.path.join(d, 'ic_stat_soranix.png'))
print('notification icon written')
