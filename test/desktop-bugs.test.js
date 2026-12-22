// The desktop side (main.js), run in pieces with stand-ins for Electron: the music folders while they
// are being read, the local server, and the hidden Spotify window.
const test = require('node:test'), assert = require('node:assert/strict'), fs = require('fs'), os = require('os'), path = require('path'), http = require('http');
const main = fs.readFileSync(path.join(__dirname, '..', 'main.js'), 'utf8').replace(/\r\n/g, '\n');
const between = (from, to) => { const a = main.indexOf(from), b = main.indexOf(to, a); assert.ok(a >= 0 && b > a, from); return main.slice(a, b + to.length); };
const run = (names, code) => new Function(...Object.keys(names), code)(...Object.values(names));
const wait = ms => new Promise(r => setTimeout(r, ms));
const until = async (f, ms = 5000) => { for (const t = Date.now(); Date.now() - t < ms; await wait(20)) if (f()) return true; return false; };
const { stamp } = require('../local-scan.js'), tags = require('../local-tags.js');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sx-desk-'));
test.after(() => fs.rmSync(dir, { recursive: true, force: true }));

/* main.js's music folders, on a data folder of their own. Each reading waits in scans until the test ends it */
let copies = 0;
function musicFolders(t, saved) {
  const data = path.join(dir, 'data' + ++copies), scans = [], sent = [], quit = [], handlers = {};
  fs.mkdirSync(data);
  const file = path.join(data, 'local-music.json');
  if (saved) fs.writeFileSync(file, JSON.stringify(saved));
  const code = between("  const LF_FILE = path.join(app.getPath('userData')", "throw new Error('unknown local music call');\n  });");
  const lf = run({
    fs, path, stamp, ...tags, shell: {}, nativeText: x => x, IS_LINUX: process.platform === 'linux', IS_PORTABLE: false,
    app: { getPath: () => data, on: (_n, f) => quit.push(f) }, ipcMain: { handle: (n, f) => (handlers[n] = f) }, dialog: {},
    win: { isDestroyed: () => false, webContents: { send: (_n, m) => sent.push(m) } }, byteRange: run({}, between('function byteRange(', '\n}') + '\nreturn byteRange;'),
    pipeline: require('stream').pipeline,
    scanInBackground: job => new Promise(done => scans.push({ job: structuredClone(job), done })),
  }, 'let lfServe;\n' + code + '\nreturn { LF, serve: (...a) => lfServe(...a) };');
  t.after(() => { quit.forEach(f => f()); clearTimeout(lf.LF.watchTimer); });
  return { ...lf, scans, sent, file, call: (fn, arg) => handlers.lf(null, fn, arg), saved: () => { try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch { return null; } } };
}
const song = title => ({ title, playable: true, mtimeMs: 1, size: 1, v: 2 });
const folder = name => { const p = path.join(dir, name); fs.mkdirSync(p, { recursive: true }); return p; };

test('a folder removed while the folders are read: its songs are not in the answer, nor served', async t => {
  const A = folder('A'), B = folder('B'), a = path.join(A, 'a.mp3'), b = path.join(B, 'b.mp3'), alone = path.join(B, 'alone.mp3');
  const m = musicFolders(t, { folders: [A, B], files: [alone] });
  const list = m.call('list'); await until(() => m.scans.length);
  const removed = m.call('remove-folder', B);
  m.scans[0].done([[a, song('a')], [b, song('b')], [alone, song('alone')]]);
  const r = await list;
  assert.deepEqual(r.folders, [A]);
  assert.deepEqual(r.tracks.map(x => x.title), ['a', 'alone'], 'a file you picked by itself stays');
  assert.deepEqual([...m.LF.byId.values()].sort(), [a, alone].sort());
  await until(() => m.scans.length > 1); m.scans[1].done([[a, null], [alone, null]]);
  assert.deepEqual((await removed).tracks.map(x => x.title), ['a', 'alone']);
});

test('a folder added or removed is saved before the folders are read (Soranix may be closed meanwhile)', async t => {
  const A = folder('A'), B = folder('B'), C = folder('C');
  const m = musicFolders(t, { folders: [A, B], files: [] });
  m.call('remove-folder', B);
  assert.ok(await until(() => m.saved().folders.length === 1, 1500), 'removed'); assert.deepEqual(m.saved().folders, [A]);
  m.call('add-paths', [C]);
  assert.ok(await until(() => m.saved().folders.length === 2, 1500), 'added'); assert.deepEqual(m.saved().folders, [A, C]);
});

test('a new folder is watched from the start: a song put in it while it is first read is noticed', async t => {
  const D = folder('D'), m = musicFolders(t, { folders: [], files: [] });
  const added = m.call('add-paths', [D]); await until(() => m.scans.length);
  await wait(200); fs.writeFileSync(path.join(D, 'late.mp3'), 'x'); await wait(200);
  m.scans[0].done([]); await added;
  assert.ok(await until(() => m.scans.length > 1, 4000), 'the folder is read again');
});

/* main.js's local server, on a free port */
async function localServer(t, lfServe = null) {
  const probe = http.createServer(); await new Promise(r => probe.listen(0, '127.0.0.1', r));
  const PORT = probe.address().port; await new Promise(r => probe.close(r));
  const code = between('function startServer() {', '\n}') + '\nreturn startServer();';
  const srv = await run({ http, fs, path, PORT, ORIGIN: `http://127.0.0.1:${PORT}`, ROOT: path.join(__dirname, '..'), TYPES: {}, isPublic: f => f === 'manifest.json', lfServe }, code);
  t.after(() => { srv.closeAllConnections(); srv.close(); });
  const get = (url, headers = {}) => new Promise((ok, no) => http.get({ host: '127.0.0.1', port: PORT, path: url, headers }, r => { let s = ''; r.on('data', d => (s += d)); r.on('end', () => ok([r.statusCode, s])); r.on('error', no); }).on('error', no));
  return { PORT, get };
}

test('the local server answers only under its own name, not under a website that points to this PC', async t => {
  const { PORT, get } = await localServer(t, (_q, res) => { res.writeHead(200); res.end('song'); return true; });
  for (const host of [`127.0.0.1:${PORT}`, `localhost:${PORT}`]) {
    assert.deepEqual(await get('/lf/1', { Host: host }), [200, 'song'], host);
    assert.equal((await get('/manifest.json', { Host: host }))[0], 200, host);
  }
  for (const host of [`evil.example:${PORT}`, 'evil.example', `127.0.0.1.evil.example:${PORT}`, `localhost:${PORT + 1}`]) {
    const r = await get('/lf/1', { Host: host }); assert.equal(r[0], 403, host); assert.ok(!r[1].includes('song'), host);
    assert.equal((await get('/manifest.json', { Host: host }))[0], 403, host);
  }
});

/* a song (or its folder's cover) asked from the local server, with the streams that were opened for it */
async function served(t, size = 10) {
  const F = folder('F' + ++copies), mp3 = path.join(F, 'song.mp3'), jpg = path.join(F, 'cover.jpg');
  fs.writeFileSync(mp3, Buffer.alloc(size)); fs.writeFileSync(jpg, 'picture');
  const m = musicFolders(t, { folders: [F], files: [], cache: { [mp3]: { ...song('s'), id: 7 } } });
  const opened = [], real = fs.createReadStream;
  t.after(() => { fs.createReadStream = real; opened.forEach(s => s.destroy()); });
  return { ...await localServer(t, m.serve), opened, open: f => { fs.createReadStream = (...a) => { const s = f(real, ...a); opened.push(s); return s; }; } };
}

test('a song or cover that cannot be opened ends that request, and is not an uncaught error', async t => {
  const s = await served(t), errors = [];
  s.open((real, _p, o) => real(path.join(dir, 'not there'), o));
  const own = process.listeners('uncaughtException'); process.removeAllListeners('uncaughtException');
  process.on('uncaughtException', e => errors.push(e.code));
  try {
    for (const [url, h] of [['/lf/7'], ['/lf/7', { Range: 'bytes=2-' }], ['/lf-art/7']]) await Promise.race([s.get(url, h).catch(() => {}), wait(400)]);
  } finally { process.removeAllListeners('uncaughtException'); own.forEach(f => process.on('uncaughtException', f)); }
  assert.equal(s.opened.length, 3); assert.deepEqual(errors, []);
});

test('a jump in a song (the player drops its request) closes the file', async t => {
  const s = await served(t, 30e6);
  s.open((real, ...a) => real(...a));
  for (const headers of [{}, { Range: 'bytes=0-' }]) await new Promise(ok => {
    const q = http.get({ host: '127.0.0.1', port: s.PORT, path: '/lf/7', headers }, r => r.once('data', () => { q.destroy(); ok(); })); q.on('error', () => {});
  });
  assert.equal(s.opened.length, 2);
  assert.ok(await until(() => s.opened.every(x => x.closed), 1500), 'both files are closed');
});

test('songs and covers are still served whole, and in parts', async t => {
  const s = await served(t);
  assert.deepEqual(await s.get('/lf-art/7'), [200, 'picture']);
  assert.equal((await s.get('/lf/7'))[1].length, 10);
  const part = await s.get('/lf/7', { Range: 'bytes=2-4' }); assert.equal(part[0], 206); assert.equal(part[1].length, 3);
});

test('the hidden Spotify window is closed a while after a refused or a cancelled sign-in', async t => {
  const { EventEmitter } = require('events');
  for (const how of ['refused', 'cancelled']) {
    const made = [], sent = [], handlers = {};
    class BrowserWindow extends EventEmitter {
      constructor() {
        super(); made.push(this); this.shown = false; this.gone = false;
        this.webContents = Object.assign(new EventEmitter(), { id: 1, session: { webRequest: { onBeforeRequest() {}, onBeforeSendHeaders() {} }, clearStorageData: async () => {}, cookies: { get: async () => [] } },
          setAudioMuted() {}, setUserAgent() {}, setWindowOpenHandler() {}, getURL: () => '' });
      }
      show() { this.shown = true; } hide() { this.shown = false; } focus() {} loadURL() {} isVisible() { return this.shown; } destroy() { this.gone = true; } isDestroyed() { return this.gone; }
    }
    run({ BrowserWindow, path, ROOT: '', ICON: '', CHROME_UA: '', quitting: false, openLink() {}, session: {}, process: { env: { SORANIX_SPW_IDLE: '80' } },
      app: { on() {} }, ipcMain: { handle: (n, f) => (handlers[n] = f) }, win: { isDestroyed: () => false, webContents: { send: (_n, m) => sent.push(m) } } },
    between('  let spw = null, spwIdle = null', "throw new Error('unknown Spotify web call');\n  });"));
    await handlers.spw(null, 'login'); const w = made[0];
    await wait(200); assert.equal(w.gone, false, 'not while you are signing in');
    if (how === 'refused') w.webContents.emit('did-navigate', {}, 'https://accounts.google.com/v3/signin/rejected?x=1'); else w.emit('close', { preventDefault() {} });
    assert.deepEqual(sent, [how === 'refused' ? 'login-refused' : 'login-cancel']); assert.equal(w.shown, false);
    assert.ok(await until(() => w.gone, 1000), how + ': the window is closed');
  }
});

test('SoundCloud answers 400: its reason is shown, not an error of ours', async () => {
  const scText = answer => run({ fetch: async () => answer }, between('  async function scText(', '\n  }\n') + 'return scText;')('https://soundcloud.com');
  await assert.rejects(scText(new Response('{"errors":[{"error_message":"bad client"}]}', { status: 400 })), /SoundCloud rejected request \(400: bad client\)/);
  await assert.rejects(scText(new Response('', { status: 400 })), /SoundCloud request failed \(400\)/);
  await assert.rejects(scText(new Response('x', { status: 500 })), /SoundCloud request failed \(500\)/);
  assert.equal(await scText(new Response('page')), 'page');
});
