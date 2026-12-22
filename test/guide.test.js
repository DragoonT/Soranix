// The guide (guide.js): people find a feature by the words they'd use, and the page on GitHub says the same.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const { GUIDE, guideFind, guideHtml } = require('../guide.js');
const { guidePage } = require('../scripts/make-guide.js');
const first = q => guideFind(q)[0]?.e.q;

test('questions in plain words find their answer', () => {
  assert.match(first('how do i add skins to app'), /drag it onto Soranix/);
  assert.match(first('drag wsz'), /drag it onto Soranix/);
  assert.match(first('oh i didnt know i can drag the wsz file to app??'), /drag it onto Soranix/);
  for (const [q, want] of [['sleep', /sleep timer/], ['fix lyrics', /lyrics/i], ['mp3', /./], ['bluetooth', /speakers/], ['white flash', /flash white/], ['quit', /close it/], ['usb', /USB/]])
    assert.ok(guideFind(q).some(r => want.test(r.e.q)), q);
  assert.deepEqual(guideFind('zzzz'), []);
  assert.deepEqual(guideFind('how do i'), []);
});
test('every entry says something, once', () => {
  const es = GUIDE.flatMap(g => g[2]), names = es.map(e => e.q);
  assert.equal(new Set(names).size, names.length);
  for (const e of es) assert.ok(e.a.length > 20, e.q);
});
test('answers are escaped before their marks are used', () => {
  assert.equal(guideHtml('a <b> `x` **y**'), '<p>a &lt;b&gt; <kbd>x</kbd> <b>y</b></p>');
  assert.equal(guideHtml('1. one\n2. two\n\nend'), '<ol><li>one</li><li>two</li></ol><p>end</p>');
});
test('docs/GUIDE.md is up to date (node scripts/make-guide.js)', () => {
  const now = fs.readFileSync(path.join(__dirname, '..', 'docs', 'GUIDE.md'), 'utf8').replace(/\r\n/g, '\n');
  assert.equal(now, guidePage());
});
