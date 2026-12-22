// The Android page as packed into the app (sync-web.js, into www/): everything it names is there,
// and every script in it can be read. A file the desktop adds, and the page or android-node.js
// asks for, is easily forgotten in sync-web.js's list: then that service just doesn't work on
// Android (as radio-main.js and i18n.js once didn't).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const vm = require('vm');
const { execFileSync } = require('child_process');

const OUT = fs.mkdtempSync(path.join(os.tmpdir(), 'soranix-www-'));
execFileSync(process.execPath, [path.join(__dirname, '..', 'sync-web.js')], { env: { ...process.env, SORANIX_WWW: OUT }, stdio: 'pipe' });
test.after(() => fs.rmSync(OUT, { recursive: true, force: true }));
const html = fs.readFileSync(path.join(OUT, 'index.html'), 'utf8');
const local = u => !/^(https?:|data:|blob:|\/\/|#)/.test(u);

test('every script and style the page names is in the app', () => {
  const named = [...html.matchAll(/<(?:script[^>]*\ssrc|link[^>]*\shref)="([^"]+)"/g)].map(m => m[1].split('?')[0]).filter(local);
  assert.ok(named.length > 10, 'the page names its files');
  const missing = named.filter(f => !fs.existsSync(path.join(OUT, f)));
  assert.deepEqual(missing, []);
});

// (it was once left out, and Plex's library couldn't work on Android)
test('Plex\'s page (plex.js) is in the app', () => {
  assert.ok(fs.existsSync(path.join(OUT, 'plex.js')));
});

// (host-bridge.js is not a <script> of the page: the app adds it to the page itself, before the
//  page's own scripts, as the page's way to Android; it has to be packed all the same)
const ADDED_BY_THE_APP = ['host-bridge.js'];
test('every Android piece (mobile/web) is loaded by the page, or added by the app', () => {
  const pieces = fs.readdirSync(path.join(__dirname, '..', 'web')).filter(f => /\.(js|css)$/.test(f));
  const unused = pieces.filter(f => !ADDED_BY_THE_APP.includes(f) && !html.includes(`"${f}"`));
  assert.deepEqual(unused, []);
  for (const f of ADDED_BY_THE_APP) assert.ok(fs.existsSync(path.join(OUT, f)), f + ' is packed into the app');
});

test('the desktop service files android-node.js runs are in the app', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'web', 'android-node.js'), 'utf8');
  const asked = [...src.matchAll(/['"]([\w-]+-main\.js)['"]/g)].map(m => m[1]);
  assert.ok(asked.length >= 4, 'navidrome, plex, radio, soundcloud...');
  assert.deepEqual(asked.filter(f => !fs.existsSync(path.join(OUT, f))), []);
});

test('the hidden pages\' start scripts were made', () => {
  for (const f of ['hidden/spw-start.js', 'hidden/ytm-start.js']) {
    const src = fs.readFileSync(path.join(OUT, f), 'utf8');
    assert.ok(src.length > 100, f);
    assert.doesNotThrow(() => new vm.Script(src, { filename: f }), f);
  }
});

test('every script in the app can be read (no syntax errors)', () => {
  const bad = [];
  for (const f of fs.readdirSync(OUT).filter(f => f.endsWith('.js'))) {
    try { new vm.Script(fs.readFileSync(path.join(OUT, f), 'utf8'), { filename: f }); }
    catch (e) { bad.push(`${f}: ${e.message}`); }
  }
  assert.deepEqual(bad, []);
});

test('the skins that come with Soranix are listed', () => {
  const list = JSON.parse(fs.readFileSync(path.join(OUT, 'skins', 'list.json'), 'utf8'));
  assert.ok(list.length > 0);
  for (const s of list) assert.ok(fs.existsSync(path.join(OUT, 'skins', s)), s);
});

test('Android\'s pieces load before the page\'s own scripts they stand in for', () => {
  const at = f => html.indexOf(`"${f}"`);
  assert.ok(at('android.js') < at('ytm.js'), 'android.js before ytm.js');
  assert.ok(at('android-node.js') < at('app.js'), 'android-node.js before app.js');
  assert.ok(at('app.js') < at('android-audio.js'), 'android-audio.js after app.js (it replaces app.js\'s versions)');
  assert.ok(at('radio.js') < at('android-radio.js'), 'android-radio.js after radio.js');
});

// (it was once on for every build, so anyone with the phone on USB could read the page
//  and its sign-ins. PageHost turns it on only when the app is a debug build.)
test('the page can only be debugged in debug builds, not in the app people install', () => {
  const host = fs.readFileSync(path.join(__dirname, '..', 'android', 'app', 'src', 'main', 'java', 'com', 'soranix', 'mobile', 'PageHost.java'), 'utf8');
  assert.match(host, /setWebContentsDebuggingEnabled\(\(app\.getApplicationInfo\(\)\.flags & .*FLAG_DEBUGGABLE\) != 0\)/);
});
