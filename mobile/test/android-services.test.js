// The phone's own music (android-local.js), Pandora (android-pandora.js) and skins
// (android-skins.js) on Android.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const { page, ROOT } = require('./harness');

// ======================================================================== the phone's own music

const MUSIC = { base: 'http://127.0.0.1:4321', folders: ['Music', 'Download'], tracks: [{ id: 41, title: 'Tone' }] };

test('Local: the phone\'s music, from Android\'s media library, served by the relay', async () => {
  const p = page({ native: { phoneMusic: () => MUSIC } }).load('android-local.js');
  const r = await p.window.desktop.lf('list');
  assert.deepEqual([...r.folders], ['Music', 'Download']);
  assert.equal(r.tracks[0].title, 'Tone');
  assert.equal(r.dlFolder, '');
  assert.equal(p.window.LF_BASE, 'http://127.0.0.1:4321', 'local.js finds the songs here');
});

test('Local: adding folders or files just lists the phone\'s music again (Android has it all)', async () => {
  const p = page({ native: { phoneMusic: () => MUSIC } }).load('android-local.js');
  for (const fn of ['rescan', 'pick-folder', 'add-dl-folder', 'remove-folder']) assert.equal((await p.window.desktop.lf(fn)).tracks.length, 1, fn);
  for (const fn of ['pick-files', 'add-paths']) assert.deepEqual([...(await p.window.desktop.lf(fn)).added], [], fn);
  assert.equal(p.called('phoneMusic').length, 6);
});

test('Local: no folder to show and no .lrc files on a phone; unknown calls refused', async () => {
  const p = page({ native: { phoneMusic: () => MUSIC } }).load('android-local.js');
  assert.equal(await p.window.desktop.lf('show-in-folder'), false);
  assert.equal(await p.window.desktop.lf('lyrics', 41), null);
  await assert.rejects(p.window.desktop.lf('delete-everything'), /unknown local music call/);
});

test('Local: music permission refused: the reason reaches the player', async () => {
  const p = page({ native: { phoneMusic: () => { throw new Error('Soranix may not read the phone\'s music'); } } }).load('android-local.js');
  await assert.rejects(p.window.desktop.lf('list'), /may not read/);
});

test('Local: offered as a service', () => {
  assert.ok(page().load('android-local.js').window.desktop.services.includes('lf'));
});

// ======================================================================== Pandora

// pandora-core.js (shared with the desktop) stands in here: it hands over what it was given and
// answers each call as the test says
function pandoraPage({ answer = () => ({}), http, native } = {}) {
  const core = {};
  const p = page({ http, native, globals: { PandoraCore: { create: deps => { Object.assign(core, deps); return async (fn, args) => answer(fn, args); } } } });
  p.load('android-pandora.js');
  return { p, core };
}

test('Pandora: its picture links go over https (plain http won\'t load in the app)', async () => {
  const { p } = pandoraPage({ answer: () => ({ art: 'http://cont-1.p-cdn.us/images/a.jpg', list: [{ img: 'http://mediaserver-cont-ch1-1-v4v6.pandora.com/x.jpg' }], other: 'http://example.com/a.jpg', n: 3 }) });
  const r = await p.window.desktop.pdapi('stations', []);
  assert.equal(r.art, 'https://cont-1.p-cdn.us/images/a.jpg');
  assert.equal(r.list[0].img, 'https://mediaserver-cont-ch1-1-v4v6.pandora.com/x.jpg');
  assert.equal(r.other, 'http://example.com/a.jpg', 'only Pandora\'s own servers');
  assert.equal(r.n, 3);
});

test('Pandora: a song plays through the relay', async () => {
  const { p } = pandoraPage({ answer: () => ({ url: 'http://audio-dc6-t3-1-v4v6.pandora.com/access/1.mp4?token=x', title: 'Song' }) });
  const r = await p.window.desktop.pdapi('stream', ['t1']);
  assert.equal(r.url, p.RELAY + encodeURIComponent('https://audio-dc6-t3-1-v4v6.pandora.com/access/1.mp4?token=x'));
  assert.equal(r.title, 'Song');
});

test('Pandora: its API is asked by Android, as plain text, and answers read as JSON', async () => {
  const { p, core } = pandoraPage({ http: () => ({ status: 200, data: '{"stat":"ok","result":{"a":1}}' }) });
  const r = await core.post('https://tuner.pandora.com/services/json/?method=test', '{"x":1}');
  assert.equal(r.result.a, 1);
  const req = p.requests[0];
  assert.equal(req.method, 'POST');
  assert.equal(req.headers['Content-Type'], 'text/plain');
  assert.equal(req.data, '{"x":1}');
});

test('Pandora: no network, or an answer that isn\'t its API, says so', async () => {
  const down = pandoraPage({ http: () => { throw new Error('timeout'); } });
  await assert.rejects(down.core.post('https://tuner.pandora.com/', ''), /Could not reach Pandora/);
  const odd = pandoraPage({ http: () => ({ status: 502, data: '<html>Bad gateway</html>' }) });
  await assert.rejects(odd.core.post('https://tuner.pandora.com/', ''), /Pandora answered 502/);
});

test('Pandora: Blowfish runs in Java, bytes there and back as hex', async () => {
  const { p, core } = pandoraPage({ native: { blowfish: ({ hex }) => ({ hex: hex.split('').reverse().join('') }) } });
  const out = await core.blowfish(Uint8Array.from([0x01, 0xab, 0xff, 0x10]), 'key', true);
  assert.equal(JSON.stringify(p.called('blowfish')[0]), '{"hex":"01abff10","key":"key","encrypt":true}');
  assert.deepEqual(Array.from(out), [0x01, 0xff, 0xba, 0x10]);
});

test('Pandora: the login is kept locked in the keystore, and forgotten', async () => {
  const { p, core } = pandoraPage();
  assert.equal(await core.store.load(), null);
  await core.store.save({ user: 'jo@x.test', auth: 'abc' });
  assert.equal(p.kept.get('pandora'), '{"user":"jo@x.test","auth":"abc"}');
  assert.equal((await core.store.load()).auth, 'abc');
  await core.store.forget();
  assert.equal(p.kept.has('pandora'), false);
  assert.equal(core.store.canLock(), true);
});

test('Pandora: offered first among the services', () => {
  const p = page({ globals: { PandoraCore: { create: () => async () => ({}) } } });
  p.window.desktop = { services: ['spotify', 'ytm'] };
  p.load('android-pandora.js');
  assert.deepEqual([...p.window.desktop.services], ['pd', 'spotify', 'ytm']);
});

// ======================================================================== skins

const BUILTIN = fs.readdirSync(path.join(ROOT, 'skins')).filter(f => /\.wsz$/i.test(f)).sort();
const zip = (n = 64) => { const b = new Uint8Array(n); b.set([0x50, 0x4b, 0x03, 0x04]); return b; };
const skinsPage = () => page({ files: { 'skins/list.json': JSON.stringify(BUILTIN) } }).load('android-skins.js');

test('skins: the ones that come with Soranix are listed and read', { skip: !BUILTIN.length && 'no skins in this checkout' }, async () => {
  const p = skinsPage();
  assert.deepEqual([...await p.window.desktop.skins('builtin')], BUILTIN);
  const bytes = await p.window.desktop.skins('read', BUILTIN[0]);
  assert.equal(bytes.length, fs.statSync(path.join(ROOT, 'skins', BUILTIN[0])).size);
});

test('skins: one you load is kept (in the app), listed, read and removed', async () => {
  const p = skinsPage();
  assert.deepEqual([...await p.window.desktop.skins('list')], []);
  assert.equal(await p.window.desktop.skins('add', '/storage/Download/Cool Skin.wsz', zip()), 'Cool Skin.wsz');
  assert.deepEqual([...await p.window.desktop.skins('list')], ['Cool Skin.wsz']);
  const back = await p.window.desktop.skins('read', 'Cool Skin.wsz');
  assert.deepEqual(Array.from(back.slice(0, 4)), [0x50, 0x4b, 0x03, 0x04]);
  assert.equal(back.length, 64);
  assert.equal(await p.window.desktop.skins('remove', 'Cool Skin.wsz'), true);
  assert.deepEqual([...await p.window.desktop.skins('list')], []);
});

test('skins: listed in alphabetical order', async () => {
  const p = skinsPage();
  for (const n of ['b.wsz', 'A.zip', 'c.wsz']) await p.window.desktop.skins('add', n, zip());
  assert.deepEqual([...await p.window.desktop.skins('list')], ['A.zip', 'b.wsz', 'c.wsz']);
});

test('skins: only a ZIP named .wsz or .zip, and not too big', async () => {
  const p = skinsPage();
  await assert.rejects(p.window.desktop.skins('add', 'notes.txt', zip()), /not a skin file/);
  await assert.rejects(p.window.desktop.skins('add', 'fake.wsz', new Uint8Array(64)), /a \.wsz, \.wal or \.wmz is a ZIP/);
  const big = new Uint8Array(20e6 + 1); big.set([0x50, 0x4b, 0x03, 0x04]);
  await assert.rejects(p.window.desktop.skins('add', 'huge.wsz', big), /not a skin file/);
});

test('skins: a skin that isn\'t there, or a name that isn\'t a skin\'s, is refused', async () => {
  const p = skinsPage();
  await assert.rejects(p.window.desktop.skins('read', 'Missing.wsz'), /no such skin/);
  await assert.rejects(p.window.desktop.skins('read', '../../secret.txt'), /not a skin file/);
  await assert.rejects(p.window.desktop.skins('wipe'), /unknown skins call/);
});

test('skins: a path is only its file name (no reaching into folders)', async () => {
  const p = skinsPage();
  assert.equal(await p.window.desktop.skins('add', 'C:\\Users\\jo\\..\\Skins\\x.wsz', zip()), 'x.wsz');
});

test('skins: "open the skins folder" explains where skins come from on Android', async () => {
  const shown = [];
  const p = skinsPage();
  p.window.showMsg = m => shown.push(m);
  assert.equal(await p.window.desktop.skins('folder'), true);
  assert.match(shown[0], /LOAD A SKIN FILE/);
});
