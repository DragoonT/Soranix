// The people who helped build Soranix are named in the app (About > Credits) and in the README, the same ones.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\r\n/g, '\n');

test('About > Credits and the README thank the same people for the same things', () => {
  const list = /const ABOUT_CREDITS = (\[[\s\S]*?\n\])/.exec(read('app.js'))[1];
  const all = new Function('return ' + list)(), from = all.indexOf('CONTRIBUTORS') + 1;
  const app = all.slice(from, all.indexOf('', from));
  const readme = [...read('README.md').matchAll(/^- \*\*\[([\w-]+)\]\(https:\/\/github\.com\/\1\)\*\*: (.+)$/gm)].map(m => `${m[1]}: ${m[2]}`);
  assert.ok(app.length > 10);
  assert.deepEqual(readme, app);
});
