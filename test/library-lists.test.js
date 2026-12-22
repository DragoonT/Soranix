// The library's lists (app.js): searching in one, and the saved copies of playlists
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const src = fs.readFileSync(path.join(__dirname, '..', 'app.js'), 'utf8').replace(/\r\n/g, '\n');
const take = re => { const m = re.exec(src); assert.ok(m, String(re)); return m[0]; };

test('searching in a list: the start of a Shift-click range is forgotten with the selection', async () => {
  const rows = ['a', 'b', 'ab'].map(name => ({ name })), L = { view: { all: rows, rows }, sel: new Set([2]), anchor: 2 };
  await new Function('L', 'SEARCHCMD', 'norm', 'renderView', take(/^async function filterView\([\s\S]*?\n\}/m) + '\nreturn filterView;')(
    L, { parse: q => ({ rest: q }), keep: r => ({ rows: r, unused: [] }) }, s => s, () => {})('a');
  assert.equal(L.view.rows.length, 2); assert.equal(L.sel.size, 0); assert.equal(L.anchor, -1);
});
test('a playlist saved without years and dates is downloaded once more, but not while Spotify asked to wait', async () => {
  const open = async (copy, wait = 0, over = false) => {
    let did = '';
    await new Function('DB', 'setView', 'loadPaged', 'byOwner', 'pausedFor', 'overBudget', 'L', take(/^async function openOwnPlaylist\([\s\S]*?\n\}/m) + '\nreturn openOwnPlaylist;')(
      { get: async () => copy }, () => { did = 'saved'; }, async () => { did = 'download'; }, () => '', () => wait, () => over, {})({ id: 'p', snapshot: 's' });
    return did;
  };
  const old = { snapshot: 's', rows: [] };
  assert.equal(await open({ ...old, v: 2 }), 'saved'); assert.equal(await open({ ...old, v: 2, snapshot: 'x' }), 'download');
  assert.equal(await open(old), 'download');
  assert.equal(await open(old, 5000), 'saved'); assert.equal(await open(old, 0, true), 'saved');
});
test('every place that saves a playlist marks the copy', () => {
  const saved = [...src.matchAll(/DB\.set\((?:'pl:' \+ [\w.]+|v\.node), (\{[^}]*\})/g)].map(m => m[1]);
  assert.equal(saved.length, 4); for (const s of saved) assert.match(s, /^\{ v: 2, snapshot: /);
});
