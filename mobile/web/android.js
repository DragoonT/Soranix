/* Soranix for Android: runs before the page's own scripts.
   The phone layout (with android.css): the classic windows stacked and scaled to the screen's
   width; the playlist fills the rest of the height. */
document.documentElement.classList.add('android');
// the services this app has (Pandora adds itself in android-pandora.js; it comes first)
window.desktop = window.desktop || {};
window.desktop.services = ['spotify'];
// (errors kept for the debugger: window.__errs)
window.__errs = [];
addEventListener('error', e => __errs.push(String(e.message) + ' @' + (e.filename || '').split('/').pop() + ':' + e.lineno));
addEventListener('unhandledrejection', e => __errs.push('promise: ' + (e.reason?.message || e.reason)));
// a failure that's dealt with, but worth knowing about: in the log (logcat: Capacitor/Console)
// and in the debugger's list, instead of swallowed
window.sxWarn = (what, e) => { const m = what + ': ' + (e?.message || e); console.warn('[sx] ' + m); __errs.push(m); };

/* The lock screen and the notification: the page tells "media session" what plays (as for
   Windows' and macOS's media controls); on Android that goes to Soranix's playback service
   (PlaybackService.java), which also keeps the music going with the screen off. Its buttons,
   and headphone and Bluetooth buttons, come back as the page's own media actions. */
(() => {
  const N = () => window.Capacitor?.Plugins?.SoranixNative;
  const handlers = {};
  let meta = null, state = 'none', pos = { position: 0, duration: 0 }, last = '';
  const biggest = list => [...(list || [])].sort((a, b) => (parseInt(b.sizes) || 0) - (parseInt(a.sizes) || 0))[0]?.src || '';
  function send() {
    const n = N(); if (!n) return;
    const m = { title: meta?.title || '', artist: meta?.artist || '', album: meta?.album || '', art: biggest(meta?.artwork),
      playing: state === 'playing', pos: Math.round((pos.position || 0) * 1000), dur: Math.round((pos.duration || 0) * 1000) };
    const key = JSON.stringify(m);
    if (key === last) return;
    last = key;
    n.nowPlaying(m).catch(e => sxWarn('lock screen not updated', e));
  }
  if (!window.MediaMetadata) window.MediaMetadata = class { constructor(o) { Object.assign(this, o || {}); } };
  const ms = {
    get metadata() { return meta }, set metadata(m) { meta = m; send(); },
    get playbackState() { return state }, set playbackState(s) { state = s; send(); },
    setActionHandler(a, fn) { handlers[a] = fn; },
    setPositionState(p) { if (p) pos = p; send(); },
    setCameraActive() {}, setMicrophoneActive() {},
  };
  Object.defineProperty(Navigator.prototype, 'mediaSession', { get: () => ms, configurable: true });
  // "Play" (a headphone or car button, the lock screen) with nothing loaded in the player: the app has
  // come back from nothing (Android closed it, and the button woke it), and the player's own play has
  // nothing to play. As a music app does, it starts what was playing last: the first of Recent. The
  // player may still be starting (Pandora's login, Spotify's player): asked again until it is, for a
  // minute at most. Another service: the page switches to it and plays when ready.
  async function resumeLast() {
    const ask = window.remoteCommand;
    if (!ask) return false;
    const item = (await ask('recent'))?.items?.[0];
    if (!item) return false;
    const every = window.sxResumeEveryMs || 500;
    for (let i = 0; i < 60; i++) {
      const r = await ask('play_item', { item });
      if (r?.error !== 'player_not_ready') return !r?.error || !!r?.switching;
      await new Promise(res => setTimeout(res, every));
    }
    return false;
  }
  window.sxResumeLast = resumeLast;
  addEventListener('load', () => N()?.addListener('media', e => {
    const a = e.action;
    if (a === 'play' && !meta?.title) resumeLast().catch(err => sxWarn('could not resume the last song', err));
    else if (a === 'seekto') handlers.seekto?.({ action: a, seekTime: (e.seekMs || 0) / 1000 });
    else handlers[a]?.({ action: a });
  }));
})();

/* The phone layout (with android.css), Winamp's way: every window is in one stack.
   - the classic windows (player, equalizer, playlist...) are zoomed to the column's width; the
     others (library, Now Playing, Artist, MilkDrop, ...) are panels a column wide (or, a button in
     their title bar, the whole width) with a height of their own;
   - portrait (a phone, a tablet upright): one column. Landscape: two halves, each a stack of its
     own: at first the player's windows on the left, the playlist on the right (it fills the height
     its half has left). Every window on one half: that stack in the middle. A full-width window
     starts under the taller half, and the halves start again under it;
   - a window opening slots into its place in the stack (the shorter half, at the end, the first
     time: then it stays where it was put) and the page scrolls to it; one closing leaves a gap that
     closes. Whatever else moves, the view stays on what it was showing;
   - a window's title bar held (a short buzz: it lifts), then dragged up or down, moves it in its
     stack, and in landscape across to the other half; the grab bar under a window sets its height.
     Order, halves, widths and heights are kept.
   MilkDrop full screen is the one that isn't in the stack (it covers everything). */
(() => {
  const $ = s => document.querySelector(s);
  const el = id => document.getElementById(id);
  const KEY = 'sx-layout';
  const STACK = ['w-main', 'w-eqz', 'w-vz', 'w-qu', 'w-eq', 'w-pl'];   // (classic: zoomed to the column)
  const BIG = ['w-lib', 'w-lyr', 'w-art', 'w-mx', 'w-chat', 'w-md', 'w-sk'];   // (panels: a size of their own)
  const ALL = STACK.concat(BIG), MIN_BIG = 200;
  // the part of each window that grows or shrinks (in drawn pixels), and its smallest size
  const GROW = { 'w-eq': ['#upn-list', 40], 'w-vz': ['#vz-cv', 40], 'w-qu': ['#qu-list', 33] };
  const fresh = () => ({ order: ALL.slice(), heights: {}, side: {}, wide: {} });
  const L = (() => { try { return Object.assign(fresh(), JSON.parse(localStorage.getItem(KEY) || '{}')); } catch (e) { return fresh(); } })();
  L.side = L.side || {}; L.wide = L.wide || {};
  // a window's half in landscape: 'r' or 'l' (the playlist starts on the right, the rest on the left)
  const sideOf = id => L.side[id] || (id === 'w-pl' ? 'r' : 'l');
  for (const id of ALL) if (!L.order.includes(id)) L.order.push(id);
  const save = () => localStorage.setItem(KEY, JSON.stringify(L));
  const wide = () => innerWidth > innerHeight * 1.15;   // (landscape: two columns)
  const shown = id => { const w = el(id); return w && !w.classList.contains('hidden'); };
  const stacked = id => shown(id) && !(id === 'w-md' && el(id).classList.contains('md-full'));
  const hOf = (id, H) => BIG.includes(id) ? Math.max(MIN_BIG, L.heights[id] || H) : el(id).offsetHeight;
  // where a window is, from the top of the page
  const topOf = (id, two) => { const w = el(id); return !w ? 0 : two ? (parseInt(w.style.getPropertyValue('--sx-y'), 10) || 0) : (w.offsetTop || 0); };
  let was = null;   // the last layout: landscape or not, and which windows were showing

  // the page scrolls to a window (a new one, or one asked for again: Eject)
  function reveal(id, two = wide()) { $('#desktop')?.scrollTo?.({ top: topOf(id, two), behavior: 'smooth' }); }
  window.sxReveal = id => reveal(id);

  function fit() {
    const desk = $('#desktop');
    const W = document.documentElement.clientWidth, H = document.documentElement.clientHeight;
    const two = wide(), root = document.documentElement;
    root.classList.toggle('sx-wide', two);
    const ids = L.order.filter(stacked);
    // what's at the top of the view now (to hold it there when windows above it change)
    const before = Object.fromEntries(ids.map(id => [id, topOf(id, was ? was.two : two)]));
    const anchor = was && was.two === two && desk
      ? ids.filter(id => was.shown.has(id)).sort((a, b) => before[a] - before[b]).find(id => before[id] + el(id).offsetHeight > (desk.scrollTop || 0)) : null;
    // (landscape: each half is half the screen's width, the windows scaled to it)
    const left = two ? Math.round(W / 2) : W;
    const z = Math.max(1, left / 275);
    root.style.setProperty('--z', z.toFixed(4));
    root.style.setProperty('--sx-left', left + 'px');
    L.order.forEach((id, i) => { const w = el(id); if (w) w.style.order = String(i + 1); });
    for (const [id, [sel]] of Object.entries(GROW)) { const e = $(sel), h = L.heights[id]; if (e && h) e.style.height = h + 'px'; }
    // the panels: a column wide (the whole width if they were made so), their own height
    for (const id of BIG) {
      const w = el(id); if (!w) continue;
      w.style.setProperty('--sx-h', Math.max(MIN_BIG, L.heights[id] || H) + 'px');
      w.style.setProperty('--sx-w', (two && !L.wide[id] ? left : W) + 'px');
    }
    const list = $('#pllist'), pl = $('#w-pl'), pz = $('#w-pl .zoom');
    if (two) halves(W, H, left, z, list, pl, pz, ids);
    else if (list && pl && !pl.classList.contains('hidden')) {
      pl.style.removeProperty('--pz');
      if (pz) pz.style.width = '275px';
      // the playlist's song list takes what's left under the other classic windows
      const used = ids.filter(id => STACK.includes(id) && id !== 'w-pl').reduce((h, id) => h + el(id).offsetHeight, 0);
      const room = H - used - (pl.offsetHeight - list.offsetHeight * z);
      list.style.height = Math.max(58, Math.floor(room / z)) + 'px';
    }
    // a window that opened: the page goes to it; else the view stays on what it showed
    const opened = ids.filter(id => was && !was.shown.has(id));
    if (opened.length) reveal(opened[opened.length - 1], two);
    else if (anchor) { const d = topOf(anchor, two) - before[anchor]; if (d) desk.scrollTop = (desk.scrollTop || 0) + d; }
    was = { two, shown: new Set(ids) };
  }

  // Landscape: the windows in their order, each on its half; the playlist fills what's left of its
  // half's height (under the other classic windows there); a full-width one starts under both halves.
  function halves(W, H, half, z, list, pl, pz, ids) {
    if (pl && pz) { pl.style.setProperty('--pz', z.toFixed(4)); pz.style.width = '275px'; }
    if (list && pl && shown('w-pl')) {
      const mine = sideOf('w-pl');
      const others = ids.filter(id => STACK.includes(id) && id !== 'w-pl' && sideOf(id) === mine).reduce((h, id) => h + el(id).offsetHeight, 0);
      const chrome = pl.offsetHeight - list.offsetHeight * z;
      list.style.height = Math.max(58, Math.floor((H - others - chrome) / z)) + 'px';
    }
    let yL = 0, yR = 0, dirty = false;
    const spots = [];
    for (const id of ids) {
      const h = hOf(id, H);
      if (BIG.includes(id) && L.wide[id]) { const y = Math.max(yL, yR); spots.push({ id, s: 'f', y }); yL = yR = y + h; continue; }
      if (BIG.includes(id) && !L.side[id]) { L.side[id] = yL <= yR ? 'l' : 'r'; dirty = true; }   // (the first time: the shorter half; then it stays)
      const s = sideOf(id), y = s === 'l' ? yL : yR;
      spots.push({ id, s, y });
      if (s === 'l') yL += h; else yR += h;
    }
    if (dirty) save();
    // (one stack, no full-width window: where it was put, L.alone: the middle at first)
    const both = spots.some(p => p.s === 'f') || (spots.some(p => p.s === 'l') && spots.some(p => p.s === 'r'));
    const mid = L.alone === 'l' ? 0 : L.alone === 'r' ? W - half : Math.round((W - half) / 2);
    for (const { id, s, y } of spots) {
      const w = el(id), x = s === 'f' ? 0 : both ? (s === 'l' ? 0 : W - half) : mid;
      w.style.setProperty('--sx-x', x + 'px'); w.style.setProperty('--sx-y', y + 'px');
    }
  }
  // ---- the corner (Winamp's little triangle at a window's bottom right, the skin's picture): a finger-sized area over it sets the height
  function grips() {
    for (const [id, [sel, min]] of Object.entries(GROW)) {
      const w = el(id); if (!w || w.querySelector('.sx-grip')) continue;
      const g = document.createElement('div'); g.className = 'sx-grip'; g.title = 'Drag to make it taller or shorter';
      w.appendChild(g);
      g.addEventListener('pointerdown', e => {
        e.preventDefault(); e.stopPropagation(); g.setPointerCapture(e.pointerId);
        const e1 = $(sel), z = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--z')) || 1;
        const y0 = e.clientY, h0 = e1.offsetHeight;
        const mv = ev => { L.heights[id] = Math.max(min, Math.round(h0 + (ev.clientY - y0) / z)); e1.style.height = L.heights[id] + 'px'; fit(); };
        const up = () => { g.removeEventListener('pointermove', mv); save(); fit(); dispatchEvent(new Event('resize')); };
        g.addEventListener('pointermove', mv); g.addEventListener('pointerup', up, { once: true }); g.addEventListener('pointercancel', up, { once: true });
      });
    }
    // the panels: the same corner, their height in screen pixels; in landscape dragging it right (past a finger's width) makes the panel
    // the whole width, left makes it half again (Winamp's corner does the sizing, up and down and across)
    for (const id of BIG) {
      const w = el(id); if (!w || w.querySelector('.sx-grip')) continue;
      const g = document.createElement('div'); g.classList.add('sx-grip'); g.title = 'Drag to make it taller or shorter, wider or narrower';
      w.appendChild(g);
      g.addEventListener('pointerdown', e => {
        e.preventDefault(); e.stopPropagation(); g.setPointerCapture(e.pointerId);
        const x0 = e.clientX, y0 = e.clientY, h0 = w.offsetHeight, wide0 = !!L.wide[id];
        const mv = ev => {
          L.heights[id] = Math.max(MIN_BIG, Math.round(h0 + ev.clientY - y0));
          if (wide()) { const dx = ev.clientX - x0; L.wide[id] = dx > 60 ? true : dx < -60 ? false : wide0; }
          fit();
        };
        const up = () => { g.removeEventListener('pointermove', mv); save(); fit(); dispatchEvent(new Event('resize')); };
        g.addEventListener('pointermove', mv); g.addEventListener('pointerup', up, { once: true }); g.addEventListener('pointercancel', up, { once: true });
      });
    }
  }

  // ---- moving windows: a title bar held for a moment (so a stray swipe or tap moves nothing),
  // then dragged up or down in its stack, or (landscape) across
  function reorder() {
    addEventListener('pointerdown', e => {
      const title = e.target.closest('.win .title'); if (!title || e.target.closest('.tbtn')) return;
      const w = title.closest('.win'); if (!ALL.includes(w.id)) return;
      const two = wide(), x0 = e.clientX, y0 = e.clientY; let moving = false;
      const done = () => { clearTimeout(hold); removeEventListener('pointermove', mv, true); removeEventListener('pointerup', up, true); removeEventListener('pointercancel', up, true); };
      const hold = setTimeout(() => { moving = true; navigator.vibrate?.(20); w.classList.add('sx-moving'); }, 400);
      const mv = ev => {
        const dx = two ? ev.clientX - x0 : 0, dy = ev.clientY - y0;
        if (!moving) { if (Math.hypot(ev.clientX - x0, ev.clientY - y0) > 10) done(); return; }
        w.style.transform = `translate(${dx}px, ${dy}px)`;
      };
      const up = ev => {
        done();
        if (!moving) return;
        w.classList.remove('sx-moving'); w.style.transform = '';
        // landscape, the only window open: it goes where it's let go (the left, middle or right
        // third), and stays there (were it only moved to a half, one stack is put in the middle)
        if (two && !L.order.some(id => id !== w.id && stacked(id))) {
          const f = ev.clientX / innerWidth;
          L.alone = f < 1 / 3 ? 'l' : f > 2 / 3 ? 'r' : 'm';
          L.side[w.id] = L.alone === 'r' ? 'r' : 'l';
          save(); fit();
          return;
        }
        // landscape: the half the finger is over
        const side = two ? (ev.clientX < innerWidth / 2 ? 'l' : 'r') : sideOf(w.id);
        if (two) L.side[w.id] = side;
        // its new place: before the first window (on that half) whose middle is below the finger
        const y = ev.clientY, list = L.order.filter(id => id !== w.id && shown(id) && (!two || sideOf(id) === side)).map(id => el(id));
        const before = list.find(o => { const r = o.getBoundingClientRect(); return y < r.top + r.height / 2; });
        const rest = L.order.filter(id => id !== w.id);
        const at = before ? rest.indexOf(before.id) : rest.length;
        rest.splice(at < 0 ? rest.length : at, 0, w.id);
        L.order = rest; save(); fit();
      };
      addEventListener('pointermove', mv, true); addEventListener('pointerup', up, true); addEventListener('pointercancel', up, true);
    }, true);
  }

  let first = true;
  function start() {
    // first start on this phone: the equalizer and playlist show, the library waits (Eject or L)
    if (first && typeof showWin === 'function' && !localStorage.getItem('sx-android-v1')) {
      localStorage.setItem('sx-android-v1', '1');
      try { showWin('eq', true); showWin('pl', true); showWin('lib', false); } catch (e) { sxWarn('first start\'s windows', e); }
    }
    first = false;
    grips(); fit();
  }
  addEventListener('load', () => { setTimeout(start, 300); setTimeout(fit, 1500); reorder(); });
  addEventListener('resize', () => requestAnimationFrame(fit));
  // windows opening and closing change what's left for the playlist, and where the others are
  addEventListener('load', () => {
    const mo = new MutationObserver(() => requestAnimationFrame(fit));
    document.querySelectorAll('.win').forEach(w => mo.observe(w, { attributes: true, attributeFilter: ['class'] }));
    // a window asked for that's already open (Add, Eject...): the page goes to it
    if (typeof window.showWin === 'function') {
      const open = window.showWin;
      window.showWin = function (k, on) { const id = 'w-' + k, was = shown(id); const r = open.apply(this, arguments); if (on && was && ALL.includes(id)) reveal(id); return r; };
    }
  });
  // Eject: the library, scrolled to (opened first if it's closed); it doesn't close it
  addEventListener('click', e => {
    if (!e.target.closest?.('#b-eject')) return;
    e.stopImmediatePropagation(); e.preventDefault();
    if (typeof showWin === 'function') showWin('lib', true);
  }, true);
  window.sxFit = fit;
  // the layout decides the player's size (fit): the desktop's ways to change the zoom (Double size, the Size menu, the
  // corner grip) only left it small beside the windows, saved, until the next layout. They lay out again instead
  addEventListener('load', () => { if (typeof window.setZoom === 'function') window.setZoom = () => { try { localStorage.removeItem('spotamp.zoom'); localStorage.removeItem('spotamp.zoomCustom'); } catch (e) {} fit(); }; });
  window.sxLayoutReset = () => { localStorage.removeItem(KEY); location.reload(); };
})();

/* Android's Back: closes an open menu, then the full-screen window on top (library, lyrics...),
   and on the player itself sends Soranix to the background (it keeps playing). */
(() => {
  const FULL = ['lib', 'lyr', 'art', 'md', 'qu', 'mx', 'eqz', 'vz', 'chat', 'sk'];   // (Back closes these, newest first)
  function back() {
    if (window.sxHiddenBack?.()) return;   // (a sign-in page in front: back to the player)
    const menuOpen = [...document.querySelectorAll('.menu')].some(m => getComputedStyle(m).display !== 'none');
    if (menuOpen && typeof closeMenus === 'function') { closeMenus(); return; }
    const open = FULL.map(k => document.querySelector(`.win[data-win="${k}"]`))
      .filter(w => w && !w.classList.contains('hidden'))
      .sort((a, b) => (+b.style.zIndex || 0) - (+a.style.zIndex || 0));
    if (typeof MD !== 'undefined' && MD.fullscreen && typeof mdFullscreen === 'function') { mdFullscreen(null); return; }
    if (open.length && open[0].dataset.win === 'lib' && (l => l?.classList.contains('sx-pane') && !l.classList.contains('sx-split'))(document.querySelector('#libmain'))) { window.sxLibPane(false); return; }
    if (open.length && typeof showWin === 'function') { showWin(open[0].dataset.win, false); return; }
    window.Capacitor?.Plugins?.App?.minimizeApp();
  }
  addEventListener('load', () => window.Capacitor?.Plugins?.App?.addListener('backButton', back));
})();

/* Long-press = right-click: holding a finger still for half a second opens the same menu a
   right-click opens on the desktop (songs, playlists, the player...). The tap that follows the
   long-press doesn't count as a click. */
(() => {
  let timer = 0, sx = 0, sy = 0, fired = false;
  const cancel = () => { clearTimeout(timer); timer = 0; };
  // (a held title bar of the stacked windows picks the window up instead: the layout above)
  const STACKED = '#w-main, #w-eqz, #w-vz, #w-qu, #w-eq, #w-pl';
  addEventListener('pointerdown', e => {
    if (e.pointerType !== 'touch') return;
    fired = false; sx = e.clientX; sy = e.clientY; cancel();
    const t = e.target.closest('.win.classic .title');
    if (t && !e.target.closest('.tbtn') && t.closest('.win')?.matches(STACKED)) return;
    const target = e.target;
    timer = setTimeout(() => {
      timer = 0; fired = true;
      navigator.vibrate?.(15);
      target.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: sx, clientY: sy, screenX: sx, screenY: sy, button: 2, buttons: 2, view: window }));
    }, 500);
  }, true);
  addEventListener('pointermove', e => { if (timer && Math.hypot(e.clientX - sx, e.clientY - sy) > 10) cancel(); }, true);
  addEventListener('pointerup', cancel, true);
  addEventListener('pointercancel', cancel, true);
  // the browser's own long-press (text selection, its menu) stays out of the way
  addEventListener('contextmenu', e => { if (!e.isTrusted) return; e.preventDefault(); e.stopImmediatePropagation(); }, true);
  addEventListener('click', e => { if (fired) { fired = false; e.preventDefault(); e.stopImmediatePropagation(); } }, true);
})();

/* The library, phone style: a tap on a section opens it full-width (android.css); ◀ in its
   search bar, or Back, returns to the list of sections. */
(() => {
  const lm = () => document.querySelector('#libmain');
  const showPane = on => lm()?.classList.toggle('sx-pane', on);
  window.sxLibPane = showPane;
  // Room for both (a tablet, a phone on its side): the desktop's layout, the sections on the left and
  // what's in them on the right. Narrower: one at a time (a section opens full-width).
  const SPLIT_MIN = 600;
  const layout = () => { const m = lm(); if (m) m.classList.toggle('sx-split', (m.clientWidth || 0) >= SPLIT_MIN); };
  addEventListener('load', () => {
    // Play / Enqueue / More: one bar across the bottom of the library (under both), not the corner of the right side
    const body = document.querySelector('#w-lib .lib-body'), foot = document.querySelector('#w-lib .libfoot');
    if (body && foot) body.appendChild(foot);
    layout();
    addEventListener('resize', layout);
    if (typeof ResizeObserver === 'function' && lm()) new ResizeObserver(layout).observe(lm());
    document.querySelector('#tree')?.addEventListener('click', e => {
      const n = e.target.closest('.node[data-id]');
      if (n && !/login/.test(n.dataset.id)) showPane(true);   // (sign-in entries open a dialog instead)
    });
    // ◀ with nothing to go back to (the page would grey it out): the list of sections
    const bk = document.querySelector('#lib-back');
    if (bk) {
      let mine = false;
      new MutationObserver(() => {
        if (mine) { mine = false; return; }
        bk.dataset.sxEmpty = bk.disabled ? '1' : '0';
        if (bk.disabled) { mine = true; bk.disabled = false; }
      }).observe(bk, { attributes: true, attributeFilter: ['disabled'] });
      bk.dataset.sxEmpty = bk.disabled ? '1' : '0'; bk.disabled = false;
      bk.addEventListener('click', e => {
        if (bk.dataset.sxEmpty === '1' && !lm().classList.contains('sx-split')) { e.stopImmediatePropagation(); e.preventDefault(); showPane(false); }
      }, true);
    }
    // a search from anywhere shows its results
    document.querySelector('#b-search')?.addEventListener('click', () => showPane(true));
    document.querySelector('#q')?.addEventListener('keydown', e => { if (e.key === 'Enter') showPane(true); });
  });
})();


/* Touch: one tap does what a double-click does on the desktop, on songs and lists (play it),
   since a double-tap is awkward; a long-press still opens the menu. A tap on a Pandora station
   starts it (the library stays open). */
(() => {
  const ROWS = '#pllist .plrow, #grid tbody tr[data-i], .upn-row, .mx-song, .mx-list';
  let touch = false, again = false;
  addEventListener('pointerdown', e => { touch = e.pointerType === 'touch'; }, true);
  addEventListener('click', e => {
    if (!touch || !e.isTrusted) return;
    const row = e.target.closest(ROWS);
    if (row) { setTimeout(() => row.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true, view: window })), 0); return; }
    // a station in the library's list: played right away (the same as clicking it twice)
    // (looked at before the library redraws its list, which replaces the tapped entry)
    const n = e.target.closest('#tree .node[data-id]'), id = n?.dataset.id;
    if (n && !again && typeof YT !== 'undefined' && YT.on && YT.svc === 'pd' && /^(ytpl:|pl:)|^(liked|ytliked)$/.test(id)) {
      setTimeout(() => {
        const fresh = [...document.querySelectorAll('#tree .node[data-id]')].find(x => x.dataset.id === id);
        if (!fresh) return;
        again = true; fresh.click(); again = false;
      }, 30);
    }
  }, true);
})();

/* Settings > Startup sound: on the desktop the sound file is copied into Soranix's settings folder;
   here it's picked with Android's file picker and kept in the app (IndexedDB), so it still plays if
   the original moves. app.js plays it once when Soranix starts (not when switching services). */
(() => {
  const TYPES = { mp3: 'audio/mpeg', wav: 'audio/wav', ogg: 'audio/ogg', oga: 'audio/ogg', opus: 'audio/ogg', m4a: 'audio/mp4', aac: 'audio/aac', flac: 'audio/flac' };
  const db = () => new Promise((ok, no) => {
    const r = indexedDB.open('soranix-startup-sound', 1);
    r.onupgradeneeded = () => r.result.createObjectStore('s');
    r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error);
  });
  const tx = async (mode, fn) => {
    const d = await db();
    return new Promise((ok, no) => {
      const t = d.transaction('s', mode), q = fn(t.objectStore('s'));
      t.oncomplete = () => { ok(q?.result); d.close(); }; t.onerror = () => { no(t.error); d.close(); };
    });
  };
  // (the picker opens right away, while the tap that asked for it still counts)
  const choose = () => new Promise(resolve => {
    const i = document.createElement('input'); i.type = 'file'; i.accept = 'audio/*';
    i.onchange = () => resolve(i.files[0] || null);
    i.addEventListener('cancel', () => resolve(null));
    i.click();
  });
  window.desktop.startupSound = async fn => {
    if (fn === 'pick') {
      const f = await choose();
      if (!f) return null;
      const ext = (/\.([^.]+)$/.exec(f.name) || [])[1]?.toLowerCase() || '';
      const mime = TYPES[ext] || (/^audio\//.test(f.type) ? f.type : '');
      if (!mime) throw new Error('not a sound file Soranix can play');
      if (f.size > 20 * 1048576) throw new Error('that file is over 20 MB: pick a short sound');
      const m = { name: f.name, mime, data: await f.arrayBuffer() };
      await tx('readwrite', s => s.put(m, 'sound'));
      return { name: m.name, mime };
    }
    if (fn === 'clear') { await tx('readwrite', s => s.delete('sound')); return true; }
    if (fn === 'get') return (await tx('readonly', s => s.get('sound'))) || null;
    throw new Error('unknown startup sound call');
  };
})();
