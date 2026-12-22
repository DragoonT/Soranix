// Switching service starts the page again: a picture of the windows stands in for them meanwhile
// (restartPlayer / reveal in app.js, hold-picture in main.js), so no window blinks.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs'), path = require('path'), vm = require('vm');
const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\r\n/g, '\n');
const app = read('app.js'), from = app.indexOf('const OPENING = [];'), to = app.indexOf('setTimeout(reveal, 3000);');
const tick = () => new Promise(r => setTimeout(r, 5));

function world({ skin = null, saved = {} } = {}) {
  const did = [], cls = new Set(), wins = Object.fromEntries(['main', 'lib', 'eqz'].map((k, i) => {
    const c = new Set(); return [k, { k, style: { zIndex: String(3 - i) }, c, classList: { toggle: (n, on) => { on ? c.add(n) : c.delete(n); } } }];
  }));
  const w = { did, cls, wins, saved, console, WINS: Object.keys(wins), SKIN: { ready: skin }, zTop: 10,
    document: { documentElement: { classList: { add: n => { cls.add(n); did.push('shown'); }, contains: n => cls.has(n) } } },
    LS: { get: k => saved[k], set: (k, v) => { saved[k] = v; } }, winEl: k => wins[k], isShown: () => true, $$: () => Object.values(wins),
    closeMenus: () => did.push('menus'), reportShape: () => did.push('shape'), sleep: () => new Promise(() => {}),
    requestAnimationFrame: f => f(), setTimeout: f => f(), location: { reload: () => did.push('reload') } };
  w.window = { desktop: { pictureDone: () => did.push('done'), holdPicture: async () => { did.push('picture'); } } };
  vm.createContext(w); vm.runInContext(app.slice(from, to), w); return w;
}

test('the windows show only once they are all open again, and the picture goes after the outline', async () => {
  let dressed, opened; const w = world({ skin: new Promise(r => { dressed = r; }) });
  w.openAgain(new Promise(r => { opened = r; })); w.openAgain(Promise.reject(new Error('one that fails')));
  w.reveal(); dressed(); await tick(); assert.deepEqual(w.did, []);
  opened(); await tick(); assert.deepEqual(w.did, ['shown', 'shape', 'done']);
  w.reveal(); await tick(); assert.equal(w.did.length, 3, 'a second time says nothing: it would take the next picture away');
});
test('a question at the start does not wait for the windows behind it', async () => {
  const w = world(); w.openAgain(new Promise(() => {})); w.reveal(true); await tick(); assert.ok(w.cls.has('ready'));
});
test('the picture is up before the page starts again, and the windows keep their order', async () => {
  const w = world(); await w.restartPlayer(); assert.deepEqual(w.did, ['menus', 'picture', 'reload']);
  assert.deepEqual([...w.saved.stack], ['eqz', 'lib', 'main']);
  const b = world({ saved: { stack: ['lib', 'gone', 'eqz'] } }); b.reveal(); await tick();
  assert.ok(+b.wins.eqz.style.zIndex > +b.wins.lib.style.zIndex); assert.ok(b.wins.eqz.c.has('active') && !b.wins.lib.c.has('active')); assert.equal(b.saved.stack, null);
});
test('a switch that gets no picture still happens', async () => {
  const w = world(); w.window.desktop.holdPicture = async () => { throw new Error('no'); }; await w.restartPlayer(); assert.equal(w.did.at(-1), 'reload');
});
test('nothing starts the page again without it', () => {
  for (const f of ['ytm.js', 'spf.js', 'local.js']) assert.doesNotMatch(read(f), /location\.reload\(\)/, f);
});
