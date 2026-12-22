// The two pieces the other tests leave out: android-audio.js's sound for the visualizers
// (audioStart: the equalizer's tap, the analyser, and the hidden YouTube Music page's numbers),
// and android-node.js's stand-ins for SoundCloud's window and session (soundcloud-main.js).
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');

const tick = (ms = 0) => new Promise(r => setTimeout(r, ms));

// ======================================================================== the visualizers' sound

// Web Audio, as much as audioStart uses: nodes that remember what they're connected to
function webAudio() {
  const made = [];
  const node = kind => { const n = { kind, to: [], connect(x) { this.to.push(x); return x; } }; made.push(n); return n; };
  const ctx = {
    state: 'suspended', resumed: 0, destination: node('destination'),
    resume() { this.resumed++; this.state = 'running'; return Promise.resolve(); },
    createGain() { return Object.assign(node('gain'), { gain: { value: 1 } }); },
    createAnalyser() {
      const a = node('analyser');
      Object.assign(a, { fftSize: 0, smoothingTimeConstant: 0, getByteFrequencyData(arr) { arr.fill(11); }, getByteTimeDomainData(arr) { arr.fill(22); } });
      Object.defineProperty(a, 'frequencyBinCount', { get() { return this.fftSize / 2; } });
      return a;
    },
    createScriptProcessor() { return node('script'); },
  };
  return { ctx, made, tap: node('tap') };
}

function audioPage({ withEq = true } = {}) {
  const w = webAudio();
  const p = page({ globals: { AUD: {}, __sxEq: withEq ? { listen: () => ({ ctx: w.ctx, tap: w.tap }) } : undefined } }).load('android-audio.js');
  return { p, w, AUD: p.window.AUD };
}
// a frame from the hidden page: 1024 frequency bands then 2048 waveform samples, base64
const frame = (f, t) => Buffer.concat([Buffer.alloc(1024, f), Buffer.alloc(2048, t)]).toString('base64');

test('sound: without the equalizer\'s tap there\'s nothing to listen to', async () => {
  const { p } = audioPage({ withEq: false });
  assert.equal(await p.window.audioStart(), false);
});

test('sound: the player\'s sound (after the equalizer) into the analyser, with the player\'s settings', async () => {
  const { p, w, AUD } = audioPage();
  assert.equal(await p.window.audioStart(), true);
  assert.equal(AUD.ok, true);
  assert.equal(AUD.ctx, w.ctx);
  assert.ok(w.tap.to.includes(AUD.mix), 'the equalizer\'s tap into the mix');
  assert.ok(AUD.mix.to.includes(AUD.an), 'the mix into the analyser');
  assert.equal(AUD.an.fftSize, 2048);
  assert.equal(AUD.an.smoothingTimeConstant, 0.55);
  assert.equal(AUD.freq.length, 1024);
  assert.equal(AUD.time.length, 2048);
});

test('sound: the hidden YouTube Music page\'s numbers are what the visualizers read, while fresh', async () => {
  const { p, AUD } = audioPage();
  await p.window.audioStart();
  const f = new Uint8Array(1024), t = new Uint8Array(2048);
  AUD.an.getByteFrequencyData(f); AUD.an.getByteTimeDomainData(t);
  assert.equal(f[0], 11, 'nothing from it yet: the player\'s own');
  await p.emit('hiddenAudio', { data: frame(200, 140) });
  AUD.an.getByteFrequencyData(f); AUD.an.getByteTimeDomainData(t);
  assert.equal(f[500], 200);
  assert.equal(t[1000], 140);
  await tick(350);
  AUD.an.getByteFrequencyData(f);
  assert.equal(f[500], 11, 'stale after 300 ms: the player\'s own again');
});

test('sound: a frame from the hidden page wakes the sound up, and a broken one is ignored', async () => {
  const { p, w } = audioPage();
  await p.window.audioStart();
  await p.emit('hiddenAudio', { data: '%%% not base64' });
  await p.emit('hiddenAudio', { data: frame(1, 1) });
  assert.ok(w.ctx.resumed >= 1);
});

test('sound: MilkDrop and the lyrics listener hear the hidden page\'s waveform, silently', async () => {
  const { p, w, AUD } = audioPage();
  await p.window.audioStart();
  const script = w.made.find(n => n.kind === 'script');
  assert.ok(script.to.includes(AUD.mix), 'into the same mix');
  const keep = script.to.find(n => n.kind === 'gain' && n !== AUD.mix);
  assert.equal(keep.gain.value, 0, 'and to the speakers at zero (it only runs if it leads somewhere)');
  const out = new Float32Array(2048);
  const ev = { outputBuffer: { getChannelData: () => out } };
  script.onaudioprocess(ev);
  assert.equal(out[0], 0, 'nothing fresh: silence');
  await p.emit('hiddenAudio', { data: frame(0, 192) });
  script.onaudioprocess(ev);
  assert.equal(out[0], 0.5, '(192 - 128) / 128');
});

// ======================================================================== SoundCloud's window and session

// soundcloud-main.js stands in: it keeps what android-node.js gives it, and answers calls
const SC_PROBE = `module.exports = { register(deps) {
  globalThis.__sc = deps;
  deps.ipcMain.handle('scapi', async (_e, fn, args) => ({ fn, args }));
  deps.ipcMain.handle('sc', async (_e, fn, ...rest) => ({ fn, rest }));
} };`;

function scPage({ cookie = 'oauth_token=abc; sc_anonymous_id=1' } = {}) {
  const calls = [], timers = [];
  let navCb = null;
  const hidden = {
    UA: 'Mozilla/5.0 (X11; Linux aarch64) Chrome/158.0.0.0',
    open: async (...a) => { calls.push(['open', ...a]); return {}; }, load: async (...a) => calls.push(['load', ...a]),
    show: (...a) => calls.push(['show', ...a]), close: (...a) => calls.push(['close', ...a]),
    run: async (...a) => { calls.push(['run', ...a]); return 7; }, view: () => ({ loaded: true, url: 'https://soundcloud.com/you' }),
    onNav: cb => { navCb = cb; }, ytmEvent: m => calls.push(['ytmEvent', m]),
  };
  const store = { cookie };
  const p = page({ files: { 'soundcloud-main.js': SC_PROBE }, globals: { sxHidden: hidden, setInterval: fn => { timers.push(fn); return timers.length; }, clearInterval: id => { timers[id - 1] = null; } },
    native: { getCookies: () => ({ cookie: store.cookie }), setCookie: ({ value }) => { calls.push(['setCookie', value]); }, clearCookies: () => { calls.push(['clearCookies']); } } }).load('android-node.js');
  return { p, calls, store, timers, nav: (...a) => navCb(...a) };
}
const sc = async t => { await t.p.window.desktop.scapi('hello', []); return t.p.window.__sc; };

test('SoundCloud: calls reach soundcloud-main.js, the window\'s too', async () => {
  const t = scPage();
  assert.equal(JSON.stringify(await t.p.window.desktop.scapi('search', ['blue'])), '{"fn":"search","args":["blue"]}');
  assert.equal(JSON.stringify(await t.p.window.desktop.sc('login', 1)), '{"fn":"login","rest":[1]}');
  assert.ok(t.p.window.desktop.services.includes('sc'));
});

test('SoundCloud: its cookies are the phone\'s own (your login), read, set and removed', async () => {
  const t = scPage();
  const { session } = await sc(t);
  const ses = session.fromPartition('persist:sc');
  const all = await ses.cookies.get({});
  assert.equal(JSON.stringify(all.map(c => c.name)), '["oauth_token","sc_anonymous_id"]');
  assert.equal(all[0].domain, '.soundcloud.com');
  assert.equal((await ses.cookies.get({ name: 'oauth_token' }))[0].value, 'abc');
  await ses.cookies.set({ url: 'https://soundcloud.com', name: 'a', value: '1', domain: '.soundcloud.com', expirationDate: 2e9 });
  assert.match(t.calls.pop()[1], /^a=1; Path=\/; Domain=\.soundcloud\.com; Secure; Expires=/);
  await ses.cookies.remove('https://soundcloud.com', 'a');
  assert.ok(t.calls.slice(-3).every(c => c[0] === 'setCookie' && /a=; Path=\/; Expires=Thu, 01 Jan 1970/.test(c[1])), 'expired, for each domain');
  await ses.clearStorageData();
  assert.deepEqual(t.calls.pop(), ['clearCookies']);
});

test('SoundCloud: a cookie that changes is told, as Electron does', async () => {
  const t = scPage({ cookie: 'oauth_token=' });
  const { session } = await sc(t);
  const ses = session.defaultSession;
  const seen = [];
  const cb = (_e, c) => seen.push(c.name + '=' + c.value);
  ses.cookies.on('changed', cb);
  ses.cookies.on('other', () => {});   // (only 'changed' is watched)
  await tick(20);
  const poll = t.timers.find(Boolean);
  assert.ok(poll, 'looked at once a second while someone listens');
  await poll();
  assert.deepEqual(seen, [], 'nothing changed yet');
  t.store.cookie = 'oauth_token=fresh';
  await poll();
  assert.deepEqual(seen, ['oauth_token=fresh'], 'signed in: told');
  ses.cookies.removeListener('changed', cb);
  assert.equal(t.timers.find(Boolean), undefined, 'nobody listening: no more looking');
});

test('SoundCloud: the session\'s browser name and its request hooks (nothing to do here)', async () => {
  const t = scPage();
  const { session } = await sc(t);
  const ses = session.defaultSession;
  assert.equal(ses.getUserAgent(), t.p.window.sxHidden.UA);
  ses.setUserAgent('Custom/1');
  assert.equal(ses.getUserAgent(), 'Custom/1');
  for (const k of ['onBeforeSendHeaders', 'onBeforeRequest', 'onCompleted', 'onErrorOccurred', 'onHeadersReceived']) assert.doesNotThrow(() => ses.webRequest[k](() => {}));
});

test('SoundCloud: its window is a hidden page, shown to sign in', async () => {
  const t = scPage();
  const { BrowserWindow } = await sc(t);
  const win = new BrowserWindow();
  await win.loadURL('https://soundcloud.com/signin');
  assert.deepEqual(t.calls.find(c => c[0] === 'open').slice(1, 3), ['sc', 'about:blank']);
  assert.deepEqual(t.calls.find(c => c[0] === 'load'), ['load', 'sc', 'https://soundcloud.com/signin']);
  win.show();
  await tick();
  assert.equal(win.isVisible(), true);
  assert.deepEqual(t.calls.find(c => c[0] === 'show'), ['show', 'sc', true]);
  let hid = 0;
  win.on('hide', () => hid++);
  win.hide();
  assert.equal(hid, 1);
  win.hide();
  assert.equal(hid, 1, 'hidden already: once');
  assert.equal(await win.webContents.executeJavaScript('1+1'), 7);
  assert.equal(win.webContents.getURL(), 'https://soundcloud.com/you');
  assert.equal(win.webContents.isLoading(), false);
});

test('SoundCloud: closing can be held back, as Electron\'s close event allows', async () => {
  const t = scPage();
  const { BrowserWindow } = await sc(t);
  const win = new BrowserWindow();
  const stop = e => e.preventDefault();
  win.on('close', stop);
  win.close();
  assert.equal(win.isDestroyed(), false);
  win.off('close', stop);
  let closed = 0;
  win.once('closed', () => closed++);
  win.close();
  assert.equal(win.isDestroyed(), true);
  assert.equal(closed, 1);
  assert.deepEqual(t.calls.pop(), ['close', 'sc']);
  win.destroy();   // (twice: nothing)
});

test('SoundCloud: the page\'s news reaches its window (loads, moves, Back while it\'s shown)', async () => {
  const t = scPage();
  const { BrowserWindow } = await sc(t);
  const win = new BrowserWindow();
  const got = [];
  win.webContents.on('did-finish-load', () => got.push('loaded'));
  win.webContents.on('did-navigate', (_e, url) => got.push('at ' + url));
  win.show();
  await tick();
  win.on('hide', () => got.push('hidden'));
  t.nav('ytm', 'https://music.youtube.com/', true);   // (another page's news: not its)
  t.nav('sc', 'https://soundcloud.com/discover', false);
  t.nav('sc', 'https://soundcloud.com/discover', true);
  t.nav('sc', '', true, 'hidden');
  assert.deepEqual(got, ['at https://soundcloud.com/discover', 'loaded', 'hidden']);
});

test('SoundCloud: its news on the YouTube Music channel, as the desktop sends it', async () => {
  const t = scPage();
  const { getWin, openLink, CH_BRANDS, CHROME_MAJOR } = await sc(t);
  getWin().webContents.send('ytm-event', 'sc-login-done');
  getWin().webContents.send('other', 'x');
  assert.deepEqual(t.calls.filter(c => c[0] === 'ytmEvent'), [['ytmEvent', 'sc-login-done']]);
  await openLink('https://soundcloud.com/help');
  assert.equal(t.p.called('openUrl').pop().url, 'https://soundcloud.com/help');
  assert.equal(CHROME_MAJOR, '140');
  assert.match(CH_BRANDS('140'), /"Google Chrome";v="140"/);
});
