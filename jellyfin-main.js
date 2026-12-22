/* Soranix: Jellyfin, the background part.
   Your own music server, asked through its REST API (https://api.jellyfin.org; Jellyfin 10.9 or
   newer). Answers come back in the same shapes as from Navidrome / SoundCloud, so the player
   treats every web service alike.
   Login: user name and password are sent once to /Users/AuthenticateByName; only the server
   address, user, user id and the access token it gives back are kept, in jellyfin.json in
   Soranix's settings folder (encrypted with the system keyring where there is one). */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { safeStorage } = require('electron');
const TRUST = require('./server-trust.js');

const CLIENT = 'Soranix', TICKS = 10000;   // (Jellyfin times are in 100 ns ticks: ms * 10000)
let fileFor = async () => { throw new Error('Jellyfin is not connected'); };   // (set by register)

function register(ipcMain, app) {
  const FILE = path.join(app.getPath('userData'), 'jellyfin.json');
  const VERSION = (() => { try { return app.getVersion(); } catch { return '1.0'; } })();
  let login = null;   // { base, user, userId, token, deviceId }

  const canLock = () => { try { return safeStorage.isEncryptionAvailable(); } catch { return false; } };
  function load() {
    if (login) return login;
    try {
      const j = JSON.parse(fs.readFileSync(FILE, 'utf8'));
      const raw = j.locked ? safeStorage.decryptString(Buffer.from(j.data, 'base64')) : j.data;
      login = JSON.parse(raw);
    } catch { login = null; }
    return login;
  }
  function save(l) {
    login = l;
    const raw = JSON.stringify(l), locked = canLock();
    const data = locked ? safeStorage.encryptString(raw).toString('base64') : raw;
    fs.writeFileSync(FILE, JSON.stringify({ locked, data }), { mode: 0o600 });
  }
  function forget() { login = null; try { fs.rmSync(FILE, { force: true }); } catch {} }

  // the server address as typed: http(s) only, without its /web page part (a reverse proxy sub-path stays)
  function cleanBase(url) {
    let s = String(url || '').trim();
    if (!/^https?:\/\//i.test(s)) s = 'http://' + s;
    const u = new URL(s);
    if (!/^https?:$/.test(u.protocol)) throw new Error('the server address must start with http:// or https://');
    return (u.origin + u.pathname).replace(/\/+(web\/?.*)?$/, '');
  }
  const q = v => String(v).replace(/["\\]/g, '');
  const authHeader = (deviceId, token) => `MediaBrowser Client="${CLIENT}", Device="${CLIENT} Desktop", DeviceId="${q(deviceId)}", Version="${q(VERSION)}"` + (token ? `, Token="${q(token)}"` : '');
  const query = params => {
    const s = new URLSearchParams();
    for (const [k, v] of Object.entries(params || {})) if (v != null && v !== '') s.set(k, Array.isArray(v) ? v.join(',') : String(v));
    return s;
  };
  // a link to one of the server's files (stream, download): carries the token, as audio elements can't send headers
  const link = (l, p, params) => `${l.base}${p}?${query({ ...params, ApiKey: l.token })}`;
  async function call(method, p, params, body, l = load()) {
    if (!l) throw new Error('Connect to your Jellyfin server first (library).');
    const s = query(params);
    let r;
    try {
      r = await TRUST.serverFetch(`${l.base}${p}${s.size ? '?' + s : ''}`, { method,
        headers: { Authorization: authHeader(l.deviceId, l.token), ...(body ? { 'Content-Type': 'application/json' } : {}) },
        body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(30000) });
    } catch (e) { if (e.certificate) throw e; throw new Error(`Could not reach the server at ${l.base}.`); }
    if (r.status === 401) throw new Error(l.token ? 'Your Jellyfin login is no longer valid: connect again.' : 'Wrong user name or password.');
    if (r.status === 403) throw new Error('Your Jellyfin user is not allowed to do this.');
    if (r.status === 404) throw new Error('The server could not find this.');
    if (!r.ok) throw new Error(`The server answered ${r.status}.`);
    const text = await r.text();
    try { return text ? JSON.parse(text) : null; } catch { return null; }
  }
  const get = (p, params) => call('GET', p, params);
  const items = async params => (await get('/Items', { userId: load()?.userId, Recursive: true, ...params }))?.Items || [];

  // ---- what Soranix gets: the same shapes as from Navidrome / SoundCloud
  const img = (l, id, tag, size) => (id && tag ? `${l.base}/Items/${id}/Images/Primary?${query({ maxWidth: size, maxHeight: size, quality: 90, tag })}` : '');
  const songCount = n => (n === 1 ? '1 song' : `${n || 0} songs`);
  function song(s, l = load()) {
    if (!s || s.Type !== 'Audio') return null;
    const own = s.ImageTags?.Primary, at = own ? s.Id : s.AlbumId, tag = own || s.AlbumPrimaryImageTag;
    const artists = (s.Artists?.length ? s.Artists : [s.AlbumArtist]).filter(Boolean);
    return { kind: 'track', videoId: String(s.Id), url: '', type: '', title: s.Name || '', artists, album: s.Album || '',
      dur: Math.round((Number(s.RunTimeTicks) || 0) / TICKS), img: img(l, at, tag, 64), imgLarge: img(l, at, tag, 600),
      albumId: s.AlbumId || '', artistId: s.ArtistItems?.[0]?.Id || '', starred: !!s.UserData?.IsFavorite };
  }
  const songs = (list, l = load()) => (list || []).map(s => song(s, l)).filter(Boolean);
  function album(a, l = load()) {
    if (!a) return null;
    return { type: 'album', id: String(a.Id), name: a.Name || '',
      sub: ['Album', a.AlbumArtist || (a.Artists || [])[0] || '', a.ProductionYear ? String(a.ProductionYear) : ''].filter(Boolean).join(' • '),
      img: img(l, a.Id, a.ImageTags?.Primary, 200), imgLarge: img(l, a.Id, a.ImageTags?.Primary, 600) };
  }
  function artist(a, l = load()) {
    if (!a) return null;
    return { type: 'artist', id: String(a.Id), name: a.Name || '', sub: a.AlbumCount ? `${a.AlbumCount} album${a.AlbumCount === 1 ? '' : 's'}` : '',
      img: img(l, a.Id, a.ImageTags?.Primary, 200), imgLarge: img(l, a.Id, a.ImageTags?.Primary, 600) };
  }
  function playlist(p, l = load()) {
    return { id: String(p.Id), name: p.Name || '', sub: ['Playlist', songCount(p.ChildCount)].join(' • '),
      img: img(l, p.Id, p.ImageTags?.Primary, 200), own: true, sharing: p.OpenAccess ? 'public' : 'private', description: p.Overview || '' };
  }
  const PAGE = 40, HOME_PAGE = 60;
  // Discover's sections: what each asks the server for
  const LISTS = {
    newest: ['Recently added', { IncludeItemTypes: 'MusicAlbum', SortBy: 'DateCreated', SortOrder: 'Descending' }],
    recent: ['Recently played', { IncludeItemTypes: 'Audio', SortBy: 'DatePlayed', SortOrder: 'Descending', Filters: 'IsPlayed' }],
    randomSongs: ['Random songs', { IncludeItemTypes: 'Audio', SortBy: 'Random' }],
    frequent: ['Most played', { IncludeItemTypes: 'Audio', SortBy: 'PlayCount', SortOrder: 'Descending', Filters: 'IsPlayed' }],
    starred: ['Favorite albums', { IncludeItemTypes: 'MusicAlbum', Filters: 'IsFavorite', SortBy: 'SortName' }],
    random: ['Random albums', { IncludeItemTypes: 'MusicAlbum', SortBy: 'Random' }],
  };
  const shapeOf = (list, l) => list.map(x => (x.Type === 'Audio' ? song(x, l) : album(x, l))).filter(Boolean);
  // a playlist's entries: each song with its place id (to remove or move that copy)
  const entries = async id => (await get(`/Playlists/${encodeURIComponent(id)}/Items`, { userId: load().userId }))?.Items || [];
  const favorite = (id, on) => call(on ? 'POST' : 'DELETE', `/UserFavoriteItems/${encodeURIComponent(id)}`, { userId: load().userId });

  const JF_FN = {
    async signedIn() { return !!load(); },
    // the server address for links to its own web page
    async base() { return load()?.base || ''; },
    // connect: checked with the server right away; nothing is kept if it says no
    // (yes: the fingerprint of the server's own certificate you said yes to)
    async setLogin(url, user, pass, yes) {
      const base = cleanBase(url), u = String(user || '').trim(), p = String(pass || '');
      if (!u) throw new Error('give the user name');
      const cert = await TRUST.look(base, String(yes || '')); if (cert) return { cert };
      const deviceId = load()?.deviceId || crypto.randomBytes(16).toString('hex');
      const pre = { base, deviceId, token: '' };
      let info;
      try { info = await call('GET', '/System/Info/Public', null, null, pre); } catch { info = null; }
      if (!info?.Id) throw new Error('That address has no Jellyfin server (is it the address you open Jellyfin with?)');
      const j = await call('POST', '/Users/AuthenticateByName', null, { Username: u, Pw: p }, pre);
      if (!j?.AccessToken || !j.User?.Id) throw new Error('The server did not log you in.');
      save({ base, deviceId, user: j.User.Name || u, userId: j.User.Id, token: j.AccessToken, serverVersion: info.Version || '' });
      return { name: j.User.Name || u, handle: (j.User.Name || u) + '@' + new URL(base).host, base };
    },
    async logout() { const l = load(); if (l) { await call('POST', '/Sessions/Logout').catch(() => {}); TRUST.forget(l.base); } forget(); return true; },
    async account() { const l = load(); return l ? { name: l.user, handle: l.user + '@' + new URL(l.base).host, base: l.base } : null; },
    async ping() { await get(`/Users/${load()?.userId}`); return true; },

    // search: songs, albums or artists, 40 at a time (next: where the next page starts)
    async findPage(text, filter, next) {
      const off = Number(next) || 0, l = load(), searchTerm = String(text || '');
      let found;
      if (filter === 'artists') found = ((await get('/Artists', { userId: l.userId, searchTerm, StartIndex: off, Limit: PAGE }))?.Items || []).map(a => artist(a, l));
      else if (filter === 'albums') found = (await items({ searchTerm, IncludeItemTypes: 'MusicAlbum', StartIndex: off, Limit: PAGE })).map(a => album(a, l));
      else found = songs(await items({ searchTerm, IncludeItemTypes: 'Audio', StartIndex: off, Limit: PAGE }), l);
      return { items: found.filter(Boolean), next: found.length >= PAGE ? String(off + PAGE) : null };
    },
    // Discover: the server's album lists, recently / most played songs and some random ones
    async home() {
      const l = load();
      const shelves = await Promise.all(Object.entries(LISTS).map(async ([id, [title, params]]) => {
        try { return { title, items: shapeOf(await items({ ...params, Limit: HOME_PAGE }), l), more: { id, params: null } }; }
        catch { return { title, items: [], more: null }; }
      }));
      return shelves.filter(s => s.items.length);
    },
    // Discover's More: the next part of a section (random ones just give new picks)
    async shelfMore(id, _params, next) {
      const [type, at] = next ? String(next).split(':') : [String(id), String(HOME_PAGE)];
      if (!Object.hasOwn(LISTS, type)) throw new Error('unknown section');
      const params = LISTS[type][1], random = params.SortBy === 'Random', off = random ? 0 : Number(at) || 0;
      const found = shapeOf(await items({ ...params, StartIndex: off, Limit: HOME_PAGE }), load());
      return { items: found, next: random ? `${type}:0` : found.length >= HOME_PAGE ? `${type}:${off + HOME_PAGE}` : null };
    },
    async album(id) {
      return songs(await items({ ParentId: String(id), IncludeItemTypes: 'Audio', SortBy: 'ParentIndexNumber,IndexNumber,SortName' }));
    },
    // an artist: every song of theirs, album by album, newest album first
    async artist(id) {
      const list = await items({ ArtistIds: String(id), IncludeItemTypes: 'Audio', SortBy: 'SortName', Limit: 2000 });
      list.sort((x, y) => (y.ProductionYear || 0) - (x.ProductionYear || 0) || String(x.Album || '').localeCompare(String(y.Album || ''))
        || (x.ParentIndexNumber || 0) - (y.ParentIndexNumber || 0) || (x.IndexNumber || 0) - (y.IndexNumber || 0));
      return songs(list);
    },
    async playlist(id) { return songs(await entries(id)); },
    // Favorite songs: Jellyfin's favourites (the heart in its web page)
    async liked() { return songs(await items({ IncludeItemTypes: 'Audio', Filters: 'IsFavorite', SortBy: 'AlbumArtist,Album,ParentIndexNumber,IndexNumber' })); },
    async playlists() {
      const l = load();
      return (await items({ IncludeItemTypes: 'Playlist', MediaTypes: 'Audio', Fields: 'ChildCount', SortBy: 'SortName' })).map(p => playlist(p, l));
    },
    // Favorite albums and artists (the library's Favorite albums / Favorite artists)
    async starredMore() {
      const l = load();
      const [albums, artists] = await Promise.all([
        items({ IncludeItemTypes: 'MusicAlbum', Filters: 'IsFavorite', SortBy: 'SortName' }),
        get('/Artists', { userId: l.userId, isFavorite: true, SortBy: 'SortName' }).then(r => r?.Items || [])]);
      return { albums: albums.map(a => album(a, l)).filter(Boolean), artists: artists.map(a => artist(a, l)).filter(Boolean) };
    },
    // favourite (or not) a whole album or artist
    async starItem(kind, id, on) {
      if (!['album', 'artist'].includes(kind) || !id) throw new Error('only albums and artists');
      await favorite(String(id), on);
      return true;
    },
    async like(ids) { for (const id of ids || []) await favorite(String(id), true); return true; },
    async unlike(ids) { for (const id of ids || []) await favorite(String(id), false); return true; },
    async newPlaylist(title, ids) {
      const name = String(title || '').trim().slice(0, 200);
      if (!name) throw new Error('give the playlist a name');
      const j = await call('POST', '/Playlists', null, { Name: name, Ids: (ids || []).map(String), UserId: load().userId, MediaType: 'Audio' });
      if (!j?.Id) throw new Error('the server did not make the playlist');
      return { ...playlist({ Id: j.Id, Name: name, ChildCount: (ids || []).length }), type: 'playlist' };
    },
    async addToPlaylist(id, ids) {
      const have = new Set((await entries(id)).map(s => String(s.Id)));
      const add = (ids || []).map(String).filter(x => !have.has(x));
      if (add.length) await call('POST', `/Playlists/${encodeURIComponent(id)}/Items`, { ids: add, userId: load().userId });
      return true;
    },
    async editPlaylist(id, change) {
      const p = await get(`/Items/${encodeURIComponent(id)}`, { userId: load().userId });
      const body = {};
      if (change?.title != null) { const t = String(change.title).trim(); if (!t) throw new Error('give the playlist a name'); body.Name = t; }
      if (change?.sharing != null) body.IsPublic = change.sharing === 'public';
      if (Object.keys(body).length) await call('POST', `/Playlists/${encodeURIComponent(id)}`, null, body);
      return { ...playlist({ ...p, Name: body.Name ?? p.Name, OpenAccess: body.IsPublic ?? p.OpenAccess }), type: 'playlist' };
    },
    async deletePlaylist(id) { await call('DELETE', `/Items/${encodeURIComponent(id)}`); return true; },
    // songs out of the playlist: every copy of a song that's picked
    async removeFromPlaylist(id, ids) {
      const gone = new Set((ids || []).map(String));
      const at = (await entries(id)).filter(s => gone.has(String(s.Id))).map(s => s.PlaylistItemId).filter(Boolean);
      if (at.length) await call('DELETE', `/Playlists/${encodeURIComponent(id)}/Items`, { entryIds: at });
      return at.length;
    },
    // where: 'up' | 'down' | 'top' | 'bottom' | { before: a song's id, or null for the end }.
    // Jellyfin moves one entry at a time: each one out of place is moved to where it should be.
    async moveInPlaylist(id, ids, where) {
      const pick = new Set((ids || []).map(String));
      const cur = (await entries(id)).map(s => ({ id: String(s.Id), pid: s.PlaylistItemId }));
      const now = cur.map(s => s.id);
      let order = now.slice();
      if (where === 'top' || where === 'bottom') {
        const moved = order.filter(n => pick.has(n)), rest = order.filter(n => !pick.has(n));
        order = where === 'top' ? [...moved, ...rest] : [...rest, ...moved];
      } else if (where === 'up') {
        for (let i = 1; i < order.length; i++) if (pick.has(order[i]) && !pick.has(order[i - 1])) [order[i - 1], order[i]] = [order[i], order[i - 1]];
      } else if (where === 'down') {
        for (let i = order.length - 2; i >= 0; i--) if (pick.has(order[i]) && !pick.has(order[i + 1])) [order[i + 1], order[i]] = [order[i], order[i + 1]];
      } else if (where && typeof where === 'object') {
        const moved = order.filter(n => pick.has(n)), rest = order.filter(n => !pick.has(n));
        const b = where.before == null ? -1 : rest.indexOf(String(where.before));
        rest.splice(b < 0 ? rest.length : b, 0, ...moved);
        order = rest;
      } else throw new Error('bad move');
      for (let i = 0; i < order.length; i++) {
        if (cur[i].id === order[i]) continue;
        const j = cur.findIndex((s, k) => k > i && s.id === order[i]);
        if (j < 0) continue;
        await call('POST', `/Playlists/${encodeURIComponent(id)}/Items/${encodeURIComponent(cur[j].pid)}/Move/${i}`);
        cur.splice(i, 0, ...cur.splice(j, 1));
      }
      return order;
    },
    // a song to play: the original file when the player can play it, otherwise the server converts it to mp3
    async stream(id) {
      const l = load();
      const s = song(await get(`/Items/${encodeURIComponent(id)}`, { userId: l.userId }), l);
      if (!s) throw new Error('the server could not find this song');
      const url = link(l, `/Audio/${encodeURIComponent(id)}/universal`, { UserId: l.userId, DeviceId: l.deviceId, MaxStreamingBitrate: 140000000,
        Container: 'opus,webm|opus,mp3,aac,m4a|aac,m4b|aac,flac,webma,webm|webma,wav,ogg', TranscodingContainer: 'mp3', TranscodingProtocol: 'http', AudioCodec: 'mp3' });
      return { url, hls: false, track: s };
    },
    // a song's lyrics from the server (embedded, or an .lrc next to it), in the shape LRCLIB answers in
    async lyrics(id) {
      let j;
      try { j = await get(`/Audio/${encodeURIComponent(id)}/Lyrics`); } catch { return null; }
      const lines = j?.Lyrics || [];
      if (!lines.length) return null;
      const synced = lines.some(x => x.Start != null);
      const stamp = ms => { ms = Math.max(0, ms); const m = Math.floor(ms / 60000), s = (ms % 60000) / 1000; return `[${String(m).padStart(2, '0')}:${s.toFixed(2).padStart(5, '0')}]`; };
      return { source: 'jellyfin', trackName: j.Metadata?.Title || '', artistName: j.Metadata?.Artist || '', instrumental: false,
        plainLyrics: lines.map(x => x.Text || '').join('\n'),
        syncedLyrics: synced ? lines.map(x => stamp((Number(x.Start) || 0) / TICKS) + (x.Text || '')).join('\n') : '' };
    },
    // "now playing" (submission false) and a finished play (true): the server's play counts and Recently played
    async scrobble(id, submission) {
      const ItemId = String(id);
      if (submission) await call('POST', `/UserPlayedItems/${encodeURIComponent(ItemId)}`, { userId: load().userId });
      else await call('POST', '/Sessions/Playing', null, { ItemId, PositionTicks: 0, CanSeek: true, PlayMethod: 'DirectStream' });
      return true;
    },
  };

  // a song's original file on the server, for Download: its link and file type (flac, mp3...)
  fileFor = async id => {
    const l = load(); if (!l) throw new Error('Connect to your Jellyfin server first (library).');
    const s = await get(`/Items/${encodeURIComponent(id)}`, { userId: l.userId, Fields: 'MediaSources' }) || {};
    const src = s.MediaSources?.[0] || {};
    const suffix = String(src.Container || path.extname(src.Path || '').slice(1) || '').toLowerCase().split(',')[0];
    return { url: link(l, `/Items/${encodeURIComponent(id)}/Download`), suffix, size: Number(src.Size) || 0 };
  };

  ipcMain.handle('jfapi', async (_e, fn, args) => {
    if (!Object.hasOwn(JF_FN, fn)) throw new Error('unknown Jellyfin call');
    return JF_FN[fn](...(Array.isArray(args) ? args : []));
  });
}

module.exports = { register, fileFor: id => fileFor(id) };
