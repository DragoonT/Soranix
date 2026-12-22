/* Soranix: Yandex Music backend (yandex-main.js) — full playlists, artist subscriptions (returns track array for ytOpenItem), home(), real like/unlike & stream proxy */
const { BrowserWindow, safeStorage } = require('electron');
const crypto = require('crypto');
const http = require('http');
const fs = require('fs');
const path = require('path');

const YM_CLIENT_ID = '23cabbbdc6cd418abb4b39c32c41195d';
const API_BASE = 'https://api.music.yandex.net';
const SIGN_SALT = 'XGRlBW9FXlekgbPrRHuSiA';

class YandexMusicBackend {
  constructor(userDataPath) {
    this.userDataDir = userDataPath;
    this.tokenFile = path.join(userDataPath, 'ym-auth.dat');
    this.token = this.loadToken();
    this.uid = null;
    this.accountName = '';
    this.rotorBatchId = null;
    this.likedIdsCache = [];
    this.likedSet = new Set();
    this.streamCache = new Map();
    this.proxyPort = 0;
    this.startStreamProxy();
  }

  startStreamProxy() {
    if (this.proxyServer) return;
    this.proxyServer = http.createServer(async (req, res) => {
      try {
        const u = new URL(req.url, 'http://127.0.0.1');
        if (u.pathname !== '/ym-stream') {
          res.writeHead(404);
          return res.end('Not found');
        }
        // only Soranix's own page may play through here (another website can't use your account)
        const from = String(req.headers.origin || '');
        if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(from)) {
          res.writeHead(403);
          return res.end('Not allowed');
        }
        const trackId = String(u.searchParams.get('id') || '').replace(/^ym:/, '').split(':')[0].trim();
        if (!trackId) {
          res.writeHead(400);
          return res.end('Missing id');
        }

        const directUrl = await this.resolveDirectCdnUrl(trackId);
        const fwdHeaders = {
          'User-Agent': 'Yandex-Music-API',
          'Accept': '*/*'
        };
        if (req.headers.range) {
          fwdHeaders['Range'] = req.headers.range;
        }

        const upstream = await fetch(directUrl, {
          headers: fwdHeaders,
          redirect: 'follow'
        });

        const outHeaders = {
          'Access-Control-Allow-Origin': from,
          'Access-Control-Expose-Headers': 'Content-Length, Content-Range, Accept-Ranges',
          'Content-Type': upstream.headers.get('content-type') || 'audio/mpeg',
          'Accept-Ranges': 'bytes',
          'Cache-Control': 'no-cache'
        };
        const cl = upstream.headers.get('content-length');
        const cr = upstream.headers.get('content-range');
        if (cl) outHeaders['Content-Length'] = cl;
        if (cr) outHeaders['Content-Range'] = cr;

        res.writeHead(upstream.status, outHeaders);
        if (!upstream.body) return res.end();

        const reader = upstream.body.getReader();
        req.on('close', () => { try { reader.cancel(); } catch {} });

        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          if (!res.writableEnded) res.write(Buffer.from(value));
        }
        if (!res.writableEnded) res.end();
      } catch (e) {
        if (!res.headersSent) {
          res.writeHead(502);
          res.end(String(e.message || 'Stream error'));
        }
      }
    });

    this.proxyServer.listen(0, '127.0.0.1', () => {
      this.proxyPort = this.proxyServer.address().port;
    });
    this.proxyServer.unref();   // (never what keeps the app open)
  }

  loadToken() {
    try {
      if (!fs.existsSync(this.tokenFile)) return null;
      const raw = fs.readFileSync(this.tokenFile);
      return safeStorage.isEncryptionAvailable()
        ? safeStorage.decryptString(raw)
        : raw.toString('utf8');
    } catch {
      return null;
    }
  }

  saveToken(token) {
    this.token = String(token || '').trim();
    const data = safeStorage.isEncryptionAvailable()
      ? safeStorage.encryptString(this.token)
      : Buffer.from(this.token, 'utf8');
    fs.writeFileSync(this.tokenFile, data);
  }

  logout() {
    this.token = null;
    this.uid = null;
    this.accountName = '';
    this.likedIdsCache = [];
    this.likedSet.clear();
    this.streamCache.clear();
    if (fs.existsSync(this.tokenFile)) fs.unlinkSync(this.tokenFile);
    return true;
  }

  async api(endpoint, options = {}) {
    if (!this.token) throw new Error('Sign in to Yandex Music first (library).');
    const url = endpoint.startsWith('http') ? endpoint : `${API_BASE}${endpoint}`;
    const headers = {
      'Authorization': `OAuth ${this.token}`,
      'X-Yandex-Music-Client': 'YandexMusicAndroid/24023621',
      'User-Agent': 'Yandex-Music-API',
      'Accept': 'application/json',
      'Accept-Language': 'ru',
      ...(options.headers || {})
    };
    const res = await fetch(url, {
      method: options.method || 'GET',
      headers,
      body: options.body
    });
    if (!res.ok) {
      let detail = '';
      try {
        const errJson = await res.json();
        detail = errJson?.error?.message || errJson?.error?.name || '';
      } catch {}
      throw new Error(`HTTP ${res.status}${detail ? ': ' + detail : ''}`);
    }
    const json = await res.json();
    return json.result !== undefined ? json.result : json;
  }

  coverUrl(uri, size = '200x200') {
    if (!uri) return '';
    const clean = String(uri).replace(/^https?:\/\//, '').replace('%%', size);
    return `https://${clean}`;
  }

  // Отфильтровываем пустые/удаленные треки без названия (чтобы не появлялось «1. Без названия — Неofвестный исполнитель»)
  mapTrack(t) {
    if (!t || typeof t !== 'object') return null;
    const rawId = t.id || t.realId;
    if (!rawId || String(rawId) === 'undefined') return null;

    const cleanTitle = String(t.title || '').trim();
    const artistNames = Array.isArray(t.artists)
      ? t.artists.map(a => (typeof a === 'string' ? a : a?.name)).filter(Boolean)
      : [];

    if (!cleanTitle || (t.available === false && !artistNames.length)) {
      return null;
    }

    const id = String(rawId).split(':')[0];
    const album = (Array.isArray(t.albums) && t.albums[0]) || {};
    const cov = t.coverUri || album.coverUri || t.ogImage || '';

    return {
      kind: 'track',
      id,
      videoId: id,
      url: '',
      type: '',
      title: cleanTitle,
      artists: artistNames.length ? artistNames : ['Unknown artist'],
      album: String(album.title || ''),
      dur: Number(t.durationMs) || 0,
      img: this.coverUrl(cov, '100x100'),
      imgLarge: this.coverUrl(cov, '600x600'),
      albumId: album.id ? String(album.id) : '',
      artistId: (t.artists && t.artists[0] && t.artists[0].id) ? String(t.artists[0].id) : '',
      starred: this.likedSet.has(id) || Boolean(t.liked)
    };
  }

  mapAlbum(a) {
    if (!a || !a.id) return null;
    const cov = a.coverUri || a.ogImage || '';
    const artistName = (a.artists || []).map(x => (typeof x === 'string' ? x : x?.name)).filter(Boolean).join(', ');
    return {
      type: 'album',
      id: String(a.id),
      name: a.title || 'Album',
      sub: ['Album', artistName, a.year ? String(a.year) : ''].filter(Boolean).join(' \u2022 '),
      img: this.coverUrl(cov, '200x200'),
      imgLarge: this.coverUrl(cov, '600x600')
    };
  }

  mapArtist(a) {
    if (!a || !a.id) return null;
    const cov = (a.cover && a.cover.uri) || a.ogImage || '';
    const tracksCnt = a.counts?.tracks ? `${a.counts.tracks} songs` : '';
    const albumsCnt = a.counts?.directAlbums ? `${a.counts.directAlbums} albums` : '';
    return {
      type: 'artist',
      id: String(a.id),
      name: a.name || 'Unknown artist',
      sub: [albumsCnt, tracksCnt].filter(Boolean).join(' \u2022 ') || 'Yandex Music',
      img: this.coverUrl(cov, '200x200'),
      imgLarge: this.coverUrl(cov, '600x600')
    };
  }

  async signedIn() {
    if (!this.token) return false;
    try {
      await this.ensureAccount();
      return true;
    } catch {
      return false;
    }
  }

  async ensureAccount() {
    if (this.uid && this.accountName) return { uid: this.uid, name: this.accountName };
    const status = await this.api('/account/status');
    this.uid = status.account.uid;
    this.accountName = status.account.displayName || status.account.login || `ID ${this.uid}`;
    return { uid: this.uid, name: this.accountName };
  }

  async account() {
    const a = await this.ensureAccount();
    return { name: a.name, handle: a.name };
  }

  async setToken(rawToken) {
    const clean = String(rawToken || '').trim().replace(/^OAuth\s+/i, '');
    if (!clean) throw new Error('The token is empty.');
    this.saveToken(clean);
    this.uid = null;
    this.accountName = '';
    const acc = await this.ensureAccount();
    return { name: acc.name, handle: acc.name };
  }

  login() {
    return new Promise((resolve, reject) => {
      const authUrl = `https://oauth.yandex.ru/authorize?response_type=token&client_id=${YM_CLIENT_ID}`;
      let done = false;
      const win = new BrowserWindow({
        width: 480,
        height: 660,
        autoHideMenuBar: true,
        title: 'Sign in to Yandex Music',
        webPreferences: { nodeIntegration: false, contextIsolation: true }
      });

      const checkUrl = async (url) => {
        if (done || !url || !url.includes('access_token=')) return;
        const hash = url.split('#')[1] || url.split('?')[1] || '';
        const token = new URLSearchParams(hash).get('access_token');
        if (token) {
          done = true;
          try {
            const res = await this.setToken(token);
            if (!win.isDestroyed()) win.close();
            resolve(res);
          } catch (e) {
            if (!win.isDestroyed()) win.close();
            reject(e);
          }
        }
      };

      win.webContents.on('will-redirect', (_, url) => checkUrl(url));
      win.webContents.on('did-navigate', (_, url) => checkUrl(url));
      win.webContents.on('did-navigate-in-page', (_, url) => checkUrl(url));
      win.on('closed', () => {
        if (!done) reject(new Error('The sign-in window was closed.'));
      });
      win.loadURL(authUrl);
    });
  }

  async resolveDirectCdnUrl(trackId) {
    const cached = this.streamCache.get(trackId);
    if (cached && cached.expiresAt > Date.now()) {
      return cached.url;
    }

    try {
      const ts = Math.floor(Date.now() / 1000);
      const quality = 'normal';
      const codecs = 'mp3,aac';
      const transport = 'raw';
      const signRaw = `${ts}${trackId}${quality}${codecs}${transport}`;
      const sign = crypto.createHmac('sha256', SIGN_SALT).update(signRaw).digest('base64');
      const params = new URLSearchParams({
        ts: String(ts),
        trackId: String(trackId),
        quality,
        codecs,
        transport,
        sign
      });
      const info = await this.api(`/get-file-info?${params.toString()}`);
      const directUrl = info?.downloadInfo?.url || info?.url;
      if (directUrl && directUrl.startsWith('http')) {
        this.streamCache.set(trackId, { url: directUrl, expiresAt: Date.now() + 90 * 1000 });
        return directUrl;
      }
    } catch {}

    const infos = await this.api(`/tracks/${encodeURIComponent(trackId)}/download-info`);
    if (!Array.isArray(infos) || !infos.length) {
      throw new Error('Yandex Music has no sound for this song.');
    }

    const sorted = infos.slice().sort((a, b) => {
      const aMp3 = a.codec === 'mp3' ? 1000 : 0;
      const bMp3 = b.codec === 'mp3' ? 1000 : 0;
      return (bMp3 + (b.bitrateInKbps || 0)) - (aMp3 + (a.bitrateInKbps || 0));
    });

    for (const item of sorted) {
      try {
        const infoUrlObj = new URL(item.downloadInfoUrl);
        infoUrlObj.searchParams.set('format', 'json');
        const diRes = await fetch(infoUrlObj.toString(), {
          headers: {
            'Authorization': `OAuth ${this.token}`,
            'User-Agent': 'Yandex-Music-API'
          }
        });
        if (!diRes.ok) continue;

        const text = await diRes.text();
        let host, filePath, ts, s;
        if (text.trim().startsWith('{')) {
          const j = JSON.parse(text);
          host = j.host; filePath = j.path; ts = j.ts; s = j.s;
        } else {
          host = (text.match(/<host>([^<]+)<\/host>/) || [])[1];
          filePath = (text.match(/<path>([^<]+)<\/path>/) || [])[1];
          ts = (text.match(/<ts>([^<]+)<\/ts>/) || [])[1];
          s = (text.match(/<s>([^<]+)<\/s>/) || [])[1];
        }
        if (!host || !filePath || !ts || !s) continue;

        const normalizedPath = filePath.startsWith('/') ? filePath : `/${filePath}`;
        const md5 = crypto
          .createHash('md5')
          .update(`${SIGN_SALT}${normalizedPath.slice(1)}${s}`)
          .digest('hex');

        const prefix = item.codec === 'aac' ? 'get-aac' : 'get-mp3';
        const finalUrl = `https://${host}/${prefix}/${md5}/${ts}${normalizedPath}`;
        this.streamCache.set(trackId, { url: finalUrl, expiresAt: Date.now() + 90 * 1000 });
        return finalUrl;
      } catch {}
    }

    throw new Error('Yandex Music gave no working link for this song.');
  }

  async stream(id) {
    const cleanId = String(id || '').replace(/^ym:/, '').split(':')[0].trim();
    if (!cleanId || cleanId === 'undefined') {
      throw new Error('This song could not be found.');
    }
    await this.resolveDirectCdnUrl(cleanId);
    const localProxyUrl = `http://127.0.0.1:${this.proxyPort}/ym-stream?id=${encodeURIComponent(cleanId)}`;
    return { url: localProxyUrl, track: { id: cleanId } };
  }

  async wave(queueLastId = null) {
    const q = queueLastId ? `?settings2=true&queue=${encodeURIComponent(queueLastId)}` : '?settings2=true';
    const data = await this.api(`/rotor/station/user:onyourwave/tracks${q}`);
    this.rotorBatchId = data.batchId || this.rotorBatchId;
    return (data.sequence || []).map(x => this.mapTrack(x.track)).filter(Boolean);
  }

  async waveFeedback(type, trackId = null, seconds = 0) {
    const q = this.rotorBatchId ? `?batch-id=${encodeURIComponent(this.rotorBatchId)}` : '';
    const body = {
      type,
      timestamp: new Date().toISOString(),
      from: 'desktop-home-rup_main-radio-default'
    };
    if (trackId) body.trackId = String(trackId).split(':')[0];
    if (seconds) body.totalPlayedSeconds = Number(seconds) || 0;
    return this.api(`/rotor/station/user:onyourwave/feedback${q}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    });
  }

  async fetchTracksByIds(cleanIds) {
    if (!cleanIds.length) return [];
    const out = [];
    for (let i = 0; i < cleanIds.length; i += 50) {
      const chunk = cleanIds.slice(i, i + 50);
      try {
        const tracks = await this.api(`/tracks?track-ids=${encodeURIComponent(chunk.join(','))}`);
        if (Array.isArray(tracks)) {
          out.push(...tracks.map(t => this.mapTrack(t)).filter(Boolean));
        }
      } catch {
        const params = new URLSearchParams();
        params.append('track-ids', chunk.join(','));
        const tracks = await this.api('/tracks', {
          method: 'POST',
          headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
          body: params.toString()
        });
        if (Array.isArray(tracks)) {
          out.push(...tracks.map(t => this.mapTrack(t)).filter(Boolean));
        }
      }
    }
    return out;
  }

  async liked() {
    const { uid } = await this.ensureAccount();
    const res = await this.api(`/users/${uid}/likes/tracks`);
    const list = (res && res.library && res.library.tracks) || [];
    this.likedIdsCache = list.map(t => String(t.id).split(':')[0]).filter(Boolean);
    this.likedSet = new Set(this.likedIdsCache);
    return this.fetchTracksByIds(this.likedIdsCache.slice(0, 150));
  }

  async likedSlice(offset = 150, limit = 150) {
    if (!this.likedIdsCache.length) {
      const { uid } = await this.ensureAccount();
      const res = await this.api(`/users/${uid}/likes/tracks`);
      const list = (res && res.library && res.library.tracks) || [];
      this.likedIdsCache = list.map(t => String(t.id).split(':')[0]).filter(Boolean);
      this.likedSet = new Set(this.likedIdsCache);
    }
    const start = Math.max(0, Number(offset) || 0);
    const count = Math.max(1, Number(limit) || 150);
    const sliceIds = this.likedIdsCache.slice(start, start + count);
    const items = await this.fetchTracksByIds(sliceIds);
    return {
      items,
      total: this.likedIdsCache.length,
      hasMore: start + count < this.likedIdsCache.length
    };
  }

  // Объединяем собственные плейлисты (/playlists/list) И сохраненные/лайкнутые плейлисты (/likes/playlists)
  async playlists() {
    const { uid } = await this.ensureAccount();
    const [ownRes, likedPlRes] = await Promise.allSettled([
      this.api(`/users/${uid}/playlists/list`),
      this.api(`/users/${uid}/likes/playlists`)
    ]);

    const result = [];
    const seen = new Set();

    if (ownRes.status === 'fulfilled' && Array.isArray(ownRes.value)) {
      for (const p of ownRes.value) {
        const ownerUid = p.owner?.uid || uid;
        const id = `${ownerUid}:${p.kind}`;
        if (seen.has(id)) continue;
        seen.add(id);
        result.push({
          id,
          name: p.title || 'Playlist',
          sub: `${p.trackCount || 0} songs`,
          img: this.coverUrl(p.ogImage || p.cover?.uri, '200x200'),
          own: true
        });
      }
    }

    if (likedPlRes.status === 'fulfilled' && Array.isArray(likedPlRes.value)) {
      for (const entry of likedPlRes.value) {
        const p = entry?.playlist || entry;
        if (!p || !p.kind) continue;
        const ownerUid = p.owner?.uid || p.uid || uid;
        const id = `${ownerUid}:${p.kind}`;
        if (seen.has(id)) continue;
        seen.add(id);
        const author = p.owner?.name || p.owner?.login || '';
        result.push({
          id,
          name: p.title || 'Playlist',
          sub: [author, `${p.trackCount || 0} songs`].filter(Boolean).join(' \u2022 '),
          img: this.coverUrl(p.ogImage || p.cover?.uri, '200x200'),
          own: String(ownerUid) === String(uid)
        });
      }
    }

    return result;
  }

  async playlist(plId) {
    const { uid } = await this.ensureAccount();
    const [ownerUid, kind] = String(plId).includes(':') ? String(plId).split(':') : [uid, plId];
    const pl = await this.api(`/users/${ownerUid}/playlists/${kind}`);
    return (pl.tracks || []).map(x => this.mapTrack(x.track || x)).filter(Boolean);
  }

  // Подписки на исполнителей (/users/{uid}/likes/artists)
  async likedArtists() {
    const { uid } = await this.ensureAccount();
    const list = await this.api(`/users/${uid}/likes/artists`);
    if (!Array.isArray(list)) return [];
    return list.map(item => this.mapArtist(item?.artist || item)).filter(Boolean);
  }

  // Экран «Открывайте для себя новую музыку» (ythome): волна + персональные/сохраненные плейлисты
  async home() {
    const [waveRes, plRes] = await Promise.allSettled([
      this.wave(),
      this.playlists()
    ]);
    const sections = [];
    if (waveRes.status === 'fulfilled' && waveRes.value.length) {
      sections.push({ title: 'My Wave · Recommended for you', items: waveRes.value });
    }
    if (plRes.status === 'fulfilled' && plRes.value.length) {
      sections.push({
        title: 'Your and saved playlists',
        items: plRes.value.map(p => ({
          type: 'playlist',
          id: p.id,
          name: p.name,
          sub: p.sub,
          img: p.img
        }))
      });
    }
    return sections;
  }

  // Лайк и дofлайк трека в Yandex Music (POST /users/{uid}/likes/tracks/add-multiple и /remove)
  getWaveSettings() {
    try {
      const cfgPath = path.join(this.userDataDir, 'ym-wave-settings.json');
      if (fs.existsSync(cfgPath)) return JSON.parse(fs.readFileSync(cfgPath, 'utf8'));
    } catch {}
    return { moodEnergy: '', diversity: '', language: '' };
  }

  async setWaveSettings(opts = {}) {
    const clean = {
      moodEnergy: String(opts.moodEnergy || '').trim(),
      diversity: String(opts.diversity || '').trim(),
      language: String(opts.language || '').trim()
    };
    try {
      const cfgPath = path.join(this.userDataDir, 'ym-wave-settings.json');
      fs.writeFileSync(cfgPath, JSON.stringify(clean, null, 2), 'utf8');
    } catch {}
    try {
      await this.api('/rotor/station/user:onyourwave/settings2', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(clean)
      });
    } catch {}
    return clean;
  }

  async likedAlbums() {
    const { uid } = await this.ensureAccount();
    const res = await this.api(`/users/${uid}/likes/albums`);
    const rawList = Array.isArray(res) ? res : (res?.albums || []);
    if (!rawList.length) return [];

    // Собираем ID альбомов (API /likes/albums возвращает { id, timestamp } без названий)
    const ids = rawList.map(entry => String(entry?.album?.id || entry?.id || '')).filter(id => /^\d+$/.test(id));
    if (!ids.length) return [];

    let fullAlbums = [];
    for (let i = 0; i < ids.length; i += 50) {
      const chunk = ids.slice(i, i + 50);
      try {
        const params = new URLSearchParams();
        params.append('album-ids', chunk.join(','));
        const batch = await this.api('/albums', { method: 'POST', body: params });
        if (Array.isArray(batch)) fullAlbums.push(...batch);
      } catch {
        try {
          const batchGet = await this.api(`/albums?album-ids=${chunk.join(',')}`);
          if (Array.isArray(batchGet)) fullAlbums.push(...batchGet);
        } catch {}
      }
    }

    const byId = new Map(fullAlbums.filter(Boolean).map(a => [String(a.id), a]));
    return ids.map(id => {
      const a = byId.get(id);
      if (!a || !a.title) return null;
      const artistName = Array.isArray(a.artists) && a.artists.length
        ? a.artists.map(x => x.name).filter(Boolean).join(', ')
        : '';
      const year = a.year ? String(a.year) : '';
      return {
        type: 'album',
        id: String(a.id),
        name: a.title,
        sub: ['Album', artistName, year].filter(Boolean).join(' • '),
        img: a.coverUri ? 'https://' + String(a.coverUri).replace('%%', '200x200') : '',
        imgLarge: a.coverUri ? 'https://' + String(a.coverUri).replace('%%', '600x600') : ''
      };
    }).filter(Boolean);
  }

  async lyrics(trackId) {
    const cleanId = String(trackId || '').replace(/^ym:/, '').split(':')[0].trim();
    if (!/^\d+$/.test(cleanId)) return null;

    // 1. Официальный эндпоинт построчных LRC-текстов Yandex Music с HMAC-подписью
    try {
      const ts = Math.floor(Date.now() / 1000);
      const sign = crypto
        .createHmac('sha256', 'p93jhgh689SBReK6ghtw62')
        .update(`${cleanId}${ts}`)
        .digest('base64');
      const q = new URLSearchParams({
        format: 'LRC',
        timeStamp: String(ts),
        sign
      });
      const meta = await this.api(`/tracks/${cleanId}/lyrics?${q.toString()}`);
      if (meta && meta.downloadUrl) {
        const lrcRes = await fetch(meta.downloadUrl, {
          headers: { 'User-Agent': 'YandexMusicAndroid/24023621' }
        });
        if (lrcRes.ok) {
          const lrcText = await lrcRes.text();
          if (lrcText && lrcText.trim()) {
            const hasTimestamps = /\[\d{1,2}:\d{2}(?:\.\d{1,3})?\]/.test(lrcText);
            return {
              syncedLyrics: hasTimestamps ? lrcText : '',
              plainLyrics: lrcText.replace(/\[\d{1,2}:\d{2}(?:\.\d{1,3})?\]/g, '').trim(),
              source: 'yandex'
            };
          }
        }
      }
    } catch {}

    // 2. Fallback на обычный текст of supplement
    try {
      const supp = await this.api(`/tracks/${cleanId}/supplement`);
      const fullLyrics = supp?.lyrics?.fullLyrics;
      if (fullLyrics && String(fullLyrics).trim()) {
        return {
          syncedLyrics: '',
          plainLyrics: String(fullLyrics).trim(),
          source: 'yandex'
        };
      }
    } catch {}

    return null;
  }

  async isLiked(trackId) {
    const cleanId = String(trackId || '').replace(/^ym:/, '').split(':')[0].trim();
    if (!/^\d+$/.test(cleanId)) return { liked: false };
    try {
      if (!this.likedSet || this.likedSet.size === 0) {
        const { uid } = await this.ensureAccount();
        const res = await this.api(`/users/${uid}/likes/tracks`);
        const list = (res && res.library && res.library.tracks) || [];
        this.likedIdsCache = list.map(t => String(t.id).split(':')[0]).filter(Boolean);
        this.likedSet = new Set(this.likedIdsCache);
      }
      return { liked: this.likedSet.has(cleanId) };
    } catch {
      return { liked: false };
    }
  }

  async like(ids) {
    const { uid } = await this.ensureAccount();
    const list = (Array.isArray(ids) ? ids : [ids])
      .map(x => String(x || '').replace(/^ym:/, '').split(':')[0].trim())
      .filter(id => /^\d+$/.test(id));
    if (!list.length) throw new Error('This song could not be found.');

    const params = new URLSearchParams();
    params.append('track-ids', list.join(','));
    await this.api(`/users/${uid}/likes/tracks/add-multiple`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: params.toString()
    });
    for (const id of list) {
      this.likedSet.add(id);
      if (!this.likedIdsCache.includes(id)) this.likedIdsCache.unshift(id);
    }
    return true;
  }

  async unlike(ids) {
    const { uid } = await this.ensureAccount();
    const list = (Array.isArray(ids) ? ids : [ids])
      .map(x => String(x || '').replace(/^ym:/, '').split(':')[0].trim())
      .filter(id => /^\d+$/.test(id));
    if (!list.length) throw new Error('This song could not be found.');

    const params = new URLSearchParams();
    params.append('track-ids', list.join(','));
    await this.api(`/users/${uid}/likes/tracks/remove`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: params.toString()
    });
    const gone = new Set(list);
    for (const id of list) this.likedSet.delete(id);
    this.likedIdsCache = this.likedIdsCache.filter(id => !gone.has(id));
    return true;
  }

  async findPage(query, filter = '', pageToken = '0') {
    const page = Number(pageToken) || 0;
    const typeMap = { songs: 'track', albums: 'album', artists: 'artist', playlists: 'playlist' };
    const searchType = typeMap[filter] || 'all';
    const data = await this.api(`/search?text=${encodeURIComponent(query)}&type=${searchType}&page=${page}`);
    const items = [];

    if (data.tracks?.results) items.push(...data.tracks.results.map(t => this.mapTrack(t)).filter(Boolean));
    if (data.albums?.results) items.push(...data.albums.results.map(a => this.mapAlbum(a)).filter(Boolean));
    if (data.artists?.results) items.push(...data.artists.results.map(a => this.mapArtist(a)).filter(Boolean));
    if (data.playlists?.results) {
      items.push(...data.playlists.results.map(p => ({
        type: 'playlist',
        id: `${p.owner?.uid || 0}:${p.kind}`,
        name: p.title || 'Playlist',
        sub: [p.owner?.name || '', `${p.trackCount || 0} songs`].filter(Boolean).join(' \u2022 '),
        img: this.coverUrl(p.ogImage || p.cover?.uri, '200x200')
      })));
    }

    const total = data.tracks?.total || data.albums?.total || data.artists?.total || 0;
    const hasMore = (page + 1) * 20 < total;
    return { items, next: hasMore ? String(page + 1) : '' };
  }

  async album(albumId) {
    const cleanId = String(albumId).replace(/^ym-album:/, '');
    const data = await this.api(`/albums/${encodeURIComponent(cleanId)}/with-tracks`);
    const tracks = [];
    for (const vol of (data.volumes || [])) {
      for (const t of vol) {
        const mapped = this.mapTrack(t);
        if (mapped) tracks.push(mapped);
      }
    }
    return tracks;
  }

  // Строка 1055 ytm.js: ytCall('artist', r.id) ожидает плоский массив треков этого конкретного артиста!
  async artist(artistId) {
    const cleanId = String(artistId).replace(/^ym-artist:/, '');
    const seen = new Set();
    const songs = [];

    try {
      const brief = await this.api(`/artists/${encodeURIComponent(cleanId)}/brief-info`);
      if (Array.isArray(brief?.popularTracks)) {
        for (const t of brief.popularTracks) {
          const mapped = this.mapTrack(t);
          if (mapped && !seen.has(mapped.id)) {
            seen.add(mapped.id);
            songs.push(mapped);
          }
        }
      }
    } catch {}

    const pageSize = 100;
    for (let page = 0; page < 30; page++) {
      try {
        const res = await this.api(`/artists/${encodeURIComponent(cleanId)}/tracks?page=${page}&page-size=${pageSize}`);
        const list = Array.isArray(res?.tracks) ? res.tracks : [];
        if (!list.length) break;
        for (const t of list) {
          const mapped = this.mapTrack(t);
          if (mapped && !seen.has(mapped.id)) {
            seen.add(mapped.id);
            songs.push(mapped);
          }
        }
        const total = Number(res?.pager?.total) || 0;
        if (list.length < pageSize || (total > 0 && (page + 1) * pageSize >= total)) break;
      } catch {
        break;
      }
    }

    return songs;
  }

  async scrobble(trackId, finished = false, playedSec = 0) {
    try {
      const { uid } = await this.ensureAccount();
      const params = new URLSearchParams({
        'track-id': String(trackId).split(':')[0],
        'from': 'desktop-win-default',
        'play-id': crypto.randomUUID(),
        'uid': String(uid),
        'timestamp': new Date().toISOString(),
        'total-played-seconds': String(Math.floor(playedSec || 0)),
        'end-position-seconds': String(Math.floor(playedSec || 0))
      });
      await this.api('/play-audio', {
        method: 'POST',
        headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
        body: params.toString()
      });
    } catch {}
    return true;
  }
}

// what the page may ask for (never the token itself, nor a request to another address)
const CALLS = new Set(['signedIn', 'login', 'setToken', 'logout', 'account', 'stream', 'wave', 'waveFeedback', 'getWaveSettings', 'setWaveSettings',
  'liked', 'likedSlice', 'likedAlbums', 'likedArtists', 'playlists', 'playlist', 'home', 'lyrics', 'isLiked', 'like', 'unlike',
  'findPage', 'album', 'artist', 'scrobble']);

function register(ipcMain, app) {
  const ym = new YandexMusicBackend(app.getPath('userData'));
  ipcMain.handle('ymapi', async (_e, fn, args = []) => {
    if (!CALLS.has(fn)) {
      throw new Error(`Unknown ymapi method: ${fn}`);
    }
    return ym[fn](...(Array.isArray(args) ? args : [args]));
  });
}

module.exports = { register, YandexMusicBackend, CALLS };
