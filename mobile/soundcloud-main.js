/* The Android app's own copy, until it uses SoundCloud's official API like the desktop's
   soundcloud-main.js: SoundCloud isn't offered on Android meanwhile (ytm.js, SVC_SWITCH). */
/* Soranix: SoundCloud, the desktop app's main-process part (moved here from main.js as it was, so
   the Android app can run it too, with its own stand-ins for the Electron pieces it uses):
   SoundCloud's web API with the site's public client id, a SoundCloud browser window for your
   sign-in, SoundCloud's human check and the changes its bot protection only takes from a page,
   and the window's session, which keeps your SoundCloud login. */
const fs = require('fs');
const path = require('path');

function register({ ipcMain, app, BrowserWindow, session, shell, getWin, openLink, ICON, ROOT, isQuitting, CHROME_UA, CHROME_MAJOR, CH_BRANDS, language }) {
  let scw = null;   // the SoundCloud window (scWindow)
  // ---------------------------------------------------------------- SoundCloud (test)
  // Like Aurora: Soranix asks SoundCloud's web API itself (api-v2.soundcloud.com, the API the
  // site's own player uses), with the site's public client id, and plays SoundCloud's own stream
  // links in its player (see ytm.js). You sign in with an authorized token from your own browser
  // (library > Sign in with authorized token): SoundCloud's own sign-in refuses browsers built
  // into apps. A SoundCloud browser window only opens for SoundCloud's human check; its session
  // keeps the SoundCloud login (and the check's pass) apart from everything else.
  const SC_URL = 'https://soundcloud.com/';
  const SC_WEB = 'https://soundcloud.com', SC_API = 'https://api-v2.soundcloud.com';
  // a desktop Chrome (the mobile site's page carries no list of scripts to find the client id in)
  const SC_UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36';
  const SC_VERIFY = 'SoundCloud wants to check that you are human: open Verify SoundCloud in the library and pass its check.';
  // sign-in pop-ups of the SoundCloud browser: same session (so the sign-in reaches the page),
  // a small window over it, closed by the provider when it's done
  const SC_SIGN_HOSTS = /(^|\.)(soundcloud\.com|google\.com|gstatic\.com|youtube\.com|apple\.com|icloud\.com|facebook\.com|fbcdn\.net|recaptcha\.net)$/;
  function scPopups(wc, ses) {
    wc.setWindowOpenHandler(({ url }) => {
      let ok = url === 'about:blank' || url === '';
      try { const u = new URL(url); if (u.protocol === 'https:' && SC_SIGN_HOSTS.test(u.hostname)) ok = true; } catch {}
      if (!ok) { openLink(url); return { action: 'deny' }; }
      const parent = BrowserWindow.fromWebContents(wc);
      return { action: 'allow', overrideBrowserWindowOptions: {
        width: 520, height: 720, icon: ICON, autoHideMenuBar: true, title: 'Soranix - Sign in', parent: parent || undefined,
        webPreferences: { session: ses, contextIsolation: true, nodeIntegration: false, sandbox: true } } };
    });
    // the pop-up's own pop-ups follow the same rule
    wc.on('did-create-window', child => { try { scPopups(child.webContents, ses); } catch {} });
  }
  // The SoundCloud browser gives ONE identity on every request, as Aurora's Chromium does: the
  // plain Chrome form of the Chromium it is. Electron leaves its own name ("soranix/... Electron")
  // on requests the window's setting doesn't reach (SoundCloud's service worker, some frames'
  // files), so one visitor showed two browsers at once, which SoundCloud's bot protection blocks.
  // SoundCloud's service worker isn't installed either (as in the YouTube Music window).
  // SORANIX_SCLOG=1: every request is also written to sc-requests.log in the app's data folder:
  // address without its query (no email or tokens), status and a few headers.
  {
    const ses = session.fromPartition('persist:sc');
    ses.setUserAgent(CHROME_UA);
    ses.clearStorageData({ storages: ['serviceworkers'] }).catch(() => {});
    const LOG = process.env.SORANIX_SCLOG === '1', file = path.join(app.getPath('userData'), 'sc-requests.log');
    if (LOG) try { fs.writeFileSync(file, ''); } catch {}
    const line = t => { try { fs.appendFileSync(file, new Date().toISOString().slice(11, 23) + ' ' + t + '\n'); } catch {} };
    const short = u => { try { const x = new URL(u); return x.origin + x.pathname; } catch { return String(u).slice(0, 80); } };
    ses.webRequest.onBeforeRequest((d, cb) => cb({ cancel: /^https:\/\/(www\.)?soundcloud\.com\/service-worker\.js/.test(d.url) }));
    ses.webRequest.onBeforeSendHeaders((d, cb) => {
      const h = d.requestHeaders;
      for (const k of Object.keys(h)) if (k.toLowerCase() === 'user-agent' && h[k] !== CHROME_UA) h[k] = CHROME_UA;
      if (LOG && /soundcloud|captcha-delivery|google|apple|facebook/.test(d.url) && d.resourceType !== 'image' && d.resourceType !== 'media')
        line(`>> ${d.method} ${short(d.url)} [${d.resourceType}] ua=${(h['User-Agent'] || '').slice(0, 120)} ch=${h['sec-ch-ua'] || '-'} lang=${h['Accept-Language'] || '-'}`);
      cb({ requestHeaders: h });
    });
    if (LOG) {
      ses.webRequest.onCompleted(d => {
        if (d.statusCode < 300 && d.resourceType !== 'mainFrame' && d.resourceType !== 'subFrame' && d.resourceType !== 'xhr') return;
        const g = k => { const v = Object.entries(d.responseHeaders || {}).find(([n]) => n.toLowerCase() === k)?.[1]; return v ? String(v).slice(0, 80) : '-'; };
        line(`<< ${d.statusCode} ${d.method} ${short(d.url)} [${d.resourceType}] server=${g('server')} dd=${g('x-datadome')} cache=${g('x-cache')} cf=${g('x-amz-cf-id')}`);
      });
      ses.webRequest.onErrorOccurred(d => line(`!! ${d.error} ${d.method} ${short(d.url)} [${d.resourceType}]`));
    }
  }
  function scWindow() {
    if (scw && !scw.isDestroyed()) return scw;
    const ses = session.fromPartition('persist:sc');
    // a plain Chrome, which is what this is (only the app's name is left out)
    ses.setUserAgent(CHROME_UA);
    scw = new BrowserWindow({
      width: 1000, height: 780, show: false, title: 'Soranix - SoundCloud', icon: ICON, autoHideMenuBar: true,
      webPreferences: { session: ses, contextIsolation: true, nodeIntegration: false, sandbox: true },
    });
    scw.on('close', e => { if (!isQuitting()) { e.preventDefault(); scw.hide(); } }); // closing just hides it
    // "Continue with Google / Apple / Facebook" open their sign-in pop-up in this same browser
    // (as in Aurora: the pop-up hands the sign-in back to the page that opened it). A pop-up that
    // starts blank (sign-in buttons often open it empty, then send it on) is allowed too, and so
    // are the pop-up's own pop-ups (Google's account chooser, Apple's two-step code); anything
    // else opens in your own browser.
    scPopups(scw.webContents, ses);
    return scw;
  }
  ipcMain.handle('sc', async (_e, fn) => {
    if (fn === 'stop') { if (scw && !scw.isDestroyed()) scw.destroy(); scw = null; return true; }
    // log out: your login (and everything else the SoundCloud session keeps) is cleared
    if (fn === 'logout') { await session.fromPartition('persist:sc').clearStorageData(); return true; }
    if (fn === 'signin') return scSignIn();
    // a change may be coming (a menu opened): the page starts loading now, so it's ready
    if (fn === 'warm') { if ((await scCookies()).oauth_token) { clearTimeout(scPageIdle); scPage().then(scPageDone, () => {}); } return true; }
    const w = scWindow();
    if (fn === 'show') { w.show(); w.focus(); return true; }
    if (fn === 'hide') { w.hide(); return true; }
    // SoundCloud's human check: its page, shown, so you can pass the check yourself
    if (fn === 'verify') { w.loadURL(SC_URL); w.show(); w.focus(); return true; }
    throw new Error('unknown SoundCloud call');
  });

  // ---- SoundCloud's web API, asked from here (like Aurora's own HTTP client)
  const scSes = () => session.fromPartition('persist:sc');
  const SC_ID_FILE = path.join(app.getPath('userData'), 'soundcloud-client.json');
  let scCid = '';
  async function scText(url, headers = {}) {
    const r = await fetch(url, { headers, signal: AbortSignal.timeout(30000) });
    if (r.status === 400 && text) {
      let msg = '';
      try { const j = JSON.parse(text); msg = j?.error || j?.message || (Array.isArray(j?.errors) ? j.errors.map(e => e.error_message || e.message || e).join('; ') : ''); } catch {}
      throw new Error(`SoundCloud rejected request (400${msg ? ': ' + msg : ''}).`);
    }
    if (!r.ok) throw new Error(`SoundCloud request failed (${r.status}). Try again later.`);
    return r.text();
  }
  // the client id: in one of the last scripts soundcloud.com loads; kept, and found again when it stops working
  async function scClientId(fresh) {
    if (!fresh && !scCid) { try { scCid = JSON.parse(fs.readFileSync(SC_ID_FILE, 'utf8')).id || ''; } catch {} }
    if (!fresh && scCid) return scCid;
    const page = await scText(SC_WEB, { 'User-Agent': SC_UA });
    const scripts = [...page.matchAll(/https:\/\/a-v2\.sndcdn\.com\/assets\/[^"]+\.js/g)].map(m => m[0]).reverse();
    for (const s of scripts) {
      const m = /client_id[:=]"?([a-zA-Z0-9]{32})/.exec(await scText(s, { 'User-Agent': SC_UA }));
      if (m) { scCid = m[1]; try { fs.writeFileSync(SC_ID_FILE, JSON.stringify({ id: scCid })); } catch {} return scCid; }
    }
    throw new Error('Could not reach SoundCloud. Please retry.');
  }
  // your SoundCloud login (from signing in in the SoundCloud window) and the human check's pass
  async function scCookies() {
    const out = {};
    for (const c of await scSes().cookies.get({ url: SC_WEB })) out[c.name] = c;
    return out;
  }
  const scTokenExp = tok => { try { return JSON.parse(Buffer.from(tok.split('.')[1], 'base64url').toString()).exp || 0; } catch { return 0; } };
  // the login lasts a day; the site swaps its refresh cookie for a new one the same way
  async function scRefresh() {
    const c = await scCookies();
    if (!c.oauth_token) return false;
    const r = await fetch(SC_WEB + '/n/api/refresh-token', { method: 'POST', signal: AbortSignal.timeout(20000),
      headers: { Cookie: Object.values(c).map(x => `${x.name}=${x.value}`).join('; '), Origin: SC_WEB, Referer: SC_WEB + '/', 'User-Agent': SC_UA } }).catch(() => null);
    if (!r?.ok) return false;
    for (const h of r.headers.getSetCookie?.() || []) {
      const [pair, ...attrs] = h.split(';'), i = pair.indexOf('='); if (i < 1) continue;
      const name = pair.slice(0, i).trim(), value = pair.slice(i + 1).trim();
      const was = c[name], gone = !value || /max-age=0/i.test(attrs.join(';'));
      if (gone) await scSes().cookies.remove(SC_WEB, name).catch(() => {});
      else await scSes().cookies.set({ url: SC_WEB, name, value, domain: was?.domain, path: was?.path || '/', secure: true, httpOnly: was?.httpOnly ?? true,
        expirationDate: Math.floor(Date.now() / 1000) + 30 * 86400 }).catch(() => {});
    }
    return true;
  }
  // ---- Changes (likes, playlists) go out from a real soundcloud.com page, like Aurora's
  // SoundCloudWebWriter: SoundCloud's bot protection (DataDome) turns away changes that don't come
  // from a browser it has seen. A hidden soundcloud.com page (the SoundCloud session, so your
  // login and its pass are there) runs the site's own scripts, its protection included, and the
  // change is sent from inside it the way the site sends it: with your login, the protection's
  // cookie and its id header. Closed again 2 minutes after the last change.
  let scPageIdle = null, scPageBusy = Promise.resolve();
  // Ready as soon as the page itself is there (not after all its ads) and the protection's cookie
  // is set; one load at a time (a change and an early "warm" share it).
  let scPageLoading = null;
  async function scPage() {
    const w = scWindow();
    if (scPageLoading) { await scPageLoading; return w; }
    const u = w.webContents.getURL();
    if (u.startsWith(SC_WEB + '/') && !w.webContents.isLoading()) return w;
    scPageLoading = (async () => {
      const ready = new Promise(res => { const t = setTimeout(res, 20000); w.webContents.once('dom-ready', () => { clearTimeout(t); res(); }); });
      if (!u.startsWith(SC_WEB + '/')) w.loadURL(SC_URL);
      await ready;
      for (let i = 0; i < 30; i++) {
        if (i >= 3 && (await scSes().cookies.get({ url: SC_WEB, name: 'datadome' }).catch(() => [])).length) break;
        await new Promise(r => setTimeout(r, 100));
      }
    })();
    try { await scPageLoading; } finally { scPageLoading = null; }
    return w;
  }
  function scPageDone() {
    clearTimeout(scPageIdle);
    scPageIdle = setTimeout(() => { if (scw && !scw.isDestroyed() && !scw.isVisible()) { scw.destroy(); scw = null; } }, 120000);
  }
  async function scPageFetch(w, method, url, token, body) {
    const js = `(async () => {
      const dd = (document.cookie.match(/(?:^|; )datadome=([^;]+)/) || [])[1];
      const h = { Authorization: ${JSON.stringify('OAuth ' + token)}, Accept: 'application/json', 'Content-Type': 'application/json' };
      if (dd) h['x-datadome-clientid'] = dd;
      try {
        const r = await fetch(${JSON.stringify(url)}, { method: ${JSON.stringify(method)}, credentials: 'include', headers: h, body: ${body ? JSON.stringify(JSON.stringify(body)) : 'undefined'} });
        return { status: r.status, text: await r.text() };
      } catch (e) { return { status: 0, text: String(e) }; }
    })()`;
    const r = await Promise.race([w.webContents.executeJavaScript(js, true), new Promise(res => setTimeout(() => res({ status: 0, text: 'timeout' }), 20000))]);
    if (!r?.status) throw new Error('Could not connect to SoundCloud. Please retry.');
    return r;
  }
  // SoundCloud's check, when it asks: shown in that page for you to pass yourself (Soranix never
  // answers it). Its frame hands the page the cookie it earned, as the site's own script does.
  function scCheckUrl(status, text) {
    if (status !== 403) return null;
    try { const u = new URL(JSON.parse(text).url); return u.protocol === 'https:' && /(^|\.)captcha-delivery\.com$/.test(u.hostname) ? u.href : null; } catch { return null; }
  }
  async function scPageCheck(w, url) {
    const shown = () => { w.setTitle('Soranix - SoundCloud check (pass it to continue)'); w.show(); w.focus(); };
    shown();
    const js = `new Promise(res => {
      const f = document.createElement('iframe'); f.id = 'soranix-check'; f.src = ${JSON.stringify(url)};
      f.style.cssText = 'position:fixed;top:0;left:0;width:100vw;height:100vh;border:0;z-index:2147483647;background:#fff';
      const h = e => {
        let host = ''; try { host = new URL(e.origin).hostname; } catch (x) { return; }
        if (host !== 'captcha-delivery.com' && !host.endsWith('.captcha-delivery.com')) return;
        let d = e.data; try { if (typeof d === 'string') d = JSON.parse(d); } catch (x) { return; }
        if (!d || !d.cookie) return;
        document.cookie = d.cookie; f.remove(); removeEventListener('message', h); res(true);
      };
      addEventListener('message', h);
      window.__sxCheckCancel = () => { f.remove(); removeEventListener('message', h); res(false); };
      document.body.appendChild(f);
    })`;
    let onHide;
    const closed = new Promise(res => { onHide = () => res(false); w.once('hide', onHide); });
    const ok = await Promise.race([w.webContents.executeJavaScript(js, true).catch(() => false), closed, new Promise(res => setTimeout(() => res(false), 300000))]);
    w.removeListener('hide', onHide);
    if (!ok) w.webContents.executeJavaScript('window.__sxCheckCancel && __sxCheckCancel()').catch(() => {});
    if (w.isVisible()) w.hide();
    return !!ok;
  }
  // a change, from the page; one at a time
  function scWrite(method, url, token, body) {
    const run = scPageBusy.then(async () => {
      clearTimeout(scPageIdle);
      try {
        let w = await scPage();
        let r = await scPageFetch(w, method, url, token, body);
        const check = scCheckUrl(r.status, r.text);
        if (check) {
          if (!(await scPageCheck(w, check))) return r;
          // the page's protection script still holds the refused visit: a fresh page, then once more
          w.loadURL(SC_URL); w = await scPage();
          r = await scPageFetch(w, method, url, token, body);
        }
        return r;
      } finally { scPageDone(); }
    });
    scPageBusy = run.catch(() => {});
    return run;
  }
  const scGet = (pathOrUrl, retry = false) => scReq('GET', pathOrUrl, null, retry);
  let scMe = { tok: '', id: '' };
  async function scMeId() {
    const tok = (await scCookies()).oauth_token?.value || '';
    if (tok && scMe.tok === tok && scMe.id) return scMe.id;
    const me = await scGet('/me'); scMe = { tok, id: String(me.id) }; return scMe.id;
  }
  // (anon: without your login, for what anyone may read, like a public song to download)
  async function scReq(method, pathOrUrl, body = null, retry = false, anon = false) {
    const u = new URL(String(pathOrUrl).startsWith('https://') ? pathOrUrl : SC_API + pathOrUrl);
    if (u.origin !== SC_API) throw new Error('not a SoundCloud address');
    u.searchParams.set('client_id', await scClientId(retry));
    let c = await scCookies();
    if (anon) c = { datadome: c.datadome };
    // (renewed only when it says it runs out within 5 minutes; a login without a date isn't renewed ahead)
    const exp = c.oauth_token ? scTokenExp(c.oauth_token.value) : 0;
    if (exp && exp - Date.now() / 1000 < 300) { await scRefresh(); c = await scCookies(); }
    const headers = { Accept: 'application/json', Origin: SC_WEB, Referer: SC_WEB + '/', 'User-Agent': SC_UA };
    if (body) headers['Content-Type'] = 'application/json';
    if (c.oauth_token) headers.Authorization = 'OAuth ' + c.oauth_token.value;
    if (c.datadome) headers.Cookie = 'datadome=' + c.datadome.value;   // (a passed human check counts)
    let r, text;
    if (method !== 'GET' && c.oauth_token) {
      const w = await scWrite(method, u.href, c.oauth_token.value, body);
      r = { status: w.status, ok: w.status >= 200 && w.status < 300 }; text = w.text;
    } else {
      try { r = await fetch(u, { method, headers, body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(30000) }); }
      catch { throw new Error('Could not connect to SoundCloud. Please retry.'); }
      text = await r.text();
    }
    if (r.status === 403 && /captcha-delivery\.com/.test(text)) throw new Error(SC_VERIFY);
    // a stale client id is refused like a bad login: once more with a fresh id (and a fresh login)
    if ((r.status === 401 || r.status === 403) && !retry) { if (r.status === 401 && c.oauth_token) await scRefresh(); return scReq(method, pathOrUrl, body, true, anon); }
    if (r.status === 401) throw new Error(c.oauth_token ? 'Your SoundCloud login ran out: sign in again from the library.' : 'Sign in to SoundCloud to do this.');
    if (r.status === 403) throw new Error('SoundCloud did not allow this request. Please try again.');
    if (r.status === 404) throw new Error('SoundCloud could not find this.');
    if (r.status === 400 && text) {
      let msg = '';
      try { const j = JSON.parse(text); msg = j?.error || j?.message || (Array.isArray(j?.errors) ? j.errors.map(e => e.error_message || e.message || e).join('; ') : ''); } catch {}
      throw new Error(`SoundCloud rejected request (400${msg ? ': ' + msg : ''}).`);
    }
    if (!r.ok) throw new Error(`SoundCloud request failed (${r.status}). Try again later.`);
    return text ? JSON.parse(text) : null;
  }
  // what Soranix gets: songs in the same shape as from YouTube Music
  const scPath = url => { try { return new URL(url).pathname.replace(/\/$/, ''); } catch { return ''; } };
  const scArt = (u, size) => String(u || '').replace(/-(large|t\d+x\d+|crop|original)\.(jpg|png)/, `-${size}.$2`);
  const scList = j => (Array.isArray(j) ? j : j?.collection || []);
  function scSong(a) {
    if (!a || a.kind !== 'track' || a.policy === 'BLOCK') return null;
    const pm = a.publisher_metadata || {}, user = a.user || {}, cover = a.artwork_url || user.avatar_url || '';
    return { kind: 'track', videoId: String(a.id), url: scPath(a.permalink_url), type: a.policy === 'SNIP' ? 'SNIP' : '',
      title: a.title || '', artists: [pm.artist || user.username || ''].filter(Boolean), album: pm.album_title || '',
      dur: a.full_duration || a.duration || 0, img: scArt(cover, 't67x67'), imgLarge: scArt(cover, 't500x500') };
  }
  function scCard(a) {
    if (!a) return null;
    if (a.kind === 'track') return scSong(a);
    const pic = a.artwork_url || a.avatar_url || a.calculated_artwork_url || a.user?.avatar_url, img = scArt(pic, 't200x200'), imgLarge = scArt(pic, 't500x500');
    if (a.kind === 'user') return { type: 'artist', id: scPath(a.permalink_url), name: a.username || a.full_name || '', sub: [a.city, a.followers_count != null ? `${Number(a.followers_count).toLocaleString(language?.() || 'en')} followers` : ''].filter(Boolean).join(' • '), img, imgLarge };
    if (/playlist/.test(a.kind || '')) {
      const album = /album|ep|single|compilation/i.test(a.set_type || '');
      return { type: album ? 'album' : 'playlist', id: a.kind === 'system-playlist' && a.urn ? 'urn:' + a.urn : scPath(a.permalink_url), name: a.title || a.short_title || '',
        num: a.kind === 'system-playlist' ? undefined : a.id, ownerId: a.user_id ?? a.user?.id, sharing: a.sharing, description: a.description || '', link: a.permalink_url || '',
        sub: [album ? 'Album' : 'Playlist', a.user?.username || a.made_for?.username || '', a.release_date ? String(a.release_date).slice(0, 4) : a.track_count ? `${a.track_count} songs` : ''].filter(Boolean).join(' • '), img, imgLarge };
    }
    return null;
  }
  // a playlist's songs come partly as bare ids: the rest are asked for, 50 at a time
  async function scFullTracks(tracks) {
    const have = new Map(tracks.filter(t => t?.title).map(t => [String(t.id), t]));
    const need = tracks.filter(t => t && !t.title).map(t => String(t.id));
    for (let i = 0; i < need.length && i < 500; i += 50) for (const t of scList(await scGet('/tracks?ids=' + need.slice(i, i + 50).join(',')))) have.set(String(t.id), t);
    return tracks.map(t => have.get(String(t?.id))).map(scSong).filter(Boolean);
  }
  const scPlMeta = new Map();
  const scRememberPl = (raw, c) => {
    if (c?.id && raw?.id && raw.kind !== 'system-playlist') scPlMeta.set(c.id, { num: raw.id, secret: raw.secret_token || '' });
  };
  const scResolve = p => scGet('/resolve?url=' + encodeURIComponent(SC_WEB + String(p)));
  async function scFetchPlaylist(id) {
    if (String(id).startsWith('urn:')) return scGet('/system-playlists/' + encodeURIComponent(String(id).slice(4)));
    let m = scPlMeta.get(String(id));
    if (!m && /^\d+$/.test(String(id))) m = { num: String(id), secret: '' };
    if (m?.num) {
      try { return await scGet(`/playlists/${m.num}${m.secret ? '?secret_token=' + encodeURIComponent(m.secret) : ''}`); }
      catch {}
    }
    try { return await scResolve(id); }
    catch (e) {
      // Private playlist opened from a cached sidebar: refresh library map once and fetch by numeric ID
      if (/could not find/i.test(e.message) && !m) {
        try { await SC_FN.playlists(); m = scPlMeta.get(String(id)); } catch {}
        if (m?.num) return scGet(`/playlists/${m.num}${m.secret ? '?secret_token=' + encodeURIComponent(m.secret) : ''}`);
      }
      throw e;
    }
  }
  async function scOwnPlaylist(id) {
    if (String(id).startsWith('urn:')) throw new Error('SoundCloud\'s own mixes can\'t be changed');
    const pl = await scFetchPlaylist(id), me = await scMeId();
    if (!pl?.id) throw new Error('SoundCloud could not find this playlist');
    if (String(pl.user_id ?? pl.user?.id) !== me) throw new Error('this isn\'t your playlist');
    return pl;
  }
  const SC_FN = {
    async signedIn() { return !!(await scCookies()).oauth_token; },
    // your login, pasted from your own browser (Firefox / Chrome: the soundcloud.com cookie
    // "oauth_token"), for when SoundCloud's sign-in refuses Soranix's built-in browser. Kept in the
    // SoundCloud session like a sign-in there, and checked with SoundCloud right away.
    async setLogin(value) {
      let v = String(value || '').trim().replace(/^oauth_token\s*[=:]\s*/i, '').replace(/^["']|["']$/g, '');
      if (!/^[\w.\-~+/=]{20,4096}$/.test(v)) throw new Error('That doesn\'t look like the oauth_token value. Copy only its Value.');
      const exp = scTokenExp(v), ses = scSes();
      const old = (await ses.cookies.get({ url: SC_WEB, name: 'oauth_token' }).catch(() => []))[0];
      await ses.cookies.set({ url: SC_WEB, name: 'oauth_token', value: v, domain: '.soundcloud.com', path: '/', secure: true,
        expirationDate: exp > Date.now() / 1000 ? exp : Math.floor(Date.now() / 1000) + 86400 });
      try { const me = await scGet('/me'); return { name: me.username || me.full_name || '', handle: me.permalink ? '@' + me.permalink : '' }; }
      catch (e) {
        await ses.cookies.remove(SC_WEB, 'oauth_token').catch(() => {});
        // (the login you had before stays)
        if (old) await ses.cookies.set({ url: SC_WEB, name: 'oauth_token', value: old.value, domain: old.domain, path: old.path || '/', secure: true,
          ...(old.expirationDate ? { expirationDate: old.expirationDate } : {}) }).catch(() => {});
        throw new Error(/ran out|Sign in/.test(e.message) ? 'SoundCloud didn\'t accept that login (it may have run out): copy it again from your browser.' : e.message);
      }
    },
    // a small question, to see whether SoundCloud answers again (after its human check)
    async ping() { await scGet('/search/tracks?q=a&limit=1'); return true; },
    async find(q, filter) {
      const p = { songs: '/search/tracks', artists: '/search/users', albums: '/search/albums', playlists: '/search/playlists_without_albums' }[filter] || '/search';
      return scList(await scGet(`${p}?q=${encodeURIComponent(String(q))}&limit=40`)).map(scCard).filter(Boolean).slice(0, 60);
    },
    // one page of results and SoundCloud's link to the next (More)
    async findPage(q, filter, next) {
      const p = { songs: '/search/tracks', artists: '/search/users', albums: '/search/albums', playlists: '/search/playlists_without_albums' }[filter] || '/search';
      const j = await scGet(next || `${p}?q=${encodeURIComponent(String(q))}&limit=40`);
      return { items: scList(j).map(scCard).filter(Boolean), next: j?.next_href || null };
    },
    // Discover: the sections of SoundCloud's Discover page (its "mixed selections")
    async home() {
      return scList(await scGet('/mixed-selections?limit=12')).map(s => ({ title: s.title || s.short_title || '', items: scList(s.items).map(scCard).filter(Boolean), more: null }))
        .filter(s => s.title && s.items.length);
    },
    async playlist(id) {
      const pl = await scFetchPlaylist(id);
      return scFullTracks(pl?.tracks || []);
    },
    async album(id) { return SC_FN.playlist(id); },
    // a pasted / copied SoundCloud link: a song, a playlist or album, or someone's page (their popular songs)
    async link(url) {
      const u = new URL(String(url));
      if (!/(^|\.)soundcloud\.com$/i.test(u.hostname)) throw new Error('not a SoundCloud link');
      const x = await scGet('/resolve?url=' + encodeURIComponent(SC_WEB + u.pathname));
      if (x?.kind === 'track') { const s = scSong(x); if (!s) throw new Error('SoundCloud doesn\'t play this song here'); return { kind: 'song', title: s.title, sub: s.artists.join(', '), songs: [s] }; }
      if (x?.kind === 'playlist' || x?.kind === 'system-playlist') return { kind: 'playlist', title: x.title || '', sub: x.user?.username || 'SoundCloud', img: scArt(x.artwork_url || '', 't67x67'), songs: await scFullTracks(x.tracks || []) };
      if (x?.kind === 'user') return { kind: 'artist', title: x.username || '', sub: 'Popular songs', img: scArt(x.avatar_url || '', 't67x67'), songs: scList(await scGet(`/users/${x.id}/toptracks?limit=50`)).map(scSong).filter(Boolean) };
      throw new Error('Soranix can\'t play this kind of SoundCloud link');
    },
    // Download a SoundCloud link (My lists > SoundCloud link...): its songs, with what a download
    // needs too: genre, year, the biggest artwork, and whether the artist lets people download the
    // original file. A song, a playlist or album (also by its secret link), someone's page or their
    // tracks (all of them, not just the popular ones), their popular tracks, or their likes; at most
    // 500 songs. Short links (on.soundcloud.com) are followed first.
    async dlLink(url) {
      let u = new URL(String(url).trim());
      if (/^on\.soundcloud\.com$/i.test(u.hostname)) u = new URL((await fetch(u.href, { redirect: 'follow', headers: { 'user-agent': CHROME_UA } })).url);
      if (!/^(www\.|m\.)?soundcloud\.com$/i.test(u.hostname) || u.protocol !== 'https:') throw new Error('that isn\'t a SoundCloud link');
      const parts = u.pathname.split('/').filter(Boolean);
      if (!parts.length) throw new Error('that link is SoundCloud\'s home page, not a song, playlist or person');
      // (with your login when it works: your private things too; a login that ran out doesn't stop
      //  public songs from being read)
      const scGet = p => scReq('GET', p).catch(e => (/login ran out/i.test(e.message) ? scReq('GET', p, null, true, true) : Promise.reject(e)));
      const song = a => {
        const s = scSong(a); if (!s) return null;
        // (a private song's page needs its secret part, or yt-dlp can't open it)
        if (a.secret_token && !s.url.includes('/s-')) s.url += '/' + a.secret_token;
        return { ...s, user: a.user?.username || '', genre: String(a.genre || '').slice(0, 80), year: String(a.release_date || a.display_date || a.created_at || '').slice(0, 4),
          original: !!(a.downloadable && a.has_downloads_left), art: scArt(a.artwork_url || a.user?.avatar_url || '', 'original') };
      };
      const pages = async (first, pick) => {
        const out = []; let next = first;
        for (let i = 0; next && i < 25 && out.length < 500; i++) { const j = await scGet(next); out.push(...scList(j).map(pick).filter(Boolean)); next = j?.next_href || null; }
        return out.slice(0, 500);
      };
      const TABS = { likes: 'likes', tracks: 'tracks', 'popular-tracks': 'popular', '': 'tracks' };
      if (parts.length <= 2 && Object.hasOwn(TABS, parts[1] || '')) {
        const who = await scGet('/resolve?url=' + encodeURIComponent(SC_WEB + '/' + parts[0]));
        if (who?.kind === 'user') {
          const tab = TABS[parts[1] || ''], name = who.username || parts[0];
          if (tab === 'likes') return { kind: 'likes', title: name + ' - Likes', songs: await pages(`/users/${who.id}/track_likes?limit=50`, x => song(x.track)) };
          if (tab === 'popular') return { kind: 'popular', title: name + ' - Popular tracks', songs: scList(await scGet(`/users/${who.id}/toptracks?limit=50`)).map(song).filter(Boolean) };
          return { kind: 'tracks', title: name, songs: await pages(`/users/${who.id}/tracks?limit=50`, song) };
        }
      }
      const x = await scGet('/resolve?url=' + encodeURIComponent(SC_WEB + u.pathname));
      if (x?.kind === 'track') { const one = song(x); if (!one) throw new Error('SoundCloud doesn\'t allow this song here'); return { kind: 'song', title: '', songs: [one] }; }
      if (x?.kind === 'playlist' || x?.kind === 'system-playlist') {
        const tracks = x.tracks || [], have = new Map(tracks.filter(t => t?.title).map(t => [String(t.id), t]));
        const need = tracks.filter(t => t && !t.title).map(t => String(t.id));
        for (let i = 0; i < need.length && i < 500; i += 50) for (const t of scList(await scGet('/tracks?ids=' + need.slice(i, i + 50).join(',')))) have.set(String(t.id), t);
        return { kind: 'playlist', title: x.title || x.short_title || 'SoundCloud playlist', songs: tracks.map(t => have.get(String(t?.id))).map(song).filter(Boolean).slice(0, 500) };
      }
      if (x?.kind === 'user') return { kind: 'tracks', title: x.username || '', songs: await pages(`/users/${x.id}/tracks?limit=50`, song) };
      throw new Error('Soranix can\'t download this kind of SoundCloud link');
    },
    async artist(p) { const u = await scResolve(p); return scList(await scGet(`/users/${u.id}/toptracks?limit=50`)).map(scSong).filter(Boolean); },
    async liked() { const me = await scGet('/me'); return scList(await scGet(`/users/${me.id}/track_likes?limit=200`)).map(x => scSong(x.track)).filter(Boolean); },
    // your library: the playlists and albums you made or liked (and SoundCloud's mixes you saved),
    // newest first, every page (up to 500); own = made by you (liked ones can be unliked)
    async playlists() {
      const out = [];
      let next = '/me/library/all?limit=50';
      for (let i = 0; next && i < 10; i++) {
        const j = await scGet(next);
        for (const x of scList(j)) {
          const raw = x.playlist || x.system_playlist, c = scCard(raw);
          if (c) {
            scRememberPl(raw, c);
            out.push({ id: c.id, name: c.name, sub: c.sub, img: c.img, own: !/like/i.test(String(x.type || '')) && !x.system_playlist, kind: String(x.type || ''),
              num: c.num, sharing: c.sharing, description: c.description, link: c.link });
          }
        }
        next = j?.next_href || null;
      }
      return out;
    },
    // a new playlist (private), with songs if given
    async newPlaylist(title, ids) {
      const name = String(title || '').trim().slice(0, 100);
      if (!name) throw new Error('give the playlist a name');
      const tracks = (ids || []).map(Number).filter(Boolean);
      const pl = await scReq('POST', '/playlists', { playlist: { title: name, sharing: 'private', tracks } });
      const c = scCard(pl); if (!c) throw new Error('SoundCloud did not make the playlist');
      scRememberPl(pl, c);
      return c;
    },
    // like (save to your library) or unlike someone's playlist or album
    async likePlaylist(id, on, num, ownerId) {
      if (String(id).startsWith('urn:')) throw new Error('SoundCloud\'s own mixes can\'t be liked here');
      const pl = num ? { id: num, user_id: ownerId } : await scResolve(id), me = await scMeId();
      if (!pl?.id) throw new Error('SoundCloud could not find this playlist');
      if (String(pl.user_id ?? pl.user?.id) === me) throw new Error('this is your own playlist');
      await scReq(on ? 'PUT' : 'DELETE', `/users/${me}/playlist_likes/${pl.id}`);
      return true;
    },
    // your Likes and your playlists (signed in): what SoundCloud's own buttons do
    async like(ids) { const me = await scMeId(); for (const id of ids || []) await scReq('PUT', `/users/${me}/track_likes/${encodeURIComponent(String(id))}`); return true; },
    async unlike(ids) { const me = await scMeId(); for (const id of ids || []) await scReq('DELETE', `/users/${me}/track_likes/${encodeURIComponent(String(id))}`); return true; },
    async addToPlaylist(id, ids) {
      if (String(id).startsWith('urn:')) throw new Error('SoundCloud\'s own mixes can\'t be changed');
      const pl = await scFetchPlaylist(id), me = await scGet('/me');
      if (String(pl?.user_id ?? pl?.user?.id) !== String(me.id)) throw new Error('you can only add songs to your own playlists');
      const have = (pl.tracks || []).map(t => Number(t.id)), add = (ids || []).map(Number).filter(n => n && !have.includes(n));
      if (!add.length) return true;
      await scReq('PUT', `/playlists/${pl.id}`, { playlist: { tracks: [...have, ...add] } });
      return true;
    },
    // ---- your own playlists: rename / description / public or private, delete, remove and move songs
    async editPlaylist(id, change) {
      const pl = await scOwnPlaylist(id), body = {};
      if (change?.title != null) { const t = String(change.title).trim().slice(0, 100); if (!t) throw new Error('give the playlist a name'); body.title = t; }
      if (change?.description != null) body.description = String(change.description).slice(0, 4000);
      if (change?.sharing != null) { if (!['public', 'private'].includes(change.sharing)) throw new Error('bad sharing'); body.sharing = change.sharing; }
      const j = await scReq('PUT', `/playlists/${pl.id}`, { playlist: body });
      return scCard(j || { ...pl, ...body });
    },
    // a song's SoundCloud page (for Copy link, when the row doesn't carry it)
    async trackLink(id) { const t = await scGet('/tracks/' + encodeURIComponent(String(id))); return t?.permalink_url || ''; },
    async deletePlaylist(id) { const pl = await scOwnPlaylist(id); await scReq('DELETE', `/playlists/${pl.id}`); return true; },
    async removeFromPlaylist(id, ids) {
      const pl = await scOwnPlaylist(id), gone = new Set((ids || []).map(String));
      const now = (pl.tracks || []).map(t => Number(t.id)), keep = now.filter(n => !gone.has(String(n)));
      if (keep.length !== now.length) await scReq('PUT', `/playlists/${pl.id}`, { playlist: { tracks: keep } });
      return now.length - keep.length;
    },
    // where: 'up' | 'down' | 'top' | 'bottom' | { before: a song's id, or null for the end }
    // (the songs keep their order among themselves)
    async moveInPlaylist(id, ids, where) {
      const pl = await scOwnPlaylist(id), pick = new Set((ids || []).map(String));
      const now = (pl.tracks || []).map(t => Number(t.id));
      let order = now.slice();
      if (where === 'top' || where === 'bottom') {
        const moved = order.filter(n => pick.has(String(n))), rest = order.filter(n => !pick.has(String(n)));
        order = where === 'top' ? [...moved, ...rest] : [...rest, ...moved];
      } else if (where === 'up') {
        for (let i = 1; i < order.length; i++) if (pick.has(String(order[i])) && !pick.has(String(order[i - 1]))) [order[i - 1], order[i]] = [order[i], order[i - 1]];
      } else if (where === 'down') {
        for (let i = order.length - 2; i >= 0; i--) if (pick.has(String(order[i])) && !pick.has(String(order[i + 1]))) [order[i + 1], order[i]] = [order[i], order[i + 1]];
      } else if (where && typeof where === 'object') {
        // dragged: the songs go right before that song (at the end when it's gone or not given)
        const moved = order.filter(n => pick.has(String(n))), rest = order.filter(n => !pick.has(String(n)));
        const b = where.before == null ? -1 : rest.findIndex(n => String(n) === String(where.before));
        rest.splice(b < 0 ? rest.length : b, 0, ...moved);
        order = rest;
      } else throw new Error('bad move');
      if (order.join() !== now.join()) await scReq('PUT', `/playlists/${pl.id}`, { playlist: { tracks: order } });
      return order.map(String);
    },
    async account() { if (!(await scCookies()).oauth_token) return null; const a = await scGet('/me'); return { name: a.username || a.full_name || '', handle: a.permalink ? '@' + a.permalink : '' }; },
    // a song's stream: SoundCloud's signed link to it (HLS or a plain file), like Aurora; previews
    // (Go+ songs) and encrypted streams can't be played here
    async stream(id) {
      const t = await scGet('/tracks/' + encodeURIComponent(String(id)));
      const all = t?.media?.transcodings || [];
      const ok = all.filter(x => !x.snipped && x.url && ['hls', 'progressive'].includes(x.format?.protocol) && !/ogg|opus/i.test(x.format?.mime_type || ''));
      const pick = ok.find(x => x.format.protocol === 'progressive') || ok[0];
      if (!pick) throw new Error(all.some(x => x.snipped) || t?.policy === 'SNIP' ? 'Go+ only - skipped' : 'SoundCloud only streams this song encrypted (Go+) - skipped');
      const s = await scGet(pick.url + (pick.url.includes('?') ? '&' : '?') + 'track_authorization=' + encodeURIComponent(t.track_authorization || ''));
      if (!/^https:\/\//.test(s?.url || '')) throw new Error('SoundCloud gave no stream for this song');
      return { url: s.url, hls: pick.format.protocol === 'hls', mime: pick.format?.mime_type || '', track: scSong(t) };
    },
    // timed comments on a SoundCloud track (paged, newest 500 at most; works signed out too)
    async comments(id) {
      const sid = String(id || '').trim();
      if (!/^\d{1,15}$/.test(sid)) return { disabled: false, timed: true, items: [] };
      const items = [], seen = new Set();
      let next = `/tracks/${sid}/comments?limit=200&linked_partitioning=1&threaded=0`, guest = false;
      for (let page = 0; next && page < 4 && items.length < 500; page++) {
        let j;
        try { j = await scReq('GET', next, null, false, guest); }
        catch (e) {
          if (!guest && /ran out|Sign in/.test(e.message)) { guest = true; j = await scReq('GET', next, null, false, true); }
          else if (/not allow|could not find/i.test(e.message)) return { disabled: true, timed: true, items: [] };
          else throw e;
        }
        for (const x of scList(j)) {
          const cid = String(x?.id || '');
          const text = String(x?.body || '').trim();
          if (!text || (cid && seen.has(cid))) continue;
          if (cid) seen.add(cid);
          const ts = x.timestamp != null && Number.isFinite(+x.timestamp) ? Math.max(0, Math.round(+x.timestamp)) : null;
          items.push({ id: cid || String(items.length), ts, user: String(x.user?.username || x.user?.permalink || 'listener').trim(), text, at: x.created_at || '' });
          if (items.length >= 500) break;
        }
        next = j?.next_href || null;
      }
      if (!items.length) {
        try {
          const t = await scReq('GET', `/tracks/${sid}`, null, false, guest);
          if (t && t.commentable === false) return { disabled: true, timed: true, items: [] };
        } catch {}
      }
      return { disabled: false, timed: true, items };
    },
    // post a timestamped comment on a SoundCloud track (signed-in only, sent through scWrite)
    async postComment(id, body, timestampMs) {
      const sid = String(id || '').trim();
      const text = String(body || '').trim().slice(0, 500);
      if (!/^\d{1,15}$/.test(sid)) throw new Error('bad track id');
      if (!text) throw new Error('empty comment');
      const ts = Math.max(0, Math.round(Number(timestampMs) || 0));
      const qs = new URLSearchParams({ body: text, timestamp: String(ts), threaded: '1', app_locale: 'en' }).toString();
      const j = await scReq('POST', `/tracks/${sid}/comments?${qs}`, { body: text, timestamp: ts });
      return { id: String(j?.id || Date.now()), ts, user: String(j?.user?.username || 'you'), text };
    },
  };

  let scSigning = null;
  function scSignIn() {
    const w = scWindow();
    w.setTitle('Soranix - Sign in to SoundCloud');
    w.show(); w.focus();
    if (scSigning) return true;
    const ses = scSes();
    const send = m => { if (getWin() && !getWin().isDestroyed()) getWin().webContents.send('ytm-event', m); };
    let busy = false;
    const done = () => { ses.cookies.removeListener('changed', onCookie); w.removeListener('hide', onHide); scSigning = null; };
    const take = async () => {
      if (busy) return; busy = true;
      await new Promise(r => setTimeout(r, 1500));   // (the renewal key comes in the same answer)
      try {
        const me = await scGet('/me');
        send({ type: 'sc-login', account: { name: me.username || me.full_name || '', handle: me.permalink ? '@' + me.permalink : '' } });
        done();
        if (!w.isDestroyed()) { w.hide(); scPageDone(); }
      } catch (e) { busy = false; send({ type: 'sc-login', error: e.message }); }
    };
    const onCookie = (_e, c, _cause, removed) => {
      if (!removed && c.name === 'oauth_token' && c.value && /(^|\.)soundcloud\.com$/.test(String(c.domain).replace(/^\./, ''))) take();
    };
    const onHide = () => { if (!busy) { done(); scPageDone(); } };   // (closed without signing in)
    ses.cookies.on('changed', onCookie);
    w.once('hide', onHide);
    scSigning = true;
    clearTimeout(scPageIdle);
    w.loadURL('https://soundcloud.com/signin');
    return true;
  }

  // (SoundCloud gives the artist's original file only to someone signed in: downloads may use
  //  your SoundCloud login, renewed first if it has run out; null when you're not signed in)
  const scLoginForDownloads = async () => {
    let t = (await scCookies()).oauth_token?.value;
    if (t && scTokenExp(t) && scTokenExp(t) - Date.now() / 1000 < 300) { await scRefresh().catch(() => {}); t = (await scCookies()).oauth_token?.value; }
    return t && !(scTokenExp(t) && scTokenExp(t) < Date.now() / 1000) ? t : null;
  };

  ipcMain.handle('scapi', async (_e, fn, args) => {
    if (!Object.hasOwn(SC_FN, fn)) throw new Error('unknown SoundCloud call');
    return SC_FN[fn](...(Array.isArray(args) ? args : []));
  });

  return {
    // (main.js: when Soranix quits, the SoundCloud window goes without asking)
    destroy() { try { if (scw && !scw.isDestroyed()) scw.destroy(); } catch {} },
    // (downloads.js: your SoundCloud login, renewed first if it has run out)
    loginForDownloads: scLoginForDownloads,
  };
}

module.exports = { register };
