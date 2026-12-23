'use strict';
// The playlist window's rows (plDraw, app.js): only what changed is touched, and what's shown is always what a full drawing would show
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const src = fs.readFileSync(path.join(__dirname, '..', 'app.js'), 'utf8').replace(/\r\n/g, '\n');
const code = /^const PLD = [\s\S]*?^function plDraw[\s\S]*?\n\}/m.exec(src)[0];

// a list as the page keeps it, as little of it as plDraw needs; it counts what is made new
function page() {
  const made = { full: 0, rows: 0, cls: 0, text: 0 };
  const row = m => { let c = m[1], t = m[3]; return { i: m[2], get className() { return c; }, set className(v) { made.cls++; c = v; }, get innerHTML() { return t; }, set innerHTML(v) { made.text++; t = v; } }; };
  const parse = h => [...h.matchAll(/<div class="([^"]*)" data-i="(\d+)">([\s\S]*?)<\/div>/g)].map(row);
  const link = b => b.children.forEach((e, i) => { e.nextElementSibling = b.children[i + 1] || null; });
  const box = { children: [], get childElementCount() { return this.children.length; }, get firstElementChild() { return this.children[0] || null; }, set innerHTML(h) { made.full++; this.children = parse(h); made.rows += this.children.length; link(this); }, insertAdjacentHTML(_, h) { const n = parse(h); made.rows += n.length; this.children.push(...n); link(this); } };
  return { box, made, draw: new Function(`${code}\nreturn plDraw;`)(), shown: () => box.children.map(e => [e.className, e.innerHTML, +e.i]) };
}
const rows = (n, cur, sel = []) => Array.from({ length: n }, (_, i) => [`plrow${sel.includes(i) ? ' sel' : ''}${i === cur ? ' cur' : ''}`, `<span>${i + 1}. song</span>`]);
const as = r => r.map(([c, t], i) => [c, t, i]);

test('the next song: two rows change, nothing is made new', () => {
  const p = page(); p.draw(p.box, rows(5000, 0)); assert.deepEqual([p.made.full, p.made.rows], [1, 5000]);
  p.draw(p.box, rows(5000, 1)); assert.deepEqual(p.made, { full: 1, rows: 5000, cls: 2, text: 0 }); assert.deepEqual(p.shown(), as(rows(5000, 1)));
});
test('songs added at the end, and a few changed: only those', () => {
  const p = page(); p.draw(p.box, rows(100, 0)); const r = rows(103, 0); r[7][1] = '<span>8. another</span>'; p.draw(p.box, r);
  assert.deepEqual(p.made, { full: 1, rows: 103, cls: 0, text: 1 }); assert.deepEqual(p.shown(), as(r));
});
test('a shorter list, another order, an empty one before, or rows somebody else put there: drawn anew', () => {
  const p = page(); p.draw(p.box, rows(300, 0)); p.draw(p.box, rows(299, 0)); assert.equal(p.made.full, 2); assert.deepEqual(p.shown(), as(rows(299, 0)));
  p.draw(p.box, rows(299, 0).map(([c, t]) => [c, t + '!'])); assert.equal(p.made.full, 3);
  p.box.innerHTML = '<div class="plempty" data-i="0">empty</div>'; p.draw(p.box, rows(1, 0)); assert.deepEqual(p.shown(), as(rows(1, 0)));
});
test('a row marked by a click, which the list does not know about, is put right', () => {
  const p = page(); p.draw(p.box, rows(20, 3)); p.box.children[5].className = 'plrow sel'; p.draw(p.box, rows(20, 3)); assert.deepEqual(p.shown(), as(rows(20, 3)));
  p.box.children[5].className = 'plrow sel'; p.draw(p.box, rows(20, 4, [5])); assert.deepEqual(p.shown(), as(rows(20, 4, [5])));
});
