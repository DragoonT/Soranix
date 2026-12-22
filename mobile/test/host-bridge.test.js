// The page's way to Android in the service-owned page (web/host-bridge.js): what Capacitor's
// JavaScript was. The page calls window.Capacitor.Plugins.<plugin>.<method>(args), gets a promise,
// and Android answers by id (__sxHost.reply) or says something happened (__sxHost.emit).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const SRC = fs.readFileSync(path.join(__dirname, '..', 'web', 'host-bridge.js'), 'utf8');

// a page (a fresh document each time: a service switch reloads it) with a record of what it asked Android
function page({ native = true } = {}) {
  const sent = [], heard = [];
  const window = {};
  if (native) window.SxBridge = { call: (...a) => sent.push(a), listen: (...a) => heard.push(a) };
  vm.runInNewContext(SRC, { window, Math, JSON, Promise, Error, Object, Map, Set, console: { error() {} } });
  return { window, sent, heard, P: window.Capacitor.Plugins, host: window.__sxHost };
}
const answer = (pg, i, ok, value) => pg.host.reply(pg.sent[i][0], ok, JSON.stringify(value));
const flush = () => new Promise(r => setImmediate(r));

test('a call goes to Android with an id, the plugin, the method and its arguments as JSON', () => {
  const pg = page();
  pg.P.SoranixNative.read({ name: 'pandora' });
  assert.equal(pg.sent.length, 1);
  const [id, plugin, method, args] = pg.sent[0];
  assert.match(id, /^[a-z0-9]+:1$/);
  assert.deepEqual([plugin, method, JSON.parse(args)], ['SoranixNative', 'read', { name: 'pandora' }]);
});

test('a call with no arguments sends an empty object', () => {
  const pg = page();
  pg.P.App.minimizeApp();
  assert.equal(pg.sent[0][3], '{}');
});

test('the answer resolves that call', async () => {
  const pg = page();
  const a = pg.P.SoranixNative.read({ name: 'a' }), b = pg.P.SoranixNative.read({ name: 'b' });
  answer(pg, 1, true, { value: 'B' });   // (out of order)
  answer(pg, 0, true, { value: 'A' });
  assert.deepEqual(await a, { value: 'A' });
  assert.deepEqual(await b, { value: 'B' });
});

test('an error answer rejects with an error that has the message (and a code when there is one)', async () => {
  const pg = page();
  const p = pg.P.CapacitorHttp.request({ url: 'x' });
  answer(pg, 0, false, { message: 'Could not reach it', code: 'IOException' });
  await assert.rejects(p, e => e instanceof Error && e.message === 'Could not reach it' && e.code === 'IOException');
});

test('an error answer that is only text still gives an error with the text', async () => {
  const pg = page();
  const p = pg.P.SoranixNative.read({});
  pg.host.reply(pg.sent[0][0], false, 'plain words');
  await assert.rejects(p, /plain words/);
});

test('an answer for a call this page never made is ignored (a late answer to the page before it)', async () => {
  const old = page(), now = page();
  const p = now.P.SoranixNative.read({});
  old.host.reply(now.sent[0][0], true, '{"value":"wrong"}');   // (the old document has no such call)
  now.host.reply('zzzzzzzz:1', true, '{"value":"wrong"}');      // (another document's number 1)
  let settled = false; p.then(() => { settled = true; }, () => { settled = true; });
  await flush();
  assert.equal(settled, false);
  now.host.reply(now.sent[0][0], true, '{"value":"right"}');
  assert.deepEqual(await p, { value: 'right' });
});

test('every document numbers its calls differently, so an old answer can not meet a new call', () => {
  const ids = new Set();
  for (let i = 0; i < 20; i++) { const pg = page(); pg.P.App.minimizeApp(); ids.add(pg.sent[0][0]); }
  assert.ok(ids.size > 15, 'the ids differ between documents: ' + ids.size);
});

test('a call is answered once: a second answer does nothing', async () => {
  const pg = page();
  const p = pg.P.SoranixNative.read({});
  answer(pg, 0, true, { n: 1 });
  answer(pg, 0, true, { n: 2 });
  assert.deepEqual(await p, { n: 1 });
});

test('with no Android behind it, a call rejects (it does not throw)', async () => {
  const pg = page({ native: false });
  await assert.rejects(pg.P.SoranixNative.read({}), /Android/);
});

test('if Android throws when asked, the call rejects and is forgotten', async () => {
  const pg = page();
  pg.window.SxBridge.call = () => { throw new Error('bridge gone'); };
  await assert.rejects(pg.P.SoranixNative.read({}), /bridge gone/);
});

test('a plugin is not thenable (awaiting it gives the plugin, it does not wait forever)', async () => {
  const pg = page();
  const got = await Promise.resolve(pg.P.SoranixNative);
  assert.equal(typeof got.read, 'function');
});

test('a listener hears the events Android sends for that plugin and event, and only those', () => {
  const pg = page();
  const heardA = [], heardB = [];
  pg.P.SoranixNative.addListener('carAsk', d => heardA.push(d));
  pg.P.SoranixNative.addListener('wake', d => heardB.push(d));
  pg.host.emit('SoranixNative', 'carAsk', JSON.stringify({ req: 1 }));
  pg.host.emit('SoranixNative', 'wake', JSON.stringify({ id: 7 }));
  pg.host.emit('App', 'carAsk', JSON.stringify({ req: 2 }));   // (another plugin)
  assert.deepEqual(heardA, [{ req: 1 }]);
  assert.deepEqual(heardB, [{ id: 7 }]);
  assert.deepEqual(pg.heard.map(h => h.join('.')), ['SoranixNative.carAsk', 'SoranixNative.wake']);
});

test('several listeners for one event all hear it, and each is told to Android', () => {
  const pg = page();
  let a = 0, b = 0;
  pg.P.App.addListener('backButton', () => a++);
  pg.P.App.addListener('backButton', () => b++);
  pg.host.emit('App', 'backButton', '{}');
  assert.deepEqual([a, b], [1, 1]);
});

test('a listener can be removed, and a handle comes back whether it is awaited or not', async () => {
  const pg = page();
  let n = 0;
  const h = pg.P.App.addListener('backButton', () => n++);
  assert.equal(typeof h.remove, 'function');
  pg.host.emit('App', 'backButton', '{}');
  (await h).remove();
  pg.host.emit('App', 'backButton', '{}');
  assert.equal(n, 1);
});

test('a listener that throws does not stop the others hearing', () => {
  const pg = page();
  let ok = 0;
  pg.P.App.addListener('backButton', () => { throw new Error('mine'); });
  pg.P.App.addListener('backButton', () => ok++);
  assert.doesNotThrow(() => pg.host.emit('App', 'backButton', '{}'));
  assert.equal(ok, 1);
});

test('the page can tell it is on Android with the three plugins it uses', () => {
  const { window } = page();
  assert.equal(window.Capacitor.isNativePlatform(), true);
  assert.equal(window.Capacitor.getPlatform(), 'android');
  for (const n of ['SoranixNative', 'CapacitorHttp', 'App']) assert.equal(window.Capacitor.isPluginAvailable(n), true);
  assert.equal(window.Capacitor.isPluginAvailable('Camera'), false);
  assert.equal(window.Capacitor.Plugins.Camera, undefined);
});

test('loading it twice does not start over (calls in flight keep their answers)', async () => {
  const pg = page();
  const p = pg.P.SoranixNative.read({});
  vm.runInNewContext(SRC, { window: pg.window, Math, JSON, Promise, Error, Object, Map, Set, console: { error() {} } });
  answer(pg, 0, true, { n: 1 });
  assert.deepEqual(await p, { n: 1 });
});
