// yandex-main.js (Yandex Music): what the page may ask for, who may play through the local stream,
// and My Wave's settings. Yandex's answers are stand-ins (fetch); Electron is a stand-in too.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const http = require('http');
const Module = require('module');

const realLoad = Module._load;
Module._load = function (req, ...rest) {
  if (req === 'electron') return { BrowserWindow: class {}, safeStorage: { isEncryptionAvailable: () => false } };
  return realLoad.call(this, req, ...rest);
};
const { register, YandexMusicBackend, CALLS } = require('../yandex-main.js');
Module._load = realLoad;

const folder = () => fs.mkdtempSync(path.join(os.tmpdir(), 'sx-ym-'));
const realFetch = globalThis.fetch;
test.afterEach(() => { globalThis.fetch = realFetch; });

test('the page can call only what is listed, never the token or a request to any address', async () => {
  const handlers = {};
  register({ handle: (name, fn) => { handlers[name] = fn; } }, { getPath: folder });
  for (const fn of ['api', 'loadToken', 'saveToken', 'constructor', 'startStreamProxy']) {
    await assert.rejects(handlers.ymapi({}, fn, ['https://example.com/']), /Unknown ymapi method/);
  }
  for (const fn of CALLS) assert.equal(typeof YandexMusicBackend.prototype[fn], 'function', fn);
  assert.equal(await handlers.ymapi({}, 'signedIn', []), false);
});

test('only Soranix\'s own page can play through the local stream', async () => {
  const ym = new YandexMusicBackend(folder());
  await new Promise(r => { const t = setInterval(() => { if (ym.proxyPort) { clearInterval(t); r(); } }, 5); });
  ym.resolveDirectCdnUrl = async () => 'https://cdn.example/song.mp3';
  globalThis.fetch = async () => new Response('sound', { headers: { 'content-type': 'audio/mpeg' } });
  const get = origin => new Promise((resolve, reject) => http.get(`http://127.0.0.1:${ym.proxyPort}/ym-stream?id=12`, { headers: origin ? { origin } : {}, agent: false },
    r => { let b = ''; r.on('data', d => { b += d; }); r.on('end', () => resolve({ code: r.statusCode, allow: r.headers['access-control-allow-origin'], b })); }).on('error', reject));
  assert.deepEqual(await get('http://127.0.0.1:8888'), { code: 200, allow: 'http://127.0.0.1:8888', b: 'sound' });
  for (const other of ['https://example.com', 'http://127.0.0.1.example.com:80', '']) assert.equal((await get(other)).code, 403, other);
  ym.proxyServer.close();
});

test('My Wave\'s settings are kept', async () => {
  const dir = folder(), ym = new YandexMusicBackend(dir);
  await ym.setWaveSettings({ moodEnergy: 'calm', language: 'russian' });
  const again = new YandexMusicBackend(dir);
  assert.deepEqual(again.getWaveSettings(), { moodEnergy: 'calm', diversity: '', language: 'russian' });
  ym.proxyServer.close(); again.proxyServer.close();
});

test('nothing of Yandex Music touches the page before it is the service playing', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'yandex.js'), 'utf8').replace(/\r\n/g, '\n');
  let page = 0;
  const note = () => { page++; };
  const document = { addEventListener: note, createElement: () => { note(); return {}; }, getElementById: note, querySelectorAll: () => { note(); return []; }, head: { appendChild: note } };
  new Function('document', 'window', 'SC_LOCAL', 'setInterval', 'setTimeout', src)(document, {}, {}, note, note);
  assert.equal(page, 0);
});

test('the one web-answer hook stays Spotify\'s, Deezer\'s and the radio\'s', () => {
  const main = fs.readFileSync(path.join(__dirname, '..', 'main.js'), 'utf8');
  assert.equal(main.match(/onHeadersReceived\(/g).length, 1);
  assert.doesNotMatch(main, /yandex\.(net|ru)/);
});
