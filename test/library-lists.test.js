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
