"""Makes vendor/soranix-pixel.ttf, the letters on Soranix's buttons, from the pixel font drawn in app.js (PXF).
Run it again after changing a letter there:  pip install fonttools  &&  python scripts/make-pixel-font.py
One drawn pixel is 100 units of 800, so at 16px every pixel is exactly 2 screen pixels."""
import json, re, subprocess
from pathlib import Path
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

ROOT = Path(__file__).resolve().parent.parent
src = (ROOT / 'app.js').read_text(encoding='utf-8')
block = src[src.index('const PXF ='):src.index('/* SVG for text in the pixel font')]
glyphs = json.loads(subprocess.run(['node', '-e', block + ';process.stdout.write(JSON.stringify(PXF))'], capture_output=True, check=True).stdout)
assert all(len(g) == 5 for g in glyphs.values())
# signs only buttons use
SIGNS = {
    '◀': '..#|.##|###|.##|..#', '▶': '#..|##.|###|##.|#..', '▼': '.....|#####|.###.|..#..|.....', '▾': '.....|#####|.###.|..#..|.....',
    '▲': '.....|..#..|.###.|#####|.....', '▴': '.....|..#..|.###.|#####|.....', '×': '#.#|#.#|.#.|#.#|#.#',
    '•': '..|##|##|..|..', '·': '.|.|#|.|.', '’': '#|#|.|.|.', '±': '.#.|###|.#.|...|###', '✓': '....#|...#.|#.#..|.#...|.....',
}
glyphs.update({k: v.split('|') for k, v in SIGNS.items()})

order, cmap, outlines, widths = ['.notdef'], {}, {'.notdef': TTGlyphPen(None).glyph()}, {'.notdef': (400, 0)}
for ch, rows in glyphs.items():
    name = f'uni{ord(ch):04X}'
    pen = TTGlyphPen(None)
    for y, row in enumerate(rows):
        for run in re.finditer('#+', row):
            x0, x1, top = run.start() * 100, run.end() * 100, 500 - y * 100
            pen.moveTo((x0, top - 100)); pen.lineTo((x0, top)); pen.lineTo((x1, top)); pen.lineTo((x1, top - 100)); pen.closePath()
    order.append(name); outlines[name] = pen.glyph(); widths[name] = (len(rows[0]) * 100 + 100, 0)
    cmap[ord(ch)] = name
    low = ch.lower()
    if len(low) == 1 and low not in glyphs: cmap[ord(low)] = name   # small letters are drawn as capitals

fb = FontBuilder(800, isTTF=True)
fb.setupGlyphOrder(order); fb.setupCharacterMap(cmap); fb.setupGlyf(outlines)
fb.setupHorizontalMetrics({n: (w, fb.font['glyf'][n].xMin if fb.font['glyf'][n].numberOfContours else 0) for n, (w, _) in widths.items()})
fb.setupHorizontalHeader(ascent=650, descent=-150)   # 5 pixels of letter, 1.5 above and below: centred in a line
fb.setupNameTable({'familyName': 'Soranix Pixel', 'styleName': 'Regular'})
fb.setupOS2(sTypoAscender=650, sTypoDescender=-150, sTypoLineGap=0, usWinAscent=650, usWinDescent=150, sCapHeight=500, sxHeight=500)
fb.setupPost(); fb.setupHead(unitsPerEm=800, created=0, modified=0)
fb.font.recalcTimestamp = False
fb.save(ROOT / 'vendor' / 'soranix-pixel.ttf')
print(f'vendor/soranix-pixel.ttf: {len(order) - 1} letters and signs')
