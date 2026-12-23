/* ---------- The rest of what a classic skin draws ----------
   Everything in a .wsz that moves, lights up or changes: titles that light up with the window you use, every
   button's pressed picture, the playlist's pop-up buttons, the rolled-up bars (eq_ex.bmp, pledit.bmp), the
   display's own letters (text.bmp), windows that aren't rectangles (region.txt) and the second title bar.
   Loaded before skin.js, which calls skinPartsOn / skinPartsOff and adds SKIN_PART_CSS after the other styles. */

/* ---- letters of the display: text.bmp, 5 x 6 each, 31 in a row (Winamp's own order) */
const SKIN_FONT = (() => {
  const m = { ' ': [30, 0] }, row = (y, s) => [...s].forEach((c, x) => { m[c] = [x, y]; });
  row(0, 'ABCDEFGHIJKLMNOPQRSTUVWXYZ"@'); row(1, "0123456789\u2026.:()-'!_+\\/[]^&%,=$#"); row(2, '\u00c5\u00d6\u00c4?*');
  for (const [a, b] of Object.entries({ '{': '[', '}': ']', '<': '[', '>': ']', '`': "'", '\u2018': "'", '\u2019': "'", '\u201c': '"', '\u201d': '"', '\u2013': '-', '\u2014': '-', '~': '-', ';': ':', '|': '/', '\u00a0': ' ' })) m[a] = m[b];
  return m;
})();
/* where each letter of a text is in text.bmp, or null when it has one the skin can't write (Japanese, Russian...).
   An accent the skin doesn't have is left out, as Winamp does: É is E */
function skinSpell(text) {
  const out = [];
  for (const c of String(text).toUpperCase()) {
    const g = SKIN_FONT[c] || [...c.normalize('NFD').replace(/[\u0300-\u036f]/g, '')].map(x => SKIN_FONT[x]);
    if (typeof g[0] === 'number') out.push(g);
    else if (g.length && g.every(Boolean)) out.push(...g);
    else return null;
  }
  return out;
}
const SKIN_TEXTS = ['marqtext', 'mini-text', 'mini-time', 'kbps', 'khz', 'pltime', 'plcur', 'pls-t', 'pls-d'];
/* Winamp paints the letters' background behind the song, kbps and kHz, so some skins have words left on that spot (SKINAMP). They
   are covered, but only words on a flat display: a picture that goes on behind the song (Garfield, Zelda) stays as it is.
   d: the spot's pixels (w wide), back: the letters' background [r, g, b] */
function skinPainted(d, w, back) {
  const n = {}; let odd = 0, run = 0, long = 0;
  for (let i = 0; i < d.length; i += 4) {
    if (i % (w * 4) === 0) run = 0;
    if (Math.max(Math.abs(d[i] - back[0]), Math.abs(d[i + 1] - back[1]), Math.abs(d[i + 2] - back[2])) <= 24) { run = 0; continue; }
    const k = `${d[i]},${d[i + 1]},${d[i + 2]}`; n[k] = (n[k] || 0) + 1; odd++; long = Math.max(long, ++run);
  }
  const all = d.length / 4;   // (letters: one colour, short strokes, less than half of it)
  return odd > all * .05 && odd < all * .5 && long <= 8 && Math.max(...Object.values(n)) > odd * .6;
}
// the same for a spot of the player (6 high), in a skin's pictures
function skinPaintedAt(img, x, y, w) {
  const tx = img.text; if (!tx || tx.width < 155 || tx.height < 6 || !img.main) return false;
  const px = (bm, x, y, w) => { const [, g] = skinCanvas(w, 6); g.drawImage(bm, x, y, w, 6, 0, 0, w, 6); return g.getImageData(0, 0, w, 6).data; };
  return skinPainted(px(img.main, x, y, w), w, px(tx, 152, 0, 1));
}
/* setPx asks here first: true = written in the skin's own letters. (A font picked in Settings comes first.) */
function skinWrite(el, text) {
  if (!SKIN_TEXTS.includes(el.id)) return false;
  const bm = SKIN.on && SKIN.img.text, on = bm && bm.width >= 155 && bm.height >= 18 && !document.body.classList.contains('txtfont');
  const at = on && text ? skinSpell(text) : null; el.classList.toggle('sk-txt', !!at);
  if (!at) return false;
  const c = document.createElement('canvas'); c.width = at.length * 5; c.height = 6;
  const g = c.getContext('2d'); at.forEach(([x, y], i) => g.drawImage(bm, x * 5, y * 6, 5, 6, i * 5, 0, 5, 6));
  el.classList.remove('pxfallback'); el.replaceChildren(c);
  return true;
}
// everything written before the skin was put on (or taken off), again
function skinTexts() {
  for (const id of SKIN_TEXTS) { const el = document.getElementById(id); if (el && el.dataset.txt != null) setPx(el, el.dataset.txt); }
  const m = $('#marqtext'); if (m) { m.dataset.mode = m.dataset.base = ''; }
  if (typeof MINI === 'object') MINI.timeKey = MINI.textKey = '';
}

/* ---- region.txt: windows that aren't rectangles. Winamp's own way: one or more polygons a window, everything outside is
   cut away. Read as rows of whole pixels, so the edge has the same steps as the picture. */
function skinRegions(text) {
  const out = {}; let sec = '';
  for (const raw of String(text).split(/\r?\n/)) {
    const l = raw.trim(); if (!l || /^(;|\/\/)/.test(l)) continue;
    const h = /^\[(.+?)\]/.exec(l); if (h) { sec = h[1].toLowerCase(); continue; }
    const m = /^(numpoints|pointlist)\s*=(.*)$/i.exec(l); if (m && sec) (out[sec] ||= {})[m[1].toLowerCase()] ||= (m[2].match(/-?\d+/g) || []).map(Number);
  }
  const polys = {};
  for (const [k, { numpoints: n = [], pointlist: p = [] }] of Object.entries(out)) {
    const list = []; let i = 0;
    for (const c of n) { const one = []; for (let j = 0; j < c && i + 1 < p.length; j++, i += 2) one.push([p[i], p[i + 1]]); if (one.length > 2) list.push(one); }
    if (list.length) polys[k] = list;
  }
  return polys;
}
/* the polygons as rectangles in a W x H window: [x, y, w, h], rows that are the same put together. null: all of it, or next to
   nothing (some skins hid a window that way, which would leave you without it) */
function skinRegionRects(polys, W, H) {
  const out = []; let last = '', area = 0;
  for (let y = 0; y < H; y++) {
    const on = new Uint8Array(W), mid = y + .5;
    for (const p of polys) {
      const xs = [];
      p.forEach(([x0, y0], i) => { const [x1, y1] = p[(i + 1) % p.length]; if ((y0 <= mid) !== (y1 <= mid)) xs.push(x0 + (mid - y0) * (x1 - x0) / (y1 - y0)); });
      xs.sort((a, b) => a - b);
      for (let i = 0; i + 1 < xs.length; i += 2) on.fill(1, Math.max(0, Math.round(xs[i])), Math.max(0, Math.min(W, Math.round(xs[i + 1]))));
    }
    const runs = []; for (let x = 0; x < W; x++) if (on[x]) { const s = x; while (x < W && on[x]) x++; runs.push([s, x - s]); area += x - s; }
    const key = runs.join('|');
    if (key && key === last) for (let i = out.length - runs.length; i < out.length; i++) out[i][3]++;
    else for (const [x, w] of runs) out.push([x, y, w, 1]);
    last = key;
  }
  return area === W * H || area < W * H * .1 ? null : out;
}
const SKIN_REGION_OF = [['normal', '#w-main:not(.shaded,.minibar)', 116], ['windowshade', '#w-main:is(.shaded,.minibar)', 14], ['equalizer', '#w-eqz:not(.shaded)', 116], ['equalizerws', '#w-eqz.shaded', 14]];
// the pieces of the screen a cut window covers (reportShape), or null for a plain one
function skinCutRects(el) {
  if (SKIN.wal && el.classList.contains('wal-on')) return walCutRects(el);
  if (!SKIN.on || !SKIN.regions) return null;
  const k = SKIN_REGION_OF.find(([name, sel]) => SKIN.regions[name] && el.matches(sel)); if (!k) return null;
  const r = el.getBoundingClientRect(), z = r.width / 275;
  return SKIN.regions[k[0]].map(([x, y, w, h]) => {
    const l = Math.floor(r.left + x * z), t = Math.floor(r.top + y * z);
    return { x: Math.max(0, l), y: Math.max(0, t), width: Math.ceil(r.left + (x + w) * z) - Math.max(0, l), height: Math.ceil(r.top + (y + h) * z) - Math.max(0, t) };
  });
}

/* ---- titles. A skin without letters for the other windows (gen.bmp) has titles for its playlist and equalizer: theirs are lit
   while you use the window and dim when you don't. The other windows' titles take the same two colours. */
/* the colour most of a title's letters have: d the pixels (w x h), back(y) what is behind them on row y; null: nothing written */
function skinInk(d, w, h, back) {
  const n = {}, sum = {}; let tot = 0;
  for (let y = 0; y < h; y++) {
    const b = `rgb(${back(y).join(',')})`, seen = {};
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4, k = `${d[i]},${d[i + 1]},${d[i + 2]}`, c = seen[k] ??= skinContrast(`rgb(${k})`, b); if (c < 1.8) continue;
      const q = `${d[i] >> 4},${d[i + 1] >> 4},${d[i + 2] >> 4}`; n[q] = (n[q] || 0) + Math.sqrt(c); tot++;
      const s = sum[q] ||= [0, 0, 0, 0]; s[0] += d[i]; s[1] += d[i + 1]; s[2] += d[i + 2]; s[3]++;
    }
  }
  if (tot < 40) return null;
  const s = sum[Object.keys(n).sort((a, b) => n[b] - n[a])[0]];
  return `rgb(${s.slice(0, 3).map(v => Math.round(v / s[3])).join(',')})`;
}
/* the two colours for a title on these bars (lit, dim). pairs: what the skin's own titles have, the best first */
function skinTitleTones(bar, bar0, pairs, ...more) {
  const differ = ([a, b]) => a && b && skinContrast(a, b) >= 1.25;
  const [a, b] = pairs.find(p => differ(p) && skinContrast(p[0], bar) >= 3) || pairs.find(p => p[0] && skinContrast(p[0], bar) >= 3) || [];
  const on = skinReadable(bar, 3, a, ...more), dim = skinMix(on, bar0, .5);
  // (dim: the skin's own, else the lit one halfway to the bar; never brighter than the lit one, always still there)
  const off = [b, dim, skinMix(on, bar0, .3)].find(c => c && skinContrast(c, bar0) >= 2.2 && skinContrast(c, on) >= 1.25 && skinContrast(c, bar0) < skinContrast(on, bar) * 1.05) || skinToned(dim, bar0, 2.4);
  return [on, off];
}
function skinTitleLook(img, col) {
  const p = img.pledit, e = img.eqmain, g = img.gen, mid = l => [0, 1, 2].map(k => l.map(c => c[k]).sort((a, b) => a - b)[l.length >> 1]);
  const px = (bm, x, y, w, h) => { if (!bm || bm.width < x + w || bm.height < y + h) return null; const [, c] = skinCanvas(w, h); c.drawImage(bm, x, y, w, h, 0, 0, w, h); return c.getImageData(0, 0, w, h).data; };
  const row = (d, w, y) => Array.from({ length: w }, (_, x) => [d[(y * w + x) * 4], d[(y * w + x) * 4 + 1], d[(y * w + x) * 4 + 2]]);
  const pl = y => { const d = px(p, 26, y + 2, 100, 10), b = px(p, 127, y + 2, 25, 10); return d && b ? skinInk(d, 100, 10, r => mid(row(b, 25, r))) : null; };
  const eq = y => { const d = px(e, 30, y + 2, 215, 10); return d ? skinInk(d, 215, 10, r => mid(row(d, 215, r))) : null; };
  // the bar the title lies on: its usual colour, and how much goes on in it
  const [bx, bm] = g ? [52, g] : [127, p];
  const bar = y => {
    const d = px(bm, bx, y + 3, 25, 8); if (!d) return ['#808080', 0];
    const all = Array.from({ length: 8 }, (_, r) => row(d, 25, r)).flat(), lum = all.map(c => (c[0] * 3 + c[1] * 6 + c[2]) / 10), avg = lum.reduce((a, b) => a + b) / lum.length;
    return [`rgb(${mid(all).join(',')})`, Math.sqrt(lum.reduce((a, b) => a + (b - avg) ** 2, 0) / lum.length)];
  };
  const [b1, n1] = bar(0), [b0, n0] = bar(21), [on, off] = skinTitleTones(b1, b0, [[pl(0), pl(21)], [eq(134), eq(149)]], col.plNormal, col.winText);
  const lum = c => skinRgb(c).reduce((a, v, i) => a + v * [.3, .6, .1][i], 0);
  // (a soft edge round the letters, dark round light ones, where the bar is busy or close to them; a glow for light ones that are lit)
  const edge = (c, b, need) => { const h = skinMix(b, lum(c) > lum(b) ? '#000000' : '#ffffff', .6); return need ? [`0 0 1.5px ${h}`, `0 0 2px ${h}`] : []; };
  const glow = lum(on) > lum(b1) ? [`0 0 4px ${skinMix(on, '#ffffff', .25)}`] : [];
  // (stripes or a drawing right behind the letters: a quiet piece of the bar's own colour, soft at its ends)
  const plate = (b, busy) => busy > 26 && !g ? `linear-gradient(90deg,transparent,${b} 6px,${b} calc(100% - 6px),transparent) 0 2px/100% 10px no-repeat` : 'none';
  return { ttl: on, ttl0: off, ttls: [...edge(on, b1, n1 > 14 || skinContrast(on, b1) < 4), ...glow].join() || 'none', ttls0: edge(off, b0, skinContrast(off, b0) < 2.6).slice(0, 1).join() || 'none', ttlp: plate(b1, n1), ttlp0: plate(b0, n0) };
}

/* ---- buttons. A quick tap is over before the screen has drawn the pressed picture, so it stays for a moment (class sk-dn),
   and the player's keys (Z X C V B...) press the buttons too. */
const SKIN_PRESS = '.tbtn,.tb,.mb,.led-btn,.plain-btn,.pb,.vs,.hslider,.posbar,.hthumb,.posthumb,.eqs,.clutter i,.btn,.npbtn,.np-dl,.chip,.th-tog,.about-tab';
function skinPressed(els, ms = 130) { for (const el of els) if (el) { el.classList.add('sk-dn'); clearTimeout(el.skDn); el.skDn = setTimeout(() => el.classList.remove('sk-dn'), ms); } }
const SKIN_KEYS = { z: '#b-prev', x: '#b-play', c: '#b-pause', v: '#b-stop', b: '#b-next', l: '#b-eject', s: '#tog-shuf', r: '#tog-rep' };
function skinKey(k) { if (SKIN.on) { const s = SKIN_KEYS[k]; skinPressed([s && $(s), s && document.querySelector(`.mb[data-m=${s.slice(3)}]`)]); } }
function skinTap(e) {
  if (e.button) return;
  const els = []; for (let el = e.target.closest?.(SKIN_PRESS); el; el = el.parentElement?.closest(SKIN_PRESS)) els.push(el);
  skinPressed(els);
}

/* ---- the playlist's pop-up buttons (pledit.bmp): ADD, REM, SEL, MISC and LIST open a strip of the skin's own small buttons.
   at: where its button is in the bottom bar (r: from the right), x: the strip in the picture, bar: the line left of it.
   Items from top to bottom: [row in the picture, what it does, function] */
const SKIN_POP = {
  add: { at: 14, x: 0, bar: 48, items: [
    [111, 'Add songs from the library', () => { showWin('lib', true); if (S.me || YT.on) $('#q').focus(); }],
    [130, 'Add a music folder', () => lfAddFolder()],
    [149, 'Add music files', () => lfOpenFiles(true)]] },
  rem: { at: 43, x: 54, bar: 100, items: [
    [111, 'Remove every song', () => skinPlEmpty()],
    [130, 'Keep only the selected songs', () => { if (!S.plSel.size) return; S.pl = S.pl.filter((_, i) => S.plSel.has(i)); S.plSel.clear(); renderPL(); }],
    [149, 'Remove the selected songs', () => plRemove()],
    [168, 'Sort, remove duplicates...', e => $('#pl-misc').onclick(e)]] },
  sel: { at: 72, x: 104, bar: 150, items: [
    [111, 'Turn the selection round', () => { S.plSel = new Set(plRows().map((_, i) => i).filter(i => !S.plSel.has(i))); renderPL(false); }],
    [130, 'Select none', () => { S.plSel.clear(); renderPL(false); }],
    [149, 'Select all', () => $('#pl-sel').onclick()]] },
  misc: { at: 101, x: 154, bar: 200, items: [
    [111, 'Sort, remove duplicates...', e => $('#pl-misc').onclick(e)],
    [130, 'Song info', () => showSongInfo()],
    [149, 'List options', e => $('#pl-list').onclick(e)]] },
  list: { at: 22, r: true, x: 204, bar: 250, items: [
    [111, 'New list: takes every song out of this one', () => skinPlEmpty()],
    [130, 'Save as one of my playlists', () => mixSavePlaylistWindow()],
    [149, 'My playlists', () => toggleMyLists(true)]] },
};
async function skinPlEmpty() {
  if (!S.pl.length || !await winConfirm('Remove every song from the playlist window?', { title: 'PLAYLIST', ok: 'Remove' })) return;
  S.pl = []; S.plSel.clear(); renderPL();
}
// which of them this skin has drawn (an empty piece of the sheet is one colour)
function skinPops(p) {
  const out = {};
  if (p && p.width >= 253 && p.height >= 167) for (const [k, q] of Object.entries(SKIN_POP)) out[k] = q.items.every(([y]) => y + 18 <= p.height && [0, 23].every(d => skinColors(p, q.x + d, y, 22, 18).length > 1));
  return out;
}
let skinPopNow = null;
function skinPopClose() { skinPopNow?.remove(); skinPopNow = null; }
function skinPopOpen(k) {
  skinPopClose();
  const q = SKIN_POP[k], el = document.createElement('div'); el.className = 'plpop'; el.dataset.k = k;
  el.style.cssText = `${q.r ? 'right' : 'left'}:${q.at}px;height:${q.items.length * 18}px`;
  const bar = document.createElement('b'); bar.style.backgroundPosition = `${-q.bar}px -111px`; el.append(bar);
  q.items.forEach(([y, what], i) => { const b = document.createElement('i'); b.dataset.i = i; b.title = tr(what); b.style.cssText = `background-position:${-q.x}px ${-y}px;--on:${-q.x - 23}px ${-y}px`; el.append(b); });
  $('#w-pl .plfoot').append(el); skinPopNow = el;
}
function skinPopPick(b, e) { const q = SKIN_POP[skinPopNow.dataset.k].items[b.dataset.i]; skinPopClose(); q[2](e); }
function skinPopSetup() {
  // as in Winamp: press, slide to one and let go; or click, then click one
  let at = 0, held = false;   // (held: the press that opened it still goes on)
  document.addEventListener('pointerdown', e => {
    const b = e.target.closest?.('.plpop i'), pb = e.target.closest?.('#w-pl .pb'), k = pb?.id.slice(3);
    if (b) return;
    const was = skinPopNow?.dataset.k; skinPopClose();
    if (pb && !e.button && SKIN.on && SKIN.pops?.[k] && !plUp()) { pb.dataset.pop = '1'; if (was !== k) { skinPopOpen(k); at = Date.now(); held = true; } }
    else if (pb) delete pb.dataset.pop;
  }, true);
  // (lit from where the mouse is: :hover stands still while a button is held)
  const light = e => { if (!skinPopNow) return; const b = document.elementFromPoint(e.clientX, e.clientY)?.closest?.('.plpop i'); for (const i of skinPopNow.querySelectorAll('i')) i.classList.toggle('on', i === b); };
  document.addEventListener('pointermove', light, true); document.addEventListener('pointerdown', light);
  document.addEventListener('pointerup', e => {
    const was = held; held = false;
    if (!was || !skinPopNow || Date.now() - at < 220) return;
    const b = document.elementFromPoint(e.clientX, e.clientY)?.closest?.('.plpop i'); if (b) skinPopPick(b, e);
  }, true);
  document.addEventListener('click', e => {
    const b = e.target.closest?.('.plpop i'); if (b) { e.stopPropagation(); return skinPopPick(b, e); }
    const pb = e.target.closest?.('#w-pl .pb'); if (pb?.dataset.pop) { delete pb.dataset.pop; e.stopPropagation(); }   // (the strip took it)
  }, true);
  addEventListener('keydown', e => { if (e.key === 'Escape' && skinPopNow) { skinPopClose(); e.preventDefault(); e.stopPropagation(); } }, true);
}

/* ---- rolled up: the equalizer's bar has the volume and the balance, the playlist's the song and its time */
function skinShade() {
  if (!SKIN.on) return;
  const third = f => (f <= .34 ? 0 : f <= .67 ? 1 : 2);
  const put = (id, f, x) => { const i = document.querySelector(`#${id} i`); if (!i) return; const [w, t] = thumbOf(i.parentElement); i.style.left = Math.round(f * (w - t)) + 'px'; i.style.backgroundPosition = `${-x - 3 * third(f)}px -30px`; };
  put('eqs-vol', S.vol / 100, 1); put('eqs-bal', (LS.get('bal', 0) + 100) / 200, 11);
}
function skinPlShade() {
  if (!SKIN.on || !document.querySelector('#w-pl.shaded')) return;
  const on = S.track && !S.stopped, t = on ? S.marqBase.replace(/ \([\d:]+\)$/, '') : '', d = on ? fmt(curPos()) : '';
  for (const [id, v] of [['pls-t', t], ['pls-d', d]]) { const el = document.getElementById(id); if (el.dataset.txt !== v) setPx(el, v); }
}
function skinEgg() { if (SKIN.on && SKIN.egg) document.body.classList.toggle('sk-egg'); }

let skinPartsReady = false;
function skinPartsSetup() {
  if (skinPartsReady) return; skinPartsReady = true;
  document.addEventListener('pointerdown', e => { if (SKIN.on) skinTap(e); }, true);
  skinPopSetup();
  hDrag($('#eqs-vol'), f => setVol(f * 100));
  hDrag($('#eqs-bal'), f => { const b = Math.round(f * 200 - 100), v = Math.abs(b) < 12 ? 0 : b; setBal(v); showMsg('BALANCE: ' + (v ? Math.abs(v) + '% ' + (v < 0 ? 'LEFT' : 'RIGHT') : 'CENTER')); });
  $('#w-main .title').addEventListener('click', e => { if (e.altKey && !e.target.closest('.tbtn')) skinEgg(); });
  $('#mini-marq').addEventListener('dblclick', () => { const m = winEl('main'); if (m.classList.contains('shaded')) toggleShade(m, false); });
}
/* a skin goes on: cut the pictures, note what it has. Returns { cut, col } for skin.js */
function skinPartsOn(img, files, col) {
  const p = img.pledit, x = img.eq_ex, t = img.titlebar, body = document.body.classList;
  const many = (bm, a, b, w, h) => !!bm && bm.width >= a + w && bm.height >= b + h && skinColors(bm, a, b, w, h).length > 2;
  const regions = {}, polys = skinRegions(skinText(files['region.txt']));
  for (const [k, , H] of SKIN_REGION_OF) { const r = polys[k] && skinRegionRects(polys[k], 275, H); if (r) { regions[k] = r; } }
  SKIN.regions = Object.keys(regions).length ? regions : null;
  SKIN.pops = skinPops(p); SKIN.egg = many(t, 27, 57, 275, 14);
  const set = { 'sk-eqx': many(x, 0, 0, 275, 14) && x.height >= 56, 'sk-pls': !!p && p.width >= 149 && p.height >= 71 && skinColors(p, 99, 42, 50, 14).length > 1, 'sk-plv': many(p, 205, 0, 75, 38), 'sk-pops': Object.values(SKIN.pops).some(Boolean) };
  for (const [k, v] of Object.entries(set)) body.toggle(k, v);
  // (the display behind the song, kbps and kHz in the letters' own background, as Winamp fills it: some skins have words painted there)
  const tx = img.text, blank = () => { const [c, g] = skinCanvas(154, 6); for (let x = 0; x < 154; x += 5) g.drawImage(tx, 150, 0, 5, 6, x, 0, 5, 6); return c.toDataURL(); };
  const hasTx = !!tx && tx.width >= 155 && tx.height >= 6;
  body.toggle('sk-txbg', skinPaintedAt(img, 111, 27, 154)); body.toggle('sk-txbk', skinPaintedAt(img, 111, 43, 15) || skinPaintedAt(img, 156, 43, 10));
  const cut = {
    txBg: hasTx ? blank() : '',
    plSL: skinCut(p, 72, 42, 25, 14), plSM: skinCut(p, 72, 57, 25, 14), plSR: skinCut(p, 99, 42, 50, 14), plSRi: skinCut(p, 99, 57, 50, 14),
    plX: skinCut(p, 52, 42, 9, 9), plU: skinCut(p, 62, 42, 9, 9), plD: skinCut(p, 150, 42, 9, 9), plVis: skinCut(p, 205, 0, 75, 38),
  };
  const look = skinTitleLook(img, col), font = /^\s*font\s*=\s*([\w \-]+?)\s*$/im.exec(skinText(files['pledit.txt']))?.[1];
  const path = r => `path("${r.map(([a, b, w, h]) => `M${a} ${b}h${w}v${h}h-${w}z`).join('')}")`;
  return { cut, vars: { ...Object.fromEntries(Object.entries(look).map(([k, v]) => ['--sk-' + k, v])), ...(font ? { '--sk-plfont': `"${font}"` } : {}), ...Object.fromEntries(Object.entries(regions).map(([k, r]) => ['--sk-rg-' + k, path(r)])) } };
}
function skinPartsOff() {
  skinPopClose(); SKIN.regions = null; SKIN.pops = {}; SKIN.egg = false;
  document.body.classList.remove('sk-eqx', 'sk-pls', 'sk-plv', 'sk-pops', 'sk-egg', 'sk-txbg', 'sk-txbk');
}

const SKIN_PART_CSS = (() => {
  const B = 'body.skinned.skinned.skinned', M = `${B} #w-main`, E = `${B}.sk-eq #w-eqz`, P = `${B}.sk-pl #w-pl`;
  const G = `${B}.sk-gen :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave))`, btn = a => `.tbtn[data-act=${a}]`;
  const px = 'image-rendering:pixelated';
  return `
/* titles: lit in the window you use, dim in the others */
${G} .title .tname:not(.sk-ltr){color:var(--sk-ttl);text-shadow:var(--sk-ttls)}
${G}:not(.active) .title .tname:not(.sk-ltr){color:var(--sk-ttl0);text-shadow:var(--sk-ttls0)}
${G} .title .tname:not(.sk-ltr)::after{opacity:1!important;filter:none}
${B}.sk-genfill :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)) .title .tname{background:var(--sk-ttlp)!important;padding:0 7px}
${B}.sk-genfill :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)):not(.active) .title .tname{background:var(--sk-ttlp0)!important}
/* (in the middle of the bar, also in a narrow window, where the pieces beside it get shorter: its buttons stay free) */
${G} .title{padding:0!important} ${G} .title .ridge{display:none}
${B}.sk-gen:not(.sk-genfill) :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)) .title .tname{padding:0 clamp(3px,calc((100% - var(--sk-tw,110px))/2 - 14px),25px);
  background-origin:content-box;background-position:-25px 0,calc(100% + 25px) 0,0 0}
${B}.sk-ltr1 :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)):not(.active) .title .tname.sk-ltr::after{opacity:.5!important}
/* the player */
${M}:not(.minibar):not(.shaded) ${btn('shade')}:active{background:var(--sk-titlebar) -9px -18px}
${M}.shaded:not(.minibar) ${btn('shade')}:active{background:var(--sk-titlebar) -9px -27px}
${M} #vol:active .hthumb,${M} #bal:active .hthumb{background-position:0 -422px} ${M} #seek:active .posthumb{background-position:-278px 0}
${M} .playstate.playing::before{content:"";position:absolute;left:-2px;top:0;width:3px;height:9px;background:var(--sk-playpaus) -36px 0 no-repeat}
${B}.sk-egg #w-main:not(.minibar):not(.shaded) .title{background-position:-27px -57px} ${B}.sk-egg #w-main:not(.active):not(.minibar):not(.shaded) .title{background-position:-27px -72px}
/* the display's letters: exactly where Winamp puts them */
.sk-txt canvas{display:block;${px}}
${B}.sk-txbg #w-main .marquee{background:var(--sc-txBg) 1px 2.6px/154px 6.8px no-repeat}
${B}.sk-txbk #w-main :is(#kbps,#khz){background:var(--sc-txBg) 0 .6px/154px 6.8px no-repeat}
${M} #marqtext.sk-txt{left:1px;top:3px;padding:0} ${M} :is(#kbps,#khz).sk-txt{align-items:flex-start;padding-top:1px;box-sizing:border-box}
${M} #mini-text.sk-txt{top:1px;padding:0} ${M} #mini-time.sk-txt{display:block;padding:1px 0 0;line-height:0} ${M} #mini-time.sk-txt canvas{margin:0 0 0 auto}
${P} #pltime.sk-txt{display:block;left:7px;top:10px;padding:0;min-width:0} ${P} #plcur.sk-txt{display:block;padding:0;min-width:0;right:52px}
/* the equalizer: its buttons, and rolled up */
.eqs,.pls,.plvis{display:none}
${B}.sk-eqx #w-eqz:not(.shaded) ${btn('shade')}:active{background:var(--sk-eq_ex) -1px -38px}
${B}.sk-eqx #w-eqz.shaded .title{background:var(--sk-eq_ex) 0 0 no-repeat} ${B}.sk-eqx #w-eqz.shaded:not(.active) .title{background-position:0 -15px}
${B}.sk-eqx #w-eqz.shaded .zoom{border:none;box-shadow:none;background:none}
${B}.sk-eqx #w-eqz.shaded ${btn('shade')}:active{background:var(--sk-eq_ex) -1px -47px} ${B}.sk-eqx #w-eqz.shaded ${btn('close')}:active{background:var(--sk-eq_ex) -11px -47px}
${B}.sk-eqx #w-eqz.shaded .eqs{display:block;position:absolute;top:4px;height:7px;cursor:pointer} ${B}.sk-eqx #w-eqz.shaded #eqs-vol{left:61px;width:97px} ${B}.sk-eqx #w-eqz.shaded #eqs-bal{left:164px;width:43px}
${B}.sk-eqx #w-eqz .eqs i{position:absolute;top:0;width:3px;height:7px;background:var(--sk-eq_ex) no-repeat;${px}}
${E} .vs:active .vthumb{background-position:0 -176px}
/* the playlist: its buttons, scroll handle, pop-up buttons, and rolled up */
${P}:not(.shaded) ${btn('shade')}:active{background:var(--sc-plU)} ${P}.shaded ${btn('shade')}:active{background:var(--sc-plD)} ${P} ${btn('close')}:active{background:var(--sc-plX)}
${B}.sk-genfill :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)) .title ${btn('shade')}:active{background:var(--sc-plU);opacity:1}
${P} .pllist::-webkit-scrollbar-thumb:active{background:var(--sc-plThumbOn) center/8px 18px no-repeat}
${B}:not(.txtfont).sk-pl #w-pl .pllist{font-family:var(--sk-plfont,var(--font))}
${P} .plfoot{z-index:3} ${P} .pb{top:8px} ${B}.sk-pops #w-pl .pb:active{background:none}
${P} .plpop{position:absolute;bottom:12px;width:22px;z-index:4} ${P} .plpop > *{position:relative;display:block;width:22px;height:18px;background:var(--sk-pledit) no-repeat;cursor:pointer;${px}}
${P} .plpop > b{position:absolute;left:-3px;top:0;width:3px;height:100%;cursor:default} ${P} .plpop > i.on{background-position:var(--on)!important}
${B}.sk-pls #w-pl.shaded .title{background:var(--sc-plSL) left top no-repeat,var(--sc-plSR) right top no-repeat,var(--sc-plSM) 0 0 repeat-x}
${B}.sk-pls #w-pl.shaded:not(.active) .title{background:var(--sc-plSL) left top no-repeat,var(--sc-plSRi) right top no-repeat,var(--sc-plSM) 0 0 repeat-x}
${B}.sk-pls #w-pl.shaded .pls{display:block;position:absolute;top:4px;height:6px;overflow:hidden;white-space:nowrap;color:var(--sk-c-text);font:7px/6px var(--mono);pointer-events:none;line-height:0}
${B}.sk-pls #w-pl.shaded #pls-t{left:5px;right:62px} ${B}.sk-pls #w-pl.shaded #pls-d{right:30px}
/* (a wide playlist has room for the skin's small display, with the player's visualizer in it) */
${P} .pl-body{container:skpl/inline-size}
@container skpl (min-width:320px){${B}.sk-plv #w-pl .plvis{display:block;position:absolute;right:150px;top:0;width:75px;height:38px;background:var(--sc-plVis) no-repeat} ${B}.sk-plv #w-pl .plvis canvas{position:absolute;left:2px;top:12px;width:72px;height:16px;${px}}}
/* windows that aren't rectangles */
${SKIN_REGION_OF.map(([k, s]) => `${B} ${s} .zoom{clip-path:var(--sk-rg-${k},none)}`).join('\n')}
`;
})();
// (a pressed picture also while sk-dn is on; the scrollbars' own parts can't have a class)
const skinPressCss = css => css.replace(/[^\s,{}]*:active/g, s => (s.includes('::-webkit') ? s : s.replace(':active', ':is(:active,.sk-dn)')));
