/* Soranix: Yandex Music provider (yandex.js) — 'Favorite artists', infinite My Wave, liked pagination, real likes & lyrics contrast fix */
const ymApi = (fn, ...args) => window.desktop.ymapi(fn, args);
// What Yandex Music adds to the page (its colours, the heart, My Wave's window, their timers):
// run once by ytStart, only when Yandex Music is the service playing, so the others keep their own
const YM_START = [];
let ymStarted = false;
function ymStart() {
  if (ymStarted) return;
  ymStarted = true;
  for (const f of YM_START) f();
}
const YM = {
  scrobbled: '',
  hooked: false,
  waveActive: false,
  waveIds: new Set(),
  lastWaveId: '',
  fetchingMore: false,
  likedBusy: false,
  likedHasMore: true,
  likedTotal: 0
};

// 0. Фикс видимости караоке-текста в окне «SORANIX СЕЙЧАС ИГРАЕТ»
YM_START.push(function injectYandexLyricsFix() {
  if (document.getElementById('ym-lyrics-contrast-fix')) return;
  const st = document.createElement('style');
  st.id = 'ym-lyrics-contrast-fix';
  st.textContent = `
    #lyr-text .lyr-line {
      color: #b8bcc4 !important;
      opacity: 1 !important;
      visibility: visible !important;
      min-height: 1.35em;
    }
    #lyr-text .lyr-line.past {
      color: #7c828d !important;
    }
    #lyr-text .lyr-line.next {
      color: #d8dce4 !important;
    }
    #lyr-text .lyr-line.on {
      color: var(--ym-accent, #FFCC00) !important;
      text-shadow: 0 0 6px rgba(255, 204, 0, 0.35);
    }
    #lyr-text .lyr-line .w {
      color: inherit !important;
      -webkit-text-fill-color: currentColor !important;
      background: none !important;
    }
    #lyr-text .lyr-line.on .w {
      color: var(--ym-accent, #FFCC00) !important;
      -webkit-text-fill-color: var(--ym-accent, #FFCC00) !important;
    }
  `;
  document.head.appendChild(st);
});

function ymExtractTrackId(idOrObj) {
  if (!idOrObj) return '';
  if (typeof idOrObj === 'object') {
    const raw = idOrObj.videoId || idOrObj.id || idOrObj.uri || '';
    return String(raw).replace(/^ym:/, '').split(':')[0].trim();
  }
  return String(idOrObj).replace(/^ym:/, '').split(':')[0].trim();
}

function ymCollectSelectedTrackIds(rawIds) {
  const fromArgs = (Array.isArray(rawIds) ? rawIds : [rawIds])
    .map(ymExtractTrackId)
    .filter(id => /^\d+$/.test(id));
  if (fromArgs.length) return fromArgs;

  const picked = [];
  if (typeof L !== 'undefined' && L.view && Array.isArray(L.view.rows) && L.sel && L.sel.size) {
    for (const i of L.sel) {
      const id = ymExtractTrackId(L.view.rows[i]);
      if (/^\d+$/.test(id)) picked.push(id);
    }
  }
  if (!picked.length && typeof S !== 'undefined' && Array.isArray(S.pl) && S.plSel && S.plSel.size) {
    for (const i of S.plSel) {
      const id = ymExtractTrackId(S.pl[i]);
      if (/^\d+$/.test(id)) picked.push(id);
    }
  }
  if (!picked.length && typeof S !== 'undefined' && S.track) {
    const curId = ymExtractTrackId(S.track);
    if (/^\d+$/.test(curId)) picked.push(curId);
  }
  return [...new Set(picked)];
}

async function ymFetchWaveBatch(targetCount = 15, startAfterId = '') {
  const collected = [];
  let cursor = startAfterId || '';
  const maxRequests = Math.ceil(targetCount / 5) + 1;

  for (let i = 0; i < maxRequests && collected.length < targetCount; i++) {
    const raw = await ymApi('wave', cursor || null).catch(() => []);
    if (!Array.isArray(raw) || !raw.length) break;

    let addedInStep = 0;
    for (const item of raw) {
      const tid = ymExtractTrackId(item);
      if (!tid) continue;
      cursor = tid;
      if (!YM.waveIds.has(tid)) {
        YM.waveIds.add(tid);
        collected.push(item);
        addedInStep++;
      }
    }
    if (addedInStep === 0) break;
  }

  if (cursor) YM.lastWaveId = cursor;
  return collected;
}

async function ymEnsureInfiniteWave(autoPlayNext = false) {
  if (!YM.waveActive || YM.fetchingMore) return;
  YM.fetchingMore = true;
  try {
    const fresh = await ymFetchWaveBatch(10, YM.lastWaveId);
    if (!fresh.length) return;
    const rows = fresh.map(ytItem);

    if (typeof L !== 'undefined' && L.view && L.view.node === 'ymwave' && Array.isArray(L.view.rows)) {
      const seenLibView = new Set(L.view.rows.map(r => r && r.uri));
      const newLibViewRows = rows.filter(r => r && !seenLibView.has(r.uri));
      if (newLibViewRows.length) {
        L.view.rows.push(...newLibViewRows);
        if (typeof renderView === 'function') renderView();
      }
    }

    let appendedToLib = false;
    if (typeof S !== 'undefined' && S.src === 'lib' && Array.isArray(S.lib)) {
      const seenSLib = new Set(S.lib.map(r => r && r.uri));
      const newSLibRows = rows.filter(r => r && r.type === 'track' && !seenSLib.has(r.uri)).map(r => ({ ...r }));
      if (newSLibRows.length) {
        S.lib.push(...newSLibRows);
        appendedToLib = true;
        if (typeof saveNow === 'function') saveNow();
        if (typeof renderUpNext === 'function') renderUpNext();
      }
    }

    if (autoPlayNext && appendedToLib && typeof playIndex === 'function' && typeof S.idx === 'number') {
      playIndex(S.idx + 1);
    }
  } finally {
    YM.fetchingMore = false;
  }
}

function ymOnAudioEnded() {
  if (typeof YT === 'undefined' || !YT.on || YT.svc !== 'ym') return;
  if (YM.waveActive && typeof S !== 'undefined' && S.src === 'lib' && Array.isArray(S.lib)) {
    const idx = typeof S.idx === 'number' ? S.idx : S.lib.findIndex(t => t && (t.uri === S.track?.uri || ymExtractTrackId(t) === SCP.id));
    if (idx >= 0 && idx >= S.lib.length - 1) {
      ymEnsureInfiniteWave(true).catch(() => {});
    }
  }
}

const YM_LOCAL = {
  ...SC_LOCAL,
  async hello() {
    const signedIn = await ymApi('signedIn').catch(() => false);
    return { signedIn, hasPlayer: true };
  },
  async like(rawIds) {
    const ids = ymCollectSelectedTrackIds(rawIds);
    return ymApi('like', ids);
  },
  async unlike(rawIds) {
    const ids = ymCollectSelectedTrackIds(rawIds);
    return ymApi('unlike', ids);
  },
  async load(idOrTrack, startMs) {
    const a = scAudio();
    if (!YM.hooked) {
      YM.hooked = true;
      a.addEventListener('timeupdate', ymPlayedEnough);
      a.addEventListener('ended', ymOnAudioEnded);
    }
    let cleanId = ymExtractTrackId(idOrTrack);
    if (!cleanId || cleanId === 'undefined') {
      const cur = (typeof S !== 'undefined' && S.track) || (typeof curSong === 'function' && curSong()) || null;
      cleanId = ymExtractTrackId(cur);
    }
    if (!cleanId || cleanId === 'undefined') {
      throw new Error('Bad track ID: undefined');
    }

    const s = await ymApi('stream', cleanId);
    SCP.hls?.destroy(); SCP.hls = null; SCP.cued = null;
    SCP.id = cleanId; SCP.meta = s.track; SCP.ended = false; SCP.err = ''; YM.scrobbled = '';
    a.crossOrigin = 'anonymous';
    a.src = s.url;
    if (Number(startMs) > 0) {
      a.addEventListener('loadedmetadata', () => { a.currentTime = Number(startMs) / 1000; }, { once: true });
    }
    await a.play().catch(e => { if (!/interrupted|aborted/i.test(e.message)) throw e; });

    ymApi('scrobble', cleanId, false, 0).catch(() => {});

    if (YM.waveActive) {
      ymApi('waveFeedback', 'trackStarted', cleanId, 0).catch(() => {});
      const list = (typeof S !== 'undefined' && S.src === 'lib' && Array.isArray(S.lib)) ? S.lib : (L?.view?.rows || []);
      const curIdx = list.findIndex(t => t && (ymExtractTrackId(t) === cleanId || (S?.track && t.uri === S.track.uri)));
      const remaining = curIdx >= 0 ? (list.length - 1 - curIdx) : 0;
      if (remaining <= 4 || cleanId === YM.lastWaveId) {
        ymEnsureInfiniteWave(false).catch(() => {});
      }
    }
    return true;
  },
  async cue() { return true; }
};

const ymRoute = (fn, args) => (fn in YM_LOCAL ? Promise.resolve().then(() => YM_LOCAL[fn](...args)) : window.desktop.ymapi(fn, args));

function ymPlayedEnough() {
  const a = SCP.a;
  if (!YT.on || YT.svc !== 'ym' || !a || !SCP.id || YM.scrobbled === SCP.id || !(a.duration > 20)) return;
  if (a.currentTime < Math.min(180, a.duration / 2)) return;
  YM.scrobbled = SCP.id;
  ymApi('scrobble', SCP.id, true, a.currentTime).catch(() => {});
}

async function ymPromptToken(reasonText = '') {
  const authLink = 'https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d';
  const msg = (reasonText ? reasonText + '\n\n' : '') +
    'How to get your Yandex Music token:\n' +
    '1. Open this link in your browser:\n' + authLink + '\n' +
    '2. Sign in to your Yandex ID and allow access.\n' +
    '3. Copy the whole address of the page you land on (or only the part after #access_token= up to the & sign).\n' +
    '4. Paste it below and press Connect. Treat it like a password: never send it to anyone.';

  const r = await winDialog({
    title: 'CONNECT TO YANDEX MUSIC',
    wide: true,
    ok: 'Connect',
    message: msg,
    fields: [{ label: 'Token, or the whole address', type: 'password', required: true }]
  });
  if (!r || !r[0]) return;

  let raw = String(r[0]).trim();
  const m = raw.match(/access_token=([^&\s]+)/);
  if (m) raw = m[1];

  try {
    const a = await ymApi('setToken', raw);
    YT.signedIn = true;
    YT.account = a.handle || a.name;
    for (const k of await DB.keys()) if (k.startsWith('ym:')) await DB.del(k);
    libStatus('Connected to Yandex Music as ' + YT.account + '.');
    showMsg('YANDEX MUSIC CONNECTED (' + YT.account.toUpperCase() + ')', 3000);
    ytAccount(); ytLoadPlaylists(); ytRenderTree(); ytOpenNode('ymwave');
  } catch (err) {
    libStatus('Could not connect: ' + err.message);
    showMsg('YANDEX MUSIC: ' + err.message.toUpperCase(), 5000);
  }
}

async function ymConnect() {
  libStatus('Opening the Yandex sign-in window...');
  try {
    const a = await ymApi('login');
    YT.signedIn = true;
    YT.account = a.handle || a.name;
    for (const k of await DB.keys()) if (k.startsWith('ym:')) await DB.del(k);
    libStatus('Connected to Yandex Music as ' + YT.account + '.');
    showMsg('YANDEX MUSIC CONNECTED (' + YT.account.toUpperCase() + ')', 3000);
    ytAccount(); ytLoadPlaylists(); ytRenderTree(); ytOpenNode('ymwave');
  } catch (e) {
    await ymPromptToken('The sign-in window was closed or blocked.');
  }
}

async function ymOpenWave(push = true) {
  YM.waveActive = true;
  YM.waveIds.clear();
  YM.lastWaveId = '';

  const view = {
    node: 'ymwave',
    kind: 'track',
    title: 'My Wave',
    sub: 'Yandex Music',
    rows: [],
    loading: true,
    canMore: () => !YM.fetchingMore,
    onMore: async () => {
      await ymEnsureInfiniteWave(false);
    }
  };
  setView(view, push);

  try {
    const initial = await ymFetchWaveBatch(20, '');
    view.rows = initial.map(ytItem);
    if (view.rows.length) {
      const firstId = ymExtractTrackId(view.rows[0]);
      ymApi('waveFeedback', 'radioStarted', firstId, 0).catch(() => {});
    } else {
      view.empty = 'Could not load My Wave.';
    }
  } catch (e) {
    view.empty = 'Could not load: ' + e.message;
  }
  view.loading = false;
  if (L.view === view) renderView();
}

// Раздел «Favorite artists»
async function ymOpenArtists(push = true) {
  YM.waveActive = false;
  const view = {
    node: 'ymartists',
    kind: 'artist',
    title: 'Favorite artists',
    sub: 'Yandex Music',
    rows: [],
    loading: true
  };
  setView(view, push);

  try {
    const list = await ymApi('likedArtists');
    view.rows = (list || []).map(ytItem).filter(r => r && r.type === 'artist');
    view.sub = `Yandex Music · ${view.rows.length} artists`;
    if (!view.rows.length) {
      view.empty = 'No favorite artists on Yandex Music yet.';
    }
  } catch (e) {
    view.empty = 'Could not load: ' + e.message;
  }
  view.loading = false;
  if (L.view === view) renderView();
  document.querySelectorAll('[data-node]').forEach(el => {
    el.classList.toggle('sel', el.dataset.node === 'ymartists');
  });
}

// Гарантируем пункт «Favorite artists» в левом дереве библиотеки
function ymSyncArtistsTreeNode() {
  if (typeof YT === 'undefined' || !YT.on || YT.svc !== 'ym' || !YT.signedIn) return;
  const waveEl = document.querySelector('[data-node="ymwave"]');
  if (!waveEl) return;

  let artEl = document.querySelector('[data-node="ymartists"]');
  if (!artEl) {
    artEl = waveEl.cloneNode(true);
    artEl.dataset.node = 'ymartists';
    waveEl.insertAdjacentElement('afterend', artEl);
  }
  const labelEl = artEl.querySelector('.tn-lb, .lb, span:last-child') || artEl;
  if (labelEl.textContent.trim() !== 'Favorite artists') {
    labelEl.textContent = 'Favorite artists';
  }
  artEl.classList.toggle('sel', typeof L !== 'undefined' && L.view?.node === 'ymartists');
}

// Перехватываем и pointerdown, и click (capture: true), чтобы гарантированно открыть «Favorite artists»
function ymHandleArtistsNav(ev) {
  const nodeEl = ev.target && ev.target.closest ? ev.target.closest('[data-node]') : null;
  if (!nodeEl) return;
  const nodeId = nodeEl.dataset.node;
  const text = (nodeEl.textContent || '').trim();
  if (nodeId === 'ymartists' || text === 'Favorite artists' || text === 'Favorite artists') {
    ev.preventDefault();
    ev.stopPropagation();
    ev.stopImmediatePropagation();
    if (ev.type === 'click') {
      ymOpenArtists(true);
    }
  }
}
YM_START.push(() => {
  document.addEventListener('pointerdown', ymHandleArtistsNav, true);
  document.addEventListener('click', ymHandleArtistsNav, true);
});

function ymAttachLikedPagination() {
  ymSyncArtistsTreeNode();

  if (typeof L === 'undefined' || !L.view || L.view.node !== 'ytliked') return;
  if (typeof YT === 'undefined' || !YT.on || YT.svc !== 'ym') return;
  if (L.view._ymLikedHooked) return;

  L.view._ymLikedHooked = true;
  YM.likedHasMore = true;

  L.view.canMore = () => !YM.likedBusy && YM.likedHasMore && Array.isArray(L.view.rows) && L.view.rows.length > 0;
  L.view.onMore = async () => {
    if (YM.likedBusy || !YM.likedHasMore || !Array.isArray(L.view.rows)) return;
    YM.likedBusy = true;
    if (typeof renderView === 'function') renderView();
    if (typeof libStatus === 'function') libStatus('Loading more songs...');
    try {
      const offset = L.view.rows.length;
      const res = await ymApi('likedSlice', offset, 150);
      const rows = (res?.items || []).map(ytItem);
      const seen = new Set(L.view.rows.map(r => r && r.uri));
      const uniqueRows = rows.filter(r => r && !seen.has(r.uri));
      L.view.rows.push(...uniqueRows);
      YM.likedTotal = Number(res?.total) || L.view.rows.length;
      YM.likedHasMore = Boolean(res?.hasMore) && uniqueRows.length > 0;
      if (YM.likedTotal > 0) {
        L.view.sub = `Yandex Music · ${L.view.rows.length} of ${YM.likedTotal}`;
      }
      if (typeof libStatus === 'function') {
        libStatus(YM.likedHasMore
          ? `Loaded ${L.view.rows.length} of ${YM.likedTotal} liked songs.`
          : `All ${L.view.rows.length} liked songs loaded.`);
      }
    } catch (e) {
      if (typeof libStatus === 'function') libStatus('Could not load: ' + e.message);
    } finally {
      YM.likedBusy = false;
      if (typeof renderView === 'function') renderView();
    }
  };
  if (typeof renderView === 'function') renderView();
}

YM_START.push(() => setInterval(ymAttachLikedPagination, 250));

YM_START.push(() => setTimeout(async () => {
  try {
    if (typeof DB !== 'undefined' && DB.keys) {
      for (const k of await DB.keys()) {
        if (k.startsWith('ym:')) await DB.del(k);
      }
    }
    if (typeof YT !== 'undefined' && YT.on && YT.svc === 'ym' && YT.signedIn && typeof ytLoadPlaylists === 'function') {
      ytLoadPlaylists(true);
    }
  } catch {}
}, 1500));



// Фикс подсветки светодиодных индикаторов (LED) на активных кнопках ВКЛ., АВТО, СЛУЧ., ЭКВЛ, ПЛ
YM_START.push(function injectYandexLedFix() {
  if (document.getElementById('ym-led-indicator-fix')) return;
  const st = document.createElement('style');
  st.id = 'ym-led-indicator-fix';
  st.textContent = `
    .led-btn.on i,
    .on > i,
    #eq-on.on i,
    #eq-auto.on i,
    #tog-shuf.on i,
    #tog-rep.on i,
    #tog-eq.on i,
    #tog-pl.on i {
      background: var(--ym-accent, #FFCC00) !important;
      background-color: var(--ym-accent, #FFCC00) !important;
      box-shadow: 0 0 5px var(--ym-accent, #FFCC00), inset 0 0 2px #fff !important;
      border-color: #ffe066 !important;
    }
  `;
  document.head.appendChild(st);
});

// Индикатор-кнопка лайка ♥ в главном окне плеера (выровнен по линейке без наезда на логотип)
YM_START.push(function initYandexMainHeart() {
  if (document.getElementById('ym-main-heart-style')) return;
  const st = document.createElement('style');
  st.id = 'ym-main-heart-style';
  st.textContent = `
    body.ym-heart-off #tog-shuf {
      padding-left: 2px !important;
      padding-right: 2px !important;
      width: 39px !important;
      min-width: 39px !important;
      letter-spacing: -0.5px !important;
    }
    body.ym-heart-off #tog-rep {
      width: 21px !important;
      min-width: 21px !important;
      padding-left: 1px !important;
      padding-right: 1px !important;
    }
    #ym-main-heart {
      position: absolute !important;
      display: none;
      align-items: center;
      justify-content: center;
      width: 18px !important;
      min-width: 18px !important;
      padding: 0 !important;
      cursor: pointer;
      user-select: none;
      background: transparent;
      border: none;
      box-shadow: none;
      border-radius: 1px;
      box-sizing: border-box;
      z-index: 5;
      transition: filter 0.12s ease, transform 0.08s ease;
    }
    #ym-main-heart.visible {
      display: flex !important;
    }
    #ym-main-heart svg {
      width: 10px;
      height: 10px;
      display: block;
      fill: #6c727f;
      stroke: #2b2e36;
      stroke-width: 1.4;
      transition: fill 0.12s ease, filter 0.12s ease;
    }
    #ym-main-heart:hover svg {
      fill: #d4a000;
    }
    #ym-main-heart:active {
      box-shadow: none;
    }
    #ym-main-heart.liked svg {
      fill: var(--ym-accent, #FFCC00) !important;
      stroke: #4d3800 !important;
      filter: drop-shadow(0 0 2px rgba(255, 204, 0, 0.9));
    }
    #ym-main-heart.busy {
      opacity: 0.5;
      pointer-events: none;
    }
  `;
  document.head.appendChild(st);

  let lastCheckedId = '';
  let currentLiked = false;
  let origShufLeft = null;

  function layoutHeartRow(btn) {
    const m = document.getElementById('w-main');
    const host = (m && m.querySelector('.zoom')) || m;
    if (!btn || !host) return;
    if (btn.parentNode !== host) host.appendChild(btn);
    btn.style.setProperty('width', '13px', 'important');
    btn.style.setProperty('min-width', '13px', 'important');
    btn.style.setProperty('height', '13px', 'important');
    btn.style.setProperty('left', 'auto', 'important');
    btn.style.setProperty('right', '7px', 'important');
    btn.style.setProperty('top', '23px', 'important');
    btn.style.setProperty('bottom', 'auto', 'important');
    btn.style.setProperty('z-index', '99', 'important');
  }

  function resetHeartRow() {
    const shuf = document.getElementById('tog-shuf');
    const rep = document.getElementById('tog-rep');
    if (shuf && origShufLeft !== null) {
      shuf.style.removeProperty('left');
    }
    if (rep) {
      rep.style.removeProperty('left');
      rep.style.removeProperty('top');
    }
  }

  function ensureHeartButton() {
    let btn = document.getElementById('ym-main-heart');
    if (!btn) {
      const anchor = document.getElementById('tog-rep') || document.getElementById('tog-shuf');
      if (!anchor || !anchor.parentNode) return null;
      btn = document.createElement('span');
      btn.id = 'ym-main-heart';
      btn.innerHTML = '<svg viewBox="0 0 16 16"><path d="M8 14.2S1.5 9.8 1.5 5.2C1.5 3.1 3.1 1.5 5.1 1.5c1.2 0 2.3.6 2.9 1.6.6-1 1.7-1.6 2.9-1.6 2 0 3.6 1.6 3.6 3.7 0 4.6-6.5 9-6.5 9z"/></svg>';
      btn.title = 'Like on Yandex Music';
      btn.addEventListener('click', async (e) => {
        e.preventDefault();
        e.stopPropagation();
        const cur = (typeof S !== 'undefined' && S.track) || null;
        const tid = ymExtractTrackId(cur) || SCP.id;
        if (!/^\d+$/.test(tid) || btn.classList.contains('busy')) return;

        btn.classList.add('busy');
        const nextState = !currentLiked;
        try {
          await ymApi(nextState ? 'like' : 'unlike', [tid]);
          currentLiked = nextState;
          btn.classList.toggle('liked', currentLiked);
          btn.title = currentLiked ? 'Remove from Liked songs' : 'Add to Liked songs';
          if (typeof DB !== 'undefined' && DB.del) await DB.del('ym:liked').catch(() => {});
          if (typeof showMsg === 'function') {
            showMsg(currentLiked ? 'ADDED TO LIKED SONGS' : 'REMOVED FROM LIKED SONGS', 2200);
          }
        } catch (err) {
          if (typeof showMsg === 'function') showMsg('COULD NOT LIKE: ' + String(err.message || err).toUpperCase(), 3500);
        } finally {
          btn.classList.remove('busy');
        }
      });
      anchor.insertAdjacentElement('afterend', btn);
    }
    return btn;
  }

  async function refreshHeartState() {
    const btn = ensureHeartButton();
    if (!btn) return;

    const isYmMode = typeof YT !== 'undefined' && YT.on && YT.svc === 'ym';
    if (!isYmMode) { btn.style.display = 'none';
      btn.classList.remove('visible');
      document.body.classList.remove('ym-heart-row');
      resetHeartRow();
      lastCheckedId = '';
      return;
    }

    document.body.classList.add('ym-heart-row');
    btn.style.removeProperty('display'); btn.classList.add('visible');
    layoutHeartRow(btn);

    const cur = (typeof S !== 'undefined' && S.track) || null;
    const tid = ymExtractTrackId(cur) || SCP.id || '';

    if (!/^\d+$/.test(tid)) {
      currentLiked = false;
      btn.classList.remove('liked');
      btn.title = 'Select a track to like on Yandex Music';
      lastCheckedId = '';
      return;
    }

    if (tid === lastCheckedId) return;
    lastCheckedId = tid;

    try {
      const res = await ymApi('isLiked', tid);
      if (lastCheckedId !== tid) return;
      currentLiked = Boolean(res && res.liked);
      btn.classList.toggle('liked', currentLiked);
      btn.title = currentLiked ? 'Remove from Liked songs' : 'Add to Liked songs';
    } catch {}
  }

  setInterval(refreshHeartState, 400);
});

// 1. Открытие раздела «Favorite albums» в библиотеке
async function ymOpenAlbums(push = true) {
  const view = {
    node: 'ymalbums',
    kind: 'album',
    cards: true,
    title: 'Favorite albums',
    sub: 'Yandex Music',
    rows: [],
    loading: true
  };
  setView(view, push);
  try {
    const items = await ytCached('ym:likedAlbumsV2', 120000, () => ymApi('likedAlbums'));
    view.rows = (items || []).map(ytItem).filter(Boolean);
    if (!view.rows.length) view.empty = 'No favorite albums on Yandex Music yet.';
  } catch (e) {
    view.empty = 'Could not load: ' + e.message;
  }
  view.loading = false;
  if (L.view === view) renderView();
}

// 2. Fallback для получения построчного LRC-текста с серверов Яндекса, если в общей базе текста нет
async function ymFallbackLyrics(t) {
  if (!t) return null;
  const isYmTrack = svcOfRow(t) === 'ym' || (typeof YT !== 'undefined' && YT.on && YT.svc === 'ym');
  if (!isYmTrack) return null;
  const tid = ymExtractTrackId(t) || (typeof SCP !== 'undefined' ? SCP.id : '');
  if (!/^\d+$/.test(tid)) return null;
  try {
    const res = await ytCached('lyrym:' + tid, 86400000, () => ymApi('lyrics', tid));
    return res && (res.syncedLyrics || res.plainLyrics) ? res : null;
  } catch {
    return null;
  }
}

// 3. Нативное перемещаемое и прилипающее окно настройки «My Wave» в теме Soranix (.win.classic)
YM_START.push(function initNativeWaveWindowStyles() {
  if (document.getElementById('ym-wave-native-win-style')) return;
  const st = document.createElement('style');
  st.id = 'ym-wave-native-win-style';
  st.textContent = `
    #w-ymwave {
      position: fixed !important;
      width: 395px;
      min-width: 395px;
      max-width: none !important;
      height: auto;
      z-index: 9500 !important;
      display: block;
    }
    #w-ymwave.hidden {
      display: none !important;
    }
    #w-ymwave .title {
      cursor: move;
    }
    #w-ymwave .ym-w-body {
      padding: 8px 10px 10px;
      font-size: 11px;
    }
    #w-ymwave .ym-w-group {
      margin-bottom: 7px;
      padding: 5px 7px;
      border: 1px solid rgba(255, 255, 255, 0.12);
      background: rgba(0, 0, 0, 0.25);
    }
    #w-ymwave .ym-w-label {
      font-size: 10px;
      text-transform: uppercase;
      letter-spacing: 0.4px;
      margin-bottom: 5px;
      opacity: 0.85;
    }
    #w-ymwave .ym-w-btns {
      display: flex;
      flex-wrap: wrap;
      gap: 4px;
    }
    /* Используем родные стили .led-btn как у эквалайзера */
    #w-ymwave .led-btn {
      position: static !important;
      display: inline-flex !important;
      align-items: center;
      gap: 4px;
      height: 17px !important;
      padding: 0 6px 0 4px !important;
      cursor: pointer;
      user-select: none;
    }
    #w-ymwave .led-btn > span {
      font: 8px/13px var(--font);
      overflow: visible;
    }
    #w-ymwave .led-btn.on i {
      background: var(--ym-accent, #FFCC00) !important;
      box-shadow: 0 0 4px var(--ym-accent, #FFCC00) !important;
    }
    #w-ymwave .ym-w-foot {
      display: flex;
      justify-content: flex-end;
      gap: 5px;
      margin-top: 8px;
      padding-top: 6px;
      border-top: 1px solid rgba(255, 255, 255, 0.12);
    }
    #w-ymwave .ym-w-foot .btn {
      position: static !important;
      height: 19px;
      padding: 0 8px;
      cursor: pointer;
    }
  `;
  document.head.appendChild(st);
});

function wireDockableDrag(winEl) {
  const titleEl = winEl.querySelector('.title');
  if (!titleEl || winEl.dataset.ymDragWired) return;
  winEl.dataset.ymDragWired = '1';

  const SNAP = 12; // порог магнитного прилипания к окнам и краям экрана (как в Soranix)
  let dragging = false;
  let startX = 0, startY = 0, origLeft = 0, origTop = 0;

  titleEl.addEventListener('pointerdown', (e) => {
    if (e.target.closest('.tbtn')) return;
    e.preventDefault();
    dragging = true;
    const rect = winEl.getBoundingClientRect();
    startX = e.clientX;
    startY = e.clientY;
    origLeft = rect.left;
    origTop = rect.top;
    titleEl.setPointerCapture(e.pointerId);
  });

  titleEl.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    let nextL = origLeft + (e.clientX - startX);
    let nextT = origTop + (e.clientY - startY);
    const w = winEl.offsetWidth;
    const h = winEl.offsetHeight;
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    // Прилипание к краям экрана
    if (Math.abs(nextL) <= SNAP) nextL = 0;
    if (Math.abs(nextT) <= SNAP) nextT = 0;
    if (Math.abs(nextL + w - vw) <= SNAP) nextL = vw - w;
    if (Math.abs(nextT + h - vh) <= SNAP) nextT = vh - h;

    // Магнитное прилипание ко всем остальным видимым окнам Soranix (#w-main, #w-pl, #w-lib, #w-eq, #w-lyr)
    document.querySelectorAll('.win').forEach((other) => {
      if (other === winEl || other.offsetParent === null) return;
      const r = other.getBoundingClientRect();
      if (r.width === 0 || r.height === 0) return;

      const overlapY = nextT < r.bottom + SNAP && nextT + h > r.top - SNAP;
      const overlapX = nextL < r.right + SNAP && nextL + w > r.left - SNAP;

      if (overlapY) {
        if (Math.abs(nextL - r.right) <= SNAP) nextL = r.right;
        if (Math.abs((nextL + w) - r.left) <= SNAP) nextL = r.left - w;
        if (Math.abs(nextL - r.left) <= SNAP) nextL = r.left;
        if (Math.abs((nextL + w) - r.right) <= SNAP) nextL = r.right - w;
      }
      if (overlapX) {
        if (Math.abs(nextT - r.bottom) <= SNAP) nextT = r.bottom;
        if (Math.abs((nextT + h) - r.top) <= SNAP) nextT = r.top - h;
        if (Math.abs(nextT - r.top) <= SNAP) nextT = r.top;
        if (Math.abs((nextT + h) - r.bottom) <= SNAP) nextT = r.bottom - h;
      }
    });

    winEl.style.left = Math.max(0, Math.min(vw - w, Math.round(nextL))) + 'px';
    winEl.style.top = Math.max(0, Math.min(vh - h, Math.round(nextT))) + 'px';
    if (typeof reportShape === 'function') reportShape();
  });

  const endDrag = (e) => {
    if (!dragging) return;
    dragging = false;
    try { titleEl.releasePointerCapture(e.pointerId); } catch {}
    localStorage.setItem('ym_wave_win_pos', JSON.stringify({
      left: parseInt(winEl.style.left, 10) || 120,
      top: parseInt(winEl.style.top, 10) || 120
    }));
    if (typeof reportShape === 'function') reportShape();
  };

  titleEl.addEventListener('pointerup', endDrag);
  titleEl.addEventListener('pointercancel', endDrag);
}

window.ymOpenWaveSettings = async function ymOpenWaveSettings() {
  let win = document.getElementById('w-ymwave');
  const cur = await ymApi('getWaveSettings').catch(() => ({ moodEnergy: '', diversity: '', language: '' }));

  const state = {
    moodEnergy: cur.moodEnergy || '',
    diversity: cur.diversity || '',
    language: cur.language || ''
  };

  const GROUPS = [
    {
      key: 'moodEnergy',
      title: 'Mood',
      options: [
        { val: '', label: 'Any' },
        { val: 'active', label: 'Energetic' },
        { val: 'fun', label: 'Joyful' },
        { val: 'calm', label: 'Calm' },
        { val: 'sad', label: 'Sad' }
      ]
    },
    {
      key: 'diversity',
      title: 'Character',
      options: [
        { val: '', label: 'Any' },
        { val: 'favorite', label: 'Favorite' },
        { val: 'discover', label: 'Unfamiliar' },
        { val: 'popular', label: 'Popular' }
      ]
    },
    {
      key: 'language',
      title: 'Language',
      options: [
        { val: '', label: 'Any' },
        { val: 'russian', label: 'Russian' },
        { val: 'not-russian', label: 'Foreign' },
        { val: 'without-words', label: 'Instrumental' }
      ]
    }
  ];

  if (!win) {
    win = document.createElement('div');
    win.className = 'win classic hidden';
    win.id = 'w-ymwave';
    win.dataset.win = 'ymwave';

    const host = document.getElementById('desktop') || document.body;
    host.appendChild(win);
  }

  const groupsHtml = GROUPS.map(g => {
    const btnsHtml = g.options.map(opt => {
      const isOn = state[g.key] === opt.val;
      return `<span class="led-btn ym-led-opt${isOn ? ' on' : ''}" data-group="${g.key}" data-val="${opt.val}"><i></i><span>${opt.label}</span></span>`;
    }).join('');
    return `<div class="ym-w-group"><div class="ym-w-label">${g.title}</div><div class="ym-w-btns">${btnsHtml}</div></div>`;
  }).join('');

  // Точная HTML-структура окон Soranix (как у Плейлиста и Эквалайзера) для автоматического применения темы и скина
  win.innerHTML = `
    <div class="title">
      <span class="ridge"></span><span class="tname" data-px="MY WAVE">MY WAVE</span><span class="ridge"></span>
      <span class="tbtn" id="ym-wave-close" data-act="close" title="Close">&times;</span>
    </div>
    <div class="body ym-w-body">
      ${groupsHtml}
      <div class="ym-w-foot">
        <button type="button" class="btn" id="ym-wave-reset">Reset</button>
        <button type="button" class="btn" id="ym-wave-apply">Apply</button>
      </div>
    </div>
  `;

  delete win.dataset.ymSkin; if (typeof skinTitles === 'function') skinTitles();   // (its title in the skin's letters)

  // Восстанавливаем сохранённую позицию или ставим рядом с библиотекой
  let savedPos = null;
  try { savedPos = JSON.parse(localStorage.getItem('ym_wave_win_pos') || 'null'); } catch {}
  if (savedPos && typeof savedPos.left === 'number') {
    win.style.left = savedPos.left + 'px';
    win.style.top = savedPos.top + 'px';
  } else {
    const lib = document.getElementById('w-lib');
    const lr = lib ? lib.getBoundingClientRect() : { left: 100, top: 100 };
    win.style.left = Math.max(20, Math.round(lr.left + 40)) + 'px';
    win.style.top = Math.max(20, Math.round(lr.top + 40)) + 'px';
  }

  win.classList.remove('hidden');
  wireDockableDrag(win);
  if (typeof reportShape === 'function') reportShape();

  const closeWin = () => {
    win.classList.add('hidden');
    if (typeof reportShape === 'function') reportShape();
  };

  win.querySelector('#ym-wave-close').addEventListener('click', closeWin);

  win.querySelectorAll('.ym-led-opt').forEach(btn => {
    btn.addEventListener('click', () => {
      const gKey = btn.dataset.group;
      const val = btn.dataset.val;
      state[gKey] = val;
      win.querySelectorAll(`.ym-led-opt[data-group="${gKey}"]`).forEach(b => {
        b.classList.toggle('on', b.dataset.val === val);
      });
    });
  });

  win.querySelector('#ym-wave-reset').addEventListener('click', () => {
    state.moodEnergy = '';
    state.diversity = '';
    state.language = '';
    win.querySelectorAll('.ym-led-opt').forEach(b => {
      b.classList.toggle('on', b.dataset.val === '');
    });
  });

  win.querySelector('#ym-wave-apply').addEventListener('click', async () => {
    await ymApi('setWaveSettings', state);
    if (typeof DB !== 'undefined' && DB.del) await DB.del('ym:wave').catch(() => {});
    if (typeof showMsg === 'function') showMsg('MY WAVE SETTINGS APPLIED', 2200);
    if (typeof ymOpenWave === 'function') ymOpenWave(false);
  });
};

// Кнопка «Wave settings» в нижней панели окна библиотеки при открытой «My Wave»
YM_START.push(function injectWaveSettingsButton() {
  setInterval(() => {
    const isYmWave = typeof YT !== 'undefined' && YT.on && YT.svc === 'ym' && typeof L !== 'undefined' && L.view?.node === 'ymwave';
    let btn = document.getElementById('ym-wave-settings-btn');
    if (!isYmWave) {
      if (btn) btn.style.display = 'none';
      const w = document.getElementById('w-ymwave');
      if (w && !w.classList.contains('hidden')) w.classList.add('hidden');
      return;
    }
    const bar = document.getElementById('lib-more')?.parentNode || document.querySelector('#w-lib .lib-foot');
    if (!bar) return;
    if (!btn) {
      btn = document.createElement('button');
      btn.id = 'ym-wave-settings-btn';
      btn.className = 'btn';
      btn.textContent = 'Wave settings';
      btn.style.marginLeft = '6px';
      btn.onclick = () => window.ymOpenWaveSettings();
      bar.appendChild(btn);
    }
    btn.style.display = '';
  }, 500);
});

// Фикс маски прозрачности Windows (reportShape):
// В app.js строка 1962 включает в маску клиппинга все элементы с классом `.dlg-back.dlg-float`.
// Добавляя `#w-ymwave` (когда он открыт) как невидимый или целевой блок `.dlg-back.dlg-float`,
// мы гарантируем, что `popupRects()` в `reportShape()` ВСЕГДА передаёт полный прямоугольник `395px` в `layerShape`!
YM_START.push(function initYmDlgFloatHook() {
  if (window.__ymDlgFloatHooked) return;
  window.__ymDlgFloatHooked = true;

  const ensureFloatClass = () => {
    const w = document.getElementById('w-ymwave');
    if (!w) return;
    const isVisible = !w.classList.contains('hidden') && w.style.display !== 'none' && w.offsetWidth > 0;
    w.classList.toggle('dlg', isVisible);
    w.classList.toggle('dlg-float', isVisible);
    if (isVisible) {
      w.style.setProperty('min-width', '395px', 'important');
      w.style.setProperty('max-width', 'none', 'important');
      w.style.setProperty('position', 'fixed', 'important');
      w.style.setProperty('z-index', '9500', 'important');
    }
  };

  setInterval(ensureFloatClass, 100);
});

// Фикс белой вертикальной полосы и маски клиппинга:
// 1. Встраиваем внутреннюю подложку #ym-wave-overlay-bg с непрозрачным фоном темы (#232433) и обводкой,
//    а также вешаем на #w-ymwave класс `dlg` (штатный диалог Soranix), чтобы Windows shape-маска
//    и сам движок отрисовки гарантированно заливали весь прямоугольник 395px без прозрачных швов.
YM_START.push(function(){if(window.__ymRes4)return;window.__ymRes4=1;const s=document.createElement('style');s.textContent='#w-ymwave{min-width:275px!important;min-height:210px!important;box-sizing:border-box!important;display:flex;flex-direction:column}#w-ymwave .ym-w-body{flex:1 1 auto!important;overflow-y:auto!important;overflow-x:hidden!important;box-sizing:border-box!important}#w-ymwave .ym-rs-r{position:absolute;top:14px;right:0;width:6px;bottom:14px;cursor:ew-resize;z-index:20}#w-ymwave .ym-rs-b{position:absolute;left:14px;right:14px;bottom:0;height:6px;cursor:ns-resize;z-index:20}#w-ymwave .ym-rs-se{position:absolute;right:1px;bottom:1px;width:14px;height:14px;cursor:nwse-resize;z-index:25}';document.head.appendChild(s);setInterval(()=>{const w=document.getElementById('w-ymwave');if(!w||w.dataset.rs4)return;w.dataset.rs4='1';try{const z=JSON.parse(localStorage.getItem('ym_wave_sz')||'null');if(z?.w>=275)w.style.width=z.w+'px';if(z?.h>=210)w.style.height=z.h+'px'}catch{}const mk=(c,m)=>{const d=document.createElement('div');d.className=c;d.onpointerdown=ev=>{ev.preventDefault();ev.stopPropagation();const r=w.getBoundingClientRect(),sx=ev.clientX,sy=ev.clientY,sw=r.width,sh=r.height;const mv=e=>{if(m==='r'||m==='se'){let nw=Math.max(275,Math.round(sw+e.clientX-sx));document.querySelectorAll('.win:not(.hidden)').forEach(o=>{if(o!==w){const b=o.getBoundingClientRect();if(Math.abs(r.left+nw-b.left)<10)nw=Math.round(b.left-r.left);if(Math.abs(r.left+nw-b.right)<10)nw=Math.round(b.right-r.left)}});w.style.setProperty('width',nw+'px','important')}if(m==='b'||m==='se'){let nh=Math.max(210,Math.round(sh+e.clientY-sy));document.querySelectorAll('.win:not(.hidden)').forEach(o=>{if(o!==w){const b=o.getBoundingClientRect();if(Math.abs(r.top+nh-b.top)<10)nh=Math.round(b.top-r.top);if(Math.abs(r.top+nh-b.bottom)<10)nh=Math.round(b.bottom-r.top)}});w.style.setProperty('height',nh+'px','important')}if(typeof reportShape==='function')reportShape()};const up=()=>{window.removeEventListener('pointermove',mv);window.removeEventListener('pointerup',up);const f=w.getBoundingClientRect();localStorage.setItem('ym_wave_sz',JSON.stringify({w:Math.round(f.width),h:Math.round(f.height)}));if(typeof reportShape==='function')reportShape()};window.addEventListener('pointermove',mv);window.addEventListener('pointerup',up)};return d};w.append(mk('ym-rs-r','r'),mk('ym-rs-b','b'),mk('ym-rs-se','se'))},250)});
YM_START.push(function(){if(window.__ymAutoCloseWave)return;window.__ymAutoCloseWave=1;document.addEventListener('click',e=>{const b=e.target.closest('#w-ymwave button, #w-ymwave .btn');if(!b)return;const t=(b.textContent||'').trim();if(t==='Apply'||t==='Apply'){setTimeout(()=>{const w=document.getElementById('w-ymwave');if(!w)return;w.classList.add('hidden');w.classList.remove('open','dlg','dlg-back','dlg-float');w.style.removeProperty('display');if(typeof reportShape==='function')reportShape()},350)}},true)});
YM_START.push(function(){if(window.__ymReopenWaveFix)return;window.__ymReopenWaveFix=1;document.addEventListener('click',e=>{const b=e.target.closest('button,.btn');if(!b)return;const t=(b.textContent||'').trim();if(t.includes('Wave settings')||t.includes('Wave settings')){setTimeout(()=>{const w=document.getElementById('w-ymwave');if(!w)return;w.classList.remove('hidden');w.style.removeProperty('display');w.classList.add('open','dlg','dlg-back','dlg-float');if(typeof reportShape==='function')reportShape()},50)}},true)});
YM_START.push(function(){if(window.__ymI18nPatch)return;window.__ymI18nPatch=1;const t=s=>window.I18n?.t(s)||s;setInterval(()=>{document.querySelectorAll('#w-ymwave .ym-w-label,#w-ymwave .led-btn span,#w-ymwave .btn,#ym-wave-cfg-btn').forEach(el=>{const raw=el.dataset.ymRaw||(el.dataset.ymRaw=el.textContent.trim());const tr=t(raw);if(el.textContent!==tr)el.textContent=tr});const wt=document.querySelector('#w-ymwave .tname');if(wt){const tr=t('My Wave').toUpperCase();if(wt.textContent!==tr){wt.textContent=tr;wt.dataset.txt=tr}}},400)});
YM_START.push(function(){if(window.__ymTreeI18n)return;window.__ymTreeI18n=1;const t=s=>window.I18n?.t(s)||s;setInterval(()=>{document.querySelectorAll('.tnode,[data-node]').forEach(el=>{const k=el.dataset.node;if(['ymwave','ymartists','ymalbums','ytliked'].includes(k)){const map={ymwave:'My Wave',ymartists:'Favorite artists',ymalbums:'Favorite albums',ytliked:'Liked songs'};const tr=t(map[k]);if(el.textContent.trim()!==tr)el.textContent=tr}});const hb=document.getElementById('ym-heart-btn');if(hb&&hb.title){const raw=hb.dataset.rawTitle||(hb.dataset.rawTitle=hb.title);const tr=t(raw);if(hb.title!==tr)hb.title=tr}},400)});
YM_START.push(function(){if(window.__ymHeartSafe)return;window.__ymHeartSafe=1;const st=document.createElement('style');st.id='ym-heart-safe';st.textContent='#ym-main-heart{position:absolute!important;right:7px!important;top:23px!important;left:auto!important;bottom:auto!important;width:13px!important;min-width:13px!important;height:13px!important;padding:0!important;background:transparent!important;border:none!important;box-shadow:none!important;z-index:40!important;align-items:center;justify-content:center;display:none}#ym-main-heart.visible{display:flex!important}#ym-main-heart svg{width:10px;height:10px;display:block}';document.head.appendChild(st);setInterval(()=>{const b=document.getElementById('ym-main-heart'),m=document.getElementById('w-main');if(!b||!m)return;const host=m.querySelector('.zoom')||m;if(b.parentNode!==host)host.appendChild(b);b.style.setProperty('left','auto','important');b.style.setProperty('right','7px','important');b.style.setProperty('top','23px','important');b.style.setProperty('bottom','auto','important')},150)});
YM_START.push(function(){if(window.__ymCvGold)return;window.__ymCvGold=1;const st=document.createElement('style');st.id='ym-cv-gold';st.textContent='body.svc-ym #timecv,body.svc-ym #viscv{filter:grayscale(1) sepia(1) saturate(4.5) hue-rotate(8deg) brightness(1.05)!important}';document.head.appendChild(st)});
YM_START.push(function(){if(window.__ymHeartSkinColor)return;window.__ymHeartSkinColor=1;const pick=()=>{if(typeof SKIN==='object'&&SKIN&&SKIN.on){const sc=SKIN.colors||{};const direct=sc.normal||sc.text||sc.selected||'';if(direct)return direct;const m=document.getElementById('w-main');if(m){const mr=m.getBoundingClientRect();const els=[...m.querySelectorAll('*')].filter(el=>{if(el.id==='ym-main-heart'||el.closest('#ym-main-heart')||el.children.length>0)return false;const r=el.getBoundingClientRect();return r.width>=30&&r.height>=6&&(r.top-mr.top)<55&&(el.textContent||'').trim().length>=3});if(els.length){const col=getComputedStyle(els[0]).color;if(col&&col!=='rgba(0, 0, 0, 0)')return col}}}return '#FFCC00'};setInterval(()=>{const b=document.getElementById('ym-main-heart');if(!b)return;const svg=b.querySelector('svg'),path=b.querySelector('path');if(!svg)return;const col=pick();const targets=path?[svg,path]:[svg];if(b.classList.contains('liked')){targets.forEach(el=>{el.style.setProperty('fill',col,'important');el.style.setProperty('stroke','rgba(0,0,0,0.45)','important')});svg.style.setProperty('filter','none','important');svg.style.setProperty('opacity','1','important')}else{targets.forEach(el=>{el.style.setProperty('fill','none','important');el.style.setProperty('stroke',col,'important')});svg.style.setProperty('filter','none','important');svg.style.setProperty('opacity','0.7','important')}},250)});
YM_START.push(function () {
  if (window.__ymWaveSkinFinal) return;
  window.__ymWaveSkinFinal = 1;

  const st = document.createElement('style');
  st.id = 'wave-skin-final';
  st.textContent = `
    #w-ymwave,
    #w-ymwave .ym-w-body,
    #w-ymwave .ym-w-label,
    #w-ymwave .led-btn,
    #w-ymwave .led-btn > span,
    #w-ymwave .btn,
    #w-ymwave .tname {
      font-family: var(--font) !important;
    }
    body.skinned #w-ymwave,
    body.skinned #w-ymwave.win.dlg,
    body.skinned.sk-gen #w-ymwave.win.dlg {
      background-color: var(--ym-lib-bg, var(--sk-c-winBg)) !important;
    }
    body.skinned #w-ymwave > .ym-w-body {
      background: transparent !important;
      color: var(--sk-c-winText, inherit) !important;
    }
    body.skinned #w-ymwave .ym-w-group {
      background: var(--sk-c-itemBg) !important;
      border: 1px solid var(--sk-c-divider) !important;
    }
    body.skinned #w-ymwave .ym-w-label {
      color: var(--sk-c-itemFg) !important;
      opacity: 1 !important;
    }
    #w-ymwave .led-btn {
      display: inline-flex !important;
      align-items: center !important;
      gap: 5px !important;
      width: auto !important;
      min-width: 0 !important;
      height: 19px !important;
      padding: 0 7px 0 5px !important;
      text-indent: 0 !important;
      overflow: visible !important;
      font-size: 11px !important;
      line-height: 1 !important;
      white-space: nowrap !important;
    }
    body.skinned #w-ymwave .led-btn {
      background: var(--sk-c-headBg) !important;
      color: var(--sk-c-btnText) !important;
      border-color: var(--sk-c-divider) !important;
    }
    body.skinned #w-ymwave .led-btn.on {
      background: var(--sk-c-headBg) !important;
      color: var(--sk-c-btnText) !important;
    }
    #w-ymwave .led-btn > span {
      position: static !important;
      display: inline-block !important;
      width: auto !important;
      height: auto !important;
      margin: 0 !important;
      padding: 0 !important;
      text-indent: 0 !important;
      overflow: visible !important;
      font-size: 11px !important;
      line-height: 1 !important;
      color: inherit !important;
      visibility: visible !important;
      opacity: 1 !important;
    }
  `;
  document.head.appendChild(st);

  const normalize = () => {
    const w = document.getElementById('w-ymwave');
    if (!w) return;
    if (w.classList.contains('dlg-back')) w.classList.remove('dlg-back');
    if (w.classList.contains('dlg-float')) w.classList.remove('dlg-float');
    if (!w.classList.contains('win')) w.classList.add('win');
    if (!w.classList.contains('dlg')) w.classList.add('dlg');
    if (!w.classList.contains('active')) w.classList.add('active');
    const lib = document.getElementById('w-lib');
    if (lib && document.body.classList.contains('skinned')) {
      const lb = getComputedStyle(lib).backgroundColor;
      if (lb && lb !== 'rgba(0, 0, 0, 0)' && lb !== 'transparent' && w.style.getPropertyValue('--ym-lib-bg') !== lb) {
        w.style.setProperty('--ym-lib-bg', lb);
      }
    }
  };

  new MutationObserver(normalize).observe(document.body || document.documentElement, { childList: true, subtree: true });
  normalize();
});
YM_START.push(function () {
  if (window.__ymWaveDragResize) return;
  window.__ymWaveDragResize = 1;

  const st = document.createElement('style');
  st.id = 'wave-drag-resize';
  st.textContent = `
    #w-ymwave > .title {
      cursor: move !important;
      user-select: none !important;
      touch-action: none !important;
    }
    #w-ymwave > .ym-rs-r {
      position: absolute !important;
      top: 18px !important;
      right: 0 !important;
      width: 7px !important;
      bottom: 14px !important;
      cursor: ew-resize !important;
      z-index: 60 !important;
      pointer-events: auto !important;
    }
    #w-ymwave > .ym-rs-b {
      position: absolute !important;
      left: 14px !important;
      right: 14px !important;
      bottom: 0 !important;
      height: 7px !important;
      cursor: ns-resize !important;
      z-index: 60 !important;
      pointer-events: auto !important;
    }
    #w-ymwave > .ym-rs-se {
      position: absolute !important;
      right: 1px !important;
      bottom: 1px !important;
      width: 14px !important;
      height: 14px !important;
      cursor: nwse-resize !important;
      z-index: 65 !important;
      pointer-events: auto !important;
    }
  `;
  document.head.appendChild(st);

  const wire = () => {
    const w = document.getElementById('w-ymwave');
    if (!w || w.dataset.ymDrWired === '1') return;
    w.dataset.ymDrWired = '1';

    try {
      const sp = JSON.parse(localStorage.getItem('ym_wave_win_pos') || 'null');
      if (sp && typeof sp.left === 'number' && typeof sp.top === 'number') {
        w.style.setProperty('left', sp.left + 'px', 'important');
        w.style.setProperty('top', sp.top + 'px', 'important');
      }
      const sz = JSON.parse(localStorage.getItem('ym_wave_sz') || 'null');
      if (sz?.w >= 275) w.style.setProperty('width', sz.w + 'px', 'important');
      if (sz?.h >= 210) w.style.setProperty('height', sz.h + 'px', 'important');
    } catch {}

    w.addEventListener('pointerdown', ev => {
      const title = ev.target.closest('#w-ymwave > .title');
      if (!title || ev.target.closest('.tbtn, #ym-wave-close')) return;
      if (ev.button !== 0) return;
      ev.preventDefault();
      ev.stopPropagation();
      const r = w.getBoundingClientRect();
      const ox = ev.clientX - r.left;
      const oy = ev.clientY - r.top;
      const onMove = e => {
        const snap = 10;
        let nx = Math.round(e.clientX - ox);
        let ny = Math.round(e.clientY - oy);
        const wr = w.getBoundingClientRect();
        const ww = wr.width, wh = wr.height;
        if (Math.abs(nx) < snap) nx = 0;
        if (Math.abs(ny) < snap) ny = 0;
        if (Math.abs(nx + ww - window.innerWidth) < snap) nx = Math.round(window.innerWidth - ww);
        if (Math.abs(ny + wh - window.innerHeight) < snap) ny = Math.round(window.innerHeight - wh);
        document.querySelectorAll('.win:not(.hidden)').forEach(o => {
          if (o === w) return;
          const b = o.getBoundingClientRect();
          if (Math.abs(nx - b.left) < snap) nx = Math.round(b.left);
          if (Math.abs(nx - b.right) < snap) nx = Math.round(b.right);
          if (Math.abs(nx + ww - b.left) < snap) nx = Math.round(b.left - ww);
          if (Math.abs(nx + ww - b.right) < snap) nx = Math.round(b.right - ww);
          if (Math.abs(ny - b.top) < snap) ny = Math.round(b.top);
          if (Math.abs(ny - b.bottom) < snap) ny = Math.round(b.bottom);
          if (Math.abs(ny + wh - b.top) < snap) ny = Math.round(b.top - wh);
          if (Math.abs(ny + wh - b.bottom) < snap) ny = Math.round(b.bottom - wh);
        });
        w.style.setProperty('left', nx + 'px', 'important');
        w.style.setProperty('top', ny + 'px', 'important');
        if (typeof reportShape === 'function') reportShape();
      };
      const onUp = () => {
        window.removeEventListener('pointermove', onMove, true);
        window.removeEventListener('pointerup', onUp, true);
        const f = w.getBoundingClientRect();
        try {
          localStorage.setItem('ym_wave_win_pos', JSON.stringify({ left: Math.round(f.left), top: Math.round(f.top) }));
        } catch {}
        if (typeof reportShape === 'function') reportShape();
      };
      window.addEventListener('pointermove', onMove, true);
      window.addEventListener('pointerup', onUp, true);
    }, true);

    w.querySelectorAll('.ym-rs-r, .ym-rs-b, .ym-rs-se').forEach(el => el.remove());
    const mkHandle = (cls, mode) => {
      const d = document.createElement('div');
      d.className = cls;
      d.addEventListener('pointerdown', ev => {
        if (ev.button !== 0) return;
        ev.preventDefault();
        ev.stopPropagation();
        const r = w.getBoundingClientRect();
        const sx = ev.clientX, sy = ev.clientY;
        const sw = r.width, sh = r.height;
        const onMove = e => {
          if (mode === 'r' || mode === 'se') {
            let nw = Math.max(275, Math.round(sw + e.clientX - sx));
            document.querySelectorAll('.win:not(.hidden)').forEach(o => {
              if (o === w) return;
              const b = o.getBoundingClientRect();
              if (Math.abs(r.left + nw - b.left) < 10) nw = Math.round(b.left - r.left);
              if (Math.abs(r.left + nw - b.right) < 10) nw = Math.round(b.right - r.left);
            });
            w.style.setProperty('width', nw + 'px', 'important');
          }
          if (mode === 'b' || mode === 'se') {
            let nh = Math.max(210, Math.round(sh + e.clientY - sy));
            document.querySelectorAll('.win:not(.hidden)').forEach(o => {
              if (o === w) return;
              const b = o.getBoundingClientRect();
              if (Math.abs(r.top + nh - b.top) < 10) nh = Math.round(b.top - r.top);
              if (Math.abs(r.top + nh - b.bottom) < 10) nh = Math.round(b.bottom - r.top);
            });
            w.style.setProperty('height', nh + 'px', 'important');
          }
          if (typeof reportShape === 'function') reportShape();
        };
        const onUp = () => {
          window.removeEventListener('pointermove', onMove, true);
          window.removeEventListener('pointerup', onUp, true);
          const f = w.getBoundingClientRect();
          try {
            localStorage.setItem('ym_wave_sz', JSON.stringify({ w: Math.round(f.width), h: Math.round(f.height) }));
          } catch {}
          if (typeof reportShape === 'function') reportShape();
        };
        window.addEventListener('pointermove', onMove, true);
        window.addEventListener('pointerup', onUp, true);
      }, true);
      return d;
    };
    w.append(mkHandle('ym-rs-r', 'r'), mkHandle('ym-rs-b', 'b'), mkHandle('ym-rs-se', 'se'));
  };

  new MutationObserver(wire).observe(document.body || document.documentElement, { childList: true, subtree: true });
  wire();
});
YM_START.push(function __waveFontSync() {
  const apply = () => {
    let st = document.getElementById('wave-font-sync');
    if (!st) {
      st = document.createElement('style');
      st.id = 'wave-font-sync';
      st.textContent = 'body.txtfont #w-ymwave, body.txtfont #w-ymwave *:not(i) { font-family: var(--tfont, var(--font)) !important; }';
    }
    if (document.head.lastElementChild !== st) document.head.appendChild(st);
    const tn = document.querySelector('#w-ymwave .tname');
    if (tn) {
      if (tn.hasAttribute('data-px')) tn.removeAttribute('data-px');
      const label = (window.I18n?.t('My Wave') || 'MY WAVE').toUpperCase();
      if (tn.querySelector('svg') || tn.textContent !== label) tn.textContent = label;
    }
  };
  apply();
  setInterval(apply, 500);
});
YM_START.push(function __waveFrameScale() {
  if (document.getElementById('wave-frame-scale')) return;
  const st = document.createElement('style');
  st.id = 'wave-frame-scale';
  st.textContent = [
    'body.skinned.sk-gen #w-ymwave.win.dlg {',
    '  padding: 0 calc(8px * var(--z, 1)) calc(14px * var(--z, 1)) calc(11px * var(--z, 1)) !important;',
    '  image-rendering: pixelated !important;',
    '  background-size: calc(125px * var(--z, 1)) calc(14px * var(--z, 1)), calc(125px * var(--z, 1)) calc(14px * var(--z, 1)), calc(25px * var(--z, 1)) calc(14px * var(--z, 1)), calc(11px * var(--z, 1)) calc(29px * var(--z, 1)), calc(8px * var(--z, 1)) calc(29px * var(--z, 1)), auto !important;',
    '}',
    'body.skinned.sk-gen #w-ymwave.win.dlg > .title {',
    '  zoom: var(--z, 1) !important;',
    '  height: 14px !important;',
    '  margin: 0 -8.1px 0 -11px !important;',
    '  padding: 0 14.45px 0 17.05px !important;',
    '}',
    'body.skinned.sk-gen #w-ymwave.win.dlg > .title .tname.sk-ltr { font-size: 0 !important; }',   // (the skin's own letters are drawn instead: skin-windows.js)
    'body.skinned.sk-gen #w-ymwave.win.dlg > .title .tname:not(.sk-ltr)::after { content: none !important; }',   // (a title without the skin's letters is plain text: not drawn a second time)
    'body.skinned.sk-gen #w-ymwave.win.dlg > .title .tname:not(.sk-ltr) {',
    '  height: 14px !important;',
    '  line-height: 14px !important;',
    '  font-size: 8.1px !important;',
    '  letter-spacing: 1px !important;',
    '}',
    'body.skinned.sk-gen #w-ymwave.win.dlg > :not(.title) {',
    '  image-rendering: auto !important;',
    '}',
    '#w-ymwave .ym-w-label {',
    '  font-size: 12px !important;',
    '}',
    '#w-ymwave .led-btn, #w-ymwave .led-btn > span, #w-ymwave .ym-w-foot .btn {',
    '  font-size: 11px !important;',
    '}'
  ].join('\n');
  document.head.appendChild(st);
});
