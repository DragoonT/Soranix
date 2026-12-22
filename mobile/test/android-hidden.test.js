// android-hidden.js: the hidden YouTube Music and Spotify pages (HiddenWebs.java), with the calls
// the player makes of them on the desktop (window.desktop.ytm, window.desktop.spw).
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');

const YTM = 'https://music.youtube.com/', SPW = 'https://open.spotify.com/';
const tick = (ms = 0) => new Promise(r => setTimeout(r, ms));
// (objects made in the page aren't this realm's: compared as data)
const same = (a, b, msg) => assert.equal(JSON.stringify(a), JSON.stringify(b), msg);

// a page with android-hidden.js; answer(js): what the hidden page answers a script with
function hiddenPage({ answer = () => ({ v: 'ok' }), cookie = true, platform = 'Linux aarch64', run } = {}) {
  const ran = [];
  const p = page({
    files: { 'hidden/ytm-start.js': '/*ytm start*/', 'hidden/spw-start.js': '/*spw start*/', 'ytm-bridge.js': '/*bridge*/', 'eq-frame.js': '/*eq*/' },
    globals: { navigator: { userAgent: 'Mozilla/5.0 (Linux; Android 16) AppleWebKit/537.36 Chrome/158.0.8127.92 Mobile Safari/537.36', platform } },
    native: {
      hiddenRun: run || (({ name, js }) => { ran.push([name, js]); return { json: JSON.stringify(answer(js, name)) }; }),
      hasCookie: () => ({ has: cookie }),
    },
  }).load('android-hidden.js');
  p.fire('load');
  // the hidden page tells where it is (HiddenWebs.java: hiddenNav)
  p.nav = (name, url, loaded = true) => p.emit('hiddenNav', { name, url, loaded });
  return { p, w: p.window, ran };
}
// a call that waits for its page to load: the page loads while it waits
async function withLoad(h, name, url, call) {
  const done = call();
  await tick(20);
  await h.p.nav(name, url, true);
  return done;
}

// ======================================================================== the hidden pages' browser name

test('they introduce themselves as desktop Chrome on this device\'s Linux, its own Chrome version', () => {
  const { w } = hiddenPage({ platform: 'Linux armv8l' });
  assert.equal(w.sxHidden.UA, 'Mozilla/5.0 (X11; Linux armv8l) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36');
});

test('an odd platform name: Linux aarch64 instead (nothing odd goes into the browser name)', () => {
  const { w } = hiddenPage({ platform: 'Linux aarch64"; evil' });
  assert.match(w.sxHidden.UA, /\(X11; Linux aarch64\)/);
});

// ======================================================================== YouTube Music

test('YouTube Music: opened once, its start script first, then the bridge, then the call', async () => {
  const h = hiddenPage({ answer: () => ({ v: [{ title: 'Song' }] }) });
  const r = await withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('search', ['blue']));
  assert.equal(r[0].title, 'Song');
  const [opened] = h.p.called('hiddenOpen');
  assert.equal(opened.name, 'ytm');
  assert.equal(opened.url, YTM);
  assert.equal(opened.ua, h.w.sxHidden.UA);
  assert.ok(opened.start.startsWith('/*ytm start*/'), 'the desktop\'s start script');
  assert.match(opened.start, /setPlaybackQualityRange\('tiny'/, 'the hidden video at its lowest');
  assert.match(opened.start, /serviceWorker/, 'no service workers');
  const execs = h.p.called('hiddenExec').map(e => e.code);
  assert.equal(execs[0], '/*bridge*/');
  assert.ok(execs[1].startsWith('/*eq*/'), 'the equalizer and the sound for the visualizers');
  assert.deepEqual(h.ran, [['ytm', 'window.__sx.search(...["blue"])']]);
});

test('YouTube Music: the bridge goes in once per page, again after the page changes', async () => {
  const h = hiddenPage();
  await withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('state', []));
  await h.w.desktop.ytm('state', []);
  assert.equal(h.p.called('hiddenOpen').length, 1);
  assert.equal(h.p.called('hiddenExec').filter(e => e.code === '/*bridge*/').length, 1);
  await h.p.nav('ytm', YTM + 'watch?v=x', false);   // (a new page: its scripts are gone)
  await withLoad(h, 'ytm', YTM + 'watch?v=x', () => h.w.desktop.ytm('state', []));
  assert.equal(h.p.called('hiddenExec').filter(e => e.code === '/*bridge*/').length, 2);
});

test('YouTube Music: the call\'s words go in as data, never as code', async () => {
  const h = hiddenPage();
  await withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('search', ['"); alert(1); ("', ' ']));
  assert.equal(h.ran[0][1], 'window.__sx.search(...' + JSON.stringify(['"); alert(1); ("', ' ']) + ')');
});

test('YouTube Music: only its known calls', async () => {
  const h = hiddenPage();
  await assert.rejects(h.w.desktop.ytm('constructor', []), /unknown YouTube Music call/);
  await assert.rejects(h.w.desktop.ytm('__proto__', []), /unknown YouTube Music call/);
});

test('YouTube Music: an error in the page reaches the player', async () => {
  const h = hiddenPage({ answer: () => ({ e: 'no such song' }) });
  await assert.rejects(withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('song', ['x'])), /no such song/);
});

test('a page that never answers is given up on, not waited for forever', async () => {
  const h = hiddenPage({ run: () => new Promise(() => {}) });
  await h.w.sxHidden.open('ytm', YTM, null);
  await assert.rejects(h.w.sxHidden.run('ytm', '1', 30), /the ytm page did not answer/);
});

test('YouTube Music: the equalizer and balance set before it opened are applied when it does', async () => {
  const h = hiddenPage();
  h.w.sxHiddenEq({ on: true, pre: 3, bands: [1] });
  h.w.sxHiddenMix(0.5, 1);
  assert.equal(h.p.called('hiddenExec').length, 0, 'not open yet: kept for later');
  await withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('state', []));
  const eq = h.p.called('hiddenExec')[1].code;
  assert.match(eq, /window\.__sxEq\.set\(\{"on":true,"pre":3,"bands":\[1\]\}\)/);
  assert.match(eq, /window\.__sxEq\.setMix\(0\.5,1, 0\)/);
  h.w.sxHiddenMix(1, 0.25);
  await tick();
  assert.match(h.p.called('hiddenExec').pop().code, /setMix\(1, 0\.25, 0\.02\)/, 'open: straight away');
});

test('YouTube Music: signing in shows Google\'s page; back on YouTube Music it hides and says so', async () => {
  const h = hiddenPage();
  const news = [];
  h.w.desktop.onYtm(m => news.push(m));
  await h.w.desktop.ytm('login');
  assert.match(h.p.called('hiddenLoad')[0].url, /^https:\/\/accounts\.google\.com\/ServiceLogin\?service=youtube/);
  same(h.p.called('hiddenShow').pop(), { name: 'ytm', on: true });
  await h.p.nav('ytm', 'https://accounts.google.com/signin/v2', true);
  assert.deepEqual(news, [], 'still signing in');
  await h.p.nav('ytm', YTM, true);
  assert.deepEqual(news, ['login-done']);
  assert.equal(h.p.called('hiddenShow').pop().on, false);
});

test('YouTube Music: signing out clears Google\'s cookies and reloads it', async () => {
  const h = hiddenPage();
  await h.w.desktop.ytm('logout');
  const urls = [...h.p.called('clearCookies')[0].urls];
  assert.ok(urls.includes('https://music.youtube.com') && urls.includes('https://accounts.google.com'));
  assert.equal(h.p.called('hiddenLoad').pop().url, YTM);
});

test('a page Android stopped (memory) is forgotten, and opened again on the next call', async () => {
  const h = hiddenPage();
  await withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('state', []));
  await h.p.nav('ytm', 'gone:', true);
  assert.equal(h.w.sxHidden.view('ytm'), undefined);
  await withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('state', []));
  assert.equal(h.p.called('hiddenOpen').length, 2);
});

test('YouTube Music: stop closes it', async () => {
  const h = hiddenPage();
  await withLoad(h, 'ytm', YTM, () => h.w.desktop.ytm('state', []));
  assert.equal(await h.w.desktop.ytm('stop'), true);
  same(h.p.called('hiddenClose'), [{ name: 'ytm' }]);
  assert.equal(h.w.sxHidden.view('ytm'), undefined);
});

// ======================================================================== Spotify's web player (Spotify Free)

test('Spotify: not signed in (no sp_dc cookie) is said at once, without asking the page', async () => {
  const h = hiddenPage({ cookie: false });
  assert.deepEqual({ ...await h.w.desktop.spw('status') }, { signedIn: false, noCookie: true });
  assert.equal(h.ran.length, 0);
});

test('Spotify: a query name is checked, and its values go in as data', async () => {
  const h = hiddenPage({ answer: js => (js.includes('status') ? { v: { signedIn: true } } : { v: 'done' }) });
  await withLoad(h, 'spw', SPW, () => h.w.desktop.spw('status'));
  await assert.rejects(h.w.desktop.spw('query', ['x); alert(1); (', {}]), /bad query name/);
  assert.equal(await h.w.desktop.spw('query', ['fetchPlaylist', { uri: '"); alert(1); ("' }]), 'done');
  assert.equal(h.ran.pop()[1], '__sxw.query("fetchPlaylist", ' + JSON.stringify({ uri: '"); alert(1); ("' }) + ')');
});

test('Spotify: web API calls go in as data too', async () => {
  const h = hiddenPage({ answer: js => (js.includes('status') ? { v: { signedIn: true } } : { v: 1 }) });
  await withLoad(h, 'spw', SPW, () => h.w.desktop.spw('status'));
  await h.w.desktop.spw('webApi', ['PUT', '/v1/me/tracks?ids="x"', { ids: ['a'] }]);
  assert.equal(h.ran.pop()[1], '__sxw.webApi("PUT", "/v1/me/tracks?ids=\\"x\\"", {"ids":["a"]})');
  await h.w.desktop.spw('webApi', ['GET', '/v1/me']);
  assert.equal(h.ran.pop()[1], '__sxw.webApi("GET", "/v1/me", undefined)');
});

test('Spotify: signing in as the Android browser; signed in, the desktop player again, and news of it', async () => {
  const h = hiddenPage();
  const news = [];
  h.w.desktop.onSpw(m => news.push(m));
  await h.w.desktop.spw('login');
  same(h.p.called('hiddenUa')[0], { name: 'spw', ua: '' }, 'its sign-in: the phone\'s own browser name');
  assert.match(h.p.called('hiddenLoad')[0].url, /^https:\/\/accounts\.spotify\.com\/login\?continue=/);
  await h.p.nav('spw', SPW, true);   // (back on the web player, with the sign-in cookie)
  for (let i = 0; i < 100 && h.p.called('hiddenLoad').length < 2; i++) await tick(10);
  assert.equal(h.p.called('hiddenLoad')[1].url, SPW, 'the web player is loaded again, as desktop Chrome');
  await h.p.nav('spw', SPW, true);   // (and has loaded)
  for (let i = 0; i < 100 && !news.length; i++) await tick(10);
  same(h.p.called('hiddenUa')[1], { name: 'spw', ua: h.w.sxHidden.UA }, 'the web player: desktop Chrome');
  assert.deepEqual(news, ['login-done']);
});

test('Spotify: signing out closes it and clears Spotify\'s cookies', async () => {
  const h = hiddenPage();
  await h.w.desktop.spw('logout');
  const urls = [...h.p.called('clearCookies')[0].urls];
  assert.ok(urls.includes('https://open.spotify.com') && urls.includes('https://accounts.spotify.com'));
});

test('Spotify: unknown calls refused', async () => {
  const h = hiddenPage();
  await withLoad(h, 'spw', SPW, () => assert.rejects(h.w.desktop.spw('eval', ['1']), /unknown Spotify web call/));
});

// ======================================================================== Back while a sign-in page is in front

test('Back: nothing in front, nothing to do (the player handles it)', () => {
  assert.equal(hiddenPage().w.sxHiddenBack(), false);
});

test('Back during Spotify\'s sign-in: hidden again, the sign-in called off, the desktop player name back', async () => {
  const h = hiddenPage();
  const news = [];
  h.w.desktop.onSpw(m => news.push(m));
  await h.w.desktop.spw('login');
  assert.equal(h.w.sxHiddenBack(), true);
  await tick();
  assert.equal(h.p.called('hiddenShow').pop().on, false);
  assert.deepEqual(news, ['login-cancel']);
  assert.equal(h.p.called('hiddenUa').pop().ua, h.w.sxHidden.UA);
  assert.equal(h.w.sxHiddenBack(), false, 'and then nothing more in front');
});

test('Back during a SoundCloud page in front: its owner is told (as closing the desktop window)', async () => {
  const h = hiddenPage();
  const told = [];
  h.w.sxHidden.onNav((name, url, loaded, why) => told.push([name, why]));
  await h.w.sxHidden.open('sc', 'https://soundcloud.com/', null);
  await h.w.sxHidden.show('sc', true);
  assert.equal(h.w.sxHiddenBack(), true);
  assert.deepEqual(told, [['sc', 'hidden']]);
});

// ======================================================================== starting up

test('YouTube Music is warmed up at start for Spotify Free and YouTube Music, not for Premium', async () => {
  for (const [service, free, warmed] of [['ytm', false, true], ['spotify', true, true], ['spotify', false, false], ['sc', true, false]]) {
    const h = hiddenPage();
    h.w.localStorage.setItem('spotamp.service', JSON.stringify(service));
    h.w.localStorage.setItem('spotamp.spFree', JSON.stringify(free));
    h.p.fire('load');
    await tick(1600);
    assert.equal(h.p.called('hiddenOpen').length > 0, warmed, `${service}, free: ${free}`);
  }
});

test('offered as a service: YouTube Music', () => {
  assert.ok(hiddenPage().w.desktop.services.includes('ytm'));
});
