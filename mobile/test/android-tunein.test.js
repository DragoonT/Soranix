// android-tunein.js: TuneIn's stations and episodes on Android, through the relay (HLS piece by piece).
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');

const RELAY = 'http://127.0.0.1:4321/a?u=';

function tuneInPage(stream, { parsed = true } = {}) {
  const audio = { played: 0, crossOrigin: null, src: '', currentTime: 3, events: {},
    play: async () => { audio.played++; },
    addEventListener(ev, fn) { audio.events[ev] = fn; } };
  class Hls {
    static Events = { MANIFEST_PARSED: 'parsed', ERROR: 'error' };
    static isSupported() { return true; }
    constructor(config) { this.config = config; this.on_ = {}; Hls.last = this; }
    loadSource(url) { this.src = url; }
    attachMedia(a) { this.media = a; }
    once(ev, cb) { if (ev === 'parsed' && parsed) setTimeout(cb); if (ev === 'error' && !parsed) setTimeout(() => cb(null, { fatal: true })); }
    on(ev, cb) { this.on_[ev] = cb; }
    destroy() { this.gone = true; }
  }
  let started = 0;
  const p = page({ globals: {
    TI_LOCAL: {}, SCP: { hls: null }, Hls,
    scAudio: () => audio,
    tiApi: async () => stream,
    loadHlsJs: async () => {},
    sxHlsLoader: () => 'the relay loader',
    rbStarted: () => { started++; },
  } }).load('android-tunein.js');
  return { p, audio, Hls, started: () => started };
}

test('a station: plays its relayed address, read as cross-site; the song on air asked for', async () => {
  const t = tuneInPage({ url: RELAY + 'x', hls: false, kbps: 192, track: { title: 'Jazz FM', live: true } });
  assert.equal(await t.p.window.TI_LOCAL.load('s1'), true);
  assert.equal(t.audio.src, RELAY + 'x');
  assert.equal(t.audio.crossOrigin, 'anonymous');
  assert.equal(t.audio.played, 1);
  const S = t.p.window.SCP;
  assert.equal(S.id, 's1');
  assert.equal(S.meta.title, 'Jazz FM');
  assert.equal(S.kbps, 192);
  assert.equal(S.rbFrom, 3, 'its clock starts where the stream is');
  assert.equal(t.started(), 1);
  assert.equal(t.audio.events.loadedmetadata, undefined, 'a live station has nowhere to start from');
});

test('an HLS station: hls.js plays it with the relay loader', async () => {
  const t = tuneInPage({ url: 'https://hls.test/live.m3u8', hls: true, track: { live: true } });
  await t.p.window.TI_LOCAL.load('s2', 5000);
  const h = t.Hls.last;
  assert.equal(h.src, 'https://hls.test/live.m3u8');
  assert.equal(h.config.loader, 'the relay loader');
  assert.equal(h.config.enableWorker, false);
  assert.equal(h.config.startPosition, undefined, 'a live station starts now');
  assert.equal(t.p.window.SCP.hls, h);
  // a failure later on ends it
  h.on_.error(null, { fatal: true, details: 'levelLoadError' });
  assert.equal(t.p.window.SCP.ended, true);
  assert.equal(t.p.window.SCP.err, 'levelLoadError');
});

test('an episode: starts where it was left (HLS and plain)', async () => {
  const a = tuneInPage({ url: 'https://hls.test/ep.m3u8', hls: true, track: { live: false } });
  await a.p.window.TI_LOCAL.load('t1', 90000);
  assert.equal(a.Hls.last.config.startPosition, 90);
  const b = tuneInPage({ url: RELAY + 'ep.mp3', hls: false, track: { live: false } });
  await b.p.window.TI_LOCAL.load('t2', 30000);
  b.audio.events.loadedmetadata();
  assert.equal(b.audio.currentTime, 30);
});

test('an HLS stream that fails to load: an error, nothing played', async () => {
  const t = tuneInPage({ url: 'https://hls.test/bad.m3u8', hls: true, track: { live: true } }, { parsed: false });
  await assert.rejects(t.p.window.TI_LOCAL.load('s3'), /Could not load this TuneIn stream/);
  assert.equal(t.audio.played, 0);
});

test('without tunein.js (TI_LOCAL), nothing is changed', () => {
  assert.doesNotThrow(() => page().load('android-tunein.js'));
});
