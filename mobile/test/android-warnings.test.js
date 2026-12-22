// Failures the Android pieces deal with, but that are worth knowing about, aren't
// swallowed: they go to the log and the debugger's list (window.sxWarn, android.js).
const test = require('node:test');
const assert = require('node:assert/strict');
const { page, PROBE } = require('./harness');

const tick = (ms = 0) => new Promise(r => setTimeout(r, ms));
const warnings = () => { const got = []; return { got, sxWarn: (what, e) => got.push(what + ': ' + (e?.message || e)) }; };

test('a service\'s settings that couldn\'t be kept (keystore) are reported, not lost quietly', async () => {
  const w = warnings();
  const p = page({ files: { 'radio-main.js': PROBE }, globals: { sxWarn: w.sxWarn }, native: { keep: () => { throw new Error('keystore locked'); }, forget: () => { throw new Error('gone'); } } }).load('android-node.js');
  await p.window.desktop.rbapi('hello', []);
  const fs = p.window.__given.require('fs');
  fs.writeFileSync('/data/navidrome.json', '{}');
  fs.rmSync('/data/plex.json');
  await tick(5);
  assert.deepEqual(w.got, ['could not keep navidrome.json: keystore locked', 'could not forget plex.json: gone']);
});

test('the lock screen not taking the song is reported', async () => {
  class Navigator {}
  const p = page({ globals: { Navigator, navigator: new Navigator(), document: { documentElement: { classList: { add() {} } } } },
    native: { nowPlaying: () => { throw new Error('no service'); } } }).load('android.js');
  p.window.navigator.mediaSession.playbackState = 'playing';
  await tick(5);
  assert.ok(p.window.__errs.some(e => /lock screen.*no service/.test(e)), JSON.stringify(p.window.__errs));
});

test('the equalizer or balance not reaching YouTube Music\'s page is reported', async () => {
  const w = warnings();
  const p = page({
    files: { 'hidden/ytm-start.js': '', 'ytm-bridge.js': '', 'eq-frame.js': '' },
    globals: { sxWarn: w.sxWarn, navigator: { userAgent: 'Chrome/158.0', platform: 'Linux aarch64' } },
    native: { hiddenRun: () => ({ json: '{"v":1}' }), hiddenExec: ({ code }) => { if (code.startsWith('window.__sxEq')) throw new Error('page gone'); } },   // (the bridge goes in; later changes don't)
  }).load('android-hidden.js');
  p.fire('load');
  const done = p.window.desktop.ytm('state', []);
  await tick(20);
  await p.emit('hiddenNav', { name: 'ytm', url: 'https://music.youtube.com/', loaded: true });
  await done;
  p.window.sxHiddenMix(1, 0.5);
  p.window.sxHiddenEq({ on: true });
  await tick(5);
  assert.deepEqual(w.got, ['balance not sent to YouTube Music: page gone', 'equalizer not sent to YouTube Music: page gone']);
});

test('YouTube Music not warming up at start is reported', async () => {
  const w = warnings();
  const p = page({ files: { 'hidden/ytm-start.js': '' }, globals: { sxWarn: w.sxWarn, navigator: { userAgent: 'Chrome/158.0', platform: 'Linux aarch64' } },
    native: { hiddenOpen: () => { throw new Error('no web view'); } } }).load('android-hidden.js');
  p.window.localStorage.setItem('spotamp.service', '"ytm"');
  p.fire('load');
  await tick(1600);
  assert.deepEqual(w.got, ['YouTube Music did not start: no web view']);
});

test('without android.js (tests, or a page in the wrong order) a warning still goes to the log', async () => {
  const p = page({ files: { 'radio-main.js': PROBE }, native: { keep: () => { throw new Error('locked'); } } }).load('android-node.js');
  await p.window.desktop.rbapi('hello', []);
  const logged = [];
  const orig = console.warn; console.warn = (...a) => logged.push(a.join(' '));
  try { p.window.__given.require('fs').writeFileSync('/x/radio.json', '{}'); await tick(5); } finally { console.warn = orig; }
  assert.ok(logged.some(l => /could not keep radio\.json/.test(l)), JSON.stringify(logged));
});
