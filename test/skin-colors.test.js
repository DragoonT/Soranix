// The colours a skin gives the library's search tabs (skin.js): taken from the file and run on
// their own (skin.js only runs in the app's window).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
// a top-level function from a file, by its name
function take(file, re, name, deps = {}) {
  const src = fs.readFileSync(path.join(ROOT, file), 'utf8');
  const m = re.exec(src);
  assert.ok(m, `${name} in ${file}`);
  return new Function(...Object.keys(deps), `${m[0]}\nreturn ${name};`)(...Object.values(deps));
}
const skinContrast = take('skin.js', /^function skinContrast\(a, b\) \{[\s\S]*?\n\}/m, 'skinContrast');
const skinTabOn = take('skin.js', /^function skinTabOn\(col\) \{[\s\S]*?\n\}/m, 'skinTabOn', { skinContrast });

test('skin: the search tab you\'re on is in the selection colour, its text the list\'s', () => {
  const on = skinTabOn({ headBg: '#202020', btnText: '#e0e0e0', selBg: '#0000c6', itemFg: '#ffffff' });
  assert.deepEqual(on, { tabOnBg: '#0000c6', tabOnText: '#ffffff' });
});

test('skin: a selection colour too close to the tabs\' own: the buttons\' colours turned round', () => {
  const on = skinTabOn({ headBg: 'rgb(32,32,32)', btnText: 'rgb(0,224,0)', selBg: 'rgb(36,36,36)', itemFg: 'rgb(0,224,0)' });
  assert.equal(on.tabOnBg, 'rgb(0,224,0)');
  assert.equal(on.tabOnText, 'rgb(32,32,32)', 'the tabs\' background colour as its text');
  assert.ok(skinContrast(on.tabOnBg, 'rgb(32,32,32)') >= 1.25, 'stands apart from the other tabs');
});

test('skin: text that can\'t be read on the tab: another colour that can', () => {
  const on = skinTabOn({ headBg: '#000000', btnText: '#c0c0c0', selBg: '#ffff00', itemFg: '#ffffe0' });
  assert.equal(on.tabOnBg, '#ffff00');
  assert.equal(on.tabOnText, '#000000');
  assert.ok(skinContrast(on.tabOnText, on.tabOnBg) >= 3);
});

// A skin without gen.bmp: the other windows' frame is made from the playlist's (skin.js, skinGenFromPlaylist). What it decides from
// the playlist's pixels: where the resize grip starts (so the bottom keeps it whole and drops the empty rows above it), and which
// stretch goes under the title bar (the one that continues the corner's line).
const skinGenPlan = take('skin.js', /^function skinGenPlan\(at\) \{[\s\S]*?\n\}/m, 'skinGenPlan');
// a playlist picture: black, with what's given drawn on it
const pledit = (marks = {}) => (x, y) => marks[x + ',' + y] || [0, 0, 0];
test('skin: no gen.bmp: the bottom keeps the line under the content, a row of band, and the grip from its first row', () => {
  const marks = {};
  for (let y = 24; y <= 32; y++) for (let x = 275 - (y - 24); x <= 275; x++) marks[x + ',' + (72 + y)] = [240, 220, 0];   // a yellow triangle (Technics)
  const plan = skinGenPlan(pledit(marks));
  assert.equal(plan.grip, 24);
  assert.deepEqual(plan.rows, [0, 1, 2, 3, 4, ...Array.from({ length: 14 }, (_, i) => 24 + i)], '19 rows: 0..3, 4, 24..37');
});
test('skin: no gen.bmp: faint dithering in the corner is not a grip (a difference of 40 or less)', () => {
  const marks = {};
  for (let y = 14; y < 30; y++) marks['270,' + (72 + y)] = [y % 2 ? 30 : 0, 0, 30];
  assert.equal(skinGenPlan(pledit(marks)).grip, 38, 'no grip: the bottom is the line, the band and nothing more');
});
test('skin: no gen.bmp: a grip that starts high (Konsole\'s hatch from row 14) is kept whole', () => {
  const marks = { [`265,${72 + 14}`]: [0, 200, 0] };
  assert.equal(skinGenPlan(pledit(marks)).grip, 14);
});
test('skin: no gen.bmp: under the title, the stretch that continues the corner\'s line', () => {
  const teal = [24, 148, 148], grey = [107, 123, 132], marks = {};
  for (let y = 14; y < 20; y++) { marks['24,' + y] = teal; marks['26,' + y] = teal; marks['127,' + y] = grey; }
  assert.equal(skinGenPlan(pledit(marks)).titleUnder, true, 'Technics: the title piece (teal), not the tile (grey)');
  for (let y = 14; y < 20; y++) marks['127,' + y] = teal;
  assert.equal(skinGenPlan(pledit(marks)).titleUnder, false, 'the tile when it continues the corner as well');
});

test('skins: a new installation starts with no skin, and a skin already worn stays on', () => {
  const src = take2(/^function skinStart\(\) \{[\s\S]*?\n\}/m);
  const start = (kept, noSkin, hash = '', seen = {}) => {
    const worn = [], LS = { get: (k, d) => (k in kept ? kept[k] : d), set: (k, v) => { kept[k] = v; } };
    new Function('window', 'addEventListener', 'LS', 'SKIN', 'skinApply', 'skinOff', 'location', 'history', 'sessionStorage', src + '\nskinStart();')(
      { desktop: { skins() {}, noSkin } }, () => {}, LS, {}, async n => { worn.push(n); }, () => {}, { hash, pathname: '/' }, { replaceState() {} }, { getItem: k => seen[k] ?? null, setItem: (k, v) => { seen[k] = v; } });
    return worn;
  };
  assert.deepEqual(start({}), [], 'new installation');
  assert.deepEqual(start({ skinDefV1: true, skin: 'Classic.wsz' }), ['Classic.wsz'], 'an update keeps the skin');
  assert.deepEqual(start({ skinDefV1: true, skin: '' }), [], 'taken off stays off');
  const kept = { skin: 'Bad.wmz' }, seen = {}; assert.deepEqual(start(kept, true, '', seen), [], 'started with --no-skin'); assert.equal(kept.skin, '');
  kept.skin = 'Good.wmz'; assert.deepEqual(start(kept, true, '', seen), ['Good.wmz'], 'the one picked since stays on when the page starts again');
  assert.deepEqual(start({ skin: 'Bad.wmz' }, false, '#no-skin'), [], 'the page crashed twice');
});
function take2(re) { return re.exec(require('fs').readFileSync(require('path').join(__dirname, '..', 'skin.js'), 'utf8').replace(/\r\n/g, '\n'))[0]; }
test('skin: no gen.bmp: a playlist picture without the empty columns after 275 works too', () => {
  let right = 0;
  const g = { drawImage(_p, sx, _sy, sw) { if (sw) right = Math.max(right, sx + sw); }, getImageData: (_x, _y, w, h) => ({ data: new Uint8Array(w * h * 4).fill(200, (92 * w + 275) * 4, (92 * w + 276) * 4) }) };   // (a grip's corner at the far right)
  const from = take('skin.js', /^function skinGenFromPlaylist\(p\) \{[\s\S]*?\n\}/m, 'skinGenFromPlaylist', { SKIN_READ: {}, skinGenPlan, skinBottom: () => null, skinGenFill: () => true, document: { createElement: () => ({ getContext: () => g, toDataURL: () => '' }) } });
  assert.ok(from({ width: 276, height: 110 })); assert.equal(right, 276, 'nothing after column 275 is read');
  assert.equal(from({ width: 275, height: 110 }), null);
});
