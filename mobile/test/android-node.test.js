// android-node.js: the stand-ins that let the desktop's service code (navidrome-main.js,
// plex-main.js, radio-main.js, soundcloud-main.js) run in the Android page.
//   cd mobile && npm test
const test = require('node:test');
const assert = require('node:assert/strict');
const { page, PROBE, md5 } = require('./harness');

// a page with android-node.js, its desktop service code being the probe (see harness.js)
async function probe(opts = {}) {
  const p = page({ ...opts, files: { 'radio-main.js': PROBE, ...(opts.files || {}) } }).load('android-node.js');
  await p.window.desktop.rbapi('hello', []);
  return { p, ...p.window.__given };
}

// ---------------------------------------------------------------- Buffer

test('Buffer: text to bytes and back, in every encoding the services use', async () => {
  const { Buffer } = await probe();
  assert.equal(Buffer.from('hello').toString('base64'), 'aGVsbG8=');
  assert.equal(Buffer.from('aGVsbG8=', 'base64').toString(), 'hello');
  assert.equal(Buffer.from('hello').toString('hex'), '68656c6c6f');
  assert.equal(Buffer.from('68656c6c6f', 'hex').toString(), 'hello');
  assert.equal(Buffer.from('héllo ♪').toString(), 'héllo ♪');
  assert.equal(Buffer.from('é', 'latin1').length, 1);
  assert.equal(Buffer.from([0xe9]).toString('latin1'), 'é');
});

test('Buffer: base64url (no padding, - and _)', async () => {
  const { Buffer } = await probe();
  const bytes = [0xfb, 0xff, 0xfe, 0x01];
  assert.equal(Buffer.from(bytes).toString('base64url'), Buffer.from(bytes).toString('base64').replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''));
  assert.equal(Buffer.from(bytes).toString('base64url'), '-__-AQ');
  assert.deepEqual(Array.from(Buffer.from('-__-AQ', 'base64url')), bytes);
});

test('Buffer: big data to base64 (in pieces, no stack overflow)', async () => {
  const { Buffer } = await probe();
  // (made in the page: arrays from outside its sandbox aren't the page's own Uint8Array)
  const big = Buffer.alloc(300000);
  for (let i = 0; i < big.length; i++) big[i] = i % 251;
  assert.equal(big.toString('base64'), globalThis.Buffer.from(big).toString('base64'));
});

test('Buffer: concat and alloc', async () => {
  const { Buffer } = await probe();
  assert.equal(Buffer.concat([Buffer.from('ab'), Buffer.from('cd')]).toString(), 'abcd');
  assert.equal(Buffer.alloc(3).length, 3);
});

// ---------------------------------------------------------------- crypto

test('MD5: the standard examples (RFC 1321)', async () => {
  const { require } = await probe();
  const h = s => require('crypto').createHash('md5').update(s).digest('hex');
  assert.equal(h(''), 'd41d8cd98f00b204e9800998ecf8427e');
  assert.equal(h('abc'), '900150983cd24fb0d6963f7d28e17f72');
  assert.equal(h('message digest'), 'f96b697d7cb7938d525a2f31aaf161d0');
  assert.equal(h('The quick brown fox jumps over the lazy dog'), '9e107d9d372bb6826bd81d3542a419d6');
  assert.equal(h('12345678901234567890123456789012345678901234567890123456789012345678901234567890'), '57edf4a22be3c955ac49da2e2107b67a');
});

test('MD5: every length around its 64-byte blocks, and text that is not ASCII', async () => {
  const { require } = await probe();
  const h = s => require('crypto').createHash('md5').update(s).digest('hex');
  for (let n = 0; n <= 130; n++) { const s = 'x'.repeat(n); assert.equal(h(s), md5(s), `length ${n}`); }
  assert.equal(h('pässwörd ♪ 日本'), md5('pässwörd ♪ 日本'));
});

test('MD5: in parts, as Subsonic logins do (password, then salt)', async () => {
  const { require } = await probe();
  assert.equal(require('crypto').createHash('md5').update('sesame').update('c19b2d').digest('hex'), md5('sesamec19b2d'));
});

test('crypto: random bytes and UUIDs', async () => {
  const { require } = await probe();
  const c = require('crypto');
  assert.match(c.randomBytes(12).toString('hex'), /^[0-9a-f]{24}$/);
  assert.notEqual(c.randomBytes(12).toString('hex'), c.randomBytes(12).toString('hex'));
  assert.match(c.randomUUID(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.throws(() => c.createHash('sha1'), /only md5/);
});

// ---------------------------------------------------------------- fs, path, require

test('fs: a settings file is kept in the keystore, and read back', async () => {
  const { p, require } = await probe();
  const fs = require('fs');
  assert.equal(fs.existsSync('/data/navidrome.json'), false);
  assert.throws(() => fs.readFileSync('/data/navidrome.json', 'utf8'), e => e.code === 'ENOENT');
  fs.writeFileSync('/data/navidrome.json', '{"a":1}', { mode: 0o600 });
  assert.equal(fs.readFileSync('/data/navidrome.json', 'utf8'), '{"a":1}');
  assert.equal(fs.existsSync('/data/navidrome.json'), true);
  await new Promise(r => setTimeout(r));
  assert.equal(p.kept.get('file:navidrome.json'), '{"a":1}');
  fs.rmSync('/data/navidrome.json', { force: true });
  assert.equal(fs.existsSync('/data/navidrome.json'), false);
  await new Promise(r => setTimeout(r));
  assert.equal(p.kept.has('file:navidrome.json'), false);
});

test('fs: a service finds the settings it kept last time (read before it starts)', async () => {
  const p = page({ files: { 'radio-main.js': PROBE } }).load('android-node.js');
  p.kept.set('file:radio.json', '{"favs":[1]}');
  await p.window.desktop.rbapi('hello', []);
  assert.equal(p.window.__given.require('fs').readFileSync('/x/radio.json', 'utf8'), '{"favs":[1]}');
});

test('path: join, basename, dirname, extname', async () => {
  const { require } = await probe();
  const path = require('path');
  assert.equal(path.join('/data', 'x', 'navidrome.json'), '/data/x/navidrome.json');
  assert.equal(path.join('/data/', '/x'), '/data/x');
  assert.equal(path.basename('/data/x/a.json'), 'a.json');
  assert.equal(path.dirname('/data/x/a.json'), '/data/x');
  assert.equal(path.dirname('/a.json'), '/');
  assert.equal(path.extname('/data/song.flac'), '.flac');
  assert.equal(path.extname('/data.dir/noext'), '');
});

test('require: a module Android has no stand-in for says so', async () => {
  const { require } = await probe();
  assert.throws(() => require('child_process'), /not on Android: child_process/);
});

test('process: says it is Android, with the web view\'s Chrome version', async () => {
  const { process } = await probe();
  assert.equal(process.platform, 'android');
  assert.equal(process.versions.chrome, '140.0.0.0');
});

// ---------------------------------------------------------------- fetch (by Android: CapacitorHttp)

test('fetch: asks Android, and answers like the browser\'s fetch', async () => {
  const { p, fetch } = await probe({ http: () => ({ status: 200, data: '{"ok":true}', headers: { 'Content-Type': 'application/json' }, url: 'https://x.test/final' }) });
  const r = await fetch('https://x.test/api', { method: 'POST', headers: { 'X-Num': 5 }, body: 'hi' });
  assert.equal(r.ok, true);
  assert.equal(r.status, 200);
  assert.equal(r.url, 'https://x.test/final');
  assert.equal(r.headers.get('content-type'), 'application/json');
  assert.equal(JSON.stringify(await r.json()), '{"ok":true}');
  const req = p.requests[0];
  assert.equal(req.url, 'https://x.test/api');
  assert.equal(req.method, 'POST');
  assert.equal(req.headers['X-Num'], '5');
  assert.equal(req.data, 'hi');
});

test('fetch: the page asks Deezer through Android (it allows no other site); the rest as before', async () => {
  const { p } = await probe({ http: () => ({ status: 200, data: '{"data":[{"name":"Gary Allan"}]}' }) });
  const r = await p.window.fetch('https://api.deezer.com/search/artist?limit=10&q=Gary%20Allan');
  assert.equal((await r.json()).data[0].name, 'Gary Allan');
  assert.equal(p.requests.at(-1).url, 'https://api.deezer.com/search/artist?limit=10&q=Gary%20Allan');
  const n = p.requests.length;
  await p.window.fetch('radio-main.js');
  assert.equal(p.requests.length, n, 'the page\'s own files: not asked of Android');
});

test('fetch: a form is sent as a browser sends one', async () => {
  const { p, fetch } = await probe({ http: () => ({ status: 200, data: '' }) });
  await fetch('http://music.lan/rest/ping', { method: 'POST', body: new URLSearchParams({ u: 'jo', t: 'a b' }) });
  assert.equal(p.requests[0].data, 'u=jo&t=a+b');
  assert.equal(p.requests[0].headers['Content-Type'], 'application/x-www-form-urlencoded;charset=UTF-8');
});

test('fetch: an answer Android already read as JSON is text again', async () => {
  const { fetch } = await probe({ http: () => ({ status: 200, data: { a: 1 } }) });
  assert.equal(await (await fetch('https://x.test')).text(), '{"a":1}');
});

test('fetch: an error status is not ok; no network is a TypeError, as in a browser', async () => {
  const { fetch } = await probe({ http: req => { if (req.url.includes('down')) throw new Error('timeout'); return { status: 503, data: 'busy' }; } });
  const r = await fetch('https://x.test/busy');
  assert.equal(r.ok, false);
  assert.equal(r.status, 503);
  await assert.rejects(fetch('https://down.test/'), e => e.name === 'TypeError' && /timeout/.test(e.message));
});

// ---------------------------------------------------------------- the links a service gives the player

test('links: plain http goes through the relay (the page may not load it); https stays', async () => {
  const { p } = await probe();
  const r = await p.window.desktop.rbapi('list', [{ img: 'http://music.lan:4533/cover/1', img2: 'https://cdn.test/c.jpg', n: 5, x: null }]);
  assert.equal(r[0].img, p.RELAY + encodeURIComponent('http://music.lan:4533/cover/1'));
  assert.equal(r[0].img2, 'https://cdn.test/c.jpg');
  assert.equal(r[0].n, 5);
  assert.equal(r[0].x, null);
  assert.ok(p.calls.some(([k, a]) => k === 'relayAllow' && a.host === 'music.lan:4533'), 'the relay is told it may fetch from that server');
});

test('links: a web page\'s address (link) stays as it is, to open in the phone\'s browser', async () => {
  const { p } = await probe();
  const r = await p.window.desktop.rbapi('list', [{ link: 'http://station.test/home', img: 'http://station.test/logo.png' }]);
  assert.equal(r[0].link, 'http://station.test/home');
  assert.notEqual(r[0].img, 'http://station.test/logo.png');
});

test('links: names that are not web addresses stay as they are', async () => {
  const { p } = await probe();
  const r = await p.window.desktop.rbapi('list', [{ name: 'Jazz FM', id: 'lf:12', file: 'data:audio/mp3;base64,AA' }]);
  assert.deepEqual({ ...r[0] }, { name: 'Jazz FM', id: 'lf:12', file: 'data:audio/mp3;base64,AA' });
});

test('Radio: a station\'s stream always goes through the relay (https too: the equalizer must read it)', async () => {
  const { p } = await probe();
  const s = await p.window.desktop.rbapi('stream', { url: 'https://ice.test/jazz.mp3', hls: false, track: { img: 'http://ice.test/logo.png' } });
  assert.equal(s.url, p.RELAY + encodeURIComponent('https://ice.test/jazz.mp3'));
  assert.equal(s.track.img, p.RELAY + encodeURIComponent('http://ice.test/logo.png'));
});

test('Radio: an HLS station\'s playlist stays as it is (hls.js asks the relay for each piece)', async () => {
  const { p } = await probe();
  const s = await p.window.desktop.rbapi('stream', { url: 'https://hls.test/live.m3u8', hls: true, track: {} });
  assert.equal(s.url, 'https://hls.test/live.m3u8');
});

test('Radio: window.sxRelay gives any address through the relay', async () => {
  const { p } = await probe();
  assert.equal(await p.window.sxRelay('https://hls.test/a.ts'), p.RELAY + encodeURIComponent('https://hls.test/a.ts'));
});

test('services: Navidrome, Plex, Radio, TuneIn and SoundCloud are offered', async () => {
  const p = page().load('android-node.js');
  assert.deepEqual([...p.window.desktop.services], ['nd', 'px', 'rb', 'ti', 'sc']);
});

// ---------------------------------------------------------------- the desktop's real Navidrome code

function subsonic(extra = {}) {
  return { status: 200, data: JSON.stringify({ 'subsonic-response': { status: 'ok', version: '1.16.1', type: 'navidrome', serverVersion: '0.53.3', ...extra } }) };
}

test('Navidrome (real navidrome-main.js): signs in with md5(password + salt), never the password', async () => {
  const p = page({ http: () => subsonic() }).load('android-node.js');
  const r = await p.window.desktop.ndapi('setLogin', ['http://music.lan:4533/app/', 'jo', 'hunter2-secret']);
  assert.equal(r.handle, 'jo@music.lan:4533');
  const req = p.requests[0];
  assert.equal(req.url, 'http://music.lan:4533/rest/ping');
  const q = new URLSearchParams(req.data);
  assert.equal(q.get('u'), 'jo');
  assert.equal(q.get('t'), md5('hunter2-secret' + q.get('s')));
  assert.ok(!req.data.includes('hunter2'), 'the password itself is never sent');
  await new Promise(r => setTimeout(r));
  const kept = p.kept.get('file:navidrome.json');
  assert.ok(kept, 'the login is kept (in the keystore)');
  assert.ok(!kept.includes('hunter2'), 'the password itself is never kept');
});

test('Navidrome (real navidrome-main.js): a wrong password says so, and nothing is kept', async () => {
  const p = page({ http: () => ({ status: 200, data: JSON.stringify({ 'subsonic-response': { status: 'failed', error: { code: 40 } } }) }) }).load('android-node.js');
  await assert.rejects(p.window.desktop.ndapi('setLogin', ['music.lan:4533', 'jo', 'nope']), /Wrong user name or password/);
  assert.equal(p.kept.has('file:navidrome.json'), false);
});

test('Navidrome (real navidrome-main.js): a song plays from the home server through the relay', async () => {
  const p = page({ http: req => req.url.endsWith('/getSong') ? subsonic({ song: { id: 's1', title: 'Blue', artist: 'Mo', duration: 200, coverArt: 'c1' } }) : subsonic() }).load('android-node.js');
  await p.window.desktop.ndapi('setLogin', ['http://music.lan:4533', 'jo', 'pw']);
  const s = await p.window.desktop.ndapi('stream', ['s1']);
  assert.ok(s.url.startsWith(p.RELAY), 'plain http: through the relay');
  const real = new URL(decodeURIComponent(s.url.slice(p.RELAY.length)));
  assert.equal(real.origin + real.pathname, 'http://music.lan:4533/rest/stream');
  assert.equal(real.searchParams.get('id'), 's1');
});

test('Navidrome (real navidrome-main.js): signed in again after the app restarts (the kept login)', async () => {
  const first = page({ http: () => subsonic() }).load('android-node.js');
  await first.window.desktop.ndapi('setLogin', ['http://music.lan:4533', 'jo', 'pw']);
  await new Promise(r => setTimeout(r));
  const again = page({ http: () => subsonic() }).load('android-node.js');
  for (const [k, v] of first.kept) again.kept.set(k, v);
  assert.equal(await again.window.desktop.ndapi('signedIn', []), true);
  assert.equal((await again.window.desktop.ndapi('account', [])).name, 'jo');
});

// ---------------------------------------------------------------- Radio's song on air (the real radio-main.js)

// Radio Browser's API, as much as stream() asks: the station's click address and its details
function radioBrowser(station) {
  return req => {
    const u = req.url;
    if (u.includes('/json/url/')) return { status: 200, data: JSON.stringify({ ok: true, url: station.url, name: station.name }) };
    if (u.includes('/json/stations/byuuid')) return { status: 200, data: JSON.stringify([{ stationuuid: 'st-1', name: station.name, url_resolved: station.url, hls: station.hls ? 1 : 0, country: 'NL' }]) };
    return { status: 200, data: '[]' };
  };
}

test('Radio (real radio-main.js): the song on air, read in Java from the station\'s own stream', async () => {
  const p = page({ http: radioBrowser({ name: 'Jazz FM', url: 'http://ice.test/jazz.mp3' }), native: { icyTitle: ({ url }) => ({ title: url === 'http://ice.test/jazz.mp3' ? 'Nina Simone - Feeling Good' : '' }) } }).load('android-node.js');
  await p.window.desktop.rbapi('stream', ['st-1']);
  assert.equal(JSON.stringify(await p.window.desktop.rbapi('nowPlaying', ['st-1'])), '{"artist":"Nina Simone","title":"Feeling Good"}');
  assert.equal(p.called('icyTitle')[0].url, 'http://ice.test/jazz.mp3', 'the station\'s own address, not the relay\'s');
});

test('Radio: the station\'s own name, an ad, or nothing in its stream is no song', async () => {
  for (const title of ['Jazz FM - Smooth jazz all day', 'ADVERT', '']) {
    const p = page({ http: radioBrowser({ name: 'Jazz FM', url: 'http://ice.test/a.mp3' }), native: { icyTitle: () => ({ title }) } }).load('android-node.js');
    await p.window.desktop.rbapi('stream', ['st-1']);
    assert.equal(await p.window.desktop.rbapi('nowPlaying', ['st-1']), null, JSON.stringify(title));
  }
});

test('Radio: an HLS station, or one not being played, has no song to read', async () => {
  const p = page({ http: radioBrowser({ name: 'BBC', url: 'https://hls.test/live.m3u8', hls: true }), native: { icyTitle: () => ({ title: 'x - y' }) } }).load('android-node.js');
  await p.window.desktop.rbapi('stream', ['st-1']);
  assert.equal(await p.window.desktop.rbapi('nowPlaying', ['st-1']), null);
  assert.equal(await p.window.desktop.rbapi('nowPlaying', ['never-played']), null);
  assert.equal(p.called('icyTitle').length, 0);
});

test('Radio: the stream is read at most every 15 s', async () => {
  const p = page({ http: radioBrowser({ name: 'X', url: 'http://ice.test/a.mp3' }), native: { icyTitle: () => ({ title: 'A - B' }) } }).load('android-node.js');
  await p.window.desktop.rbapi('stream', ['st-1']);
  await p.window.desktop.rbapi('nowPlaying', ['st-1']);
  await p.window.desktop.rbapi('nowPlaying', ['st-1']);
  assert.equal(p.called('icyTitle').length, 1);
});

// ---------------------------------------------------------------- TuneIn (the real tunein-main.js)

// TuneIn's OPML API, as much as the tests ask: a station's stream (Tune.ashx), its details
// (Describe.ashx), a search; anything else: nothing
function tuneIn({ url = 'http://ice.test/jazz.mp3', hls = false } = {}) {
  const json = body => ({ status: 200, data: JSON.stringify({ head: { status: '200' }, body }) });
  return req => {
    const u = new URL(req.url);
    if (u.pathname === '/Tune.ashx') return json([{ element: 'audio', url, media_type: hls ? 'hls' : 'mp3', reliability: 99, bitrate: 128 }]);
    if (u.pathname === '/Describe.ashx') return json([{ guide_id: u.searchParams.get('id'), name: 'Jazz FM', logo: 'http://cdn-profiles.tunein.com/s1/logo.png' }]);
    if (u.pathname === '/Search.ashx') return json([{ type: 'audio', guide_id: 's1', text: 'Jazz FM', subtext: 'Smooth', image: 'http://cdn-profiles.tunein.com/s1/logo.png' }]);
    return { status: 404, data: '' };
  };
}

test('TuneIn (real tunein-main.js): a station plays through the relay; the song on air from its own stream', async () => {
  const p = page({ http: tuneIn(), native: { icyTitle: ({ url }) => ({ title: url === 'http://ice.test/jazz.mp3' ? 'Nina Simone - Feeling Good' : '' }) } }).load('android-node.js');
  const s = await p.window.desktop.tiapi('stream', ['s1']);
  assert.equal(s.url, p.RELAY + encodeURIComponent('http://ice.test/jazz.mp3'));
  assert.equal(s.track.title, 'Jazz FM');
  assert.equal(s.track.live, true);
  assert.equal(s.track.img, 'https://cdn-profiles.tunein.com/s1/logo.png', 'TuneIn\'s logos are asked over https');
  const on = await p.window.desktop.tiapi('nowPlaying', ['s1']);
  assert.equal(on.artist, 'Nina Simone');
  assert.equal(on.title, 'Feeling Good');
  assert.equal(p.called('icyTitle')[0].url, 'http://ice.test/jazz.mp3', 'the station\'s own address, not the relay\'s');
});

test('TuneIn: an HLS station\'s playlist stays as it is (hls.js asks the relay for each piece)', async () => {
  const p = page({ http: tuneIn({ url: 'https://hls.test/live.m3u8', hls: true }) }).load('android-node.js');
  const s = await p.window.desktop.tiapi('stream', ['s1']);
  assert.equal(s.url, 'https://hls.test/live.m3u8');
  assert.equal(s.hls, true);
});

test('TuneIn: search, and Favorites kept in the keystore for the next start', async () => {
  const first = page({ http: tuneIn() }).load('android-node.js');
  const found = await first.window.desktop.tiapi('findPage', ['jazz', '']);
  assert.equal(found.items[0].videoId, 's1');
  await first.window.desktop.tiapi('like', [['s1']]);
  await new Promise(r => setTimeout(r));
  assert.ok(first.kept.has('file:tunein.json'));
  const again = page({ http: tuneIn() }).load('android-node.js');
  for (const [k, v] of first.kept) again.kept.set(k, v);
  const liked = await again.window.desktop.tiapi('liked', []);
  assert.equal(liked.length, 1);
  assert.equal(liked[0].title, 'Jazz FM');
});
