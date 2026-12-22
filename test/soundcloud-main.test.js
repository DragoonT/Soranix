// SoundCloud (soundcloud-main.js) against a pretend key keeper and a pretend SoundCloud.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs'), os = require('os'), path = require('path'), crypto = require('crypto');
const { create, tokenFile, song, card, reorder } = require('../soundcloud-main.js');

const KEEPER = 'https://soranix-soundcloud.soranixamp.workers.dev', API = 'https://api.soundcloud.com';
const reply = (body, status = 200, headers = {}) => new Response(status === 204 ? null : typeof body === 'string' ? body : JSON.stringify(body), { status, headers });
const track = (n, more = {}) => ({ kind: 'track', urn: 'soundcloud:tracks:' + n, title: 'Song ' + n, duration: 1000, access: 'playable', permalink_url: `https://soundcloud.com/ann/song-${n}?utm=x`, user: { username: 'Ann' }, ...more });
function world({ login = null, answer }) {
  const w = { calls: [], saved: login, told: [], opened: '', t: 1e12, listening: 0 };
  w.sc = create({
    http: async (url, opt = {}) => {
      const u = new URL(url), c = { method: opt.method || 'GET', url, at: u.origin === KEEPER ? 'keeper' : u.origin === API ? 'api' : 'other', path: decodeURIComponent(u.pathname), q: Object.fromEntries(u.searchParams), auth: opt.headers?.authorization || '', body: opt.body ? JSON.parse(opt.body) : null };
      assert.equal(opt.redirect, 'manual'); assert.notEqual(c.at, 'other', 'only the keeper and the API are asked');
      if (c.at === 'keeper') assert.equal(c.auth, '', 'a token never goes to the keeper as a login');
      w.calls.push(c); return answer(c, w);
    },
    store: { load: () => login, save: t => { w.saved = { ...t }; }, clear: () => { w.saved = null; } },
    openPage: async url => { w.opened = url; }, tell: m => w.told.push(m), listen: () => w.listening++, unlisten: () => w.listening--, now: () => w.t,
  });
  w.FN = w.sc.FN; return w;
}
const ME = () => ({ access: 'TOK1', refresh: 'REF1', until: 1e12 + 3600e3 });

test('shapes: songs, previews, blocked songs, people and playlists', () => {
  const s = song(track(5, { artwork_url: 'https://i1.sndcdn.com/a-large.jpg' }));
  assert.deepEqual([s.videoId, s.url, s.type, s.artists[0], s.uploader, s.imgLarge], ['5', '/ann/song-5', '', 'Ann', 'Ann', 'https://i1.sndcdn.com/a-t500x500.jpg']);
  assert.equal(song(track(5, { access: 'preview' })).type, 'SNIP');
  assert.equal(song(track(5, { access: 'blocked' })), null);
  const label = song(track(5, { metadata_artist: 'Real Artist' })); assert.deepEqual([label.artists, label.uploader], [['Real Artist'], 'Ann']);
  const p = card({ kind: 'playlist', urn: 'soundcloud:playlists:9', title: 'P', permalink_url: 'https://soundcloud.com/ann/sets/p', track_count: 3, user: { urn: 'soundcloud:users:1', username: 'Ann' } });
  assert.deepEqual([p.type, p.id, p.num, p.ownerId, p.link], ['playlist', '/ann/sets/p', '9', '1', 'https://soundcloud.com/ann/sets/p']);
  assert.equal(card({ kind: 'user', urn: 'soundcloud:users:1', username: 'Ann', permalink_url: 'https://soundcloud.com/ann' }).type, 'artist');
  assert.equal(card({ kind: 'playlist', urn: 'soundcloud:playlists:9', title: 'x', permalink_url: 'javascript:alert(1)' }), null);
});

test('signed out: everything goes through the keeper, and the same question is asked once', async () => {
  const w = world({ answer: c => reply({ collection: [track(1)], more: c.body.offset === 0 }) });
  const [a, b] = await Promise.all([w.FN.findPage('lofi', 'songs'), w.FN.findPage('lofi', '')]);
  assert.deepEqual([a.items.length, a.next, b.next, w.calls.length, w.calls[0].at], [1, '50', '50', 1, 'keeper']);
  assert.equal((await w.FN.findPage('lofi', 'songs', a.next)).next, null);
  await w.FN.findPage('lofi', 'songs'); assert.equal(w.calls.length, 2);
  await assert.rejects(w.FN.like(['1']), /Sign in/); await assert.rejects(w.FN.playlists(), /Sign in/); assert.equal(w.calls.length, 2);
});

test('told to wait: nothing more of that kind is asked until then', async () => {
  const w = world({ answer: c => (c.body.what === 'play' ? reply({ error: 'busy' }, 429, { 'retry-after': '600' }) : reply(track(c.body.id))) });
  await assert.rejects(w.FN.stream('1'), /try again in 10 minutes/);
  const n = w.calls.length; await assert.rejects(w.FN.stream('1'), /wait/); assert.equal(w.calls.length, n);
  await w.FN.trackLink('2'); assert.equal(w.calls.length, n + 1, 'other questions still work');
  w.t += 601e3; await assert.rejects(w.FN.stream('1'), /wait/); assert.equal(w.calls.length, n + 2);
});

test('a song plays: its address or its list; previews are skipped', async () => {
  const w = world({ answer: c => (c.body.what === 'play' ? reply(c.body.id === '1' ? { type: 'hls_mp3_128', url: 'https://cf-hls-media.sndcdn.com/x.m3u8' } : { type: 'hls_aac_160', list: '#EXTM3U' }) : reply(track(c.body.id, { access: c.body.id === '3' ? 'preview' : 'playable' }))) });
  const a = await w.FN.stream('1'); assert.deepEqual([a.hls, a.js, a.url.slice(0, 8), a.track.title], [true, true, 'https://', 'Song 1']);   // (js: never the browser's own HLS, which can't play the MP3 lists)
  const b = await w.FN.stream('2'); assert.deepEqual([b.list, /mp4a/.test(b.mime)], ['#EXTM3U', true]);
  await assert.rejects(w.FN.stream('3'), /Go\+/); assert.ok(!w.calls.some(c => c.body.what === 'play' && c.body.id === '3'), 'a preview costs no play');
});

test('signed in: SoundCloud is asked directly, and the stream token only goes to its API', async () => {
  const w = world({ login: ME(), answer: c => (c.path.endsWith('/streams') ? reply({ hls_mp3_128_url: 'https://evil.example/x', http_mp3_128_url: API + '/tracks/1/http' }) : c.path === '/tracks/1/http' ? reply('', 302, { location: 'https://cf-media.sndcdn.com/a.mp3' }) : reply(track(1))) });
  const s = await w.FN.stream('1');
  assert.deepEqual([s.url, s.hls], ['https://cf-media.sndcdn.com/a.mp3', false]);
  assert.ok(w.calls.every(c => c.at === 'api' && c.auth === 'OAuth TOK1'));
});

test('the token is renewed once for many questions, and the new pair is saved', async () => {
  const w = world({ login: { ...ME(), until: 0 }, answer: async c => {
    if (c.path === '/refresh') { await new Promise(r => setTimeout(r, 5)); return reply({ access_token: 'TOK2', refresh_token: 'REF2', expires_in: 3600 }); }
    return reply(c.path === '/me' ? { username: 'Bo', permalink: 'bo' } : { collection: [track(1)] });
  } });
  const [a, l, f] = await Promise.all([w.FN.account(), w.FN.liked(), w.FN.find('x', 'songs')]);
  assert.deepEqual([a.handle, l.length, f.length], ['@bo', 1, 1]);
  assert.deepEqual(w.calls.filter(c => c.path === '/refresh').map(c => c.body), [{ refresh_token: 'REF1' }]);
  assert.ok(w.calls.filter(c => c.at === 'api').every(c => c.auth === 'OAuth TOK2')); assert.equal(w.saved.refresh, 'REF2');
});

test('a renewal that fails: no internet keeps you signed in, a refusal signs you out', async () => {
  let how = 'down';
  const w = world({ login: { ...ME(), until: 0 }, answer: () => { if (how === 'down') throw new Error('no net'); return reply({ error: 'refused' }, 401); } });
  await assert.rejects(w.FN.liked(), /Could not connect/); assert.equal(await w.FN.signedIn(), true);
  how = 'no'; await assert.rejects(w.FN.liked(), /ran out/); assert.equal(await w.FN.signedIn(), false);
  assert.equal(w.saved, null); assert.deepEqual(w.told, [{ type: 'sc-out' }]);
});

test('signing in: PKCE, the right state, once', async () => {
  const w = world({ answer: c => (c.path === '/client' ? reply({ client_id: 'CID' }) : c.path === '/login' ? reply({ access_token: 'A', refresh_token: 'R', expires_in: 3600 }) : reply({ username: 'Bo', permalink: 'bo' })) });
  assert.equal(await w.sc.onLink('soranix://soundcloud/callback?code=x&state='), false, 'no sign-in is waiting');
  await w.FN.signin();
  const u = new URL(w.opened), q = u.searchParams; assert.equal(u.origin + u.pathname, 'https://secure.soundcloud.com/authorize');
  assert.deepEqual([q.get('client_id'), q.get('redirect_uri'), q.get('code_challenge_method'), w.listening], ['CID', 'soranix://soundcloud/callback', 'S256', 1]);
  for (const bad of ['soranix://soundcloud/callback?code=x&state=wrong', 'soranix://other/callback?code=x&state=' + q.get('state'), 'https://soundcloud/callback?code=x&state=' + q.get('state'), 'nonsense']) assert.equal(await w.sc.onLink(bad), false);
  assert.ok(!w.calls.some(c => c.path === '/login'));
  const back = 'soranix://soundcloud/callback?code=CODE&state=' + q.get('state');
  assert.equal(await w.sc.onLink(back), true);
  const sent = w.calls.find(c => c.path === '/login').body;
  assert.equal(crypto.createHash('sha256').update(sent.code_verifier).digest('base64url'), q.get('code_challenge')); assert.equal(sent.code, 'CODE');
  assert.deepEqual([w.told.at(-1), w.saved.access, w.listening], [{ type: 'sc-login', account: { name: 'Bo', handle: '@bo' } }, 'A', 0]);
  assert.equal(await w.sc.onLink(back), false, 'the same link again does nothing');
  await w.FN.signin(); w.t += 11 * 60e3; assert.equal(await w.sc.onLink('soranix://soundcloud/callback?code=C&state=' + new URL(w.opened).searchParams.get('state')), false, 'too late');
});

test('logging out takes the access away at SoundCloud, and the token goes either way', async () => {
  for (const status of [204, 500]) {
    const w = world({ login: ME(), answer: () => reply({}, status) });
    assert.equal(await w.FN.logout(), status === 204); assert.deepEqual([w.calls[0].method, w.calls[0].path, w.saved, await w.FN.signedIn()], ['POST', '/disconnect', null, false]);
  }
});

const playlistWorld = (tracks, count = tracks.length) => world({ login: ME(), answer: c => {
  if (c.path === '/me') return reply({ urn: 'soundcloud:users:1' });
  if (c.path === '/playlists/soundcloud:playlists:9/tracks') return reply({ collection: tracks, next_href: null });
  return reply({ urn: 'soundcloud:playlists:9', kind: 'playlist', title: 'P', track_count: count, permalink_url: 'https://soundcloud.com/ann/sets/p', user: { urn: 'soundcloud:users:1' } });
} });
test('changing a playlist keeps every song, blocked ones too, or changes nothing', async () => {
  const w = playlistWorld([track(1), track(2, { access: 'blocked' }), track(3)]);
  await w.FN.addToPlaylist('9', ['3', '4']);
  const put = w.calls.find(c => c.method === 'PUT'); assert.deepEqual(put.body.playlist.tracks.map(t => t.urn.split(':')[2]), ['1', '2', '3', '4']);
  assert.ok(w.calls.some(c => c.q.access === 'playable,preview,blocked'));
  const short = playlistWorld([track(1)], 5); await assert.rejects(short.FN.removeFromPlaylist('9', ['1']), /nothing was changed/); assert.ok(!short.calls.some(c => c.method === 'PUT'));
});
test('someone else\'s playlist can\'t be changed or deleted', async () => {
  const w = world({ login: ME(), answer: c => reply(c.path === '/me' ? { urn: 'soundcloud:users:2' } : { urn: 'soundcloud:playlists:9', user: { urn: 'soundcloud:users:1' } }) });
  await assert.rejects(w.FN.deletePlaylist('9'), /isn't your playlist/); assert.ok(w.calls.every(c => c.method === 'GET'));
});
test('moving songs', () => {
  const l = ['1', '2', '3', '4'];
  assert.deepEqual([reorder(l, ['3'], 'up'), reorder(l, ['1'], 'down'), reorder(l, ['3', '4'], 'top'), reorder(l, ['1'], 'bottom'), reorder(l, ['4'], { before: '2' }), reorder(l, ['1'], { before: null })].map(x => x.join('')), ['1324', '2134', '3412', '2341', '1423', '2341']);
  assert.throws(() => reorder(l, ['1'], 'sideways'));
});
test('likes and comments use the official calls', async () => {
  const w = world({ login: ME(), answer: c => reply(c.path === '/me' ? { username: 'Bo' } : {}) });
  await w.FN.like(['7']); await w.FN.unlike(['7']); await w.FN.likePlaylist('/ann/sets/p', true, '9'); await w.FN.postComment('7', ' hi ', 1234.6);
  assert.deepEqual(w.calls.filter(c => c.path !== '/me').map(c => c.method + ' ' + c.path), ['POST /likes/tracks/soundcloud:tracks:7', 'DELETE /likes/tracks/soundcloud:tracks:7', 'POST /likes/playlists/soundcloud:playlists:9', 'POST /tracks/soundcloud:tracks:7/comments']);
  assert.deepEqual(w.calls.find(c => /comments/.test(c.path)).body, { comment: { body: 'hi', timestamp: 1235 } });
  await assert.rejects(w.FN.like(['7/../../me']), /could not find/);
});
test('is it liked: from the list, the song itself or your own change, with few questions', async () => {
  let list = [track(1), track(2)];
  const w = world({ login: ME(), answer: c => reply(c.path === '/me/likes/tracks' ? { collection: list } : c.path === '/tracks' ? { collection: [track(8, { user_favorite: true })] } : c.path.startsWith('/tracks/') ? track(9, { user_favorite: true }) : {}) });
  const looks = () => w.calls.filter(c => c.path === '/me/likes/tracks').length, is = (...ids) => w.FN.isLiked(ids);
  assert.deepEqual([await is('1'), await is('3'), await is('1', '2'), await is('1', '3'), looks()], [true, false, true, false, 1]);
  await w.FN.like(['3']); await w.FN.unlike(['1']);
  assert.deepEqual([await is('3'), await is('1'), await is('4'), looks()], [true, false, false, 1], 'your own changes need no new look');
  await w.FN.find('x', 'songs'); assert.deepEqual([await is('8'), looks()], [true, 1]);
  await w.FN.logout(); await assert.rejects(is('3'), /Sign in/);
  // more likes than the list shows
  list = Array.from({ length: 200 }, (_, i) => track(100 + i));
  const big = world({ login: ME(), answer: c => reply(c.path === '/me/likes/tracks' ? { collection: list } : track(9, { user_favorite: true })) });
  assert.equal(await big.FN.isLiked(['9']), true);
});
test('Discover asks for one section only', async () => {
  const w = world({ answer: () => reply({ collection: [track(1)] }) }), h = await w.FN.home();
  assert.deepEqual([w.calls.length, h[0].items.length, h[0].lazy, h[1].items.length, h[1].lazy], [1, 1, false, 0, true]);
  assert.equal((await w.FN.section(h[1].key)).length, 1); await assert.rejects(w.FN.section('genre:made up'));
});
test('links: only soundcloud.com', async () => {
  const w = world({ answer: c => reply(c.body.what === 'link' ? { kind: 'track', id: '5' } : track(5)) });
  assert.equal((await w.FN.link('https://soundcloud.com/ann/song-5?si=abc')).songs[0].videoId, '5'); assert.equal(w.calls[0].body.url, 'https://soundcloud.com/ann/song-5');
  for (const bad of ['http://soundcloud.com/a/b', 'https://soundcloud.com.evil.example/a', 'x']) await assert.rejects(w.FN.link(bad), /not a SoundCloud link/);
});
test('the token file is encrypted, or not written at all', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sx-sc-')), f = path.join(dir, 'soundcloud.json'), flip = b => Buffer.from(b).map(x => x ^ 90);
  const safe = on => ({ isEncryptionAvailable: () => on, encryptString: s => flip(s), decryptString: b => flip(b).toString() });
  try {
    tokenFile(f, safe(false)).save(ME()); assert.ok(!fs.existsSync(f));
    tokenFile(f, { ...safe(true), getSelectedStorageBackend: () => 'basic_text' }).save(ME()); assert.ok(!fs.existsSync(f));
    const s = tokenFile(f, safe(true)); s.save(ME()); assert.ok(!/TOK1|REF1/.test(fs.readFileSync(f, 'utf8'))); assert.deepEqual(s.load(), ME());
    s.clear(); assert.equal(s.load(), null);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});
