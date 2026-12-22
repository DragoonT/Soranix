/* Soranix for Android: the hidden pages the desktop app keeps in hidden windows (main.js), here as
   hidden web views (HiddenWebs.java), with the same calls the page makes on the desktop:
   - window.desktop.ytm(fn, args): YouTube Music (music.youtube.com) plays the music and answers
     searches (ytm-bridge.js runs in it): the sound for Spotify Free, and YouTube Music itself;
   - window.desktop.spw(fn, args): Spotify's web player (open.spotify.com) reads your Spotify
     library with its own requests (spw-preload.js runs in it): Spotify Free's library.
   Both pages run their start scripts (www/hidden/*-start.js, made by sync-web.js from the
   desktop's preload scripts) before the site's own, as on the desktop. They introduce themselves
   as desktop Chrome (its phone pages are different, and point to its app); Spotify's sign-in
   page as the Android browser it is (its sign-in refuses the desktop name on Android). */
(() => {
  const N = () => window.Capacitor?.Plugins?.SoranixNative;
  const warn = (what, e) => (window.sxWarn ? window.sxWarn(what, e) : console.warn('[sx] ' + what + ':', e?.message || e));   // (android.js)
  const major = (/Chrome\/(\d+)/.exec(navigator.userAgent) || [])[1] || '140';
  // Desktop Chrome on this device's own Linux and processor (navigator.platform: "Linux aarch64",
  // "Linux armv8l", "Linux x86_64"), its own Chrome version: a desktop name that agrees with what
  // the page can see of the device. (A Windows name didn't: YouTube's player check failed, and
  // it stopped every song after about 43 s.) HiddenWebs.java sends the details to match.
  const UA = `Mozilla/5.0 (X11; ${/^Linux [\w.-]+$/.test(navigator.platform) ? navigator.platform : 'Linux aarch64'}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${major}.0.0.0 Safari/537.36`;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const text = async f => (await fetch(f)).text();
  const VIEW = {};   // name -> { url, loaded, shown, bridged, waiters }
  let showing = '';  // the hidden page in front (to sign in), if any

  async function open(name, url, startFile, ua = UA, extra = '') {
    if (VIEW[name]) return VIEW[name];
    const v = VIEW[name] = { url, loaded: false, shown: false, bridged: false, fresh: true };
    await N().hiddenOpen({ name, url, ua, start: (startFile ? await text(startFile) : '') + extra });
    return v;
  }
  async function close(name) { delete VIEW[name]; if (showing === name) showing = ''; await N().hiddenClose({ name }); }
  async function show(name, on) {
    const v = VIEW[name]; if (!v) return;
    v.shown = on; showing = on ? name : (showing === name ? '' : showing);
    // (the whole page while it's shown; just its player while hidden)
    N().hiddenExec({ name, code: `document.documentElement.classList.toggle('sx-lean', ${!on})` }).catch(e => warn('the ' + name + ' page not made ' + (on ? 'whole' : 'lean'), e));
    await N().hiddenShow({ name, on });
  }
  // until the page has loaded (at most 20 s)
  async function loaded(name) { for (let i = 0; i < 80 && VIEW[name] && !VIEW[name].loaded; i++) await sleep(250); }
  // an expression run in the page, its answer (a promise is waited for)
  // (a page that moves on, a sign-in finishing say, never answers what it was asked before: after
  //  a minute the question is given up, so nothing waits for it forever)
  async function run(name, js, ms = 60000) {
    let timer;
    const r = await Promise.race([N().hiddenRun({ name, js }),
      new Promise((_, rej) => { timer = setTimeout(() => rej(new Error('the ' + name + ' page did not answer')), ms); })])
      .finally(() => clearTimeout(timer));
    const j = JSON.parse(r.json || '{}');
    if ('e' in j) throw new Error(j.e);
    return j.v;
  }

  const NAV_WATCH = [];   // (other hidden pages' owners: android-node.js's SoundCloud window)
  // ---- events from the pages: where they are, and when they've loaded
  const LISTEN = { ytm: [], spw: [] };
  const emit = (k, m) => { for (const cb of LISTEN[k]) try { cb(m); } catch (e) { console.warn(e); } };
  addEventListener('load', () => N()?.addListener('hiddenNav', async e => {
    const v = VIEW[e.name]; if (!v) return;
    // its process was stopped (memory): forgotten here too, made again on the next call
    if (e.url === 'gone:') { delete VIEW[e.name]; if (showing === e.name) showing = ''; return; }
    v.url = e.url; v.loaded = !!e.loaded;
    if (!e.loaded) v.bridged = false;   // (a new page: the bridge goes in again)
    if (e.name === 'ytm') ytmNav(e.url);
    if (e.name === 'spw') spwNav(e.url);
    for (const cb of NAV_WATCH) try { cb(e.name, e.url, !!e.loaded); } catch (err) { console.warn(err); }
  }));

  // ======================================================================== YouTube Music
  const YTM_URL = 'https://music.youtube.com/';
  const YTM_CALLS = new Set(['hello', 'state', 'play', 'pause', 'seek', 'vol', 'next', 'prev', 'load', 'search', 'liked', 'playlists', 'playlist', 'frame', 'videoFor', 'songFor', 'account', 'find', 'findPage', 'album', 'artist', 'home', 'shelfMore', 'history', 'cue', 'like', 'unlike', 'addToPlaylist', 'song', 'page']);
  let ytmLoggingIn = false, bridgeSrc = null, eqSrc = null, eqWant = null;
  // In the YouTube Music page: what plays (after the equalizer) as a short waveform, ~20 times a
  // second while it plays, to SxHidden.audio; the player turns it back into sound its visualizers,
  // MilkDrop and the lyrics listener hear (android-audio.js)
  const AUDIO_PUMP = `(() => { if (window.__sxPump) return; window.__sxPump = 1;
    const { ctx, tap } = window.__sxEq.listen();
    // the player's own analyser settings (app.js audioStart), so the numbers are the ones it would
    // measure itself: 1024 frequency bands, then 2048 waveform samples, 25 times a second
    const an = ctx.createAnalyser(); an.fftSize = 2048; an.smoothingTimeConstant = 0.55; tap.connect(an);
    const freq = new Uint8Array(an.frequencyBinCount), time = new Uint8Array(an.fftSize);
    const both = new Uint8Array(freq.length + time.length);
    setInterval(() => {
      const v = document.querySelector('video');
      if (!v || v.paused) return;
      if (ctx.state !== 'running') ctx.resume().catch(() => {});
      an.getByteFrequencyData(freq); an.getByteTimeDomainData(time);
      both.set(freq, 0); both.set(time, freq.length);
      let s = ''; for (let i = 0; i < both.length; i += 4096) s += String.fromCharCode.apply(null, both.subarray(i, i + 4096));
      try { SxHidden.audio(btoa(s)); } catch (e) {}
    }, 40);
  })()`;
  // the balance (left and right volumes), for the YouTube Music page too (android-audio.js)
  let mixWant = null;
  window.sxHiddenMix = (l, r) => { mixWant = [l, r]; if (VIEW.ytm?.bridged) N().hiddenExec({ name: 'ytm', code: `window.__sxEq && window.__sxEq.setMix(${l}, ${r}, 0.02)` }).catch(e => warn('balance not sent to YouTube Music', e)); };
  // the player's equalizer settings, for the YouTube Music page too
  window.sxHiddenEq = s => { eqWant = s; if (VIEW.ytm?.bridged) N().hiddenExec({ name: 'ytm', code: `window.__sxEq && window.__sxEq.set(${JSON.stringify(s)})` }).catch(e => warn('equalizer not sent to YouTube Music', e)); };
  function ytmNav(url) {
    // signed in: Google sends the page back to YouTube Music; behind the player again
    if (ytmLoggingIn && url.startsWith(YTM_URL)) { ytmLoggingIn = false; show('ytm', false); emit('ytm', 'login-done'); }
  }
  // No service workers (the sites' background scripts for offline use and notifications): they
  // keep more running for nothing here. The desktop blocks them too (main.js).
  const NO_SW = `;try { const sw = navigator.serviceWorker; if (sw) { sw.getRegistrations().then(rs => rs.forEach(r => r.unregister())).catch(() => {});
    sw.register = () => Promise.reject(new DOMException('not here', 'NotSupportedError')); } } catch (e) {}`;
  // Phones and tablets: the hidden player's picture at its lowest (144p). YouTube sends the sound
  // on its own, so the music is the same; decoding a video nobody sees was most of the work.
  const LOW_VIDEO = `;setInterval(() => { try { const p = document.getElementById('movie_player');
    if (p && p.setPlaybackQualityRange && p.getPlaybackQuality && p.getPlaybackQuality() !== 'tiny') p.setPlaybackQualityRange('tiny', 'tiny'); } catch (e) {} }, 2000);`;
  // While hidden, YouTube Music's own interface (menus, queue, related, the player bar) isn't
  // drawn: rebuilding it for each new song was most of its work, and the player shares a process
  // with it, so the player stuttered while a song started (measured on the tablet: twice as many
  // frames drawn). Only the player stays; shown (to sign in), the page is whole again.
  const LEAN = `;try { const st = document.createElement('style');
    st.textContent = 'html.sx-lean :is(ytmusic-nav-bar, ytmusic-guide-renderer, #guide-wrapper, ytmusic-browse-response, ytmusic-player-bar, #side-panel, ytmusic-player-queue, #related, ytmusic-tab-renderer, ytmusic-app-layout > #content) { display: none !important; }';
    document.documentElement.appendChild(st); document.documentElement.classList.add('sx-lean'); } catch (e) {}`;
  const ytmView = () => open('ytm', YTM_URL, 'hidden/ytm-start.js', UA, LOW_VIDEO + NO_SW + LEAN);
  async function ytm(fn, args) {
    if (fn === 'stop') { if (VIEW.ytm) await close('ytm'); return true; }
    await ytmView();
    if (fn === 'login') {
      ytmLoggingIn = true;
      await N().hiddenLoad({ name: 'ytm', url: 'https://accounts.google.com/ServiceLogin?service=youtube&passive=true&continue=' +
        encodeURIComponent('https://www.youtube.com/signin?action_handle_signin=true&app=desktop&next=' + encodeURIComponent(YTM_URL)) });
      await show('ytm', true);
      return true;
    }
    if (fn === 'show') { await show('ytm', true); return true; }
    if (fn === 'logout') {
      await N().clearCookies({ urls: ['https://music.youtube.com', 'https://www.youtube.com', 'https://accounts.google.com', 'https://www.google.com'] });
      await N().hiddenLoad({ name: 'ytm', url: YTM_URL });
      return true;
    }
    if (!YTM_CALLS.has(fn)) throw new Error('unknown YouTube Music call');
    const v = VIEW.ytm;
    if (!v.loaded || !String(v.url).startsWith(YTM_URL)) await loaded('ytm');
    // (handed to the web view as a script, as the desktop does: YouTube Music's page refuses eval)
    if (!v.bridged) {
      await N().hiddenExec({ name: 'ytm', code: bridgeSrc ||= await text('ytm-bridge.js') });
      // the equalizer goes in too, as on the desktop (main.js puts eq-frame.js in this window), and
      // what plays is measured for the player's visualizers (sendAudio below)
      await N().hiddenExec({ name: 'ytm', code: (eqSrc ||= await text('eq-frame.js')) + ';' + AUDIO_PUMP + (eqWant ? `;window.__sxEq.set(${JSON.stringify(eqWant)})` : '') + (mixWant ? `;window.__sxEq.setMix(${mixWant.join(',')}, 0)` : '') });
      v.bridged = true;
    }
    return run('ytm', `window.__sx.${fn}(...${JSON.stringify(Array.isArray(args) ? args : [])})`);
  }

  // ======================================================================== Spotify web session
  const SPW_URL = 'https://open.spotify.com/';
  let spwLoggingIn = false;
  const spwHasCookie = async () => (await N().hasCookie({ url: SPW_URL, cookie: 'sp_dc' })).has;
  async function spwNav(url) {
    if (!spwLoggingIn || !String(url).startsWith(SPW_URL) || !(await spwHasCookie())) return;
    spwLoggingIn = false; show('spw', false);
    // signed in: the desktop web player again, before Soranix reads it
    await spwAsDesktop(true);
    VIEW.spw.fresh = true; VIEW.spw.loaded = false;
    await N().hiddenLoad({ name: 'spw', url: SPW_URL });
    await loaded('spw');
    emit('spw', 'login-done');
  }
  // The web player as desktop Chrome (Spotify sends phones a different player, whose insides
  // Soranix doesn't read); its sign-in page as the Android browser it is (Spotify's sign-in turns
  // away a "Windows" browser whose other details say Android). The sign-in cookie serves both.
  const spwView = () => open('spw', SPW_URL, 'hidden/spw-start.js', UA, NO_SW);
  const spwAsDesktop = on => N().hiddenUa({ name: 'spw', ua: on ? UA : '' });
  async function spwEnsureReady() {
    const v = VIEW.spw;
    if (v.fresh) {
      for (let i = 0; i < 16 && VIEW.spw; i++) {
        if ((await run('spw', 'window.__sxw ? __sxw.status() : null', 8000).catch(() => null))?.signedIn) break;
        await sleep(500);
      }
    }
    v.fresh = false;
  }
  // (10 minutes without use: closed; it opens again when it's needed. The desktop closes it after
  //  a minute, but reopening takes a few seconds on a phone or tablet, and it isn't drawn here)
  let spwIdle = 0;
  const spwRest = () => { clearTimeout(spwIdle); spwIdle = setTimeout(() => { if (VIEW.spw && !VIEW.spw.shown && !spwLoggingIn) close('spw'); }, 10 * 60000); };
  async function spw(fn, args) {
    if (VIEW.spw || !['stop', 'logout'].includes(fn)) spwRest();
    if (fn === 'stop') { spwLoggingIn = false; if (VIEW.spw) await close('spw'); return true; }
    if (fn === 'logout') {
      spwLoggingIn = false;
      if (VIEW.spw) await close('spw');
      await N().clearCookies({ urls: ['https://open.spotify.com', 'https://accounts.spotify.com', 'https://www.spotify.com', 'https://spotify.com'] });
      return true;
    }
    await spwView();
    if (fn === 'login') {
      spwLoggingIn = true;
      await spwAsDesktop(false);
      await N().hiddenLoad({ name: 'spw', url: 'https://accounts.spotify.com/login?continue=' + encodeURIComponent(SPW_URL) });
      await show('spw', true);
      return true;
    }
    if (fn === 'show') { await show('spw', true); return true; }
    if (fn === 'hide') { spwLoggingIn = false; await show('spw', false); return true; }
    if (fn === 'status' && !(await spwHasCookie())) return { signedIn: false, noCookie: true };
    if (!VIEW.spw.loaded) await loaded('spw');
    if (fn === 'status') {
      // the page picks up its access with its own first requests, a few seconds after loading
      const ask = () => run('spw', 'window.__sxw ? __sxw.status() : null', 8000).catch(() => null);
      let st = await ask();
      for (let i = 0; i < 16 && !st?.signedIn && VIEW.spw; i++) { await sleep(500); st = await ask(); }
      return st;
    }
    if (fn === 'reload') { VIEW.spw.fresh = true; await N().hiddenLoad({ name: 'spw', url: SPW_URL }); return true; }
    if (fn === 'hashes') { await spwEnsureReady(); return run('spw', '__sxw.listHashes()'); }
    if (fn === 'webApi') {
      const [method, apiPath, body] = Array.isArray(args) ? args : [];
      await spwEnsureReady();
      return run('spw', `__sxw.webApi(${JSON.stringify(String(method || 'GET'))}, ${JSON.stringify(String(apiPath || ''))}, ${body === undefined ? 'undefined' : JSON.stringify(body)})`);
    }
    if (fn === 'query') {
      const [name, vars] = Array.isArray(args) ? args : [];
      await spwEnsureReady();
      if (!/^[A-Za-z0-9]{1,60}$/.test(String(name))) throw new Error('bad query name');
      return run('spw', `__sxw.query(${JSON.stringify(String(name))}, ${JSON.stringify(vars || {})})`);
    }
    throw new Error('unknown Spotify web call');
  }

  // Spotify Free and YouTube Music play through the hidden YouTube Music page, which takes a while
  // to load on a phone or tablet (17 s on a small one): it starts loading with Soranix, with one
  // search to warm it up, so the first song starts as quickly as the rest
  addEventListener('load', () => setTimeout(() => {
    let svc = '', free = false;
    try { svc = JSON.parse(localStorage.getItem('spotamp.service') || '""'); free = JSON.parse(localStorage.getItem('spotamp.spFree') || 'false'); } catch (e) {}
    if (svc === 'ytm' || ((svc === 'spotify' || !svc) && free)) ytm('find', ['music']).catch(e => warn('YouTube Music did not start', e));
  }, 1500));

  // the same pages for others (android-node.js: SoundCloud's window, as the desktop's BrowserWindow)
  window.sxHidden = {
    UA, view: name => VIEW[name], open, close, show, run, loaded,
    load: (name, url) => { if (VIEW[name]) VIEW[name].loaded = false; return N().hiddenLoad({ name, url }); },
    ua: (name, ua) => N().hiddenUa({ name, ua }),
    onNav: cb => NAV_WATCH.push(cb),
    ytmEvent: m => emit('ytm', m),   // (the desktop sends SoundCloud's sign-in news on this channel)
  };

  window.desktop = window.desktop || {};
  Object.assign(window.desktop, {
    ytm, onYtm: cb => LISTEN.ytm.push(cb),
    spw, onSpw: cb => LISTEN.spw.push(cb),
  });
  window.desktop.services = [...(window.desktop.services || []), 'ytm'];
  // Back while a sign-in page is in front: back to the player (android.js asks this first)
  window.sxHiddenBack = () => {
    if (!showing) return false;
    const name = showing;
    show(name, false);
    if (name === 'spw' && spwLoggingIn) { spwLoggingIn = false; spwAsDesktop(true); emit('spw', 'login-cancel'); }
    if (name === 'ytm') ytmLoggingIn = false;
    for (const cb of NAV_WATCH) try { cb(name, '', true, 'hidden'); } catch (e) { warn('a hidden page\'s owner', e); }
    return true;
  };
})();
