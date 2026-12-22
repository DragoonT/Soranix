// android-radio.js: Radio's stations on Android, through the relay (HLS stations piece by piece).
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');

const RELAY = 'http://127.0.0.1:4321/a?u=';

// hls.js, as much of it as android-radio.js uses: its own loader just records what it was asked
function fakeHls(log) {
  class BaseLoader {
    constructor() { this.stats = {}; }
    load(context, config, callbacks) {
      log.push(context.url);
      // as hls.js's own loader: the address it read from (here: the relay's)
      callbacks.onSuccess({ url: context.url, data: '#EXTM3U' }, this.stats, context, null);
    }
    abort() { log.push('abort'); }
    destroy() { log.push('destroy'); }
  }
  class Hls {
    static DefaultConfig = { loader: BaseLoader };
    static Events = { MANIFEST_PARSED: 'parsed', ERROR: 'error' };
    static isSupported() { return true; }
    constructor(config) { this.config = config; Hls.last = this; }
    loadSource(url) { this.src = url; }
    attachMedia(a) { this.media = a; }
    once(ev, cb) { if (ev === 'parsed') setTimeout(cb); }
    destroy() {}
  }
  return Hls;
}

function radioPage(stream, { relay = async u => RELAY + encodeURIComponent(u) } = {}) {
  const log = [];
  const audio = { played: 0, crossOrigin: null, src: '', play: async () => { audio.played++; } };
  const Hls = fakeHls(log);
  const p = page({ globals: {
    RB_LOCAL: {}, SCP: { hls: null }, Hls,
    scAudio: () => audio,
    rbApi: async () => stream,
    loadHlsJs: async () => {},
    sxRelay: relay,
  } }).load('android-radio.js');
  return { p, audio, Hls, log };
}

test('a station: plays its relayed address, read as cross-site (the equalizer hears it)', async () => {
  const { p, audio } = radioPage({ url: RELAY + 'x', hls: false, track: { title: 'Jazz' } });
  assert.equal(await p.window.RB_LOCAL.load('st1'), true);
  assert.equal(audio.src, RELAY + 'x');
  assert.equal(audio.crossOrigin, 'anonymous');
  assert.equal(audio.played, 1);
  assert.equal(p.window.SCP.id, 'st1');
  assert.equal(p.window.SCP.meta.title, 'Jazz');
});

test('an HLS station: hls.js plays it, every request through the relay', async () => {
  const { p, Hls, log } = radioPage({ url: 'https://hls.test/live.m3u8', hls: true, track: {} });
  await p.window.RB_LOCAL.load('st2');
  const h = Hls.last;
  assert.equal(h.src, 'https://hls.test/live.m3u8', 'hls.js is given the playlist\'s own address');
  assert.equal(h.config.enableWorker, false);
  const Loader = h.config.loader;
  const ctx = { url: 'https://hls.test/seg/1.ts' };
  const got = await new Promise((resolve, reject) => new Loader({}).load(ctx, {}, {
    onSuccess: (response, stats, c) => resolve({ response, c }),
    onError: e => reject(new Error(e.text)),
  }));
  assert.deepEqual(log, [RELAY + encodeURIComponent('https://hls.test/seg/1.ts')], 'fetched from the relay');
  // hls.js finds the pieces next to the playlist from these: they must be the station's own address
  assert.equal(got.response.url, 'https://hls.test/seg/1.ts');
  assert.equal(got.c.url, 'https://hls.test/seg/1.ts');
});

test('an HLS request stopped before the relay answered is never made', async () => {
  let answer;
  const { p, Hls, log } = radioPage({ url: 'https://hls.test/live.m3u8', hls: true, track: {} }, { relay: () => new Promise(r => { answer = r; }) });
  const playing = p.window.RB_LOCAL.load('st3');
  await new Promise(r => setTimeout(r));
  const L = new (Hls.last.config.loader)({});
  L.load({ url: 'https://hls.test/seg/2.ts' }, {}, { onSuccess: () => assert.fail('no answer expected'), onError: () => {} });
  L.abort();
  answer(RELAY + 'late');
  await new Promise(r => setTimeout(r, 10));
  assert.deepEqual(log, ['abort'], 'aborted, and nothing fetched afterwards');
  void playing;
});

test('an HLS request the relay could not make says why', async () => {
  const { p, Hls } = radioPage({ url: 'https://hls.test/live.m3u8', hls: true, track: {} }, { relay: async () => { throw new Error('relay down'); } });
  const playing = p.window.RB_LOCAL.load('st4');
  await new Promise(r => setTimeout(r));
  const L = new (Hls.last.config.loader)({});
  const err = await new Promise(resolve => L.load({ url: 'https://hls.test/a.ts' }, {}, { onSuccess: () => {}, onError: e => resolve(e) }));
  assert.equal(err.text, 'relay down');
  await playing;
});

test('without radio.js (RB_LOCAL) nothing is changed', () => {
  assert.doesNotThrow(() => page().load('android-radio.js'));
});
