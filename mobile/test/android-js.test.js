// android.js, the parts that need no page layout: the lock screen and notification (what plays,
// and their buttons), and Settings > Startup sound. (Its touch handling, Back and the stacked
// windows: android-touch.test.js and android-layout.test.js.)
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');

const same = (a, b, msg) => assert.equal(JSON.stringify(a), JSON.stringify(b), msg);

// android.js with as much of a page as these parts touch; pick: the file Android's picker gives
function androidPage({ pick } = {}) {
  class Navigator {}
  const p = page({ globals: {
    Navigator, navigator: new Navigator(),
    document: {
      documentElement: { classList: { add() {} } },
      createElement: () => {
        const input = { listeners: {}, addEventListener(t, f) { this.listeners[t] = f; } };
        input.click = () => setTimeout(() => {
          if (pick === undefined || pick === null) return input.listeners.cancel?.();
          input.files = [pick];
          input.onchange();
        });
        return input;
      },
    },
  } }).load('android.js');
  return { p, w: p.window, ms: p.window.navigator.mediaSession };
}
const file = (name, type, bytes = 100) => ({ name, type, size: bytes, arrayBuffer: async () => new Uint8Array(bytes).fill(7).buffer });

// ======================================================================== the lock screen and notification

test('what plays goes to the lock screen and notification', async () => {
  const { p, w, ms } = androidPage();
  ms.metadata = new w.MediaMetadata({ title: 'Blue', artist: 'Mo', album: 'Sea', artwork: [{ src: 'small.jpg', sizes: '96x96' }, { src: 'big.jpg', sizes: '512x512' }, { src: 'mid.jpg', sizes: '256x256' }] });
  ms.playbackState = 'playing';
  ms.setPositionState({ position: 12.3456, duration: 200 });
  await new Promise(r => setTimeout(r));
  same(p.called('nowPlaying').pop(), { title: 'Blue', artist: 'Mo', album: 'Sea', art: 'big.jpg', playing: true, pos: 12346, dur: 200000 });
});

test('the same news twice is sent once', async () => {
  const { p, w, ms } = androidPage();
  ms.metadata = new w.MediaMetadata({ title: 'Blue' });
  ms.metadata = new w.MediaMetadata({ title: 'Blue' });
  ms.playbackState = 'none';
  assert.equal(p.called('nowPlaying').length, 1);
  ms.playbackState = 'paused';
  assert.equal(p.called('nowPlaying').length, 1, 'paused is still not playing');
  ms.playbackState = 'playing';
  assert.equal(p.called('nowPlaying').length, 2);
});

test('nothing playing: empty news, no cover', () => {
  const { p, ms } = androidPage();
  ms.playbackState = 'playing';
  same(p.called('nowPlaying').pop(), { title: '', artist: '', album: '', art: '', playing: true, pos: 0, dur: 0 });
});

test('the lock screen\'s, headphones\' and Bluetooth buttons reach the player', async () => {
  const { p, ms } = androidPage();
  const got = [];
  for (const a of ['play', 'pause', 'nexttrack', 'previoustrack', 'seekto']) ms.setActionHandler(a, d => got.push([d.action, d.seekTime]));
  p.fireWhere('load', "'media'");
  await new Promise(r => setTimeout(r));
  await p.emit('media', { action: 'pause' });
  await p.emit('media', { action: 'nexttrack' });
  await p.emit('media', { action: 'seekto', seekMs: 61500 });
  await p.emit('media', { action: 'stop' });   // (no handler: nothing happens)
  same(got, [['pause', null], ['nexttrack', null], ['seekto', 61.5]]);
});

test('the page\'s errors are kept for the debugger', () => {
  const { p, w } = androidPage();
  p.fire('error', { message: 'x is not defined', filename: 'https://127.0.0.1/app.js', lineno: 12 });
  p.fire('unhandledrejection', { reason: new Error('nope') });
  same(w.__errs, ['x is not defined @app.js:12', 'promise: nope']);
});

// ======================================================================== Settings > Startup sound

test('startup sound: a sound picked is kept (in the app) and given back', async () => {
  const { w } = androidPage({ pick: file('Llama.MP3', 'audio/mpeg', 1500) });
  same(await w.desktop.startupSound('pick'), { name: 'Llama.MP3', mime: 'audio/mpeg' });
  const got = await w.desktop.startupSound('get');
  assert.equal(got.name, 'Llama.MP3');
  assert.equal(got.mime, 'audio/mpeg');
  assert.equal(got.data.byteLength, 1500);
  assert.equal(new Uint8Array(got.data)[0], 7);
});

test('startup sound: the file\'s name says its kind; else Android\'s own type, if it\'s a sound', async () => {
  for (const [name, type, mime] of [['a.flac', '', 'audio/flac'], ['a.opus', '', 'audio/ogg'], ['a.m4a', 'video/mp4', 'audio/mp4'], ['recording', 'audio/amr', 'audio/amr']]) {
    const { w } = androidPage({ pick: file(name, type) });
    assert.equal((await w.desktop.startupSound('pick')).mime, mime, name);
  }
});

test('startup sound: not a sound, or too big, is refused and nothing is kept', async () => {
  const notes = androidPage({ pick: file('notes.txt', 'text/plain') });
  await assert.rejects(notes.w.desktop.startupSound('pick'), /not a sound file/);
  assert.equal(await notes.w.desktop.startupSound('get'), null);
  const big = androidPage({ pick: file('long.wav', 'audio/wav', 20 * 1048576 + 1) });
  await assert.rejects(big.w.desktop.startupSound('pick'), /over 20 MB/);
  assert.equal(await big.w.desktop.startupSound('get'), null);
});

test('startup sound: the picker closed without a file changes nothing', async () => {
  const { w } = androidPage({ pick: null });
  assert.equal(await w.desktop.startupSound('pick'), null);
  assert.equal(await w.desktop.startupSound('get'), null);
});

test('startup sound: cleared, it\'s gone', async () => {
  const { w } = androidPage({ pick: file('a.mp3', 'audio/mpeg') });
  await w.desktop.startupSound('pick');
  assert.equal(await w.desktop.startupSound('clear'), true);
  assert.equal(await w.desktop.startupSound('get'), null);
});

test('startup sound: unknown calls refused', async () => {
  await assert.rejects(androidPage().w.desktop.startupSound('play'), /unknown startup sound call/);
});

test('Spotify is offered as a service (the others add themselves)', () => {
  same(androidPage().w.desktop.services, ['spotify']);
});

// ======================================================================== "play" with nothing loaded

// the media button (a headphone or the car's, the lock screen's) pressed after the app was closed: the app
// comes back with an empty player, and Play starts what was playing last (the first of Recent), as a music app does
async function resumeSetup({ recent = [{ svc: 'pd', kind: 'playlist', id: 'st1', name: 'Station' }], answers = [{}] } = {}) {
  const asked = [];
  const { p, w, ms } = androidPage();
  w.sxResumeEveryMs = 1;
  const played = [];
  w.remoteCommand = async (name, value) => {
    asked.push(name);
    if (name === 'recent') return { items: recent };
    if (name === 'play_item') { played.push(value); return answers[Math.min(played.length - 1, answers.length - 1)]; }
    return {};
  };
  ms.setActionHandler('play', () => asked.push('handler:play'));
  p.fireWhere('load', "addListener('media'");   // (only the lock screen's part of the page's load)
  await new Promise(r => setTimeout(r));       // (the listener is added a moment after)
  return { p, w, ms, asked, played };
}
const tick = (n = 5) => new Promise(r => setTimeout(r, n));

test('play with nothing loaded starts the last thing played', async () => {
  const { p, played, asked } = await resumeSetup();
  await p.emit('media', { action: 'play' });
  await tick();
  same(played, [{ item: { svc: 'pd', kind: 'playlist', id: 'st1', name: 'Station' } }]);
  assert.ok(!asked.includes('handler:play'), 'the player had nothing to play: its own handler is not it');
});

test('play with a song loaded is the player\'s own play', async () => {
  const { p, w, ms, played, asked } = await resumeSetup();
  ms.metadata = new w.MediaMetadata({ title: 'Blue' });
  await p.emit('media', { action: 'play' });
  await tick();
  assert.deepEqual(played, []);
  assert.ok(asked.includes('handler:play'));
  assert.ok(!asked.includes('recent'));
});

test('only play resumes: pause, next and the rest are the player\'s', async () => {
  const { p, played, asked } = await resumeSetup();
  await p.emit('media', { action: 'pause' });
  await p.emit('media', { action: 'nexttrack' });
  await tick();
  assert.deepEqual(played, []);
  assert.ok(!asked.includes('recent'));
});

test('a player that is not ready yet is asked again until it is', async () => {
  const { p, played } = await resumeSetup({ answers: [{ error: 'player_not_ready' }, { error: 'player_not_ready' }, {}] });
  await p.emit('media', { action: 'play' });
  await tick(30);
  assert.equal(played.length, 3, 'twice not ready, then it played');
});

test('another service: the page switches and plays it when it is ready (nothing more to ask)', async () => {
  const { p, played } = await resumeSetup({ answers: [{ switching: 'spotify' }] });
  await p.emit('media', { action: 'play' });
  await tick(30);
  assert.equal(played.length, 1);
});

test('a refusal other than not ready is not asked again', async () => {
  const { p, played } = await resumeSetup({ answers: [{ error: 'not_set_up' }] });
  await p.emit('media', { action: 'play' });
  await tick(30);
  assert.equal(played.length, 1);
});

test('nothing was played before: nothing to resume, nothing broken', async () => {
  const { p, played } = await resumeSetup({ recent: [] });
  await p.emit('media', { action: 'play' });
  await tick();
  assert.deepEqual(played, []);
});

test('a player that never gets ready is given up on', async () => {
  const { p, played } = await resumeSetup({ answers: [{ error: 'player_not_ready' }] });
  await p.emit('media', { action: 'play' });
  await tick(150);
  assert.ok(played.length >= 30 && played.length <= 61, 'about a minute of tries at the real pace: ' + played.length);
});
