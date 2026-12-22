/* Soranix for Android: runs the desktop app's service code (navidrome-main.js, plex-main.js, radio-main.js, tunein-main.js...) as it
   is, in the page. Those files were written for the desktop's Node side; the few Node and
   Electron pieces they use are stood in for here:
   - fs: their one settings file (navidrome.json, plex.json), kept locked with a key in Android's
     keystore (SoranixNative.keep / read / forget), loaded before the service starts;
   - crypto: MD5 (Subsonic's login token), random bytes, random UUIDs;
   - fetch: made by Android (CapacitorHttp), so any server can be asked (your own server's http
     address too, which the page itself may not ask);
   - safeStorage: nothing more to lock (the whole file is locked in the keystore);
   - shell.openExternal: the phone's browser (Plex's sign-in page).
   Links they give the player (songs, cover art) go through the app's relay when the page can't
   use them directly (plain http, or no cross-site header for the equalizer). */
(() => {
  const P = () => window.Capacitor?.Plugins || {};
  const N = () => P().SoranixNative;
  const warn = (what, e) => (window.sxWarn ? window.sxWarn(what, e) : console.warn('[sx] ' + what + ':', e?.message || e));   // (android.js)

  // ---- Buffer, the part they use: bytes (Uint8Array) that also read and write text
  const b64 = (s, url) => { s = String(s); if (url) { s = s.replace(/-/g, '+').replace(/_/g, '/'); while (s.length % 4) s += '='; } return Uint8Array.from(atob(s), c => c.charCodeAt(0)); };
  class Buf extends Uint8Array {
    static from(v, enc) {
      if (v instanceof Uint8Array || Array.isArray(v)) return new Buf(v);
      if (v instanceof ArrayBuffer) return new Buf(new Uint8Array(v));
      const s = String(v);
      if (enc === 'base64' || enc === 'base64url') return new Buf(b64(s, enc === 'base64url'));
      if (enc === 'hex') return new Buf((s.match(/../g) || []).map(h => parseInt(h, 16)));
      if (enc === 'latin1' || enc === 'binary') return new Buf(Uint8Array.from(s, c => c.charCodeAt(0) & 255));
      return new Buf(new TextEncoder().encode(s));
    }
    static alloc(n) { return new Buf(n); }
    static concat(list) { const out = new Buf(list.reduce((n, b) => n + b.length, 0)); let at = 0; for (const b of list) { out.set(b, at); at += b.length; } return out; }
    toString(enc) {
      if (enc === 'base64' || enc === 'base64url') {
        let s = ''; for (let i = 0; i < this.length; i += 8192) s += String.fromCharCode.apply(null, this.subarray(i, i + 8192));
        s = btoa(s); return enc === 'base64url' ? s.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') : s;
      }
      if (enc === 'hex') return Array.from(this, b => b.toString(16).padStart(2, '0')).join('');
      if (enc === 'latin1' || enc === 'binary') { let s = ''; for (const b of this) s += String.fromCharCode(b); return s; }
      return new TextDecoder().decode(this);
    }
  }

  // ---- MD5 (RFC 1321), for Subsonic's token = md5(password + salt)
  function md5(bytes) {
    const K = [], S = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    for (let i = 0; i < 64; i++) K[i] = Math.floor(Math.abs(Math.sin(i + 1)) * 2 ** 32) >>> 0;
    const n = bytes.length, words = new Uint32Array((((n + 8) >>> 6) + 1) * 16);
    for (let i = 0; i < n; i++) words[i >> 2] |= bytes[i] << ((i % 4) * 8);
    words[n >> 2] |= 0x80 << ((n % 4) * 8);
    words[words.length - 2] = (n * 8) >>> 0; words[words.length - 1] = Math.floor(n / 0x20000000);
    let a0 = 0x67452301, b0 = 0xefcdab89, c0 = 0x98badcfe, d0 = 0x10325476;
    for (let o = 0; o < words.length; o += 16) {
      let a = a0, b = b0, c = c0, d = d0;
      for (let i = 0; i < 64; i++) {
        let f, g;
        if (i < 16) { f = (b & c) | (~b & d); g = i; }
        else if (i < 32) { f = (d & b) | (~d & c); g = (5 * i + 1) % 16; }
        else if (i < 48) { f = b ^ c ^ d; g = (3 * i + 5) % 16; }
        else { f = c ^ (b | ~d); g = (7 * i) % 16; }
        const t = d; d = c; c = b;
        const x = (a + f + K[i] + words[o + g]) >>> 0, s = S[(i >> 4) * 4 + (i % 4)];
        b = (b + ((x << s) | (x >>> (32 - s)))) >>> 0; a = t;
      }
      a0 = (a0 + a) >>> 0; b0 = (b0 + b) >>> 0; c0 = (c0 + c) >>> 0; d0 = (d0 + d) >>> 0;
    }
    const out = new Uint8Array(16);
    [a0, b0, c0, d0].forEach((w, i) => { for (let k = 0; k < 4; k++) out[i * 4 + k] = (w >>> (8 * k)) & 255; });
    return out;
  }
  const crypto_ = {
    createHash(alg) {
      if (alg !== 'md5') throw new Error('only md5 here');
      const parts = [];
      const h = { update(v) { parts.push(...Buf.from(v)); return h; }, digest(enc) { return new Buf(md5(Uint8Array.from(parts))).toString(enc); } };
      return h;
    },
    randomBytes: n => new Buf(crypto.getRandomValues(new Uint8Array(n))),
    randomUUID: () => crypto.randomUUID(),
  };

  // ---- fs: each service's one settings file, in memory, locked in the keystore
  const FILES = new Map();
  const fileKey = p => 'file:' + String(p).split('/').pop();
  const fs_ = {
    readFileSync(p) { if (!FILES.has(fileKey(p))) { const e = new Error('ENOENT: ' + p); e.code = 'ENOENT'; throw e; } return FILES.get(fileKey(p)); },
    writeFileSync(p, data) { const k = fileKey(p), v = String(data); FILES.set(k, v); N()?.keep({ name: k, value: v }).catch(e => warn('could not keep ' + k.slice(5), e)); },
    rmSync(p) { const k = fileKey(p); FILES.delete(k); N()?.forget({ name: k }).catch(e => warn('could not forget ' + k.slice(5), e)); },
    existsSync: p => FILES.has(fileKey(p)),
    mkdirSync() {},
  };
  const path_ = {
    join: (...a) => a.join('/').replace(/\/+/g, '/'),
    basename: p => String(p).split('/').pop(),
    dirname: p => String(p).replace(/\/[^/]*$/, '') || '/',
    extname: p => { const m = /\.[^./]*$/.exec(String(p).split('/').pop()); return m ? m[0] : ''; },
  };
  const electron_ = {
    safeStorage: { isEncryptionAvailable: () => true, encryptString: s => Buf.from(s), decryptString: b => new TextDecoder().decode(b) },
    shell: { openExternal: url => N()?.openUrl({ url: String(url) }) },
  };

  // ---- fetch, by Android
  async function fetch_(url, opts = {}) {
    const headers = {};
    if (opts.headers) for (const [k, v] of Object.entries(opts.headers)) headers[k] = String(v);
    // a form (Navidrome sends its requests as one): sent as the browser would
    let data = opts.body;
    if (data instanceof URLSearchParams) {
      data = data.toString();
      if (!Object.keys(headers).some(k => k.toLowerCase() === 'content-type')) headers['Content-Type'] = 'application/x-www-form-urlencoded;charset=UTF-8';
    }
    let r;
    try {
      r = await P().CapacitorHttp.request({ url: String(url), method: opts.method || 'GET', headers, data,
        responseType: 'text', connectTimeout: 20000, readTimeout: 30000 });
    } catch (e) { throw new TypeError('fetch failed: ' + (e.message || e)); }
    const text = typeof r.data === 'string' ? r.data : JSON.stringify(r.data ?? '');
    const h = Object.fromEntries(Object.entries(r.headers || {}).map(([k, v]) => [k.toLowerCase(), v]));
    return { ok: r.status >= 200 && r.status < 300, status: r.status, url: r.url || String(url),
      headers: { get: k => h[String(k).toLowerCase()] ?? null },
      text: async () => text, json: async () => JSON.parse(text) };
  }

  // the page's own asks to a site that doesn't let other sites read its answers: Deezer (Spotify's
  // Discover finds artists like yours there; the desktop adds the cross-site header itself, main.js)
  const PAGE_FETCH = window.fetch;
  const BY_ANDROID = /^https:\/\/api\.deezer\.com\//;
  window.fetch = (url, opts) => (BY_ANDROID.test(typeof url === 'string' ? url : url?.url || '') ? fetch_(url, opts) : PAGE_FETCH.call(window, url, opts));

  const CHROME = (/Chrome\/([\d.]+)/.exec(navigator.userAgent) || [])[1] || '140.0.0.0';
  // ---- the player's links: through the relay where the page can't use them as they are
  let relay = null;
  const viaRelay = async (url, always) => {
    if (typeof url !== 'string' || !/^https?:\/\//.test(url)) return url;
    if (!always && url.startsWith('https://')) return url;
    relay ||= (await N().relay()).base;
    await N().relayAllow({ host: new URL(url).host });
    return relay + encodeURIComponent(url);
  };
  async function fixLinks(v, fn, direct) {
    if (typeof v === 'string') return viaRelay(v, false);
    if (Array.isArray(v)) return Promise.all(v.map(x => fixLinks(x, fn, direct)));
    if (v && typeof v === 'object') {
      const out = {};
      // (a web page's address, opened in the phone's browser, stays as it is)
      for (const [k, x] of Object.entries(v)) out[k] = k === 'link' ? x : fn === 'stream' && k === 'url' ? await viaRelay(x, !direct) : await fixLinks(x, fn, direct);
      return out;
    }
    return v;
  }

  // ---- loading a desktop file: its source, run with the stand-ins above
  // (no DNS lookups here: Radio Browser's list of servers falls back to its fixed one)
  const dns_ = { promises: { resolve4: async () => { throw new Error('not on Android'); }, reverse: async () => [] } };
  // (your own server's certificate: Android itself decides, there's no Soranix question about it here)
  const trust_ = { look: async () => null, serverFetch: (url, opts) => fetch_(url, opts) };
  function run(src, local) {
    const mod = { exports: {} };
    const req = name => ({ fs: fs_, path: path_, crypto: crypto_, dns: dns_, electron: electron_, './server-trust.js': trust_, './package.json': { version: '1.0.0' }, ...local })[name]
      ?? (() => { throw new Error('not on Android: ' + name); })();
    new Function('require', 'module', 'exports', 'Buffer', 'fetch', 'process', src)(req, mod, mod.exports, Buf, fetch_, { platform: 'android', env: {}, versions: { chrome: CHROME } });
    return mod.exports;
  }
  async function loadMain(file, ipcName, keys, registerWith, streamsDirect, deps = []) {
    for (const k of keys) {
      const r = await N()?.read({ name: 'file:' + k }).catch(() => ({}));
      if (r?.value != null) FILES.set('file:' + k, r.value);
    }
    // (a desktop file it requires, like tunein-main.js's './radio-main': run the same way first)
    const local = {};
    for (const dep of deps) local['./' + dep.replace(/\.js$/, '')] = run(await (await fetch(dep)).text(), local);
    const mod = { exports: run(await (await fetch(file)).text(), local) };
    const handlers = {};
    const ipcMain = { handle: (n, h) => { handlers[n] = h; } }, app = { getPath: () => '/data', isPackaged: true };
    if (registerWith) registerWith(mod.exports, ipcMain, app); else mod.exports.register(ipcMain, app);
    const call = async (fn, args) => fixLinks(await handlers[ipcName](null, fn, args), fn, streamsDirect);
    call.handlers = handlers;
    return call;
  }

  // each service as soon as it's asked for (its settings file read first)
  const lazy = (file, ipc, keys) => { let p = null; return (fn, args) => (p ||= loadMain(file, ipc, keys)).then(call => call(fn, args)); };
  window.desktop = window.desktop || {};
  window.desktop.ndapi = lazy('navidrome-main.js', 'ndapi', ['navidrome.json']);
  window.desktop.pxapi = lazy('plex-main.js', 'pxapi', ['plex.json']);
  window.desktop.services = [...(window.desktop.services || []), 'nd', 'px', 'rb', 'ti'];
  // Radio Browser (radio-main.js): a station's stream through the relay (most are plain http,
  // which this page may not play, and none allow the cross-site read the equalizer needs). An HLS
  // station's playlist stays as it is: hls.js asks for it and its pieces through the relay itself
  // (android-radio.js), so the pieces' addresses are found next to the playlist's own.
  let rbP = null;
  window.sxRelay = url => viaRelay(url, true);
  window.desktop.rbapi = async (fn, args) => {
    // (the song on air, read from the stream in Java: the page can't read a live stream bit by bit)
    const call = await (rbP ||= loadMain('radio-main.js', 'rbapi', ['radio.json'],
      (exports, ipcMain, app) => exports.register(ipcMain, app, { icyTitle: url => N().icyTitle({ url }).then(r => r.title || '') })));
    if (fn !== 'stream') return call(fn, args);
    const s = await call.handlers.rbapi(null, fn, args);
    return { ...s, url: s.hls ? s.url : await viaRelay(s.url, true), track: await fixLinks(s.track, fn, true) };
  };

  // TuneIn (tunein-main.js, which reads the song on air with radio-main.js's helpers): its stations
  // and episodes as Radio's, through the relay; an HLS one's playlist as it is (android-tunein.js
  // has hls.js ask through the relay); Favorites in tunein.json, locked in the keystore
  let tiP = null;
  window.desktop.tiapi = async (fn, args) => {
    const call = await (tiP ||= loadMain('tunein-main.js', 'tiapi', ['tunein.json'],
      (exports, ipcMain, app) => exports.register(ipcMain, app, { icyTitle: url => N().icyTitle({ url }).then(r => r.title || '') }), false, ['radio-main.js']));
    if (fn !== 'stream') return call(fn, args);
    const s = await call.handlers.tiapi(null, fn, args);
    return { ...s, url: s.hls ? s.url : await viaRelay(s.url, true), track: await fixLinks(s.track, fn, true) };
  };

  // ---- SoundCloud: the desktop's soundcloud-main.js, with stand-ins for Electron's window and
  // session: the window is a hidden page (android-hidden.js; shown to sign in or pass SoundCloud's
  // check), the session's cookies are the phone's own (your SoundCloud login), its request hooks
  // have nothing to do here (Android sets the page's browser name itself)
  function scRegister(exports, ipcMain, app) {
    const H = () => window.sxHidden;
    const HOSTS = ['https://soundcloud.com', 'https://api-v2.soundcloud.com', 'https://secure.soundcloud.com', 'https://api-auth.soundcloud.com'];
    const parse = str => String(str || '').split(/;\s*/).filter(Boolean).map(kv => { const i = kv.indexOf('='); return { name: kv.slice(0, i), value: kv.slice(i + 1) }; });
    let ua = '';
    const watchers = new Set(); let poll = 0, seen = new Map();
    const cookies = {
      async get({ url, name } = {}) {
        const r = await N().getCookies({ url: url || 'https://soundcloud.com' });
        return parse(r.cookie).filter(c => !name || c.name === name).map(c => ({ ...c, domain: '.soundcloud.com', path: '/', secure: true, httpOnly: true }));
      },
      async set({ url, name, value, domain, path, expirationDate, secure }) {
        let v = `${name}=${value}; Path=${path || '/'}`;
        if (domain) v += `; Domain=${domain}`;
        if (secure !== false) v += '; Secure';
        if (expirationDate) v += '; Expires=' + new Date(expirationDate * 1000).toUTCString();
        await N().setCookie({ url: url || 'https://soundcloud.com', value: v });
      },
      async remove(url, name) {
        for (const d of ['', '; Domain=.soundcloud.com', '; Domain=soundcloud.com'])
          await N().setCookie({ url, value: `${name}=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT${d}` });
      },
      // (Electron tells when a cookie changes; here they're looked at once a second while someone listens)
      on(ev, cb) {
        if (ev !== 'changed') return;
        watchers.add(cb);
        if (!poll) { cookies.get({}).then(l => { seen = new Map(l.map(c => [c.name, c.value])); }); poll = setInterval(async () => {
          const now = await cookies.get({}).catch(() => []);
          for (const c of now) if (seen.get(c.name) !== c.value) for (const w of [...watchers]) try { w({}, c, 'explicit', false); } catch (e) { console.warn(e); }
          seen = new Map(now.map(c => [c.name, c.value]));
        }, 1000); }
      },
      removeListener(ev, cb) { watchers.delete(cb); if (!watchers.size) { clearInterval(poll); poll = 0; } },
    };
    const nop = () => {};
    const ses = {
      cookies,
      setUserAgent(u) { ua = u; },
      getUserAgent: () => ua || H().UA,
      clearStorageData: () => N().clearCookies({ urls: HOSTS }),
      webRequest: { onBeforeSendHeaders: nop, onBeforeRequest: nop, onCompleted: nop, onErrorOccurred: nop, onHeadersReceived: nop },
      setPermissionRequestHandler: nop, setPermissionCheckHandler: nop, on: nop, removeAllListeners: nop,
    };
    let current = null;   // (one SoundCloud window, as on the desktop)
    class Emitter {
      constructor() { this.ev = {}; }
      on(e, cb) { (this.ev[e] ||= []).push(cb); return this; }
      once(e, cb) { const f = (...a) => { this.removeListener(e, f); cb(...a); }; return this.on(e, f); }
      removeListener(e, cb) { this.ev[e] = (this.ev[e] || []).filter(x => x !== cb); return this; }
      off(e, cb) { return this.removeListener(e, cb); }
      emit(e, ...a) { for (const cb of [...(this.ev[e] || [])]) try { cb(...a); } catch (err) { console.warn(err); } }
    }
    class Win extends Emitter {
      constructor() {
        super();
        this.dead = false; this.vis = false;
        const wc = this.webContents = new Emitter();
        Object.assign(wc, {
          session: ses,
          executeJavaScript: js => H().run('sc', js, 60000),
          isLoading: () => !H().view('sc')?.loaded,
          getURL: () => H().view('sc')?.url || '',
          send: nop, setWindowOpenHandler: nop, setUserAgent: u => { ua = u; }, isDestroyed: () => this.dead,
        });
        current = this;
        this.ready = H().open('sc', 'about:blank', null, ua || H().UA);
      }
      async loadURL(u) { await this.ready; await H().load('sc', u); }
      show() { this.vis = true; this.ready.then(() => H().show('sc', true)); }
      hide() { if (!this.vis) return; this.vis = false; H().show('sc', false); this.emit('hide'); }
      focus() {} setTitle() {} setMenu() {} setBounds() {} center() {}
      isVisible() { return this.vis; }
      isDestroyed() { return this.dead; }
      destroy() { if (this.dead) return; this.dead = true; H().close('sc'); if (current === this) current = null; this.emit('closed'); }
      close() { let stop = false; this.emit('close', { preventDefault: () => { stop = true; } }); if (!stop) this.destroy(); }
    }
    // the page's news: loads, and Back while it's in front (it hides, as closing the desktop window does)
    H().onNav((name, url, loaded, why) => {
      const w = current; if (name !== 'sc' || !w || w.dead) return;
      if (why === 'hidden') { if (w.vis) { w.vis = false; w.emit('hide'); } return; }
      if (loaded) { w.webContents.emit('did-finish-load'); w.webContents.emit('did-frame-finish-load', {}, true); }
      else { w.webContents.emit('did-start-navigation', {}, url, false, true); w.webContents.emit('did-navigate', {}, url); }
    });
    const open = u => N().openUrl({ url: String(u) });
    const chromeMajor = CHROME.split('.')[0];
    exports.register({
      ipcMain, app, BrowserWindow: Win, session: { fromPartition: () => ses, defaultSession: ses },
      shell: { openExternal: open, showItemInFolder: nop, openPath: nop }, openLink: open,
      getWin: () => ({ isDestroyed: () => false, webContents: { send: (ch, m) => { if (ch === 'ytm-event') H().ytmEvent(m); } } }),
      ICON: '', ROOT: '', isQuitting: () => false,
      CHROME_UA: H().UA, CHROME_MAJOR: chromeMajor,
      CH_BRANDS: (v, nb = '24') => `"Google Chrome";v="${v}", "Chromium";v="${v}", "Not_A Brand";v="${nb}"`,
    });
  }
  let scP = null;
  const scLoad = () => scP ||= loadMain('soundcloud-main.js', 'scapi', [], scRegister, true);
  window.desktop.scapi = (fn, args) => scLoad().then(c => c(fn, args));
  window.desktop.sc = (fn, ...rest) => scLoad().then(c => c.handlers.sc(null, fn, ...rest));
  window.desktop.services.push('sc');
})();
