// pandora-core.js (Pandora, shared by the desktop and Android) through pandora-main.js (the
// desktop's part: the web request, the Blowfish and the login kept with the keyring). Pandora is
// a stand-in (fetch); Node has no Blowfish (Electron's BoringSSL does), so its cipher is a
// stand-in too (each byte XOR the key's first byte); the keyring is a stand-in (safeStorage).
//   npm test
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');

// the keyring: text "locked" as base64 of its reverse
let canLock = true;
const safeStorage = {
  isEncryptionAvailable: () => { if (canLock === 'throws') throw new Error('no keyring'); return canLock; },
  encryptString: s => Buffer.from([...s].reverse().join('')),
  decryptString: b => [...b.toString()].reverse().join(''),
};
const Module = require('module');
const realLoad = Module._load;
Module._load = function (req, ...rest) { return req === 'electron' ? { safeStorage } : realLoad.call(this, req, ...rest); };

// Blowfish stand-in: XOR with the key's first byte (its own inverse, block by block as the real one)
const realCipher = crypto.createCipheriv, realDecipher = crypto.createDecipheriv;
const xorCipher = (alg, key, iv) => {
  assert.equal(alg, 'bf-cbc');
  assert.equal(iv.length, 8);
  let out = [];
  return {
    setAutoPadding: v => assert.equal(v, false),
    update: b => { assert.equal(b.length, 8, 'one block at a time'); out = [...b].map(x => x ^ key[0]); return Buffer.from(out); },
    final: () => Buffer.alloc(0),
  };
};
crypto.createCipheriv = xorCipher;
crypto.createDecipheriv = xorCipher;
test.after(() => { crypto.createCipheriv = realCipher; crypto.createDecipheriv = realDecipher; });

const { register } = require('../pandora-main.js');
const ENC = '6#26FRL$ZWD'.charCodeAt(0), DEC = 'R=U!LH$O2B#'.charCodeAt(0);
const xor = (bytes, k) => Buffer.from([...bytes].map(x => x ^ k));
const realFetch = globalThis.fetch;
test.afterEach(() => { globalThis.fetch = realFetch; canLock = true; });

// a Pandora stand-in: handlers by method name, each (body, query) -> result | { error: code } |
// { raw: answer }; the asked calls are kept (method, query, body: decrypted when it was)
function pandora(handlers = {}) {
  const asked = [];
  const base = {
    'auth.partnerLogin': () => {
      // its clock: encrypted with the decrypt key: 4 bytes of noise, the seconds, zero padding
      const t = Buffer.alloc(16);
      Buffer.from('nois' + String(Math.floor(Date.now() / 1000) - 100)).copy(t);
      return { partnerId: 'P1', partnerAuthToken: 'PT', syncTime: xor(t, DEC).toString('hex') };
    },
    'auth.userLogin': b => (b.password === 'right' ? { userId: 'U1', userAuthToken: 'UT' } : { error: 1002 }),
  };
  globalThis.fetch = async (url, opts) => {
    const u = new URL(url);
    assert.equal(u.origin + u.pathname, 'https://tuner.pandora.com/services/json/');
    assert.equal(opts.method, 'POST');
    const method = u.searchParams.get('method');
    let body;
    try { body = JSON.parse(opts.body); }
    catch { body = JSON.parse(xor(Buffer.from(opts.body, 'hex'), ENC).toString().replace(/\0+$/, '')); }
    asked.push({ method, query: Object.fromEntries(u.searchParams), body });
    const h = handlers[method] || base[method];
    if (!h) return { status: 200, json: async () => ({ stat: 'fail', code: 0, message: 'no such method ' + method }) };
    const r = await h(body, Object.fromEntries(u.searchParams));
    if (r instanceof Error) throw r;
    if (r?.raw !== undefined) return { status: 500, json: async () => { if (r.raw === null) throw new SyntaxError('html'); return r.raw; } };
    if (r?.error !== undefined) return { status: 200, json: async () => ({ stat: 'fail', code: r.error }) };
    return { status: 200, json: async () => ({ stat: 'ok', result: r }) };
  };
  return asked;
}

function pd(opts) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'soranix-pandora-'));
  let handler;
  register({ handle: (name, fn) => { if (name === 'pdapi') handler = fn; } }, { getPath: () => dir }, opts);
  return Object.assign((fn, ...args) => handler(null, fn, args), { dir, file: path.join(dir, 'pandora.json') });
}
const signedIn = async (opts) => { const p = pd(opts); await p('setLogin', 'jo@x.test', 'right'); return p; };

const STATIONS = [
  { stationToken: 11, stationName: 'Rock Radio', artUrl: 'https://art/rock.jpg', genre: ['Rock'] },
  { stationToken: 10, stationName: 'QuickMix', isQuickMix: true },
  { stationToken: 12, stationName: 'Country Radio', genre: ['Country'] },
];
const song = (n, more = {}) => ({ trackToken: 't' + n, songName: 'Song ' + n, artistName: 'Artist', albumName: 'Album', trackLength: 200,
  albumArtUrl: 'https://art/' + n, songRating: 0, audioUrlMap: { highQuality: { audioUrl: 'https://p-cdn/' + n, bitrate: '192' } }, ...more });

test('signing in: checked with Pandora (partner, then you, encrypted with its clock), kept locked', async () => {
  const asked = pandora();
  const p = pd();
  assert.equal(await p('signedIn'), false);
  assert.equal(await p('account'), null);
  assert.deepEqual(await p('setLogin', ' jo@x.test ', 'right'), { name: 'jo@x.test', handle: 'jo@x.test', kept: true });
  assert.deepEqual(asked.map(a => a.method), ['auth.partnerLogin', 'auth.userLogin']);
  const user = asked[1];
  assert.equal(user.query.partner_id, 'P1');
  assert.equal(user.body.username, 'jo@x.test');
  assert.ok(Math.abs(user.body.syncTime - (Math.floor(Date.now() / 1000) - 100)) <= 2, 'Pandora\'s clock, not ours');
  const kept = JSON.parse(fs.readFileSync(p.file, 'utf8'));
  assert.equal(kept.locked, true);
  assert.ok(!fs.readFileSync(p.file, 'utf8').includes('right'), 'the password is never kept in the clear');
  assert.equal(await p('signedIn'), true);
  assert.deepEqual(await p('account'), { name: 'jo@x.test', handle: 'jo@x.test' });
  // a new start reads it back from the keyring
  const p2 = pd(); fs.copyFileSync(p.file, p2.file);
  assert.deepEqual(await p2('account'), { name: 'jo@x.test', handle: 'jo@x.test' });
  assert.equal(await p2('ping'), true);
  assert.equal(await p2('logout'), true);
  assert.equal(fs.existsSync(p2.file), false);
  assert.equal(await p2('signedIn'), false);
});

test('signing in: a wrong password, a missing one, no keyring', async () => {
  pandora();
  const p = pd();
  await assert.rejects(p('setLogin', 'jo@x.test', 'wrong'), /Wrong e-mail or password/);
  assert.equal(fs.existsSync(p.file), false, 'nothing kept when Pandora says no');
  await assert.rejects(p('setLogin', '', 'x'), /e-mail and password/);
  await assert.rejects(p('ping'), /Sign in to Pandora first/);
  canLock = 'throws';
  assert.equal((await p('setLogin', 'jo@x.test', 'right')).kept, false);
  assert.equal(fs.existsSync(p.file), false, 'kept in memory only');
  assert.equal(await p('signedIn'), true);
  canLock = true;
  fs.writeFileSync(p.file, JSON.stringify({ locked: false }));
  assert.equal(await pd()('signedIn'), false, 'an unlocked file is not read');
});

test('Pandora\'s errors: its own words for the known ones; no connection; not an API answer', async () => {
  const p = await (async () => { pandora(); return signedIn(); })();
  pandora({ 'user.getStationList': () => ({ error: 12 }) });
  await assert.rejects(p('playlists'), /only plays in the USA/);
  pandora({ 'user.getStationList': () => ({ raw: { stat: 'fail', message: 'odd' } }) });
  await assert.rejects(p('playlists'), /odd/);
  pandora({ 'user.getStationList': () => ({ raw: { stat: 'fail' } }) });
  await assert.rejects(p('playlists'), /refused this request/);
  pandora({ 'user.getStationList': () => ({ raw: null }) });
  await assert.rejects(p('playlists'), /answered 500, not an API answer/);
  pandora({ 'user.getStationList': () => new TypeError('offline') });
  await assert.rejects(p('playlists'), /Could not reach Pandora/);
  pandora({ 'auth.userLogin': () => ({ error: 1039 }) });
  await assert.rejects(pd()('setLogin', 'a@x.test', 'right'), /too many station requests/);
  await assert.rejects(p('nope'), /unknown Pandora call/);
});

test('an expired login: signed in again once, the call made again', async () => {
  pandora();
  const p = await signedIn();
  let n = 0;
  const asked = pandora({ 'user.getStationList': () => (n++ === 0 ? { error: 1001 } : { stations: STATIONS }) });
  assert.equal((await p('playlists')).length, 3);
  assert.deepEqual(asked.map(a => a.method), ['user.getStationList', 'auth.partnerLogin', 'auth.userLogin', 'user.getStationList']);
  pandora({ 'user.getStationList': () => ({ error: 1001 }) });
  await assert.rejects(p('playlists'), e => e.code === 1001, 'only once');
});

test('stations: Shuffle first; a station\'s songs (no ads), more, Shuffle\'s songs', async () => {
  pandora();
  const p = await signedIn();
  const asked = pandora({
    'user.getStationList': () => ({ stations: STATIONS }),
    'station.getPlaylist': b => ({ items: [song(1), { adToken: 'ad' }, song(2, { audioUrlMap: {} }), song(3, { audioUrlMap: { lowQuality: { audioUrl: 'https://p-cdn/3low' } } })] }),
  });
  const list = await p('playlists');
  assert.deepEqual(list.map(s => [s.id, s.name, s.sub]), [['10', 'QuickMix', 'Shuffle • all your stations'], ['11', 'Rock Radio', 'Station'], ['12', 'Country Radio', 'Station']]);
  assert.equal(list[1].img, 'https://art/rock.jpg');
  const songs = await p('playlist', '11');
  assert.deepEqual(songs.map(t => t.videoId), ['t1', 't3'], 'ads and songs without a link left out');
  assert.deepEqual(songs[0], { kind: 'track', videoId: 't1', url: '', type: '', title: 'Song 1', artists: ['Artist'], album: 'Album', dur: 200000,
    img: 'https://art/1', imgLarge: 'https://art/1', station: '11', rating: 0, kbps: 192 });
  assert.equal(asked.at(-1).body.stationToken, '11');
  assert.equal(asked.at(-1).body.userAuthToken, 'UT');
  await p('more', 12);
  assert.equal(asked.at(-1).body.stationToken, '12');
  await p('liked');
  assert.equal(asked.at(-1).body.stationToken, '10', 'Shuffle');
  pandora({ 'user.getStationList': () => ({ stations: [STATIONS[0]] }) });
  await assert.rejects(p('liked'), /no Shuffle station/);
});

test('a search or genre result: made into your station first', async () => {
  pandora();
  const p = await signedIn();
  const asked = pandora({
    'station.createStation': b => (b.musicToken === 'bad' ? {} : { stationToken: 99 }),
    'station.getPlaylist': () => ({ items: [song(1)] }),
  });
  await p('playlist', 'new:R123');
  assert.deepEqual(asked.map(a => [a.method, a.body.musicToken || a.body.stationToken]), [['station.createStation', 'R123'], ['station.getPlaylist', '99']]);
  await assert.rejects(p('playlist', 'new:bad'), /did not make the station/);
});

test('search: artists, songs and genres to start a station from', async () => {
  pandora();
  const p = await signedIn();
  pandora({ 'music.search': b => ({
    artists: [{ musicToken: 'R1', artistName: 'Gary Allan' }, { artistName: 'no token' }],
    songs: [{ musicToken: 'S1', songName: 'Smoke Rings', artistName: 'Gary Allan' }],
    genreStations: [{ musicToken: 'G1', stationName: 'Today\'s Country' }, { musicToken: 'G2' }],
  }) });
  assert.deepEqual(await p('findPage', 'gary'), { next: null, items: [
    { type: 'playlist', id: 'new:R1', name: 'Gary Allan', sub: 'New station • from the artist' },
    { type: 'playlist', id: 'new:S1', name: 'Smoke Rings - Gary Allan', sub: 'New station • from the song' },
    { type: 'playlist', id: 'new:G1', name: 'Today\'s Country', sub: 'New station • genre' },
  ] });
});

test('Discover: your stations, then your top genres; no genres if Pandora gives none', async () => {
  pandora();
  const p = await signedIn();
  pandora({
    'user.getStationList': () => ({ stations: STATIONS }),
    'station.getGenreStations': () => ({ categories: [
      { categoryName: 'Jazz', stations: [{ stationToken: 'J', stationName: 'Jazz Radio' }] },
      { categoryName: 'Country', stations: [{ stationToken: 'C', stationName: 'New Country' }] },
      { categoryName: 'Rock', stations: [] },
    ] }),
  });
  const shelves = await p('home');
  assert.deepEqual(shelves.map(s => s.title), ['Your stations', 'Country']);
  assert.deepEqual(shelves[0].items.map(i => i.id), ['10', '11', '12']);
  assert.deepEqual(shelves[1].items, [{ type: 'playlist', id: 'new:C', name: 'New Country', sub: 'New station • genre' }]);
  pandora({ 'user.getStationList': () => ({ stations: STATIONS }), 'station.getGenreStations': () => ({ error: 0 }) });
  assert.deepEqual((await p('home')).map(s => s.title), ['Your stations']);
});

test('a song: its link (the page may read its sound first), thumbs, tired, expired links', async (t) => {
  pandora();
  let streams = 0;
  const p = await signedIn({ onStream: () => streams++ });
  const asked = pandora({ 'station.getPlaylist': () => ({ items: [song(1), song(2)] }), 'station.addFeedback': () => ({}), 'user.sleepSong': () => ({}), 'station.deleteStation': () => ({}) });
  await p('playlist', '11');
  const s = await p('stream', 't1');
  assert.equal(s.url, 'https://p-cdn/1');
  assert.equal(s.hls, false);
  assert.equal(streams, 1, 'onStream before the song plays');
  assert.deepEqual(await p('stream', 'unknown'), { expired: true });
  assert.equal(await p('like', ['t1']), true);
  assert.deepEqual(asked.at(-1).body, { ...asked.at(-1).body, stationToken: '11', trackToken: 't1', isPositive: true });
  assert.equal((await p('stream', 't1')).track.rating, 1);
  await p('unlike', ['t2']);
  assert.equal(asked.at(-1).body.isPositive, false);
  await assert.rejects(p('rate', 'other', true), /only rates songs it played/);
  await p('tired', 't1');
  assert.equal(asked.at(-1).method, 'user.sleepSong');
  await p('deleteStation', 11);
  assert.deepEqual([asked.at(-1).method, asked.at(-1).body.stationToken], ['station.deleteStation', '11']);
  // links run out after a few hours: the station to ask for fresh songs
  t.mock.timers.enable({ apis: ['Date'], now: Date.now() + 4 * 3600e3 });
  assert.deepEqual(await p('stream', 't2'), { expired: true, station: '11' });
  assert.deepEqual(await p('stream', 't2'), { expired: true }, 'forgotten');
});

test('only the newest 400 songs\' links are kept', async () => {
  pandora();
  const p = await signedIn();
  let n = 0;
  pandora({ 'station.getPlaylist': () => ({ items: Array.from({ length: 50 }, () => song(n++)) }) });
  for (let i = 0; i < 9; i++) await p('more', '11');
  assert.deepEqual(await p('stream', 't0'), { expired: true });
  assert.equal((await p('stream', 't449')).url, 'https://p-cdn/449');
  assert.equal((await p('stream', 't50')).url, 'https://p-cdn/50');
});

test('calls made while signing in wait for that one sign-in', async () => {
  pandora();
  const p0 = await signedIn();
  const p = pd(); fs.copyFileSync(p0.file, p.file);
  const asked = pandora({ 'user.getStationList': () => ({ stations: STATIONS }) });
  await Promise.all([p('playlists'), p('playlists'), p('ping')]);
  assert.equal(asked.filter(a => a.method === 'auth.userLogin').length, 1);
});
