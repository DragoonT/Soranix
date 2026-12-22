// The pixel letters (app.js PXF): whole shapes, Russian too, and the buttons' font made from them.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs'), path = require('path');
const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8');
const src = read('app.js');
const PXF = new Function(src.slice(src.indexOf('const PXF ='), src.indexOf('/* SVG for text in the pixel font')) + ';return PXF;')();

test('pixel font: every letter is 5 rows of one width, and Russian is complete', () => {
  for (const [ch, rows] of Object.entries(PXF)) {
    assert.equal(rows.length, 5, ch);
    assert.ok(rows.every(r => r.length === rows[0].length && /^[.#]+$/.test(r)), ch);
  }
  for (const ch of 'АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ') assert.ok(PXF[ch], ch);
});

test('pixel font: the buttons use the font file, and it is there', () => {
  const file = /font-family:"SxPixel";src:url\(([^)]+)\)/.exec(read('style.css'))[1];
  assert.equal(fs.readFileSync(path.join(__dirname, '..', file)).readUInt32BE(0), 0x00010000, 'a TrueType font');
});
