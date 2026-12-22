/* ------------------------------------------------------------------ sorting the library's lists
   Any list, of any service: click a column's name (again: the other way round; once more: the list's
   own order), or the Sort button under it. Only what you see and what plays from it is sorted: the
   list itself (v.rows) keeps its own order, so saved copies and your playlists on the service don't
   change. Rows are drawn in sorted order, and each still carries its place in v.rows (data-i).
   Loaded before app.js; L, LS, YT, svcOfRow and the rest used here are app.js's and ytm.js's. */
const sortNum = x => { const m = /\d+/.exec(String(x ?? '').replace(/(\d)[,.\s](?=\d{3}\b)/g, '$1')); return m ? +m[0] : 0; };
/* what a list can be sorted by: its name, its value in a row ('' or 0: this row doesn't say), and
   whether the first click puts the highest first (the newest) */
const LIST_SORTS = {
  title: ['Title', r => r.title || r.name],
  artist: ['Artist', r => (r.type === 'sx' ? '' : r.artist || (r.type === 'playlist' ? r.owner : ''))],
  album: ['Album', r => r.album],
  dur: ['Time', r => r.dur || 0],
  year: ['Year', r => sortNum(r.year || r.yr), 1],
  added: ['Date added', r => Date.parse(r.added || '') || 0, 1],
  file: ['File name', r => r.path],
  genres: ['Genres', r => r.genres],
  owner: ['Owner', r => r.owner],
  count: ['Tracks', r => sortNum(r.count), 1],
  svc: ['Service', r => (r.sx ? sxSvcName(r.sx.svc) : r.mix ? SVC_NAME[ROW_SVC[svcOfRow(r)]] : '')],
};
const SORTS_OF = {
  track: ['title', 'artist', 'album', 'dur', 'year', 'added', 'file', 'svc'],
  artist: ['title', 'genres'], album: ['title', 'artist', 'year', 'count', 'added'],
  playlist: ['title', 'owner', 'count'], show: ['title', 'owner', 'count'],
  cards: ['title', 'artist', 'year', 'svc'],
};
const SORT_WORDS = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

/* the places of the rows, sorted. Rows that don't say go last, either way round; equal ones keep the
   list's order (an artist's songs: by album; an album's: by track number where it's known) */
function sortedOrder(rows, key, desc) {
  const get = LIST_SORTS[key][1], val = rows.map(get), way = desc ? -1 : 1;
  const cmp = (a, b) => (typeof a === 'number' ? a - b : SORT_WORDS.compare(a, b));
  const track = r => (r.track ? (r.disc || 1) * 10000 + r.track : 1e9);
  return rows.map((_, i) => i).sort((a, b) => {
    const x = val[a], y = val[b];
    if (!x || !y) return (x ? 0 : 1) - (y ? 0 : 1) || a - b;
    const d = cmp(x, y) * way; if (d) return d;
    if (key === 'artist' || key === 'album') {
      const s = !rows[a].album - !rows[b].album || SORT_WORDS.compare(rows[a].album || '', rows[b].album || '') || track(rows[a]) - track(rows[b]); if (s) return s;
    }
    return a - b;
  });
}
/* what this list can be sorted by: only what its rows say */
const sortsFor = v => (v?.rows?.length > 1 ? (SORTS_OF[v.kind] || SORTS_OF.track).filter(k => v.rows.some(LIST_SORTS[k][1])) : []);

/* The order picked for a list, remembered for the next time it's opened (not for searches and
   Discover: they're another list every time). {key, desc}, or null for the list's own order. */
const sortSaveAs = v => (!v?.node || v.tabs && v.node !== 'ytliked' && !/^ytpl:/.test(v.node) || /search|home|discover|^tib:/i.test(v.node) ? ''
  : [typeof YT === 'object' && YT.on ? YT.svc : 'spotify', v.node, v.kind, v.title].join('|'));
function listOrder(v) {
  if (!v) return null;
  if (v.order === undefined) { const k = sortSaveAs(v); v.order = (k && LS.get('listSort', {})[k]) || null; }
  return v.order && LIST_SORTS[v.order.key] ? v.order : null;
}
function saveListOrder(v) {
  const k = sortSaveAs(v); if (!k) return;
  const all = LS.get('listSort', {}); delete all[k];
  if (v.order) all[k] = v.order;
  LS.set('listSort', Object.fromEntries(Object.entries(all).slice(-200)));
}
/* the places of a list's rows in the order they're shown, and the rows themselves */
function viewOrder(v) {
  const o = listOrder(v), c = v.sorted;
  if (!o) return v.rows.map((_, i) => i);
  if (c && c.rows === v.rows && c.n === v.rows.length && c.key === o.key && c.desc === o.desc) return c.order;
  const order = sortedOrder(v.rows, o.key, o.desc);
  v.sorted = { rows: v.rows, n: v.rows.length, key: o.key, desc: o.desc, order };
  return order;
}
const viewRows = v => (listOrder(v) ? viewOrder(v).map(i => v.rows[i]) : v.rows);
/* the selected rows, as they're shown from top to bottom */
const selectedRows = v => (listOrder(v) ? viewOrder(v).filter(i => L.sel.has(i)) : [...L.sel].sort((a, b) => a - b)).map(i => v.rows[i]).filter(Boolean);

async function setListOrder(order) {
  const v = L.view; if (!v || v.loading) return;
  v.order = order; saveListOrder(v);
  // (a Spotify list that isn't all here yet: the rest first, as searching in it does; kept afterwards)
  if (order && v.next && !v.all && listSearchable(v)) { await filterView($('#q').value); if (L.view !== v) return; }
  renderView();
  $('.tablewrap').scrollTop = 0; if ($('#cards')) $('#cards').scrollTop = 0;
}
/* a click on a column's name */
function sortByColumn(key) {
  const o = listOrder(L.view), first = !!LIST_SORTS[key][2];
  setListOrder(o?.key !== key ? { key, desc: first } : o.desc === first ? { key, desc: !first } : null);
}
function listSortMenu(e) {
  const v = L.view, o = listOrder(v);
  openMenu(e, [
    { label: "The list's own order", check: !o, fn: () => setListOrder(null) },
    ...sortsFor(v).map(k => ({ label: LIST_SORTS[k][0], check: o?.key === k, fn: () => setListOrder({ key: k, desc: !!LIST_SORTS[k][2] }) })),
    '-',
    { label: 'Reverse order', check: !!o?.desc, disabled: !o, fn: () => setListOrder({ key: o.key, desc: !o.desc }) },
  ]);
}
/* the Sort button under the list, and the arrow on the column it's sorted by (after each drawing) */
function drawListSort(v) {
  const b = $('#lib-sort'), o = listOrder(v), can = !v.loading && sortsFor(v).length > 0;
  b.style.display = v.sort || can ? '' : 'none';
  if (v.sort) { b.textContent = v.sort.label(); b.onclick = v.sort.next; b.title = 'The order of your stations here and in the sidebar'; }
  else {
    b.innerHTML = `<span>${o ? 'Sort: ' + LIST_SORTS[o.key][0] : 'Sort'}</span>${o ? `<span>${o.desc ? '\u25BC' : '\u25B2'}</span>` : ''}`;
    b.onclick = listSortMenu; b.title = 'Sort this list by title, artist, album, time...';
  }
  for (const th of $$('#grid thead th[data-sort]')) {
    const on = o?.key === th.dataset.sort;
    th.classList.toggle('sorted', on); th.setAttribute('aria-sort', on ? (o.desc ? 'descending' : 'ascending') : 'none');
    if (on) th.insertAdjacentHTML('beforeend', `<i class="sort-ar">${o.desc ? '\u25BC' : '\u25B2'}</i>`);
  }
}

/* The playlist window's own list: this one is put in the new order itself. The song that's playing
   keeps its place in the queue (what plays next is the one after it in the new order). */
function plReorder(change) {
  const cur = S.src === 'pl' ? S.pl[S.plCur] : null;
  S.pl = change(S.pl.slice());
  if (cur) S.plCur = Math.max(0, S.pl.indexOf(cur));
  S.plSel.clear(); renderPL();
}
const plSortBy = key => plReorder(l => sortedOrder(l, key, false).map(i => l[i]));
