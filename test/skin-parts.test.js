// What skin-parts.js reads from a skin: the display's letters (text.bmp), window shapes (region.txt), and the two colours
// of a title (lit in the window you use, dim in the others). Taken from the files and run on their own.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\r/g, '');
const contrast = /^function skinContrast\(a, b\) \{[\s\S]*?\n\}/m.exec(read('skin.js'))[0];
const P = new Function(`${contrast}\n${read('skin-windows.js')}\n${read('skin-parts.js')}
return { skinContrast, skinSpell, skinRegions, skinRegionRects, skinInk, skinTitleTones, skinPressCss, SKIN_PART_CSS, SKIN_POP };`)();

test('skin letters: where each one is in text.bmp', () => {
  assert.deepEqual(P.skinSpell('Az 09'), [[0, 0], [25, 0], [30, 0], [0, 1], [9, 1]]);
  assert.deepEqual(P.skinSpell('\u00e5?*'), [[0, 2], [3, 2], [4, 2]]);
  assert.deepEqual(P.skinSpell('Beyonc\u00e9'), P.skinSpell('Beyonce'), 'an accent the skin has no letter for is left out');
  assert.equal(P.skinSpell('\u5bbf\u547d'), null, 'Soranix writes what the skin can\'t');
  assert.equal(P.skinSpell('\u041a\u0438\u043d\u043e'), null);
});

test('skin shapes: region.txt in every way skins write it', () => {
  const one = [[[0, 0], [275, 0], [275, 116], [0, 116]]];
  for (const list of ['0,0 275,0 275,116 0,116', '0,0, 275,0, 275,116, 0,116', '0 0 275 0 275 116 0 116'])
    assert.deepEqual(P.skinRegions(`; a note\r\n[Normal]\r\nNumPoints=4\r\nPointList=${list}\r\n`).normal, one);
  const two = P.skinRegions('[Equalizer]\nNumPoints = 4, 4\nPointList = 0,0 10,0 10,5 0,5 20,0 30,0 30,5 20,5');
  assert.equal(two.equalizer.length, 2);
  assert.deepEqual(P.skinRegions('[Normal]\n;NumPoints=4\n;PointList=0,0 1,0 1,1 0,1'), {}, 'a template with only notes is no shape');
});

test('skin shapes: as pieces of whole pixels', () => {
  assert.equal(P.skinRegionRects([[[0, 0], [20, 0], [20, 10], [0, 10]]], 20, 10), null, 'the whole window: nothing to cut');
  assert.equal(P.skinRegionRects([[[0, 0], [1, 0], [1, 1], [0, 1]]], 20, 10), null, 'a window that would be gone stays whole');
  assert.deepEqual(P.skinRegionRects([[[0, 0], [8, 0], [8, 10], [0, 10]], [[12, 0], [20, 0], [20, 10], [12, 10]]], 20, 10), [[0, 0, 8, 10], [12, 0, 8, 10]]);
  assert.deepEqual(P.skinRegionRects([[[0, 0], [10, 0], [10, 10], [0, 10]], [[5, 0], [15, 0], [15, 10], [5, 10]]], 20, 10), [[0, 0, 15, 10]], 'pieces that overlap are one');
  for (const [x, y, w, h] of P.skinRegionRects([[[-5, -5], [40, -5], [10, 30]]], 20, 10)) assert.ok(x >= 0 && y >= 0 && x + w <= 20 && y + h <= 10);
});

test('skin titles: lit and dim differ, and both can be read', () => {
  const W = '#ffffff', K = '#000000';
  for (const [bar, bar0, pairs] of [
    ['#38375a', '#2a2a40', [['#ffffff', '#a8a8b8']]],   // the skin has both
    ['#5a68b6', '#5a68b6', [['#030303', '#030303']]],   // the same twice
    ['#000000', '#000000', [[null, null], [null, null]]], ['#ffffff', '#ececec', [['#272727', '#f8f8f8']]],
    ['#808080', '#808080', [['#828282', '#7e7e7e']]],   // titles in the bar's own colour
  ]) {
    const [on, off] = P.skinTitleTones(bar, bar0, pairs, W, K);
    assert.ok(P.skinContrast(on, bar) >= 2.4, `${on} on ${bar}`);
    assert.ok(P.skinContrast(off, bar0) >= 1.55, `${off} on ${bar0}`);
    assert.ok(P.skinContrast(on, off) >= 1.2, `${on} / ${off} on ${bar}`);
  }
  assert.deepEqual(P.skinTitleTones('#38375a', '#2a2a40', [['#ffffff', '#a8a8b8']], W), ['#ffffff', '#a8a8b8'], 'the skin\'s own two are kept');
});

test('skin titles: the letters\' colour is found in a title picture', () => {
  const w = 40, h = 10, d = new Uint8ClampedArray(w * h * 4);
  for (let i = 0; i < w * h; i++) d.set(i % 4 ? [20, 20, 60, 255] : [250, 240, 10, 255], i * 4);
  assert.equal(P.skinInk(d, w, h, () => [20, 20, 60]), 'rgb(250,240,10)');
  assert.equal(P.skinInk(new Uint8ClampedArray(w * h * 4), w, h, () => [0, 0, 0]), null, 'an empty bar has none');
});

test('skin buttons: a quick tap shows the pressed picture, the scrollbar rules stay valid', () => {
  assert.equal(P.skinPressCss('a .tb:active{x:1}'), 'a .tb:is(:active,.sk-dn){x:1}');
  assert.equal(P.skinPressCss('.l::-webkit-scrollbar-thumb:active{x:1}'), '.l::-webkit-scrollbar-thumb:active{x:1}');
  const css = P.SKIN_PART_CSS; assert.equal(css.split('{').length, css.split('}').length);
  assert.ok(!/undefined|NaN/.test(css));
  for (const q of Object.values(P.SKIN_POP)) for (const [y, what, fn] of q.items) assert.ok(y >= 111 && what && typeof fn === 'function');
});

test('skin windows: a drawing in the bottom\'s tile isn\'t repeated along the window', () => {
  const { calm } = new Function(`${/^const skinSideBottom = [\s\S]*?\n\};/m.exec(read('skin.js'))[0]}\n${/^function skinCalmBottom\(at\) \{[\s\S]*?\n\}/m.exec(read('skin.js'))[0]}\nreturn { calm: skinCalmBottom };`)();
  const N = [20, 20, 30], line = [150, 150, 150], fig = [40, 200, 250], edge = [90, 90, 120];
  const plain = (x, y) => (y === 1 ? line : y === 37 ? edge : N);
  assert.equal(calm(plain), null, 'a plain tile stays');
  assert.equal(calm((x, y) => (x % 3 ? N : fig)), null, 'stripes are made to repeat');
  const a = calm((x, y) => (x >= 183 && x < 195 && y > 5 && y < 32 ? fig : plain(x, y)));
  assert.equal(a.side, false); assert.deepEqual(a.band, N); assert.ok(!a.rows.some(r => r[2] === 250), 'nothing of the figure is left');
  assert.deepEqual(a.rows[1], line, 'the line under the content stays'); assert.deepEqual(a.rows.at(-1), edge, 'and the bottom edge');
  const b = calm((x, y) => (x < 12 && y >= 42 ? [x * 10, 0, 0] : [(x * 37 + y * 11) % 256, (x * 91) % 256, 60]));
  assert.equal(b.side, true); assert.deepEqual(b.rows[0], [110, 0, 0], 'a picture to the top: the side, turned'); assert.deepEqual(b.rows.at(-1), [0, 0, 0]);
});

test('skin windows: only words painted on a flat display are covered, not a picture behind the song', () => {
  const painted = new Function(`${/^function skinPainted\(d, w, back\) \{[\s\S]*?\n\}/m.exec(read('skin-parts.js'))[0]}\nreturn skinPainted;`)();
  const spot = at => { const d = []; for (let y = 0; y < 6; y++) for (let x = 0; x < 154; x++) d.push(...at(x, y), 255); return painted(d, 154, [0, 0, 47]); };
  const N = [0, 0, 47], C = [90, 220, 250];
  assert.equal(spot(x => (x % 5 < 2 ? C : N)), true, 'words');
  assert.equal(spot(() => N), false, 'a plain display');
  assert.equal(spot(() => [250, 200, 160]), false, 'another colour than the letters\' background');
  assert.equal(spot(x => (x > 110 && x < 140 ? C : N)), false, 'a drawing in one colour');
  assert.equal(spot((x, y) => (x % 5 < 2 ? [x + 60, y * 30, 90] : N)), false, 'a drawing in many');
});

test('My Wave: its title is written once, also in a skin\'s own letters', () => {
  const y = require('node:fs').readFileSync(require('node:path').join(__dirname, '..', 'yandex.js'), 'utf8');
  assert.match(y, /#w-ymwave\.win\.dlg > \.title \.tname\.sk-ltr \{ font-size: 0 !important; \}/);
  assert.doesNotMatch(y, /class="tname"[^>]*data-txt/);
  assert.match(y, /\.tname:not\(\.sk-ltr\)::after \{ content: none !important; \}/);
});
