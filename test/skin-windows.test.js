// What skin-windows.js decides from a skin's colours and pictures: colours that can be read on each background, and
// where the title letters are in gen.bmp. Taken from the files and run on their own (they only run in the app's window).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8');
const contrast = /^function skinContrast\(a, b\) \{[\s\S]*?\n\}/m.exec(read('skin.js').replace(/\r/g, ''))[0];
const src = read('skin-windows.js').replace(/\r/g, '');
const K = new Function(`${contrast}\n${src}\nreturn { skinContrast, skinReadable, skinToned, skinMix, skinWinColors, skinLetters, skinCurFrames, SKIN_SVC, SKIN_WIN_CSS };`)();

const DARK = { itemBg: '#000000', itemFg: '#00ff00', winBg: '#38375a', winText: '#ffffff', btnText: '#000000', divider: '#757497', selBg: '#0000c6', headBg: '#484878', headText: '#ffffff', plNormal: '#00ff00', plCurrent: '#ffffff', plBg: '#000000', plSel: '#0000c6', text: '#00e000' };
const SKINS = {
  dark: [DARK, { btn: '#bdced6', btnD: '#7b8c9c', btnOn: '#3939de' }],
  light: [{ ...DARK, itemBg: '#f7dba9', itemFg: '#5a4218', winBg: '#f7dba9', winText: '#5a4218', selBg: '#e6c78c', headBg: '#bdb5a5', plBg: '#f7dba9', plNormal: '#5a4218', plCurrent: '#84633a' }, { btn: '#bdb5a5', btnD: '#a59c8c', btnOn: '#735a39' }],
  // a skin that would write everything in the colour of what it is written on
  sameAll: [Object.fromEntries(Object.keys(DARK).map(k => [k, '#808080'])), { btn: '#808080', btnD: '#808080', btnOn: '#808080' }],
};
for (const [name, [col, face]] of Object.entries(SKINS)) test(`skin windows: every text can be read (${name})`, () => {
  const o = { ...col, ...K.skinWinColors(col, face) };
  for (const [fg, bg, min] of [['itemFg', o.itemBg, 3], ['itemDim', o.itemBg, 3], ['winText', o.winBg, 3.5], ['winDim', o.winBg, 3], ['selText', o.selBg, 3.5], ['headText', o.headBg, 3.5], ['curText', o.itemBg, 3],
    ['lcdText', o.lcdBg, 3.5], ['lcdDim', o.lcdBg, 3], ['lcdOn', o.lcdBg, 3.5], ['btnText', face.btn, 3.9], ['btnDText', face.btnD, 3.9], ['btnOnText', face.btnOn, 3.9], ['btnBad', face.btn, 3.9]])
    assert.ok(K.skinContrast(o[fg], bg) >= min, `${fg} ${o[fg]} on ${bg}: ${K.skinContrast(o[fg], bg).toFixed(2)}`);
  assert.ok(K.skinContrast(o.selBg, o.itemBg) >= 1.15, 'the selection can be seen');
  for (const k of Object.keys(K.SKIN_SVC)) assert.ok(K.skinContrast(o['svc_' + k], o.itemBg) >= 3.4, `service colour ${k}`);
});

test('skin windows: colours that already read stay as the skin has them', () => {
  const o = K.skinWinColors(...SKINS.dark);
  assert.equal(o.itemFg, DARK.itemFg); assert.equal(o.winText, DARK.winText); assert.equal(o.selBg, DARK.selBg); assert.equal(o.svc_sp, K.SKIN_SVC.sp);
});

test('skin windows: the letters in gen.bmp are found by the columns between them', () => {
  const widths = [...Array(26)].map((_, i) => 4 + i % 3), px = [0]; for (const w of widths) px.push(...Array(w).fill(1), 0);
  const at = (x, y) => (y === 88 ? px[x] ?? 0 : 0);
  assert.deepEqual(K.skinLetters(at, px.length, 88).map(l => l[1]), widths);
  assert.equal(K.skinLetters(at, px.length, 96), null, 'an empty row has none');
  assert.equal(K.skinLetters((x, y) => (x ? 1 : 0), 200, 88), null, 'one long stripe isn\'t letters');
});

test('skin windows: the styles only touch a skinned page, and every colour they name is made', () => {
  const css = K.SKIN_WIN_CSS.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of css.matchAll(/([^{}]+)\{[^{}]*\}/g)) assert.match(m[1].trim(), /^body\.skinned/, m[1].trim().slice(0, 80));
  const made = new Set([...Object.keys(DARK), ...Object.keys(K.skinWinColors(...SKINS.dark)), 'scrollBg', 'scrollFg']);
  for (const m of css.matchAll(/--sk-c-([A-Za-z_]+)/g)) assert.ok(made.has(m[1]), m[1]);
});

// a small animated cursor: two frames, shown 0 1 0, the last one longer
const CUR = [0, 0, 2, 0, 1, 0, ...Array(20).fill(7)];
const u32 = n => [n & 255, n >> 8 & 255, n >> 16 & 255, n >> 24 & 255], word = s => [...s].map(c => c.charCodeAt(0));
const chunk = (k, d) => [...word(k), ...u32(d.length), ...d, ...(d.length & 1 ? [0] : [])];
test('skin cursors: an animated one gives its frames, order and speed', () => {
  const body = [...word('ACON'), ...chunk('anih', [36, 2, 3, 0, 0, 0, 0, 6, 1].flatMap(u32)), ...chunk('rate', [6, 6, 30].flatMap(u32)), ...chunk('seq ', [0, 1, 0].flatMap(u32)),
    ...chunk('LIST', [...word('fram'), ...chunk('icon', [...CUR, 1]), ...chunk('icon', CUR)])];
  const c = K.skinCurFrames(new Uint8Array([...word('RIFF'), ...u32(body.length), ...body]));
  assert.equal(c.frames.length, 2); assert.deepEqual([...c.frames[1]], CUR);
  assert.deepEqual(c.steps, [[0, 100], [1, 100], [0, 500]]);
});
test('skin cursors: an ordinary one is one frame; a broken file is none', () => {
  assert.deepEqual(K.skinCurFrames(new Uint8Array(CUR)).steps, [[0, 0]]);
  assert.equal(K.skinCurFrames(new Uint8Array(40).fill(9)), null);
  assert.equal(K.skinCurFrames(undefined), null);
  assert.equal(K.skinCurFrames(new Uint8Array([...word('RIFF'), ...u32(900), ...word('ACON'), ...chunk('LIST', word('fram'))])), null, 'no frames in it');
  assert.equal(K.skinCurFrames(new Uint8Array([...word('RIFF'), ...u32(9e8), ...word('ACONLIST'), ...u32(9e8), 0, 0, 0, 0]))  , null, 'sizes past its end');
});
test('skin cursors: an animated one stops when the mouse leaves its part', () => {
  const code = src.slice(src.indexOf('const SKIN_CUR = '), src.indexOf('function skinCursors()')), timers = new Set(); let n = 0;
  const { SKIN_CUR, over } = new Function('getComputedStyle', 'setTimeout', 'clearTimeout', code + 'return { SKIN_CUR, over: skinCursorOver };')(
    () => ({ cursor: 'url(a)' }), () => { timers.add(++n); return n; }, t => timers.delete(t));
  SKIN_CUR.on = [{ urls: ['a', 'b'], steps: [[0, 100], [1, 100]] }];
  const el = { closest() {}, style: { setProperty() {}, removeProperty() {} } };
  over({ type: 'mouseover', target: el }); over({ type: 'mouseover', target: el }); assert.equal(timers.size, 1); assert.equal(n, 1, 'not started again on the same part');
  over({ type: 'mouseout', target: el }); assert.equal(timers.size, 0); assert.equal(SKIN_CUR.el, null);
});
// the rules of SKIN_WIN_CSS whose selector has this in it
const rules = part => [...K.SKIN_WIN_CSS.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(m => m[1].includes(part)).map(m => [m[1].trim(), m[2]]);
test('skin windows: no other colour goes over a selected song', () => {
  for (const part of ['.grid tbody tr[data-i]', '.grid tbody tr.cur']) {
    assert.ok(rules(part).length); for (const [sel] of rules(part)) assert.match(sel, /:not\(\.sel\)/, sel);
  }
});
test('skin windows: the song picker has the background its letters are made for', () => {
  const has = (part, css) => assert.ok(rules(part).some(r => r[1].includes(css)), `${part}: ${css}`);
  has('.spf-list', 'background-color:var(--sk-c-itemBg)'); has('.spf-list .idl-empty', 'color:var(--sk-c-itemDim)');
  has('.spf-pick-row:hover', 'background:'); has('.spf-pick-row.on', 'background:var(--sk-c-selBg)'); has('.spf-pick-row.on :is(', 'color:var(--sk-c-selText)');
});
