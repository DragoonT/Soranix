'use strict';
// The Skin browser (skin-browser.js): finding a skin, going through them, and what the window needs to load
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\r\n/g, '\n');
const src = read('skin-browser.js');
const line = name => new RegExp(`^const ${name} = .*$`, 'm').exec(src)[0];

test('a skin is found by any words of its name, in any order', () => {
  const { find, title } = new Function('tr', `${line('skbTitle')}\n${line('skbFind')}\nreturn { find: skbFind, title: skbTitle };`)(s => s);
  const names = ['', 'Classic.wsz', 'Megaman_2_Amp.wsz', 'Megaman_X_and_Zero.zip'];
  assert.equal(title('Megaman_X_and_Zero.zip'), 'Megaman X and Zero'); assert.equal(title(''), 'Soranix (no skin)');
  assert.deepEqual(find(names, '', title), names);
  assert.deepEqual(find(names, 'amp mega', title), ['Megaman_2_Amp.wsz']);
  assert.deepEqual(find(names, 'no skin', title), ['']);
  assert.deepEqual(find(names, 'wsz', title), []);
});

test('classic skins (.wsz) stand above the modern ones (.wal)', () => {
  const order = new Function(`${line('skbModern')}\n${line('skbOrder')}\nreturn skbOrder;`)();
  assert.deepEqual(order(['Classic.wsz'], ['A.wal', 'A.wmz', 'b.wsz', 'Classic.wsz', 'c.zip', 'D.WAL']), ['', 'Classic.wsz', 'b.wsz', 'c.zip', 'A.wal', 'D.WAL', 'A.wmz']);
  assert.deepEqual(order([], []), ['']);
});

test('the keys stay inside the list', () => {
  const step = new Function(`${line('skbStep')}\nreturn skbStep;`)();
  assert.equal(step(0, 5, 'ArrowDown'), 1); assert.equal(step(0, 5, 'ArrowUp'), 0); assert.equal(step(4, 5, 'ArrowDown'), 4);
  assert.equal(step(1, 30, 'PageDown'), 11); assert.equal(step(3, 5, 'Home'), 0); assert.equal(step(0, 5, 'End'), 4);
  assert.equal(step(2, 5, 'a'), -1); assert.equal(step(-1, 0, 'ArrowDown'), -1);
});

test('the list: the classic skins that come with Soranix first, then the others', async () => {
  const names = /^async function skinNames\(\) \{[\s\S]*?\n\}/m.exec(read('skin.js'))[0];
  const desktop = { skins: async fn => (fn === 'list' ? ['Mine.wsz'] : ['Bento.wsz', 'Classic Amber.wsz', 'Classic.wsz']) };
  const got = await new Function('window', `let SKIN_LIST, SKIN_BUILTIN;\n${names}\nreturn skinNames().then(() => [SKIN_LIST, SKIN_BUILTIN]);`)({ desktop });
  assert.deepEqual(got, [['Mine.wsz'], ['Classic.wsz', 'Classic Amber.wsz', 'Bento.wsz']]);
});

test('no two scripts of the page use the same name (the second one would not load at all)', () => {
  const at = {};
  for (const [, f] of read('index.html').matchAll(/<script src="([\w-]+\.js)"/g))
    for (const m of read(f).matchAll(/^(?:async )?(?:function\*? |const |let |class )(\w+)/gm)) (at[m[1]] ||= new Set()).add(f);
  assert.ok(at.toggleSkinBrowser);
  assert.deepEqual(Object.entries(at).filter(([, s]) => s.size > 1).map(([k, s]) => k + ': ' + [...s]), []);
});

test('the window is in the page, and its files go into every build', () => {
  for (const f of ['build.js', 'main.js', 'mobile/sync-web.js']) assert.ok(read(f).includes("'skin-browser.js'"), f);
  assert.match(read('index.html'), /id="w-sk" data-win="sk"/); assert.match(read('app.js'), /const WINS = \[[^\]]*'sk'/);
  assert.ok(fs.existsSync(path.join(__dirname, '..', 'icons', 'skin-none.png')));
});

test('one way to the skins: every menu has a Skin browser entry, none a list of skins', () => {
  const files = ['app.js', 'settings-win.js', 'guide.js', 'skin.js'].map(read);
  assert.ok(files.every(s => !/skinItems/.test(s)));
  assert.equal((files[0] + files[1]).match(/toggleSkinBrowser\(true\)/g).length, 3, 'main menu, options menu (O), Settings');
});
