/* Soranix: Pandora, the background part.
   Pandora's own JSON API (the one its Android app uses; documented by the open-source players
   that talk to it, such as pianobar, pydora and Pithos). Pandora is radio: you play stations,
   not songs you pick, and it only works from the USA.
   How it talks: https://tuner.pandora.com/services/json/?method=...; the app logs in as the
   Android app ("partner"), then as you; every request after the first is Blowfish-encrypted
   (ECB, hex) and carries Pandora's clock (syncTime).
   Login: Pandora's tokens run out after a few hours, so your e-mail and password are kept, in
   pandora.json in Soranix's settings folder, only encrypted with the system keyring. Where there
   is no keyring (some Linux desktops) nothing is kept: you sign in again each time Soranix starts.
   Answers come back in the same shapes as Navidrome's and SoundCloud's, so the player treats
   every service alike. */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { safeStorage } = require('electron');

const RPC = 'https://tuner.pandora.com/services/json/';
// the Android app's public partner login (the same one pianobar, pydora and Pithos use)
const PARTNER = { username: 'android', password: 'AC7IBG09A3DTSYM4R41UJWL07VLN8JI7', deviceModel: 'android-generic', version: '5',   // (Pandora's own, public: not a secret)
  encrypt: '6#26FRL$ZWD', decrypt: 'R=U!LH$O2B#' };

// Blowfish ECB, one 8-byte block at a time. (Electron's BoringSSL has no usable bf-ecb, but
// bf-cbc with a zero IV over a single block is the same thing.)
function blowfish(buf, key, enc) {
  const out = Buffer.alloc(buf.length), iv = Buffer.alloc(8), k = Buffer.from(key);
  for (let i = 0; i < buf.length; i += 8) {
    const c = enc ? crypto.createCipheriv('bf-cbc', k, iv) : crypto.createDecipheriv('bf-cbc', k, iv);
    c.setAutoPadding(false);
    Buffer.concat([c.update(buf.subarray(i, i + 8)), c.final()]).copy(out, i);
  }
  return out;
}
function encrypt(text) {
  const b = Buffer.from(text, 'utf8'), pad = Buffer.alloc(Math.ceil(b.length / 8) * 8);   // zero padding, as Pandora expects
  b.copy(pad);
  return blowfish(pad, PARTNER.encrypt, true).toString('hex');
}
const decrypt = hex => blowfish(Buffer.from(hex, 'hex'), PARTNER.decrypt, false);

// Pandora's error codes that mean something to you (the rest: its own message)
const ERRORS = {
  1002: 'Wrong e-mail or password.',
  12: 'Pandora only plays in the USA (this connection is from somewhere else).',
  1039: 'Pandora says too many station requests: wait a few minutes.',
  1006: 'Pandora could not find that station (deleted?).',
  1005: 'You have the most stations Pandora allows: delete one first.',
  13: 'Pandora found nothing for that.',
};

// (onStream: called before a song plays; main.js lets the page read its sound then, as for Radio's
//  stations: Pandora's song servers don't allow it, and with the equalizer on the song played silent)
function register(ipcMain, app, { onStream = () => {} } = {}) {
  const FILE = path.join(app.getPath('userData'), 'pandora.json');
  let cred = null;      // { user, pass }
  let ses = null;       // { partnerId, partnerToken, userId, userToken, offset }
  let logging = null;   // a login in progress (calls made meanwhile wait for it)
  const TRACKS = new Map();   // trackToken -> { url, track, station, at }: what getPlaylist gave

  const canLock = () => { try { return safeStorage.isEncryptionAvailable(); } catch { return false; } };
  function load() {
    if (cred) return cred;
    try {
      const j = JSON.parse(fs.readFileSync(FILE, 'utf8'));
      if (j.locked) cred = JSON.parse(safeStorage.decryptString(Buffer.from(j.data, 'base64')));
    } catch { cred = null; }
    return cred;
  }
  function save(c) {
    cred = c;
    if (!canLock()) return;   // (kept in memory only: no keyring to lock it with)
    const data = safeStorage.encryptString(JSON.stringify(c)).toString('base64');
    fs.writeFileSync(FILE, JSON.stringify({ locked: true, data }), { mode: 0o600 });
  }
  function forget() { cred = null; ses = null; TRACKS.clear(); try { fs.rmSync(FILE, { force: true }); } catch {} }

  async function post(method, query, body, secret) {
    const q = new URLSearchParams({ method, ...query });
    let r;
    try {
      r = await fetch(`${RPC}?${q}`, { method: 'POST', headers: { 'Content-Type': 'text/plain' },
        body: secret ? encrypt(JSON.stringify(body)) : JSON.stringify(body), signal: AbortSignal.timeout(30000) });
    } catch { throw new Error('Could not reach Pandora.'); }
    let j;
    try { j = await r.json(); } catch { throw new Error(`Pandora answered ${r.status}, not an API answer.`); }
    if (j.stat !== 'ok') throw Object.assign(new Error(ERRORS[j.code] || j.message || 'Pandora refused this request.'), { code: j.code });
    return j.result || {};
  }

  async function login(c = load()) {
    if (!c) throw new Error('Sign in to Pandora first (library).');
    const p = await post('auth.partnerLogin', {}, { username: PARTNER.username, password: PARTNER.password,
      deviceModel: PARTNER.deviceModel, version: PARTNER.version, includeUrls: true }, false);
    // Pandora's clock: encrypted, 4 bytes of noise first, then the seconds (zero padding after)
    const theirs = parseInt(decrypt(p.syncTime).subarray(4).toString('latin1').replace(/\0+$/, ''), 10);
    const offset = Math.floor(Date.now() / 1000) - theirs;
    const sync = () => Math.floor(Date.now() / 1000) - offset;
    let u;
    try {
      u = await post('auth.userLogin', { auth_token: p.partnerAuthToken, partner_id: p.partnerId },
        { loginType: 'user', username: c.user, password: c.pass, partnerAuthToken: p.partnerAuthToken, syncTime: sync() }, true);
    } catch (e) {
      // (Pandora answers a wrong password with "invalid partner login" at this step)
      if (e.code === 1002 || e.code === 1001) throw new Error(ERRORS[1002]);
      throw e;
    }
    return { partnerId: p.partnerId, userId: u.userId, userToken: u.userAuthToken, offset, sync };
  }
  async function session() {
    if (ses) return ses;
    if (!logging) logging = login().then(s => (ses = s), e => { throw e; }).finally(() => { logging = null; });
    return logging;
  }
  // a call as you: logs in when needed, and once more if Pandora says the login ran out
  async function call(method, body = {}, secret = true, again = true) {
    const s = await session();
    try {
      return await post(method, { auth_token: s.userToken, partner_id: s.partnerId, user_id: s.userId },
        { ...body, userAuthToken: s.userToken, syncTime: s.sync() }, secret);
    } catch (e) {
      if (again && e.code === 1001) { ses = null; return call(method, body, secret, false); }
      throw e;
    }
  }

  // ---- what Soranix gets: the same shapes as from Navidrome / SoundCloud
  function station(st) {
    return { id: String(st.stationToken), name: st.stationName || '', sub: st.isQuickMix ? 'Shuffle • all your stations' : 'Station',
      img: st.artUrl || '', own: false, quickMix: !!st.isQuickMix };
  }
  const QUALITY = ['highQuality', 'mediumQuality', 'lowQuality'];
  function keepTrack(it, stationToken) {
    const map = it.audioUrlMap || {};
    const a = QUALITY.map(q => map[q]).find(x => x?.audioUrl);
    if (!a || !it.trackToken) return null;
    const track = { kind: 'track', videoId: String(it.trackToken), url: '', type: '', title: it.songName || '',
      artists: [it.artistName || ''].filter(Boolean), album: it.albumName || '', dur: (Number(it.trackLength) || 0) * 1000,
      img: it.albumArtUrl || '', imgLarge: it.albumArtUrl || '', station: String(stationToken), rating: Number(it.songRating) || 0,
      kbps: Number(a.bitrate) || 0 };
    TRACKS.set(track.videoId, { url: a.audioUrl, track, station: String(stationToken), at: Date.now() });
    // (only the newest few hundred: the links run out within hours anyway)
    if (TRACKS.size > 400) for (const k of [...TRACKS.keys()].slice(0, TRACKS.size - 400)) TRACKS.delete(k);
    return track;
  }
  // a station's next songs (Pandora hands out about four at a time; ads are left out)
  async function nextSongs(stationToken) {
    const r = await call('station.getPlaylist', { stationToken, includeTrackLength: true });
    return (r.items || []).filter(it => !it.adToken && it.songName).map(it => keepTrack(it, stationToken)).filter(Boolean);
  }
  async function stations() { return (await call('user.getStationList', { returnAllStations: true, includeStationArtUrl: true })).stations || []; }
  // "new:<musicToken>": a search or genre result, made into one of your stations first
  async function stationFor(id) {
    id = String(id || '');
    if (!id.startsWith('new:')) return id;
    const st = (await call('station.createStation', { musicToken: id.slice(4) })) || {};
    if (!st.stationToken) throw new Error('Pandora did not make the station.');
    return String(st.stationToken);
  }
  const forTrack = id => TRACKS.get(String(id));

  const PD_FN = {
    async signedIn() { return !!load(); },
    async setLogin(user, pass) {
      const c = { user: String(user || '').trim(), pass: String(pass || '') };
      if (!c.user || !c.pass) throw new Error('give your Pandora e-mail and password');
      ses = await login(c);   // checked with Pandora right away; nothing is kept if it says no
      save(c);
      return { name: c.user, handle: c.user, kept: canLock() };
    },
    async logout() { forget(); return true; },
    async account() { const c = load(); return c ? { name: c.user, handle: c.user } : null; },
    async ping() { await session(); return true; },

    // your stations (the library's Playlists), Shuffle first
    async playlists() {
      const list = (await stations()).map(station);
      return [...list.filter(s => s.quickMix), ...list.filter(s => !s.quickMix)];
    },
    // a station's next songs; "new:..." makes the station first (a search or Discover result)
    async playlist(id) { return nextSongs(await stationFor(id)); },
    async more(id) { return nextSongs(String(id)); },
    // the library's top entry: Shuffle (Pandora's QuickMix, all your stations mixed)
    async liked() {
      const q = (await stations()).find(s => s.isQuickMix);
      if (!q) throw new Error('Pandora has no Shuffle station for you yet: make a station first.');
      return nextSongs(String(q.stationToken));
    },
    // search: artists and songs to start a station from (Pandora can't play a song you pick)
    async findPage(q) {
      const r = await call('music.search', { searchText: String(q || ''), includeGenreStations: true });
      const items = [
        ...(r.artists || []).map(a => ({ type: 'playlist', id: 'new:' + a.musicToken, name: a.artistName || '', sub: 'New station • from the artist' })),
        ...(r.songs || []).map(s => ({ type: 'playlist', id: 'new:' + s.musicToken, name: `${s.songName} - ${s.artistName}`, sub: 'New station • from the song' })),
        ...(r.genreStations || []).map(g => ({ type: 'playlist', id: 'new:' + g.musicToken, name: g.stationName || '', sub: 'New station • genre' })),
      ].filter(x => x.name && x.id !== 'new:undefined');
      return { items, next: null };
    },
    // Discover: your stations, then Pandora's genre stations by category
    // Discover: your stations, then your top genres: Pandora's genre categories that match your
    // stations' genres, the most of your stations first (not its whole list, A to Z)
    async home() {
      const [list, genres] = await Promise.all([stations(), call('station.getGenreStations').catch(() => ({}))]);
      const mine = [...list.filter(s => s.isQuickMix), ...list.filter(s => !s.isQuickMix)].map(station);
      const shelves = [{ title: 'Your stations', items: mine.map(s => ({ type: 'playlist', id: s.id, name: s.name, sub: s.sub, img: s.img })) }];
      for (const c of topGenres(list, genres.categories || [])) {
        shelves.push({ title: c.categoryName || 'Genre', items: (c.stations || []).map(g => ({ type: 'playlist', id: 'new:' + g.stationToken, name: g.stationName || '', sub: 'New station • genre' })) });
      }
      return shelves.filter(s => s.items.length);
    },
    async deleteStation(id) { await call('station.deleteStation', { stationToken: String(id) }); return true; },
    // thumbs up / down (a song Pandora handed out: its station is known)
    async rate(id, up) {
      const t = forTrack(id); if (!t) throw new Error('Pandora only rates songs it played in this session.');
      await call('station.addFeedback', { stationToken: t.station, trackToken: String(id), isPositive: !!up });
      t.track.rating = up ? 1 : -1;
      return true;
    },
    async like(ids) { for (const id of ids || []) await PD_FN.rate(id, true); return true; },
    async unlike(ids) { for (const id of ids || []) await PD_FN.rate(id, false); return true; },
    // "tired of this song": Pandora leaves it out of every station for a month
    async tired(id) { await call('user.sleepSong', { trackToken: String(id) }); return true; },
    // a song to play: the link getPlaylist gave (they run out after a while: expired says so,
    // and which station to ask for fresh songs)
    async stream(id) {
      const t = forTrack(id);
      if (!t) return { expired: true };
      if (Date.now() - t.at > 3 * 3600e3) { TRACKS.delete(String(id)); return { expired: true, station: t.station }; }
      onStream();
      return { url: t.url, hls: false, track: t.track };
    },
  };

  ipcMain.handle('pdapi', async (_e, fn, args) => {
    if (!Object.hasOwn(PD_FN, fn)) throw new Error('unknown Pandora call');
    return PD_FN[fn](...(Array.isArray(args) ? args : []));
  });
}

/* Your top genres: Pandora's genre categories that match your stations' genres (Pandora names a
   station's genre a little differently from its categories: "Dance / Electronica" and
   "Dance/Electronic", "R&B / Soul" and "R&B/Soul/Funk": matched by their main words), each scored
   by how many of your stations have that genre; the best n. A genre no category matches (Holiday,
   Bluegrass) is left out rather than guessed. */
const GENRE_SKIP = new Set(['and', 'the', 'of', 'in', 'music', 'new', 'today']);
const genreWords = s => new Set(String(s || '').toLowerCase().replace(/r\s*&\s*b/g, 'rnb').split(/[^a-z0-9]+/)
  .filter(w => w.length > 1 && !GENRE_SKIP.has(w)).map(w => w.replace(/a$/, '')));   // (electronica: electronic)
function topGenres(stations, categories, n = 9) {
  const count = new Map();
  for (const st of stations || []) if (!st.isQuickMix) for (const g of st.genre || []) count.set(g, (count.get(g) || 0) + 1);
  const mine = [...count].map(([g, k]) => [genreWords(g), k]);
  return (categories || []).map((c, i) => {
    const cw = genreWords(c.categoryName);
    return { c, i, score: mine.reduce((sum, [gw, k]) => sum + ([...gw].some(w => cw.has(w)) ? k : 0), 0) };
  }).filter(x => x.score > 0).sort((a, b) => b.score - a.score || a.i - b.i).slice(0, n).map(x => x.c);
}

module.exports = { register, topGenres };
