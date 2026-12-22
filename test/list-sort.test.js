// Sorting the library's lists (list-sort.js): the order they're shown in, never the list itself
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const src = fs.readFileSync(path.join(__dirname, '..', 'list-sort.js'), 'utf8');
function setup(saved = {}) {
  const L = { sel: new Set(), view: null }, S = { src: 'pl', pl: [], plCur: 0, plSel: new Set() };
  const LS = { get: (k, d) => saved[k] ?? d, set: (k, v) => { saved[k] = v; } };
  const f = new Function('L', 'LS', 'S', 'YT', 'renderPL', src + '\nreturn { viewRows, viewOrder, selectedRows, sortsFor, listOrder, saveListOrder, plSortBy, plReorder, sortedOrder };')(L, LS, S, { on: true, svc: 'jf' }, () => {});
  return { ...f, L, S, saved };
}
const row = (name, artist, album, dur, x = {}) => ({ type: 'track', name, artist, album, dur, ...x });
const rows = () => [row('b2', 'Nas', 'It', 300), row('A10', 'abba', '', 100), row('a9', 'Nas', 'Aa', 200, { track: 2 }), row('Éa', '', 'Aa', 0, { track: 1 })];
const view = (key, desc = false) => ({ node: 'ytpl:1', kind: 'track', title: 'x', rows: rows(), order: key ? { key, desc } : null });
const names = l => l.map(r => r.name).join();

test('by title: capitals, accents and numbers as people read them', () => assert.equal(names(setup().viewRows(view('title'))), 'a9,A10,b2,Éa'));
test('songs that do not say go last, both ways round', () => {
  const x = setup();
  assert.equal(names(x.viewRows(view('dur'))), 'A10,a9,b2,Éa');
  assert.equal(names(x.viewRows(view('dur', true))), 'b2,a9,A10,Éa');
});
test('an artist: by album; an album: by track', () => {
  const x = setup();
  assert.equal(names(x.viewRows(view('artist'))), 'A10,a9,b2,Éa');
  assert.equal(names(x.viewRows(view('album'))), 'Éa,a9,b2,A10');
});
test('the list itself keeps its order, and selected rows come as shown', () => {
  const x = setup(), v = view('title'); x.L.sel = new Set([0, 2]);
  assert.equal(names(x.selectedRows(v)), 'a9,b2'); assert.equal(names(v.rows), 'b2,A10,a9,Éa');
  v.order = null; assert.equal(names(x.selectedRows(v)), 'b2,a9');
});
test('songs added to the list later are sorted in', () => {
  const x = setup(), v = view('title'); x.viewRows(v); v.rows.push(row('aa', 'Z', '', 1));
  assert.equal(names(x.viewRows(v)), 'a9,A10,aa,b2,Éa');
});
test('only what the rows say is offered', () => {
  const x = setup();
  assert.deepEqual(x.sortsFor(view()), ['title', 'artist', 'album', 'dur']);
  assert.deepEqual(x.sortsFor({ kind: 'playlist', rows: [{ name: 'a', count: '12 songs' }, { name: 'b', count: '1,200 songs' }] }), ['title', 'count']);
  assert.deepEqual(x.sortedOrder([{ count: '1,200 songs' }, { count: '12 songs' }], 'count', false), [1, 0]);
});
test('remembered per list, not for searches', () => {
  const x = setup(), v = view('title'); x.saveListOrder(v);
  assert.deepEqual(x.listOrder({ ...view(), order: undefined }), { key: 'title', desc: false });
  assert.equal(x.listOrder({ ...view(), title: 'other', order: undefined }), null);
  const s = { ...view('dur'), node: 'ytsearch' }; x.saveListOrder(s);
  assert.equal(x.listOrder({ ...s, order: undefined }), null);
});
test('the playlist window: the playing song stays the playing one', () => {
  const x = setup(); x.S.pl = rows(); x.S.plCur = 0; x.plSortBy('title');
  assert.equal(names(x.S.pl), 'a9,A10,b2,Éa'); assert.equal(x.S.plCur, 2);
});
test('among equals too, songs that do not say go last', () => {
  const x = setup(), v = l => ({ node: 'ytpl:1', kind: 'track', title: 'x', rows: l, order: { key: 'artist', desc: false } });
  assert.equal(names(x.viewRows(v([row('single', 'Nas', '', 1), row('song', 'Nas', 'It', 1)]))), 'song,single');
  assert.equal(names(x.viewRows(v([row('none', 'Nas', 'It', 1), row('two', 'Nas', 'It', 1, { track: 2 }), row('one', 'Nas', 'It', 1, { track: 1 }), row('none2', 'Nas', 'It', 1)]))), 'one,two,none,none2');
});
