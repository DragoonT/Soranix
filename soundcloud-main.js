/* Soranix: SoundCloud, the background part. Uses SoundCloud's official API
   (https://developers.soundcloud.com/docs/api).
   The API wants the app's client secret, which can't be in an open-source app. A small server of
   Soranix's (the "key keeper") has it:
     - not signed in: Soranix asks the keeper, which only answers public questions (search, open, play)
     - signed in: Soranix asks SoundCloud itself with your own token; the keeper is only needed to
       finish the sign-in and to renew the token, and doesn't save it
   You sign in on SoundCloud's own page in your own browser (OAuth with PKCE), which comes back to
   Soranix through a soranix:// link. The token is saved encrypted with the system's keyring, or
   not at all (then the sign-in lasts until Soranix closes).
   SoundCloud's rules: nothing from it is kept on disk (answers are remembered only while Soranix is
   open), its songs aren't downloaded, and logging out takes Soranix's access away at SoundCloud too.
   Answers have the same shapes as every other web service's, so the player treats them alike. */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const KEEPER = 'https://soranix-soundcloud.soranixamp.workers.dev';
const API = 'https://api.soundcloud.com', WEB = 'https://soundcloud.com';
const AUTHORIZE = 'https://secure.soundcloud.com/authorize';
const REDIRECT = 'soranix://soundcloud/callback';
const MIN = 60000, SIGN_IN_TIME = 30 * MIN;   // (time enough to make an account first)
const KEEP = { search: 60 * MIN, list: 30 * MIN, song: 6 * 60 * MIN };   // how long an answer is remembered
const GENRES = ['Electronic', 'Hip-hop', 'House', 'Lo-fi', 'Indie', 'Ambient', 'Pop', 'Rock'];
const OPEN = 'playable,preview,blocked';
const STREAMS = ['hls_aac_160_url', 'hls_mp3_128_url', 'http_mp3_128_url'];
const MIME = { hls_aac_160: 'audio/mp4; codecs="mp4a.40.2"', hls_mp3_128: 'audio/mpeg', http_mp3_128: 'audio/mpeg' };
const musicHost = h => /(^|\.)(sndcdn\.com|soundcloud\.cloud)$/.test(h);

/* ------------------------------------------------------------------ shapes */
const numOf = x => (/(\d{1,20})$/.exec(String(x?.urn || x?.id || '')) || [])[1] || '';
const urn = (kind, id) => {
  const n = String(id ?? ''); if (!/^\d{1,20}$/.test(n)) throw new Error('SoundCloud could not find this.');
  return `soundcloud:${kind}s:${n}`;
};
const pathOf = url => { try { const u = new URL(url); return /(^|\.)soundcloud\.com$/.test(u.hostname) ? u.pathname.replace(/\/$/, '') : ''; } catch { return ''; } };
const art = (u, size) => String(u || '').replace(/-(large|t\d+x\d+|crop|original)\.(jpg|png)/, `-${size}.$2`);
const list = j => (Array.isArray(j) ? j : Array.isArray(j?.collection) ? j.collection : []);
// (a song SoundCloud doesn't let apps play at all is left out; a 30-second preview is marked)
function song(a) {
  const id = numOf(a);
  if (!a || !id || (a.kind && a.kind !== 'track') || a.access === 'blocked') return null;
  const user = a.user || {}, cover = a.artwork_url || user.avatar_url || '';
  return { kind: 'track', videoId: id, url: pathOf(a.permalink_url), type: a.access === 'preview' ? 'SNIP' : '',
    title: a.title || '', artists: [a.metadata_artist || user.username || ''].filter(Boolean), uploader: user.username || '',
    album: '', dur: a.duration || 0, img: art(cover, 't67x67'), imgLarge: art(cover, 't500x500') };
}
function card(a, lang = 'en') {
  if (!a) return null;
  if (a.kind === 'track') return song(a);
  const pic = a.artwork_url || a.avatar_url || a.user?.avatar_url, img = art(pic, 't200x200'), imgLarge = art(pic, 't500x500'), id = pathOf(a.permalink_url);
  if (!id) return null;
  if (a.kind === 'user') return { type: 'artist', id, num: numOf(a), name: a.username || a.full_name || '', link: WEB + id,
    sub: [a.city, a.followers_count != null ? `${Number(a.followers_count).toLocaleString(lang)} followers` : ''].filter(Boolean).join(' \u2022 '), img, imgLarge };
  if (a.kind !== 'playlist') return null;
  const album = /album|ep|single|compilation/i.test(a.playlist_type || a.set_type || a.type || ''), year = a.release_year;
  return { type: album ? 'album' : 'playlist', id, num: numOf(a), ownerId: numOf(a.user) || numOf({ urn: a.user_urn }), name: a.title || '', sharing: a.sharing, description: a.description || '', link: WEB + id,
    sub: [album ? 'Album' : 'Playlist', a.user?.username || '', year ? String(year) : a.track_count ? `${a.track_count} songs` : ''].filter(Boolean).join(' \u2022 '), img, imgLarge };
}
/* where: 'up' | 'down' | 'top' | 'bottom' | { before: a song's id, or null for the end }
   (the songs keep their order among themselves) */
function reorder(now, ids, where) {
  const pick = new Set((ids || []).map(String)), order = now.map(String);
  const moved = order.filter(n => pick.has(n)), rest = order.filter(n => !pick.has(n));
  if (where === 'top') return [...moved, ...rest];
  if (where === 'bottom') return [...rest, ...moved];
  if (where === 'up') { for (let i = 1; i < order.length; i++) if (pick.has(order[i]) && !pick.has(order[i - 1])) [order[i - 1], order[i]] = [order[i], order[i - 1]]; return order; }
  if (where === 'down') { for (let i = order.length - 2; i >= 0; i--) if (pick.has(order[i]) && !pick.has(order[i + 1])) [order[i + 1], order[i]] = [order[i], order[i + 1]]; return order; }
  if (!where || typeof where !== 'object') throw new Error('bad move');
  const b = where.before == null ? -1 : rest.indexOf(String(where.before));
  rest.splice(b < 0 ? rest.length : b, 0, ...moved);
  return rest;
}

/* ------------------------------------------------------------------ the questions */
// the same few questions, as the keeper names them and as SoundCloud's API has them
const pageQ = (b, max) => ({ limit: Math.min(max, b.limit || 50), offset: b.offset || 0, linked_partitioning: 'true' });
const DIRECT = {
  'search-tracks': b => ['/tracks', { q: b.q, access: OPEN, ...pageQ(b, 50) }],
  'search-playlists': b => ['/playlists', { q: b.q, show_tracks: 'false', ...pageQ(b, 50) }],
  'search-users': b => ['/users', { q: b.q, ...pageQ(b, 50) }],
  track: b => ['/tracks/' + urn('track', b.id)],
  comments: b => [`/tracks/${urn('track', b.id)}/comments`, pageQ(b, 200)],
  playlist: b => ['/playlists/' + urn('playlist', b.id), { show_tracks: 'false' }],
  'playlist-tracks': b => [`/playlists/${urn('playlist', b.id)}/tracks`, { access: OPEN, ...pageQ(b, 200) }],
  'user-tracks': b => [`/users/${urn('user', b.id)}/tracks`, { access: OPEN, ...pageQ(b, 50) }],
};
const waitText = s => (s < 90 ? `${Math.max(1, Math.round(s))} seconds` : s < 5400 ? `${Math.round(s / 60)} minutes` : `${Math.round(s / 3600)} hours`);

/* store: { load() -> token or null, save(token), clear() }; openPage(url): the person's browser;
   tell(message): to the player's page; http: fetch (another one in the tests) */
function create({ http = fetch, store, openPage, tell = () => {}, listen = () => {}, unlisten = () => {}, now = Date.now, lang = 'en' }) {
  let me = store.load(), meId = '', gen = 0, renewing = null, pending = null, clientId = '';
  const kept = new Map(), asking = new Map(), rest = new Map(), nums = new Map(), songs = new Map();
  // which songs you like: what SoundCloud says on a song, your Likes list, and what you changed since
  const said = new Map(); let likes = null;   // likes: { at, ids, whole }
  const forget = (test = () => true) => { for (const k of [...kept.keys()]) if (test(k)) kept.delete(k); };
  const noLogin = () => { me = null; meId = ''; gen++; kept.clear(); asking.clear(); said.clear(); likes = null; store.clear(); };
  const remember = a => { const c = card(a, lang); if (c?.num) nums.set(c.id, c.num); return c; };
  const tune = a => { const s = song(a); if (s && me && a.user_favorite === true && !said.has(s.videoId)) said.set(s.videoId, true); if (s) { songs.delete(s.videoId); songs.set(s.videoId, s); if (songs.size > 5000) songs.delete(songs.keys().next().value); } return s; };

  async function send(url, opt) {
    try { return await http(url, { redirect: 'manual', signal: AbortSignal.timeout(20000), ...opt }); }
    catch { throw new Error('Could not connect to SoundCloud. Please retry.'); }
  }
  // told to wait: nothing more of that kind is asked until then
  function mayAsk(key) {
    const until = rest.get(key) || 0;
    if (until > now()) throw new Error(`SoundCloud asks to wait: try again in ${waitText((until - now()) / 1000)}.`);
  }
  function askedToWait(key, r) {
    const s = Math.min(86400, Math.max(1, parseInt(r.headers.get('retry-after'), 10) || 60));
    rest.set(key, now() + s * 1000); mayAsk(key);
  }
  async function keeper(where, body, kind) {
    const key = 'keeper:' + kind; mayAsk(key);
    const r = await send(KEEPER + where, body ? { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) } : {});
    let j = null; try { j = await r.json(); } catch {}
    if (r.status === 200 && j) return j;
    if (r.status === 503 && j?.error === 'off') throw new Error('SoundCloud is switched off in Soranix for now. Try again later.');
    if (r.status === 429 || r.status === 503) askedToWait(key, r);
    if (r.status === 404) throw Object.assign(new Error(kind === 'play' ? 'SoundCloud gave no stream for this song' : 'SoundCloud could not find this.'), { status: 404 });
    if (r.status === 401) throw Object.assign(new Error('SoundCloud did not accept the sign-in.'), { status: 401 });
    throw new Error('SoundCloud is not answering right now. Try again later.');
  }

  /* your own token. A renewal key works once, so only one renewal runs at a time and the new pair
     is saved before it's used */
  const keepToken = t => {
    if (!t?.access_token || !t.refresh_token) throw new Error('SoundCloud did not accept the sign-in.');
    me = { access: t.access_token, refresh: t.refresh_token, until: now() + (Number(t.expires_in) || 3600) * 1000 };
    store.save(me);
  };
  function renew() {
    return renewing ||= (async () => {
      const g = gen;
      try {
        const t = await keeper('/refresh', { refresh_token: me.refresh }, 'sign');
        if (g === gen) keepToken(t);
      } catch (e) {
        if (e.status !== 401) throw e;   // (no internet, or busy: you stay signed in)
        if (g === gen) { noLogin(); tell({ type: 'sc-out' }); }
        throw new Error('Your SoundCloud sign-in ran out: sign in again from the library.');
      }
    })().finally(() => { renewing = null; });
  }
  async function token() {
    if (!me) throw new Error('Sign in to SoundCloud to do this.');
    if (me.until - now() < MIN) await renew();
    if (!me) throw new Error('Sign in to SoundCloud to do this.');
    return me.access;
  }
  const say = (r, j) => String(j?.message || j?.error_description || (Array.isArray(j?.errors) && j.errors[0]?.error_message) || '').slice(0, 200) || `answer ${r.status}`;
  // a question to SoundCloud's API with your token (which goes nowhere else). raw: the answer itself
  async function mine(method, where, q = {}, body = null, { raw = false, kind = 'api' } = {}) {
    const u = new URL(where.startsWith('https://') ? where : API + where);
    if (u.origin !== API) throw new Error('not a SoundCloud address');
    for (const [k, v] of Object.entries(q)) u.searchParams.set(k, String(v));
    const key = 'me:' + kind;
    for (let again = false; ; again = true) {
      mayAsk(key);
      const tok = await token();
      const headers = { accept: 'application/json; charset=utf-8', authorization: 'OAuth ' + tok };
      if (body) headers['content-type'] = 'application/json; charset=utf-8';
      const r = await send(u.href, { method, headers, body: body ? JSON.stringify(body) : undefined });
      if (r.status === 401 && !again) { if (me?.access === tok) await renew(); continue; }
      if (r.status === 429) askedToWait(key, r);
      if (raw) return r;
      let j = null; try { j = await r.json(); } catch {}
      if (r.ok) return j;
      if (r.status === 404) throw Object.assign(new Error('SoundCloud could not find this.'), { status: 404 });
      if (r.status === 401 || r.status === 403) throw Object.assign(new Error('SoundCloud did not allow this.'), { status: 403 });
      if (r.status >= 500) throw new Error('SoundCloud is not answering right now. Try again later.');
      throw new Error(`SoundCloud did not accept this (${say(r, j)}).`);
    }
  }
  // an answer already there this session is used again; the same question twice at once is asked once
  function once(key, keepFor, load) {
    const k = kept.get(key); if (k && now() - k.at < keepFor) return Promise.resolve(k.v);
    if (asking.has(key)) return asking.get(key);
    const g = gen, p = load().then(v => {
      if (g === gen) { kept.set(key, { at: now(), v }); if (kept.size > 400) kept.delete(kept.keys().next().value); }
      return v;
    }).finally(() => { if (asking.get(key) === p) asking.delete(key); });
    asking.set(key, p);
    return p;
  }
  const ask = (what, b = {}, keepFor = KEEP.list) => once(what + ' ' + JSON.stringify(b), keepFor, async () => {
    if (!me) return keeper('/ask', { what, ...b }, /^search/.test(what) ? 'search' : 'api');
    const [where, q = {}] = DIRECT[what](b);
    const j = await mine('GET', where, q, null, { kind: /^search/.test(what) ? 'search' : 'api' });
    return j && 'next_href' in j ? { ...j, more: !!j.next_href } : j;
  });
  async function pages(what, b, max) {
    const out = [];
    for (let offset = 0; out.length < max; offset += 200) {
      const j = await ask(what, { ...b, limit: 200, offset }), got = list(j);
      out.push(...got); if (!j?.more || !got.length) return { all: out, whole: true };
    }
    return { all: out, whole: false };
  }
  // your own lists: SoundCloud gives the address of each next page
  const own = (where, q, max) => once('me ' + where, KEEP.list, async () => {
    const out = []; let j = await mine('GET', where, { limit: 200, linked_partitioning: 'true', ...q });
    for (;;) { out.push(...list(j)); if (!j?.next_href || out.length >= max) return out; j = await mine('GET', j.next_href); }
  });
  const signedOnly = () => { if (!me) throw new Error('Sign in to SoundCloud to do this.'); };
  async function myId() { if (!meId) meId = numOf(await once('me', KEEP.list, () => mine('GET', '/me'))); return meId; }

  // what a soundcloud.com address stands for: { kind, id }
  const resolve = url => once('link ' + url, KEEP.song, async () => {
    if (!me) return keeper('/ask', { what: 'link', url }, 'api');
    const r = await mine('GET', '/resolve', { url }, null, { raw: true });
    let to; try { to = new URL(r.headers.get('location') || '', API); } catch {}
    const m = to?.origin === API && /^\/(tracks|playlists|users)\/(?:soundcloud:(?:tracks|playlists|users):)?(\d{1,20})$/.exec(decodeURIComponent(to.pathname));
    if (!m) throw Object.assign(new Error('SoundCloud could not find this.'), { status: 404 });
    return { kind: m[1].slice(0, -1), id: m[2] };
  });
  // saved lists know people and playlists by their page ("/name/sets/x"); the API wants the number
  async function idFor(p, kind) {
    p = String(p || '');
    if (/^\d+$/.test(p)) return p;
    if (nums.has(p)) return nums.get(p);
    if (!/^\/[^/]/.test(p)) throw new Error('This list is no longer available from SoundCloud.');   // (its own mixes: not in the API)
    const r = await resolve(WEB + p);
    if (r.kind !== kind) throw new Error('SoundCloud could not find this.');
    nums.set(p, r.id); return r.id;
  }
  const songsOf = async num => (await pages('playlist-tracks', { id: num }, 1000)).all.map(tune).filter(Boolean);
  const personSongs = async num => list(await ask('user-tracks', { id: num, limit: 50 })).map(tune).filter(Boolean);

  /* a change to one of your playlists replaces its whole song list, so it's only sent when every
     song that's there now is known (blocked ones too): nothing gets lost */
  async function ownPlaylist(id) {
    signedOnly();
    const num = await idFor(id, 'playlist'), pl = await mine('GET', '/playlists/' + urn('playlist', num), { show_tracks: 'false' });
    if ((numOf(pl?.user) || numOf({ urn: pl?.user_urn })) !== await myId()) throw new Error('this isn\'t your playlist');
    return { num, pl };
  }
  async function ownSongs(id) {
    const { num, pl } = await ownPlaylist(id);
    forget(k => k.startsWith('playlist-tracks ') && k.includes(`"${num}"`));
    const { all, whole } = await pages('playlist-tracks', { id: num }, 1000), ids = all.map(numOf);
    if (!whole || ids.some(x => !x) || (pl.track_count != null && Number(pl.track_count) !== ids.length)) throw new Error('SoundCloud did not show every song of this playlist, so nothing was changed (a change could lose songs).');
    return { num, ids };
  }
  async function putSongs(num, ids) {
    await mine('PUT', '/playlists/' + urn('playlist', num), {}, { playlist: { tracks: ids.map(n => ({ urn: urn('track', n) })) } });
    forget(k => /^me \/me\/playlists/.test(k) || (k.startsWith('playlist') && k.includes(`"${num}"`)));
  }
  async function myLikes() {
    signedOnly();
    const g = gen, all = await own('/me/likes/tracks', { access: OPEN }, 200);
    if (g === gen) likes = { at: now(), ids: new Set(all.map(x => numOf(x.track || x))), whole: all.length < 200 };
    return all;
  }
  const liking = async (kind, ids, on) => {
    signedOnly();
    try {
      for (const id of ids || []) {
        await mine(on ? 'POST' : 'DELETE', `/likes/${kind}s/` + urn(kind, id), {}, null, { kind: 'like' });
        if (kind === 'track') said.set(String(id), on);
      }
    }
    finally { forget(k => k.startsWith('me /me/likes')); }
    return true;
  };

  /* ---------------------------------------------------------------- what the player may ask */
  const FN = {
    signedIn: async () => !!me,
    async account() { if (!me) return null; const a = await once('me', KEEP.list, () => mine('GET', '/me')); return { name: a.username || a.full_name || '', handle: a.permalink ? '@' + a.permalink : '' }; },
    // the refresh button
    async forget() { forget(k => /^(me|playlist)/.test(k)); return true; },

    async findPage(q, filter, next) {
      const what = { artists: 'search-users', playlists: 'search-playlists', albums: 'search-playlists' }[filter] || 'search-tracks';
      const words = String(q || '').trim().slice(0, 200), offset = Math.max(0, parseInt(next, 10) || 0);
      if (!words) return { items: [], next: null };
      const j = await ask(what, { q: words, limit: 50, offset }, KEEP.search);
      return { items: list(j).map(a => (what === 'search-tracks' ? tune(a) : remember(a))).filter(Boolean), next: j?.more ? String(offset + 50) : null };
    },
    async find(q, filter) { return (await FN.findPage(q, filter)).items; },
    /* Discover: songs of the people you follow (signed in), and a few genres. Only the section you
       look at is asked for: the others come empty with their key */
    async home() {
      const out = GENRES.map(g => ({ title: g, key: 'genre:' + g, items: [], more: null, lazy: true }));
      if (me) out.unshift({ title: 'From people you follow', key: 'feed', items: [], more: null, lazy: true });
      for (const s of [...out]) {
        s.items = await FN.section(s.key).catch(e => { if (s.key === 'feed') return []; throw e; }); s.lazy = false;
        if (s.items.length || s.key !== 'feed') break;
        out.shift();   // (you follow nobody yet)
      }
      return out;
    },
    async section(key) {
      if (key === 'feed') { signedOnly(); return list(await once('me feed', KEEP.list, () => mine('GET', '/me/feed/tracks', { limit: 50, access: 'playable,preview' }))).map(x => tune(x.origin || x)).filter(Boolean); }
      const g = GENRES.find(x => 'genre:' + x === key); if (!g) throw new Error('unknown section');
      return FN.find(g, 'songs');
    },
    async playlist(id) { return songsOf(await idFor(id, 'playlist')); },
    async album(id) { return FN.playlist(id); },
    async artist(p) { return personSongs(await idFor(p, 'user')); },
    async link(url) {
      let u; try { u = new URL(String(url)); } catch { throw new Error('not a SoundCloud link'); }
      if (u.protocol !== 'https:' || !/^((www|m|on)\.)?soundcloud\.com$/i.test(u.hostname)) throw new Error('not a SoundCloud link');
      const { kind, id } = await resolve(u.origin + u.pathname);
      if (kind === 'track') { const s = tune(await ask('track', { id }, KEEP.song)); if (!s) throw new Error('SoundCloud doesn\'t play this song here'); return { kind: 'song', title: s.title, sub: s.artists.join(', '), songs: [s] }; }
      if (kind === 'playlist') { const c = remember(await ask('playlist', { id })); return { kind, title: c?.name || '', sub: c?.sub || 'SoundCloud', img: c?.img || '', songs: await songsOf(id) }; }
      const got = await personSongs(id);
      return { kind: 'artist', title: got[0]?.uploader || 'SoundCloud', sub: 'Songs', img: got[0]?.img || '', songs: got };
    },
    async trackLink(id) { const s = songs.get(String(id)) || tune(await ask('track', { id: String(id) }, KEEP.song)); return s?.url ? WEB + s.url : ''; },

    /* a song's stream: the music server's own address (it runs out by itself), or the playlist file
       that lists its pieces. The music comes straight from SoundCloud */
    async stream(id) {
      id = String(id);
      const s = songs.get(id) || tune(await ask('track', { id }, KEEP.song));
      if (!s) throw new Error('SoundCloud doesn\'t play this song here');
      if (s.type === 'SNIP') throw new Error('Go+ only - skipped');
      const p = me ? await myStream(id) : await keeper('/ask', { what: 'play', id }, 'play');
      if (/^preview/.test(p.type)) throw new Error('Go+ only - skipped');
      if (!MIME[p.type] || !(p.list || /^https:\/\//.test(p.url || ''))) throw new Error('SoundCloud gave no stream for this song');
      return { url: p.url || '', list: p.list || '', hls: /^hls/.test(p.type), js: true, mime: MIME[p.type], track: s };
    },
    async comments(id) {
      if (!/^\d{1,20}$/.test(String(id || ''))) return { disabled: false, timed: true, items: [] };
      let j;
      try { j = await ask('comments', { id: String(id), limit: 200 }); }
      catch (e) { if (e.status === 404 || e.status === 403) return { disabled: true, timed: true, items: [] }; throw e; }
      const seen = new Set(), items = [];
      for (const x of list(j)) {
        const cid = numOf(x), text = String(x?.body || '').trim();
        if (!text || (cid && seen.has(cid))) continue;
        seen.add(cid);
        items.push({ id: cid || String(items.length), ts: x.timestamp != null && x.timestamp !== '' && Number.isFinite(+x.timestamp) ? Math.max(0, Math.round(+x.timestamp)) : null,
          user: String(x.user?.username || 'listener').trim(), text, at: x.created_at || '' });
      }
      return { disabled: false, timed: true, items };
    },
    async postComment(id, body, at) {
      signedOnly();
      const text = String(body || '').trim().slice(0, 500), ts = Math.max(0, Math.round(Number(at) || 0));
      if (!text) throw new Error('empty comment');
      const j = await mine('POST', `/tracks/${urn('track', id)}/comments`, {}, { comment: { body: text, timestamp: ts } });
      forget(k => k.startsWith('comments ') && k.includes(`"${id}"`));
      return { id: numOf(j) || String(now()), ts, user: String(j?.user?.username || (await FN.account().catch(() => null))?.name || 'you'), text };
    },

    // ---- your likes and playlists
    async liked() { return (await myLikes()).map(x => tune(x.track || x)).filter(Boolean); },
    /* are all of these liked? Asked when a song's menu opens. SoundCloud counts every look at the
       Likes list (500 a day for all users together), so it's looked at once per half hour, and
       your own likes and unlikes are noted here instead of asking again */
    async isLiked(ids) {
      signedOnly();
      ids = (ids || []).map(String); if (!ids.length) return false;
      if (ids.some(id => said.get(id) === false)) return false;
      if (ids.some(id => !said.has(id)) && (!likes || now() - likes.at > KEEP.list)) await myLikes();
      const no = ids.filter(id => !said.get(id) && !likes?.ids.has(id));
      // (more likes than the list shows: SoundCloud is asked about that one song)
      if (no.length === 1 && likes && !likes.whole) { const a = await ask('track', { id: no[0] }); if (a?.user_favorite === true) { said.set(no[0], true); return true; } }
      return !no.length;
    },
    // the playlists you made, then the ones you liked
    async playlists() {
      signedOnly();
      const [made, liked] = await Promise.all([own('/me/playlists', { show_tracks: 'false' }, 400), own('/me/likes/playlists', {}, 200)]);
      const row = (a, isOwn) => { const c = remember(a.playlist || a); return c && { id: c.id, name: c.name, sub: c.sub, img: c.img, own: isOwn, kind: isOwn ? 'playlist' : 'playlist-like', num: c.num, ownerId: c.ownerId, sharing: c.sharing, description: c.description, link: c.link }; };
      const seen = new Set();
      return [...made.map(a => row(a, true)), ...liked.map(a => row(a, false))].filter(c => c && !seen.has(c.id) && seen.add(c.id));
    },
    async like(ids) { return liking('track', ids, true); },
    async unlike(ids) { return liking('track', ids, false); },
    async likePlaylist(id, on, num) { return liking('playlist', [/^\d+$/.test(String(num ?? '')) ? num : await idFor(id, 'playlist')], !!on); },
    async newPlaylist(title, ids) {
      signedOnly();
      const name = String(title || '').trim().slice(0, 100); if (!name) throw new Error('give the playlist a name');
      const pl = await mine('POST', '/playlists', {}, { playlist: { title: name, sharing: 'private', tracks: (ids || []).map(n => ({ urn: urn('track', n) })) } });
      forget(k => k.startsWith('me /me/playlists'));
      const c = remember({ kind: 'playlist', ...pl }); if (!c) throw new Error('SoundCloud did not make the playlist');
      return c;
    },
    async addToPlaylist(id, ids) {
      const { num, ids: have } = await ownSongs(id), add = [...new Set((ids || []).map(String))].filter(n => !have.includes(n));
      if (add.length) await putSongs(num, [...have, ...add]);
      return true;
    },
    async removeFromPlaylist(id, ids) {
      const { num, ids: have } = await ownSongs(id), gone = new Set((ids || []).map(String)), keep = have.filter(n => !gone.has(n));
      if (keep.length !== have.length) await putSongs(num, keep);
      return have.length - keep.length;
    },
    async moveInPlaylist(id, ids, where) {
      const { num, ids: have } = await ownSongs(id), order = reorder(have, ids, where);
      if (order.join() !== have.join()) await putSongs(num, order);
      return order;
    },
    async editPlaylist(id, change) {
      const { num, pl } = await ownPlaylist(id), body = {};
      if (change?.title != null) { body.title = String(change.title).trim().slice(0, 100); if (!body.title) throw new Error('give the playlist a name'); }
      if (change?.description != null) body.description = String(change.description).slice(0, 4000);
      if (change?.sharing != null) { if (!['public', 'private'].includes(change.sharing)) throw new Error('bad sharing'); body.sharing = change.sharing; }
      const j = await mine('PUT', '/playlists/' + urn('playlist', num), {}, { playlist: body });
      forget(k => k.startsWith('me /me/playlists') || k.startsWith('playlist {'));
      return remember({ kind: 'playlist', ...pl, ...body, ...j });
    },
    async deletePlaylist(id) {
      const { num } = await ownPlaylist(id);
      await mine('DELETE', '/playlists/' + urn('playlist', num));
      forget(k => k.startsWith('me /me/playlists')); nums.delete(String(id));
      return true;
    },

    // ---- signing in: SoundCloud's own page, in your own browser
    async signin() {
      clientId ||= (await keeper('/client', null, 'api')).client_id || '';
      if (!clientId) throw new Error('SoundCloud is not answering right now. Try again later.');
      const verifier = crypto.randomBytes(32).toString('base64url'), state = crypto.randomBytes(24).toString('base64url');
      pending = { verifier, state, until: now() + SIGN_IN_TIME };
      await listen();   // (soranix:// links come here from now on)
      const u = new URL(AUTHORIZE);
      for (const [k, v] of Object.entries({ client_id: clientId, redirect_uri: REDIRECT, response_type: 'code', state,
        code_challenge: crypto.createHash('sha256').update(verifier).digest('base64url'), code_challenge_method: 'S256' })) u.searchParams.set(k, v);
      await openPage(u.href);
      return true;
    },
    /* log out: SoundCloud takes Soranix's access away, and the token goes from this PC either way.
       false: SoundCloud couldn't be told */
    async logout() {
      let told = !me;
      if (me) told = await mine('POST', '/disconnect', {}, null, { raw: true }).then(r => r.ok, () => false);
      pending = null; noLogin(); nums.clear();
      return told;
    },
  };
  async function myStream(id) {
    const j = await mine('GET', `/tracks/${urn('track', id)}/streams`, {}, null, { kind: 'play' });
    for (const name of STREAMS) {
      let u; try { u = new URL(j[name]); } catch { continue; }
      if (u.origin !== API) continue;   // (your token only goes to SoundCloud's API)
      const type = name.replace(/_url$/, ''), r = await mine('GET', u.href, {}, null, { raw: true, kind: 'play' });
      let to; try { to = new URL(r.headers.get('location') || ''); } catch {}
      if (r.status >= 300 && r.status < 400 && to?.protocol === 'https:' && musicHost(to.hostname)) return { type, url: to.href };
      if (r.status === 200 && /mpegurl/i.test(r.headers.get('content-type') || '')) return { type, list: await r.text() };
      break;   // (one try: every try counts for the day's plays)
    }
    return { type: j?.preview_mp3_128_url ? 'preview' : '' };
  }
  /* the browser came back: soranix://soundcloud/callback?code=...&state=... Any program or page can
     open such a link, so it only counts when a sign-in is waiting and it carries that one's state */
  async function onLink(text) {
    let u; try { u = new URL(String(text)); } catch { return false; }
    if (u.protocol !== 'soranix:' || u.host !== 'soundcloud' || u.pathname !== '/callback') return false;
    const p = pending, got = Buffer.from(u.searchParams.get('state') || ''), want = Buffer.from(p?.state || '');
    if (!p || p.until < now() || got.length !== want.length || !crypto.timingSafeEqual(got, want)) return false;
    pending = null; unlisten();
    try {
      const code = u.searchParams.get('code');
      if (!code) throw new Error(u.searchParams.get('error') === 'access_denied' ? 'You did not let Soranix in, so nothing changed.' : 'SoundCloud did not finish the sign-in. Please try again.');
      const t = await keeper('/login', { code, code_verifier: p.verifier, redirect_uri: REDIRECT }, 'sign');
      noLogin(); keepToken(t);
      tell({ type: 'sc-login', account: await FN.account().catch(() => null) });
    } catch (e) { tell({ type: 'sc-login', error: e.message }); }
    return true;
  }
  return { FN, onLink };
}

/* ------------------------------------------------------------------ in the app */
// the token's file: encrypted with the system's keyring (Windows: your Windows account), or none
function tokenFile(file, safeStorage) {
  const can = () => { try { return safeStorage.isEncryptionAvailable() && safeStorage.getSelectedStorageBackend?.() !== 'basic_text'; } catch { return false; } };
  return {
    load() {
      try { const t = JSON.parse(safeStorage.decryptString(Buffer.from(JSON.parse(fs.readFileSync(file, 'utf8')).data, 'base64'))); return t?.access && t.refresh ? t : null; }
      catch { return null; }
    },
    save(t) {
      if (!can()) return;
      const tmp = file + '.new';
      try { fs.writeFileSync(tmp, JSON.stringify({ data: safeStorage.encryptString(JSON.stringify(t)).toString('base64') }), { mode: 0o600 }); fs.renameSync(tmp, file); } catch {}
    },
    clear() { try { fs.rmSync(file, { force: true }); } catch {} },
  };
}
function register(ipcMain, app, { shell, safeStorage, root, tell, lang }) {
  const args = app.isPackaged ? [] : [root];
  // (an AppImage, or Soranix from its source: Linux doesn't know its links until they're set up)
  const own = process.platform === 'linux' && (process.env.APPIMAGE || !app.isPackaged) ? require('./mac-linux.js').signInLinks : null;
  const sc = create({
    store: tokenFile(path.join(app.getPath('userData'), 'soundcloud.json'), safeStorage),
    openPage: url => shell.openExternal(url), tell, lang,
    listen: () => own ? own(true).catch(() => {}) : app.setAsDefaultProtocolClient('soranix', process.execPath, args),
    // (Windows: the link is only Soranix's while a sign-in waits; elsewhere the installed app has it)
    unlisten: () => { if (own) own(false).catch(() => {}); if (process.platform === 'win32') app.removeAsDefaultProtocolClient('soranix', process.execPath, args); },
  });
  ipcMain.handle('scapi', async (_e, fn, a) => {
    if (!Object.hasOwn(sc.FN, fn)) throw new Error('unknown SoundCloud call');
    return sc.FN[fn](...(Array.isArray(a) ? a : []));
  });
  return sc.onLink;
}
module.exports = { register, create, tokenFile, song, card, reorder };
