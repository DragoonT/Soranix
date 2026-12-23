/* ---------- Modern Winamp skins (.wal) ----------
   A .wal is a ZIP too, but nothing in it has a fixed place: skin.xml says which windows there are, what lies where and which
   pictures it is made of, and small scripts (.maki) say what happens on a click. This file reads that (walOpen), draws a window
   from it on a canvas (walPaint: also the Skin browser's picture and the window's shape), runs the scripts (walRun) and connects
   buttons, sliders and texts to Soranix's own (walAct). The player and the equalizer are the skin's own; every other window is
   dressed with a classic picture set made from its frame, buttons and colours (walClassic), so skin.js does the rest.

   The scripts come from strangers, so they are boxed in: they never become JavaScript. walRun steps through their instructions
   one by one and knows only the calls in WAL_API: no files, no network, no other programs. Each run has a number of steps, there
   are only so many timers, and a script may only press play, stop, volume... while you are clicking on the skin yourself.
   Loaded after skin-windows.js and skin-parts.js, before skin.js. */

const WAL_MAX = { depth: 24, objs: 3000, steps: 150000, calls: 200, nest: 12, timers: 40, side: 4096, text: 4000, include: 80 };
const walNum = (v, d = 0) => { const n = parseFloat(v); return Number.isFinite(n) ? Math.max(-32768, Math.min(32768, n)) : d; };
const walIs = v => v != null && v !== '' && v !== '0' && String(v).toLowerCase() !== 'false';
const walLow = v => String(v ?? '').trim().toLowerCase();

/* ---- skin.xml. Written by hand, by many people: tags in any case, one not closed, a & that isn't one... all read */
function walXmlText(b) {
  if (!b) return '';
  if (b[0] === 0xff && b[1] === 0xfe) return new TextDecoder('utf-16le').decode(b);
  try { return new TextDecoder('utf-8', { fatal: true }).decode(b); } catch { return new TextDecoder('latin1').decode(b); }
}
const WAL_ENT = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
function walXml(text) {
  const root = { t: '', a: Object.create(null), k: [] }, open = [root];
  const plain = s => s.replace(/&(?:#(\d{1,7})|#x([0-9a-f]{1,6})|(amp|lt|gt|quot|apos));/gi, (m, d, h, n) => { if (n) return WAL_ENT[n.toLowerCase()]; const c = d ? +d : parseInt(h, 16); return c && c < 0x110000 ? String.fromCodePoint(c) : ''; });
  for (const m of text.matchAll(/<!--[\s\S]*?(?:-->|$)|<[?!][^>]*>|<(\/?)([A-Za-z_][\w:.-]*)((?:"[^"]*"|'[^']*'|[^>"'])*)>/g)) {
    if (!m[2]) continue;
    const t = m[2].toLowerCase();
    if (m[1]) { const i = open.findLastIndex(n => n.t === t); if (i > 0) open.length = i; continue; }
    const n = { t, a: Object.create(null), k: [] };
    for (const x of m[3].matchAll(/([\w:.-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g)) n.a[x[1].toLowerCase()] ??= plain(x[2] ?? x[3]);
    open.at(-1).k.push(n);
    if (!m[3].trimEnd().endsWith('/') && open.length < 60) open.push(n);
  }
  return root;
}

/* ---- the files of the skin: name (small letters, /) -> bytes. A name is looked for from the folder of the file that asks, from the
   skin's own folder, and by its last part alone (some skins were made on systems that don't mind) */
const walPath = p => { const out = []; for (const s of String(p).replace(/\\/g, '/').toLowerCase().split('/')) if (s === '..') out.pop(); else if (s && s !== '.') out.push(s); return out.join('/'); };
function walFind(files, name, from = '') {
  const n = walPath(String(name || '').replace(/^@[^@]*@/, '')); if (!n) return '';
  for (const p of [walPath(from + '/' + n), n]) if (files[p]) return p;
  const last = n.split('/').pop(), all = Object.keys(files), hit = all.filter(f => f.split('/').pop() === last);
  if (hit.length) return hit[0];
  return /\.\w+$/.test(last) ? '' : all.find(f => /\.(png|bmp|jpe?g|gif)$/.test(f) && f.replace(/\.\w+$/, '').split('/').pop() === last) || '';
}
// everything skin.xml (and what it includes) has: pictures, fonts, colours, groups, windows
function walParse(files) {
  const W = { files, bm: new Map(), fonts: new Map(), colors: new Map(), groups: new Map(), xui: new Map(), conts: new Map(), sets: [], set: 0, alias: new Map(), info: {}, pics: new Map(), cuts: new Map(), n: 0, progs: [], timers: new Set(), said: new Set(), scripts: [] };
  let includes = 0;
  const walk = (nodes, dir, depth, into) => {
    if (depth > WAL_MAX.depth) return;
    for (const n of nodes) {
      const id = walLow(n.a.id);
      if (n.t === 'include') {
        const f = walFind(files, n.a.file, dir); if (!f || ++includes > WAL_MAX.include) continue;
        const sub = walXml(walXmlText(files[f])); walk(sub.k, f.slice(0, f.lastIndexOf('/') + 1), depth + 1, into); continue;
      }
      if (into && !['elements', 'groupdef', 'container', 'gammaset'].includes(n.t)) into.k.push({ ...n, k: [], dir });
      const here = into && into.k.at(-1);
      switch (n.t) {
        case 'bitmap': if (id) W.bm.set(id, { ...n.a, dir }); break;
        case 'bitmapfont': if (id) W.fonts.set(id, { ...n.a, dir, bmp: true }); break;
        case 'truetypefont': if (id) W.fonts.set(id, { ...n.a, dir }); break;
        case 'color': if (id) W.colors.set(id, n.a.value || n.a.color || ''); break;
        case 'elementalias': if (id) W.alias.set(id, walLow(n.a.target)); break;
        case 'gammaset': W.sets.push({ name: n.a.id || '', of: new Map(n.k.filter(g => g.t === 'gammagroup').map(g => [walLow(g.a.id), g.a])) }); break;
        case 'skininfo': break;
        case 'script': if (!into) W.scripts.push({ node: { ...n, dir }, group: null }); break;   // (one for the whole skin)
        case 'groupdef': { const g = { t: 'groupdef', a: n.a, k: [], dir }; if (id) W.groups.set(id, g); if (n.a.xuitag) W.xui.set(walLow(n.a.xuitag), g); walk(n.k, dir, depth + 1, g); break; }
        case 'container': { const c = { t: 'container', a: n.a, k: [], dir }; if (id && !W.conts.has(id)) W.conts.set(id, c); walk(n.k, dir, depth + 1, c); break; }
        default: walk(n.k, dir, depth + 1, here && !['elements'].includes(n.t) ? here : into);
      }
    }
  };
  walk(walXml(walXmlText(files['skin.xml'])).k, '', 0, null);
  return W;
}
// a damaged picture: as far as it can be read
const walHalf = b => new Promise(done => {
  const i = new Image(), u = URL.createObjectURL(new Blob([b])), end = v => { URL.revokeObjectURL(u); done(v); }; i.onerror = () => end(null);
  i.onload = () => { if (!i.naturalWidth || i.naturalWidth > WAL_MAX.side || i.naturalHeight > WAL_MAX.side) return end(null); const [c, g] = skinCanvas(i.naturalWidth, i.naturalHeight); try { g.drawImage(i, 0, 0); } catch {} end(c); }; i.src = u;
});
// the pictures it uses, ready to draw. (one that is damaged, or far too big, is just not there)
async function walPictures(W) {
  const want = new Set();
  for (const b of W.bm.values()) if ((b.key = walFind(W.files, b.file, b.dir))) want.add(b.key);
  for (const f of W.fonts.values()) {
    const b = f.bmp && W.bm.get(walLow(f.file)); if (b) { f.key = b.key; f.ox = walNum(b.x); f.oy = walNum(b.y); } else f.key = walFind(W.files, f.file, f.dir);
    if (f.key && f.bmp) want.add(f.key);
  }
  await Promise.all([...want].map(async k => {
    try { const p = await createImageBitmap(new Blob([W.files[k]])); if (p.width <= WAL_MAX.side && p.height <= WAL_MAX.side) W.pics.set(k, p); else p.close(); } catch { const p = await walHalf(W.files[k]); if (p) W.pics.set(k, p); }
  }));
}
/* a picture by its id, cut out of its file: { c (canvas), w, h }, or null. Its colours follow the skin's colour theme (gammaset):
   each group of pictures has its own shift of red, green and blue, 4096 being all of it */
function walPic(W, id) {
  id = walLow(id); if (!id) return null;
  if (W.cuts.has(id)) return W.cuts.get(id);
  if (!W.bm.has(id) && WAL_OWN.test(id)) { const c = walOwn(id); W.cuts.set(id, c); return c; }
  const b = W.bm.get(id) || W.bm.get(W.alias.get(id)), p = b && W.pics.get(b.key); let out = null;
  if (p) {
    const x = walNum(b.x), y = walNum(b.y), w = Math.min(walNum(b.w) || p.width - x, p.width - x), h = Math.min(walNum(b.h) || p.height - y, p.height - y);
    if (w > 0 && h > 0 && x >= 0 && y >= 0) {
      const [c, g] = skinCanvas(w, h); g.drawImage(p, x, y, w, h, 0, 0, w, h);
      walGamma(W, b.gammagroup, g, w, h); out = { c, w, h };
    }
  }
  W.cuts.set(id, out); return out;
}
// (some skins only name what Winamp itself had: its frame and the frame's small buttons. These are ours)
const WAL_OWN = /^wasabi\.button\.(appmenu|minimize|winshade|unshade|more|close|help)(\.pressed)?$/;
const WAL_GLYPH = { appmenu: ['..#..', '..#..', '#####', '..#..', '..#..'], minimize: ['.....', '.....', '.....', '.....', '#####'], winshade: ['#####', '#####', '.....', '.....', '.....'], unshade: ['#####', '#...#', '#...#', '#...#', '#####'], more: ['.....', '#####', '.###.', '..#..', '.....'], close: ['#...#', '.#.#.', '..#..', '.#.#.', '#...#'], help: ['.###.', '...#.', '..#..', '.....', '..#..'] };
function walOwn(id) {
  const [, k, down] = WAL_OWN.exec(id), [c, g] = skinCanvas(11, 9), put = (v, x, y, w, h) => { g.fillStyle = v; g.fillRect(x, y, w, h); };
  put('#14141c', 0, 0, 11, 9); put(down ? '#8b8a80' : '#d9d6c8', 1, 1, 9, 7); put(down ? '#55544c' : '#fffef4', 1, 1, 9, 1); put(down ? '#c9c6b8' : '#8b8a80', 1, 7, 9, 1);
  WAL_GLYPH[k].forEach((r, y) => [...r].forEach((p, x) => { if (p === '#') put('#14141c', x + 3, y + 2, 1, 1); })); return { c, w: 11, h: 9 };
}
function walOwnFrame(g, o, w, h) {
  const W = o.W, put = (v, x, y, a, b) => { g.fillStyle = `rgb(${walShift(W, 'Backgrounds', v)})`; g.fillRect(x, y, a, b); }, lit = [158, 160, 184], mid = [104, 106, 130], low = [44, 45, 60];
  put([18, 18, 26], 0, 0, w, h); put(lit, 1, 1, w - 2, h - 2); put(low, 2, 2, w - 3, h - 3); put(mid, 2, 2, w - 4, h - 4);
  put(low, 5, 15, w - 10, h - 20); put(lit, 6, 16, w - 11, h - 21); put(mid, 6, 16, w - 12, h - 22);
  const t = walGet(o, 'window.titlebar.title'), name = String(t?.text ?? t?.a.default ?? 'Soranix').toUpperCase(), [n, tw] = walLetters(name, '#ffffff', true), x = Math.round((w - tw) / 2);
  for (const [a, b] of [[34, x - 6], [x + tw + 6, w - 48]]) if (b > a) { for (const y of [5, 9]) { put([255, 232, 160], a, y, b - a, 1); put([160, 122, 52], a, y + 1, b - a, 1); } }
  g.drawImage(n, x, 6);
}
// words in Soranix's own pixel letters (app.js, PXF): [canvas, width]
function walLetters(text, color, wide) {
  const at = []; let x = 0; for (const ch of String(text).toUpperCase()) { const l = PXF[ch] || PXF[' ']; at.push([l, x]); x += l[0].length + (wide ? 2 : 1); }
  const w = Math.max(1, x - (wide ? 2 : 1)), [c, g] = skinCanvas(w + 1, 5); g.fillStyle = color; for (const [l, X] of at) l.forEach((r, y) => [...r].forEach((p, i) => { if (p === '#') g.fillRect(X + i, y, 1, 1); })); return [c, w];
}
function walShift(W, group, rgb) {
  const s = W.sets[W.set]?.of.get(walLow(group)); if (!s) return rgb;
  const v = String(s.value || '').split(',').map(n => walNum(n) / 4096), l = (Math.max(...rgb) + Math.min(...rgb)) / 2, on = walIs(s.gray) ? [l, l, l] : rgb;
  return on.map((c, i) => { const b = walIs(s.boost) ? 128 + c / 2 : c; return Math.max(0, Math.min(255, Math.round(b * (1 + (v[i] || 0))))); });
}
function walGamma(W, group, g, w, h) {
  const s = group && W.sets[W.set]?.of.get(walLow(group)); if (!s || (!walIs(s.gray) && !walIs(s.boost) && !/[1-9]/.test(s.value || ''))) return;
  const px = g.getImageData(0, 0, w, h), d = px.data;
  for (let i = 0; i < d.length; i += 4) if (d[i + 3]) { const c = walShift(W, group, [d[i], d[i + 1], d[i + 2]]); d[i] = c[0]; d[i + 1] = c[1]; d[i + 2] = c[2]; }
  g.putImageData(px, 0, 0);
}
// a colour: "r,g,b", #rrggbb, or the name of one the skin has
function walColor(W, v, or = '') {
  for (let i = 0; i < 4 && v && !/^\s*(\d+\s*,|#)/.test(v); i++) v = W.colors.get(walLow(v)) || W.colors.get(W.alias.get(walLow(v)));
  if (!v) return or;
  if (/^\s*#[0-9a-f]{6}/i.test(v)) return `rgb(${skinRgb(v.trim())})`;
  const n = v.split(',').map(c => Math.max(0, Math.min(255, Math.round(walNum(c))))); return n.length >= 3 ? `rgb(${n.slice(0, 3)})` : or;
}
// a skin opened: read, with its pictures and its own fonts. files: every file in it (walFiles)
async function walOpen(files, name = '') {
  if (!files['skin.xml']) throw new Error('there is no skin.xml in it');
  const W = walParse(files); W.name = name;
  if (!W.conts.size) throw new Error('there is no window in it');
  await walPictures(W);
  let i = 0;
  await Promise.all([...W.fonts.values()].filter(f => !f.bmp && f.key).slice(0, 12).map(async f => {
    try { const n = `wal-${Date.now().toString(36)}-${i++}`, face = new FontFace(n, W.files[f.key]); await face.load(); document.fonts.add(face); f.face = face; f.css = `"${n}"`; } catch {}
  }));
  return W;
}
function walClose(W) {
  if (W.wmz) return wmzClose(W);   // (a Windows Media Player skin: wmz.js)
  walStop(W);
  for (const p of W.pics.values()) p.close?.();
  for (const f of W.fonts.values()) if (f.face) document.fonts.delete(f.face);
  W.pics.clear(); W.cuts.clear();
}

/* ---- the things in a window. { tag, id, a (what the skin says about it), p (what it is in), kids, vis, alpha } */
const WAL_XUI = { 'wasabi:standardframe:status': 'wasabi.standardframe.statusbar', 'wasabi:standardframe:nostatus': 'wasabi.standardframe.nostatusbar', 'wasabi:standardframe:modal': 'wasabi.standardframe.modal', 'wasabi:standardframe:static': 'wasabi.standardframe.static' };
function walMake(W, node, p, scripts, depth = 0) {
  if (depth > WAL_MAX.depth || ++W.n > WAL_MAX.objs) return null;
  const xui = W.xui.get(node.t) || W.groups.get(WAL_XUI[node.t]);
  if (!xui && WAL_XUI[node.t]) node = { t: 'group', a: { ...node.a, id: '', content: '' }, own: true, k: [   // (Winamp's own frame: its title, its x, and what is inside)
    { t: 'layer', a: { id: 'mousetrap', x: '0', y: '0', w: '0', h: '15', relatw: '1', rectrgn: '1' }, k: [] }, { t: 'text', a: { id: 'window.titlebar.title', x: '0', y: '0', w: '0', h: '0', ghost: '1', alpha: '0' }, k: [] },
    ...(node.a.content ? [{ t: 'group', a: { id: node.a.content, x: '5', y: '15', w: '-10', h: '-20', relatw: '1', relath: '1' }, k: [] }] : []), { t: 'button', a: { id: 'close', action: 'CLOSE', x: '-16', relatx: '1', y: '3', image: 'wasabi.button.close', downimage: 'wasabi.button.close.pressed' }, k: [] }] };
  const def = xui || (node.t === 'group' || node.t === 'cfggroup' ? W.groups.get(walLow(node.a.id)) : null);
  const o = { tag: def && node.t !== 'layout' ? 'group' : node.t, id: walLow(node.a.id), a: Object.assign(Object.create(null), def?.a, node.a), p, kids: [], frame: 0, W, own: node.own, z: W.n };
  if (xui && !node.a.id) o.id = walLow(xui.a.id);
  o.vis = o.a.visible == null || walIs(o.a.visible); o.alpha = Math.max(0, Math.min(255, walNum(o.a.alpha ?? 255)));
  if (o.a.activealpha != null) o.alpha = Math.max(0, Math.min(255, walNum(o.a.activealpha)));   // (the look of a window in front)
  if (o.tag === 'animatedlayer') { o.speed = walNum(o.a.speed, 200); o.again = o.a.autoreplay == null || walIs(o.a.autoreplay); o.run = walIs(o.a.autoplay); }
  const fill = (from, seen) => {
    if (!from || seen.has(from)) return; seen.add(from);
    if (from.a.inherit_group) { const up = W.groups.get(walLow(from.a.inherit_group)); if (up) { for (const k in up.a) o.a[k] ??= up.a[k]; fill(up, seen); } }
    for (const n of from.k) {
      if (n.t === 'script') { scripts.push({ node: n, group: o }); continue; }
      if (n.t === 'hideobject' || n.t === 'sendparams') { (o.sends ||= []).push(n); continue; }
      const kid = walMake(W, n, o, scripts, depth + 1); if (kid) o.kids.push(kid);
    }
  };
  if (def) fill(def, new Set()); fill(node, new Set());
  // (what the frame holds, by name)
  if (xui && o.a.content && W.groups.has(walLow(o.a.content))) { const kid = walMake(W, { t: 'group', a: { id: o.a.content, fitparent: '1' }, k: [] }, o, scripts, depth + 1); if (kid) o.kids.push(kid); }
  for (const n of o.sends || []) for (const id of walLow(n.a.target).split(';')) { const t = walGet(o, id); if (!t) continue; if (n.t === 'hideobject') t.vis = false; else for (const k in n.a) if (k !== 'target') walSet(t, k, n.a[k]); }
  return o;
}
function walGet(o, id) { id = walLow(id); for (const k of o?.kids || []) { if (k.id === id) return k; const d = walGet(k, id); if (d) return d; } return null; }
function walEach(o, f) { f(o); for (const k of o.kids) walEach(k, f); }
function walSet(o, k, v) {
  k = walLow(k); v = String(v ?? '').slice(0, WAL_MAX.text);
  if (k === 'visible') o.vis = walIs(v); else if (k === 'alpha') o.alpha = Math.max(0, Math.min(255, walNum(v))); else if (k === 'text' || k === 'default') o.text = v;
  o.a[k] = v;
}
// a window of the skin: its layout as a tree, and how big it is. { cont, o, w, h, scripts }
function walLayout(W, contId, which) {
  const c = W.conts.get(contId), ls = c ? c.k.filter(n => n.t === 'layout') : []; if (!ls.length) return null;
  const node = which ? ls.find(l => walLow(l.a.id) === walLow(which)) : ls.find(l => walLow(l.a.id) === 'normal') || ls[0]; if (!node) return null;
  const scripts = c.k.filter(n => n.t === 'script').map(n => ({ node: n, group: null })), o = walMake(W, node, null, scripts); if (!o) return null;
  for (const s of scripts) s.group ||= o;
  const bg = walPic(W, o.a.background), size = (k, n) => walNum(o.a[k]) || n || walNum(o.a['default_' + k]) || walNum(o.a['minimum_' + k]) || (k === 'w' ? 275 : 116);
  o.lw = Math.min(1600, size('w', bg?.w)); o.lh = Math.min(1200, size('h', bg?.h));
  return { W, cont: contId, name: c.a.name || '', o, w: o.lw, h: o.lh, scripts, layouts: ls.map(l => walLow(l.a.id)) };
}

/* ---- where a thing is: [x, y, w, h] in its parent. relatx = 1: counted from the parent's right edge; relatw = 1: as wide as the
   parent, and w more (or less); % : hundredths of it */
const walSizePic = o => o.a.image || o.a.background || (o.tag === 'nstatesbutton' ? '' : o.a.stopbitmap || o.a.playbitmap || o.a.thumb);
function walBox(o) {
  if (!o.p) return [0, 0, o.lw, o.lh];
  if (o.box) return o.box;
  const [, , PW, PH] = walBox(o.p), a = o.a, rel = (v, r, P) => (r === '%' ? P * v / 100 : walIs(r) ? P + v : v);
  if (walIs(a.fitparent)) return (o.box = [0, 0, PW, PH]);
  let b = null; const nat = i => { if (b === null) { b = walPic(o.W, o.tag === 'nstatesbutton' ? a.image + '0' : walSizePic(o)) || walPic(o.W, a.image) || 0; if (b && o.tag === 'animatedlayer') b = { w: walNum(a.framewidth) || b.w, h: walNum(a.frameheight) || (a.framewidth ? b.h : walNum(a.h) || b.h) }; } return b ? b[i] : 0; };
  const x = rel(walNum(a.x), a.relatx, PW), y = rel(walNum(a.y), a.relaty, PH);
  let w = a.w == null || (!walNum(a.w) && !walIs(a.relatw)) ? nat('w') : rel(walNum(a.w), a.relatw, PW), h = a.h == null || (!walNum(a.h) && !walIs(a.relath)) ? nat('h') : rel(walNum(a.h), a.relath, PH);
  o.free = o.tag === 'group' && (!w || !h);   // (a group without a size holds whatever is in it)
  if (o.tag === 'group') { w ||= PW - x; h ||= PH - y; } else if (o.tag === 'text' && !h) h = walNum(a.fontsize, 11) + 2;
  return (o.box = [Math.round(x), Math.round(y), Math.max(0, Math.round(w)), Math.max(0, Math.round(h))]);
}
function walMoved(o) { walEach(o, k => { k.box = null; }); }
function walAt(o) { let x = 0, y = 0; for (let k = o; k?.p; k = k.p) { const b = walBox(k); x += b[0]; y += b[1]; } return [x, y]; }

/* ---- drawing. E: what to show (WAL_LIVE, or WAL_SAMPLE for the Skin browser) */
// a line of text in the skin's own letters, or null when it has some they can't write (Japanese, Russian...)
function walSpell(W, f, text) {
  const p = W.pics.get(f.key), cw = walNum(f.charwidth), ch = walNum(f.charheight); if (!p || !cw || !ch) return null;
  const at = skinSpell(text); if (!at) return null;
  const step = cw + walNum(f.hspacing), key = 'txt\n' + f.key + '\n' + text; let c = W.cuts.get(key);
  if (!c) {
    if (W.lines > 300) { for (const k of W.cuts.keys()) if (k.startsWith('txt\n')) W.cuts.delete(k); W.lines = 0; }
    const [cv, g] = skinCanvas(Math.max(1, at.length * step + cw), ch); at.forEach(([x, y], i) => g.drawImage(p, (f.ox || 0) + x * cw, (f.oy || 0) + y * ch, cw, ch, i * step, 0, cw, ch));
    walGamma(W, f.gammagroup, g, cv.width, ch); c = { c: cv, w: Math.max(0, at.length * step), h: ch, step }; W.cuts.set(key, c); W.lines = (W.lines || 0) + 1;
  }
  return c;
}
// the colour of the skin's letters: for texts they can't write
function walInk(W, f) {
  if (f.ink) return f.ink;
  const p = W.pics.get(f.key); if (!p) return '#ffffff';
  const [, g] = skinCanvas(p.width, p.height); g.drawImage(p, 0, 0); const d = g.getImageData(0, 0, p.width, p.height).data, n = {};
  for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128) { const k = `${d[i]},${d[i + 1]},${d[i + 2]}`; n[k] = (n[k] || 0) + 1 + (d[i] + d[i + 1] + d[i + 2]) / 100; }
  return (f.ink = `rgb(${Object.keys(n).sort((a, b) => n[b] - n[a])[0] || '255,255,255'})`);
}
function walValue(o, E) {
  if (o.alt) return o.alt;
  const msg = o.id === 'songticker' || walLow(o.a.display) === 'songname' ? E.msg() : '';
  switch (walLow(o.a.display)) {
    case 'time': case 'timeelapsed': return E.time();
    case 'timeremaining': return E.time(true);
    case 'songname': case 'songtitle': return msg || E.title(walIs(o.a.showlen) || o.a.showlen == null);
    case 'songinfo': return E.info();
    case 'songbitrate': return E.info().split(' ')[0].replace(/\D+/, '');
    case 'songsamplerate': return (E.info().split(' ')[2] || '').replace(/[a-z]+/i, '');
    case 'bitrate': return E.info().split(' ')[0].replace(/\D+/, '');
    case 'frequency': return (E.info().split(' ')[2] || '').replace(/[a-z]+/i, '');
    case 'songlength': return E.time(false, true);
    case 'componentbucket': return E.bucket();
  }
  const t = o.text ?? o.a.text ?? o.a.default ?? ''; return walLow(t) === ':componentname' ? o.W.title || 'Soranix' : t;
}
function walText(g, o, w, h, E) {
  const a = o.a, W = o.W, f = W.fonts.get(walLow(a.font)) || W.fonts.get(W.alias.get(walLow(a.font))), text = String(walValue(o, E)).slice(0, WAL_MAX.text); if (!text) return;
  const time = /^time/.test(walLow(a.display)), al = walLow(a.align); let line = f?.bmp ? walSpell(W, f, text) : null, tw;
  const colon = time && walNum(a.timecolonwidth), put = [];
  if (line && colon) {   // (a narrower : between the digits)
    let x = 0; for (const ch of text) { const l = walSpell(W, f, ch), cw = ch === ':' ? colon : l.step; put.push([l.c, x + (ch === ':' ? Math.round((colon - l.step) / 2) : 0)]); x += cw; }
    tw = x;
  } else if (line) { put.push([line.c, 0]); tw = line.w; } else {
    const px = Math.max(6, f?.bmp ? Math.round(Math.max(9, walNum(f.charheight) * 1.35)) : Math.round(walNum(a.fontsize, 11) * (f ? .8 : .86)));
    const face = f?.css || (!f && /^[\w \-]{2,40}$/.test(a.font || '') && !/^wasabi\.|^studio\./i.test(a.font) ? `"${a.font}"` : '');
    g.font = `${walIs(a.bold) ? 'bold ' : ''}${walIs(a.italic) ? 'italic ' : ''}${px}px ${face ? face + ',' : ''}Arial,sans-serif`; g.textBaseline = 'middle'; g.textAlign = 'left';
    tw = Math.ceil(g.measureText(text).width);
  }
  const roll = tw > w && !time && (walIs(a.ticker) || walLow(a.display) === 'songname'); o.roll = roll ? tw + 24 : 0;
  let x = (al === 'right' ? w - tw : al === 'center' ? (w - tw) / 2 : 0) + walNum(a.offsetx);
  if (tw > w && !time) x = 0; if (roll) x = -((o.off || 0) % o.roll);
  g.save(); g.beginPath(); g.rect(0, 0, w, h); g.clip();
  for (const dx of roll ? [0, o.roll] : [0]) {
    if (put.length) { const y = Math.round((h - put[0][0].height) / 2) + walNum(a.offsety); for (const [c, at] of put) g.drawImage(c, Math.round(x + dx + at), y); }
    else {
      const col = f?.bmp ? walInk(W, f) : `rgb(${walShift(W, a.gammagroup, skinRgb(walColor(W, a.color, 'rgb(255,255,255)')))})`;
      if (walIs(a.shadowcolor)) { g.fillStyle = walColor(W, a.shadowcolor, '#000'); g.fillText(text, Math.round(x + dx) + walNum(a.shadowx, 1), h / 2 + .5 + walNum(a.shadowy, 1)); }
      g.fillStyle = col; g.fillText(text, Math.round(x + dx), h / 2 + .5 + walNum(a.offsety));
    }
  }
  g.restore();
}
function walStretch(g, b, w, h, tile) {
  if (!b) return;
  if (b.w === w && b.h === h) return g.drawImage(b.c, 0, 0);
  if (!tile) return w > 0 && h > 0 && g.drawImage(b.c, 0, 0, w, h);
  for (let y = 0; y < h; y += b.h) for (let x = 0; x < w; x += b.w) { const cw = Math.min(b.w, w - x), ch = Math.min(b.h, h - y); g.drawImage(b.c, 0, 0, cw, ch, x, y, cw, ch); }
}
// (the pictures of a film lie one below the other, or side by side)
const walAcross = (o, b, w, h) => !!walNum(o.a.framewidth) || (b.w > w && b.h <= h);
const walFrames = o => { const b = walPic(o.W, o.a.image); if (!b) return 1; const [, , w, h] = walBox(o); return Math.max(1, walAcross(o, b, w, h) ? Math.floor(b.w / Math.max(1, w)) : Math.floor(b.h / Math.max(1, h))); };
// how far along a slider is, 0 to 1 (up and right are more)
const walSlide = (o, E) => { const s = walLow(o.a.action); return o.hold ?? (s === 'seek' ? E.pos() : s === 'volume' ? E.vol() : s === 'pan' ? E.pan() : s === 'eq_preamp' ? E.eq(-1) : s === 'eq_band' ? E.eq(walNum(o.a.param, 1) - 1) : o.val ?? 0); };
const walThumb = o => walPic(o.W, (o.down && o.a.downthumb) || (o.hover && o.a.hoverthumb) || o.a.thumb);
function walStateOf(o, E) {   // a button that is on, or the state of one that has several
  if (o.tag === 'nstatesbutton') {
    const vals = String(o.a.cfgvals || '').split(';').filter(Boolean), n = Math.max(2, walNum(o.a.nstates, 2)), cfg = E.cfg(o);
    if (cfg != null) { const i = vals.indexOf(String(cfg)); return i >= 0 ? i : cfg ? Math.min(1, n - 1) : 0; }
    const on = E.on(o); return on == null ? (o.on || 0) % n : on ? 1 : 0;
  }
  const cfg = E.cfg(o); return cfg != null ? !!cfg : E.on(o) ?? !!o.on;
}
function walPaint(g, o, E, top) {
  if (!o.vis || o.alpha < 2) return;
  const [x, y, w, h] = walBox(o), a = o.a, W = o.W, tag = o.tag;
  if (E.plain && (tag === 'text' || (tag === 'button' && walLow(a.action) === 'close') || tag === 'layoutstatus')) return;
  g.save(); g.translate(x, y); g.globalAlpha *= o.alpha / 255;
  if (tag === 'group' || top) {
    if (!top && !o.free) { g.beginPath(); g.rect(0, 0, w, h); g.clip(); }
    if (a.background && (a.drawbackground == null || walIs(a.drawbackground))) { const b = walPic(W, a.background); if (b) walStretch(g, b, w, h, b.w < w || b.h < h); }
    if (o.own) walOwnFrame(g, o, w, h);
    for (const k of o.kids) walPaint(g, k, E);
  } else switch (tag) {
    // (sysregion -2: a piece that cuts the window's corners round)
    case 'layer': if (walNum(a.sysregion) === -2) { const b = walPic(W, a.image); if (b) { g.globalCompositeOperation = 'destination-out'; walStretch(g, b, w, h); } } else walStretch(g, walPic(W, a.image), w, h, walIs(a.tile)); break;
    case 'animatedlayer': {
      const b = walPic(W, a.image); if (!b) break; const n = walFrames(o), i = Math.max(0, Math.min(n - 1, Math.round(o.frame)));
      if (walAcross(o, b, w, h)) g.drawImage(b.c, i * w, 0, w, Math.min(h, b.h), 0, 0, w, Math.min(h, b.h)); else g.drawImage(b.c, 0, i * h, Math.min(w, b.w), h, 0, 0, Math.min(w, b.w), h); break;
    }
    case 'button': case 'togglebutton': case 'nstatesbutton': {
      const on = walStateOf(o, E), s = tag === 'nstatesbutton' ? String(on) : '', pic = n => (n ? walPic(W, n + s) || walPic(W, n) : null);
      const b = (o.down && o.over !== false && pic(a.downimage)) || (on && !s && pic(a.activeimage)) || (o.hover && pic(a.hoverimage)) || pic(a.image);
      if (b) g.drawImage(b.c, o.down && o.over !== false && !a.downimage ? 1 : 0, o.down && o.over !== false && !a.downimage ? 1 : 0); break;
    }
    case 'slider': {
      const t = walThumb(o); if (!t || E.plain) break; const f = Math.max(0, Math.min(1, walSlide(o, E)));
      if (walLow(a.action) === 'seek' && !E.has()) break;
      if (/^v/.test(walLow(a.orientation))) g.drawImage(t.c, Math.round((w - t.w) / 2), Math.round((1 - f) * (h - t.h))); else g.drawImage(t.c, Math.round(f * (w - t.w)), Math.round((h - t.h) / 2)); break;
    }
    case 'text': walText(g, o, w, h, E); break;
    case 'songticker': walText(g, Object.assign(o, { a: Object.assign(a, { display: a.display || 'songname', ticker: '1' }) }), w, h, E); break;
    case 'vis': if (!o.off2) E.vis(g, o, w, h); break;
    case 'eqvis': walCurve(g, o, w, h, E); break;
    case 'status': { const s = E.state(), b = walPic(W, s === 'playing' ? a.playbitmap : s === 'paused' ? a.pausebitmap : a.stopbitmap); if (b) g.drawImage(b.c, 0, 0); break; }
    case 'rect': g.fillStyle = `rgb(${walShift(W, a.gammagroup, skinRgb(walColor(W, a.color, 'rgb(0,0,0)')))})`; if (a.filled == null || walIs(a.filled)) g.fillRect(0, 0, w, h); else { g.strokeStyle = g.fillStyle; g.strokeRect(.5, .5, w - 1, h - 1); } break;
    case 'grid': case 'progressgrid': {
      const full = tag === 'grid' ? w : Math.round(w * Math.max(0, Math.min(1, E.pos()))); if (tag !== 'grid' && !E.has()) break;
      const p = n => walPic(W, a[n]), l = p('left') || p('topleft') || p('bottomleft'), r = p('right') || p('topright') || p('bottomright'), t = p('top') || p('topleft'), b = p('bottom') || p('bottomleft'), L = l?.w || 0, R = r?.w || 0, T = t?.h || 0, B = b?.h || 0;
      const at = (q, X, Y, Q, H) => { if (!q || Q <= 0 || H <= 0) return; g.save(); g.translate(X, Y); walStretch(g, q, Q, H, true); g.restore(); };
      at(p('middle'), L, T, full - L - R, h - T - B); at(p('top'), L, 0, full - L - R, T); at(p('bottom'), L, h - B, full - L - R, B); at(p('left'), 0, T, L, h - T - B); at(p('right'), full - R, T, R, h - T - B);
      at(p('topleft'), 0, 0, L, T); at(p('topright'), full - R, 0, R, T); at(p('bottomleft'), 0, h - B, L, B); at(p('bottomright'), full - R, h - B, R, B); break;
    }
    case 'albumart': { const i = E.cover(); if (i) { const k = Math.min(w / i.width, h / i.height); g.imageSmoothingEnabled = true; g.drawImage(i, (w - i.width * k) / 2, (h - i.height * k) / 2, i.width * k, i.height * k); g.imageSmoothingEnabled = false; } else walStretch(g, walPic(W, a.notfoundimage), w, h); break; }
    case 'componentbucket': walBucket(g, o, w, h, E); break;
  }
  g.restore();
}
// the equalizer's curve, from the top's colour over the middle's to the bottom's
function walCurve(g, o, w, h, E) {
  const col = k => skinRgb(walColor(o.W, o.a[k], 'rgb(200,200,200)')), T = col('colortop'), M = col('colormiddle'), B = col('colorbottom');
  g.fillStyle = walColor(o.W, o.a.colorpreamp, 'rgb(128,128,128)'); g.fillRect(0, Math.round((1 - E.eq(-1)) * (h - 1)), w, 1);
  const y = Array.from({ length: 10 }, (_, i) => (1 - E.eq(i)) * (h - 1)); let was = null;
  for (let x = 0; x < w; x++) {
    const p = x / Math.max(1, w - 1) * 9, i = Math.min(8, Math.floor(p)), t = p - i, now = Math.round(y[i] + (y[i + 1] - y[i]) * t * t * (3 - 2 * t));
    const from = was == null ? now : Math.min(now, was + Math.sign(now - was)), to = was == null ? now : Math.max(now, was + Math.sign(now - was));
    for (let q = Math.min(from, to); q <= Math.max(from, to); q++) { const f = q / Math.max(1, h - 1), c = f < .5 ? T.map((v, k) => v + (M[k] - v) * f * 2) : M.map((v, k) => v + (B[k] - v) * (f - .5) * 2); g.fillStyle = `rgb(${c.map(Math.round)})`; g.fillRect(x, q, 1, 1); }
    was = now;
  }
}

/* ---- the thinger: a small window with a row of pictures, one for each of Soranix's windows. 12 x 12, a row of hexadecimal each */
const WAL_WINS = [
  ['Playlist', 'pl', 'fff801bfd801bfd801bfd801bfd801801fff'], ['Library', 'lib', '000db6db6db6db6db7dbbdbdddb000fff000'], ['Up Next', 'eq', '000c00e00f0cf8cfccfccf8cf0ce0cc0000'.padEnd(36, '0')],
  ['Now Playing', 'lyr', '0ff0ff0810810810810816077f77f7e60000'], ['Visualizer', 'vz', '0000400404405455455455455555557ff000'.padEnd(36, '0')],
  ['MilkDrop', 'md', '0f03fc7fe79ef0ff0ff0ff0f79e7fe3fc0f0'], ['Equalizer', 'eqz', '124124124724127125127125124e24124124'], ['Settings', 'set', '0f0369ffff9f70e60660670ef9ffff3690f0'.padEnd(36, '0')], ['Skins', 'sk', '1861f87fefffdfb1f81f81f81f81f81f81f8'],
];
const walOpenWin = k => ({ lyr: () => toggleLyrics(), md: () => toggleMilkdrop(), vz: () => toggleVizWin(), eqz: () => toggleEqWin(), set: () => toggleSettingsWin(), sk: () => toggleSkinBrowser() }[k] || (() => showWin(k, !isShown(k))))();
function walBucket(g, o, w, h, E) {
  const f = [...o.W.fonts.values()].find(x => x.bmp && x.key), ink = f ? walInk(o.W, f) : '#ffffff', step = 34, n = Math.max(1, Math.floor(w / step)), pad = Math.round((w - n * step) / 2); o.show = n;
  o.first = Math.max(0, Math.min(WAL_WINS.length - n, o.first || 0));
  WAL_WINS.slice(o.first, o.first + n).forEach(([, k, bits], i) => {
    const x = pad + i * step + 5, y = Math.round((h - 24) / 2), lit = o.over2 === i, on = E.shown(k);
    if (lit || on) { g.globalAlpha = lit ? .3 : .15; g.fillStyle = ink; g.fillRect(x - 4, y - 4, 32, 32); }
    g.globalAlpha = lit || on ? 1 : .75;
    for (const [d, c] of [[1, '#000000'], [0, ink]]) { g.fillStyle = c; for (let r = 0; r < 12; r++) { const v = parseInt(bits.slice(r * 3, r * 3 + 3), 16) || 0; for (let q = 0; q < 12; q++) if (v >> (11 - q) & 1) g.fillRect(x + q * 2 + d, y + r * 2 + d, 2, 2); } }
    g.globalAlpha = 1;
  });
}

/* what the Skin browser's picture shows */
const WAL_SAMPLE = {
  time: () => '1:23', title: () => '1. Some Artist - First song (3:45)', info: () => '320kbps stereo 44khz', msg: () => '', bucket: () => '', state: () => 'playing', has: () => true, pos: () => .33, vol: () => .75, pan: () => .5,
  eq: i => [.5, .72, .8, .7, .55, .45, .42, .5, .62, .74, .8][i + 1] ?? .5, cfg: o => (o.a.cfgattrib ? (/shuffle/i.test(o.a.cfgattrib) ? 1 : 0) : null), on: o => (/^(eq_toggle)$/i.test(o.a.action || '') || (/^toggle$/i.test(o.a.action || '') && /eq|pl/i.test(o.a.param || ''))) || null, shown: () => false, cover: () => null,
  vis: (g, o, w, h) => { const c = walVisColors(o), H = Math.min(16, h); for (let i = 0; i * 4 < w; i++) { const n = Math.round(H * (.35 + .5 * Math.abs(Math.sin(i * 1.7 + 1)) * (1 - i / 40))); for (let y = 0; y < n; y++) { g.fillStyle = c[2 + Math.floor((H - 1 - y) * 16 / H)]; g.fillRect(i * 4, h - 1 - y, 3, 1); } } },
};
// the visualizer's 24 colours, as in viscolor.txt (skin.js): the skin has 16 bands from the bottom up, the peaks and the oscilloscope's five
function walVisColors(o) {
  if (o.visc) return o.visc;
  const W = o.W, c = (k, or) => `rgb(${walShift(W, o.a.gammagroup, skinRgb(walColor(W, o.a[k], or)))})`, all = o.a.colorallbands && c('colorallbands'), first = c('colorband1', all || 'rgb(255,255,255)');
  const band = Array.from({ length: 16 }, (_, i) => c('colorband' + (16 - i), all || first));
  return (o.visc = ['rgb(0,0,0)', 'rgb(0,0,0)', ...band, ...[1, 2, 3, 4, 5].map(i => c('colorosc' + i, first)), c('colorbandpeak', first)]);
}

/* ---- the scripts. A .maki: the kinds of things it knows, the calls it makes, its variables, its texts, what happens when, and the
   instructions themselves. Returns null for a file that isn't one */
const WAL_ARG4 = new Set([1, 3, 16, 17, 18, 24, 25, 96, 112]);
function walMaki(b) {
  if (!b || b.length < 24 || b[0] !== 0x46 || b[1] !== 0x47) return null;
  const v = new DataView(b.buffer, b.byteOffset, b.length), text = (o, n) => new TextDecoder('latin1').decode(b.subarray(o, o + n)); let o = 8;
  const u32 = () => { const x = v.getUint32(o, true); o += 4; return x; }, u16 = () => { const x = v.getUint16(o, true); o += 2; return x; };
  const list = (size, f) => { const n = u32(); if (n * size > b.length) throw new RangeError('damaged'); return Array.from({ length: n }, f); };
  try {
    const types = list(16, () => { const t = [...b.subarray(o, o + 4)].map(x => x.toString(16).padStart(2, '0')).join(''); o += 16; return t; });
    const calls = list(6, () => { const t = u16(); u16(); const n = u16(), s = text(o, n).toLowerCase(); o += n; return { t: t & 255, n: s }; });
    const vars = list(14, () => {
      const t = b[o], obj = b[o + 1], cls = v.getUint16(o + 2, true), lo = v.getUint32(o + 4, true), sys = b[o + 13], f = v.getFloat32(o + 4, true); o += 14;
      if (obj || cls) return { t: 7, k: t, cls: !!cls, sys: !!sys, v: null };
      return { t, v: t === 6 ? '' : t === 3 || t === 4 ? (Number.isFinite(f) ? f : 0) : t === 5 ? (lo ? 1 : 0) : lo | 0 };
    });
    list(6, () => { const i = u32(), n = u16(), s = text(o, n); o += n; if (vars[i]) { vars[i].v = s; vars[i].t = 6; } });
    const on = {}; list(12, () => { const i = u32(), m = u32(), at = u32(); if (calls[m] && vars[i]) (on[calls[m].n] ||= []).push({ v: i, at }); });
    const n = u32(), code = b.subarray(o, Math.min(b.length, o + n)), c = new DataView(code.buffer, code.byteOffset, code.length), ops = [], place = new Map();
    for (let i = 0; i < code.length;) {
      const op = code[i], at = i; i++; let a = 0, k = -1;
      if (WAL_ARG4.has(op)) { if (i + 4 > code.length) break; a = c.getUint32(i, true); i += 4; if (op === 112) k = code[i++]; if (op === 16 || op === 17 || op === 18 || op === 25) a = (a + i) >>> 0; }
      if (op === 24 && i + 4 <= code.length && c.getUint32(i, true) >>> 4 === 0xffff000) i += 4;
      place.set(at, ops.length); ops.push([op, a, k]);
    }
    for (const x of ops) if (x[0] === 16 || x[0] === 17 || x[0] === 18 || x[0] === 25) x[1] = place.get(x[1]) ?? ops.length;
    for (const l of Object.values(on)) for (const x of l) x.at = place.get(x.at) ?? ops.length;
    return { types, calls, vars, on, ops };
  } catch { return null; }
}
// how many values each call takes (older scripts don't say it themselves)
const WAL_ARGC = Object.fromEntries(Object.entries({
  1: 'integertostring findobject enumchildren getobject setactivated getitem setdata getplayitemmetadatastring getcontainer setalpha stringtointeger setdelay settargeta settargetspeed settargety settargetx newdynamiccontainer getlayout settargetw settargeth translate settext integertotime strlen strlower getitembyguid getattribute stringtofloat iskeydown getxmlparam setmode frac cos sin additem enumitem removeitem finditem setposition urlencode urldecode strupper init loadmap random getpath gotoframe getgroup getint getbool setalternatetext setautoreplay setenabled setendframe setspeed setstartframe setvolume switchtolayout newgroup setscroll navigateurl navigateurlbrowser onsetposition onsetfinalposition ontoggle ontextchanged clienttoscreenx clienttoscreeny screentoclientx clienttoscreenh callme reversetarget seteqpreamp geteqband',
  2: 'setxmlparam strleft strright strsearch newitem newattribute floattostring addsubmenu popatxy getvalue inregion seteqband getstring setpublicstring getviewportleftfrompoint getviewporttopfrompoint getviewportwidthfrompoint getviewportheightfrompoint onsetxuiparam moveto',
  3: 'getprivateint setprivateint gettoken getprivatestring setprivatestring strmid', 4: 'messagebox resize addcommand onnotify onresize snapadjust', 6: 'sendaction', 7: 'onaction',
}).flatMap(([n, s]) => s.split(' ').map(k => [k, +n])));
const walCast = (t, v) => (t === 2 ? Math.trunc(Number(v) || 0) | 0 : t === 3 || t === 4 ? +v || 0 : t === 5 ? (v ? 1 : 0) : t === 6 ? (v == null ? '' : String(v)).slice(0, WAL_MAX.text) : v && typeof v === 'object' ? v : null);
const walCell = v => ({ t: typeof v === 'string' ? 6 : typeof v === 'number' ? (Number.isInteger(v) ? 2 : 4) : typeof v === 'boolean' ? 5 : 7, v: typeof v === 'boolean' ? +v : v ?? null });
/* one run of a script from instruction `at`. Values lie on a pile: each instruction takes some off and puts its result on. M is the
   machine: { P (the script), ip, pile, back, steps }; a menu stops it and goes on with the choice */
function walRun(W, P, at, args, more) {
  const M = { P, ip: at, pile: args.map(walCell).reverse(), back: [], steps: 0, done: false, v: 0 };
  Object.assign(M, more); return walStep(W, M);
}
function walStep(W, M) {
  const { P } = M, { ops, vars, calls } = P, pile = M.pile, pop = () => pile.pop() || { t: 2, v: 0 }, same = (a, b) => (a ?? 0) === (b ?? 0) || (typeof a !== 'object' && typeof b !== 'object' && a == b);
  const push = (t, v) => pile.push({ t, v }), num = c => (typeof c.v === 'number' ? c.v : +c.v || 0);
  while (M.ip < ops.length) {
    if (++M.steps > WAL_MAX.steps || pile.length > 4000) { P.dead = true; console.warn('skin script stopped: it ran too long'); break; }
    const [op, x, k] = ops[M.ip++];
    if (op === 1) { pile.push(vars[x] || { t: 2, v: 0 }); continue; }
    switch (op) {
      case 2: pop(); break;
      case 3: { const c = pop(); if (vars[x]) vars[x].v = walCast(vars[x].t, c.v); break; }
      case 8: case 9: { const b = pop(), a = pop(), r = same(a.v, b.v); push(5, +(op === 8 ? r : !r)); break; }
      case 10: case 11: case 12: case 13: { const b = num(pop()), a = num(pop()); push(5, +(op === 10 ? a > b : op === 11 ? a >= b : op === 12 ? a < b : a <= b)); break; }
      case 16: if (!pop().v) M.ip = x; break;
      case 17: if (pop().v) M.ip = x; break;
      case 18: M.ip = x; break;
      case 24: case 112: {
        const n = calls[x]?.n || '', c = k >= 0 ? k : WAL_ARGC[n] || 0, a = []; for (let i = 0; i < c; i++) a.push(pop().v);
        const o = pop().v, r = walCall(W, M, o, n, a);
        if (r instanceof Promise) { r.then(v => { if (W.live) { pile.push(walCell(v)); walStep(W, M); } }); return M; }
        pile.push(walCell(r)); break;
      }
      case 25: if (M.back.length >= WAL_MAX.calls) { P.dead = true; return M; } M.back.push(M.ip); M.ip = x; break;
      case 33: if (!M.back.length) { M.v = pop().v; M.ip = ops.length; } else M.ip = M.back.pop(); break;
      case 40: M.done = true; break;
      case 48: { const a = pop(), b = pop(); b.v = walCast(b.t, a.v); pile.push(b); break; }
      case 56: case 57: { const a = pop(), was = a.v; a.v = walCast(a.t, num(a) + (op === 56 ? 1 : -1)); push(a.t, was); break; }
      case 58: case 59: { const a = pop(); a.v = walCast(a.t, num(a) + (op === 58 ? 1 : -1)); pile.push(a); break; }
      case 64: { const b = pop(), a = pop(); if (a.t === 6 || b.t === 6) push(6, (String(a.v ?? '') + String(b.v ?? '')).slice(0, WAL_MAX.text)); else push(a.t === 2 && b.t === 2 ? 2 : 4, num(a) + num(b)); break; }
      case 65: { const b = pop(), a = pop(); push(a.t === 2 && b.t === 2 ? 2 : 4, num(a) - num(b)); break; }
      case 66: { const b = pop(), a = pop(); push(a.t === 2 && b.t === 2 ? 2 : 4, num(a) * num(b)); break; }
      case 67: { const b = num(pop()), a = num(pop()); push(4, b ? a / b : 0); break; }
      case 68: { const b = Math.trunc(num(pop())), a = Math.trunc(num(pop())); push(2, b ? a % b : 0); break; }
      case 72: { const b = num(pop()), a = num(pop()); push(2, a & b); break; }
      case 73: { const b = num(pop()), a = num(pop()); push(2, a | b); break; }
      case 74: push(5, pop().v ? 0 : 1); break;
      case 76: { const a = pop(); push(a.t === 2 ? 2 : 4, -num(a)); break; }
      case 80: { const b = pop().v, a = pop().v; push(5, a && b ? 1 : 0); break; }
      case 81: { const b = pop().v, a = pop().v; push(5, a || b ? 1 : 0); break; }
      case 88: { const b = num(pop()), a = num(pop()); push(2, a << (b & 31)); break; }
      case 89: { const b = num(pop()), a = num(pop()); push(2, a >> (b & 31)); break; }
      case 96: push(7, walNew(W, P.types[x])); break;
      case 97: { const o = pop().v; if (o?.tag === 'timer') walTimer(W, o, false); push(2, 0); break; }
      default: break;   // (0, and 104, which no .wal here has)
    }
  }
  return M;
}
const WAL_NEW = { b65b0c5d: 'timer', f47a78f4: 'popup', b53a02b2: 'list', '65366038': 'map' };
const walNew = (W, type) => { const tag = WAL_NEW[type]; return tag && ++W.n < WAL_MAX.objs ? { tag, id: '', a: Object.create(null), kids: [], items: [], ms: 1000, W } : null; };
function walTimer(W, t, on) {
  clearInterval(t.iv); t.iv = 0; W.timers.delete(t);
  if (on && W.live && W.timers.size < WAL_MAX.timers) { t.iv = setInterval(() => { if (!unseen()) walTell(W, t, 'ontimer'); }, Math.max(20, t.ms)); W.timers.add(t); }
}
/* something happened to o: every script that wants to know is told. A variable can stand for one thing, or for all things of a kind
   (Class GuiObject HintObject): that one is set to the thing it happened to. Returns { v (the last answer), done (it asks us to leave it), n } */
function walTell(W, o, what, ...args) {
  const out = { v: null, done: false, n: 0 }; if (!W.live || (W.nest = (W.nest || 0)) >= WAL_MAX.nest) return out;
  W.nest++;
  try {
    for (const P of W.progs) for (const b of P.dead ? [] : P.on[what] || []) {
      const V = P.vars[b.v]; let hit = V.v === o && o != null;
      if (!hit && P.vars.some(x => x.cls && x.k === b.v && x.v === o)) { V.v = o; hit = true; }
      if (!hit) continue;
      const M = walRun(W, P, b.at, args); out.n++; out.v = M.v; out.done ||= M.done;
    }
  } catch (e) { console.warn('skin script:', e); } finally { W.nest--; }
  return out;
}
const walWants = (W, o, what) => W.progs.some(P => !P.dead && (P.on[what] || []).some(b => P.vars[b.v].v === o || P.vars.some(x => x.cls && x.k === b.v && x.v === o)));
function walCall(W, M, o, n, a) {
  if (/^on|^fx_on/.test(n)) return walTell(W, o, n, ...a).v ?? 0;
  const f = Object.hasOwn(WAL_API, n) ? WAL_API[n] : null;
  if (!f) { if (!W.said.has(n)) { W.said.add(n); } return 0; }
  if (!o) return f.length > 1 && !WAL_SYS.has(n) ? 0 : f(W, null, a, M);
  return f(W, o, a, M);
}
// only while a button of the mouse is down on the skin, or just was: a script can't press play or change the volume by itself
const walHand = W => Date.now() - (W.hand || 0) < 700;
const walGo = (o, k, v) => { walSet(o, k, Math.round(v)); walMoved(o); };
const WAL_SYS = new Set(['messagebox', 'integertostring', 'getskinname', 'getprivateint']);
const walZ = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--z')) || 1;
const walCfg = (W, k, v) => { const all = LS.get('walCfg', {}), mine = all[W.name] || {}; if (v === undefined) return mine[k]; if (Object.keys(mine).length < 200 || k in mine) mine[k] = v; delete all[W.name]; LS.set('walCfg', Object.fromEntries([...Object.entries(all).slice(-20), [W.name, mine]])); return v; };
const WAL_API = {
  // finding things
  getscriptgroup: (W, o, a, M) => M.P.group, getcontainer: (W, o, a) => (o.tag === 'system' ? W.boxes.get(walLow(a[0])) || null : W.boxes.get(walTop(o)?.win?.cont) || null),
  getlayout: (W, o, a) => (o.win?.o && walLow(a[0]) === o.win.o.id ? o.win.o : null), getcurlayout: (W, o) => o.win?.o || null, getparentlayout: (W, o) => walTop(o), getparent: (W, o) => o.p || null, gettopparent: (W, o) => walTop(o),
  findobject: (W, o, a) => walGet(o, a[0]), getobject: (W, o, a) => walGet(o, a[0]), enumchildren: (W, o, a) => o.kids[a[0]] || null, getnumchildren: (W, o) => o.kids.length, getid: (W, o) => o.a.id || o.id || '',
  getparam: (W, o, a, M) => M.P.param || '', getname: (W, o) => o.a.name || '',
  // how they look
  show: (W, o) => walShow(W, o, true), hide: (W, o) => walShow(W, o, false), isvisible: (W, o) => o.vis !== false, isinvalid: (W, o) => (o.tag === 'animatedlayer' || o.tag === 'layer') && !walPic(W, o.a.image),
  setalpha: (W, o, a) => { o.alpha = Math.max(0, Math.min(255, walNum(a[0]))); return 0; }, getalpha: (W, o) => o.alpha ?? 255, setenabled: (W, o, a) => { o.off = !a[0]; return 0; },
  setxmlparam: (W, o, a) => { if (!o.a) return 0; walSet(o, a[0], a[1]); o.visc = null; walMoved(o); if (walLow(a[0]) === 'text') walTell(W, o, 'ontextchanged', String(a[1])); return 0; }, getxmlparam: (W, o, a) => o.a?.[walLow(a[0])] ?? '',
  settext: (W, o, a) => { o.text = String(a[0] ?? ''); walTell(W, o, 'ontextchanged', o.text); return 0; }, gettext: (W, o) => String(walValue(o, WAL_LIVE)), setalternatetext: (W, o, a) => { o.alt = String(a[0] ?? ''); return 0; }, gettextwidth: (W, o) => walTextW(o), getautowidth: (W, o) => walTextW(o) + 4,
  // where they are
  resize: (W, o, a) => { if (!o.p) return 0; for (const k of ['relatx', 'relaty', 'relatw', 'relath', 'fitparent']) o.a[k] = '0'; ['x', 'y', 'w', 'h'].forEach((k, i) => walSet(o, k, Math.round(a[i]))); walMoved(o); return 0; },
  getleft: (W, o) => walAt(o)[0], gettop: (W, o) => walAt(o)[1], getwidth: (W, o) => (o.kids ? walBox(o)[2] : 0), getheight: (W, o) => (o.kids ? walBox(o)[3] : 0),
  getguix: (W, o) => (o.p ? walBox(o)[0] : 0), getguiy: (W, o) => (o.p ? walBox(o)[1] : 0), getguiw: (W, o) => walBox(o)[2], getguih: (W, o) => walBox(o)[3], clienttoscreenx: (W, o, a) => a[0], clienttoscreeny: (W, o, a) => a[0], screentoclientx: (W, o, a) => a[0], screentoclienty: (W, o, a) => a[0],
  settargetx: (W, o, a) => walAim(o, 'x', a[0]), settargety: (W, o, a) => walAim(o, 'y', a[0]), settargetw: (W, o, a) => walAim(o, 'w', a[0]), settargeth: (W, o, a) => walAim(o, 'h', a[0]), settargeta: (W, o, a) => walAim(o, 'a', a[0]),
  settargetspeed: (W, o, a) => { o.took = Math.max(0, Math.min(20, +a[0] || 0)); return 0; },
  gototarget: (W, o) => { if (!o.p || !o.aim) return 0; const b = walBox(o); o.go = { t0: performance.now(), ms: (o.took ?? 1) * 1000, from: { x: b[0], y: b[1], w: b[2], h: b[3], a: o.alpha }, to: o.aim }; o.aim = null; walWake(); return 0; },
  canceltarget: (W, o) => { o.go = null; return 0; }, isgoingtotarget: (W, o) => !!o.go,
  // pictures that move, buttons, sliders, the visualizer
  play: (W, o) => { if (o.tag === 'system') { if (walHand(W)) walAct(W, 'play'); } else if (o.tag === 'animatedlayer') { const n = walFrames(o) - 1; o.run = true; o.frame = o.f0 ?? 0; o.dir = (o.f1 ?? n) < (o.f0 ?? 0) ? -1 : 1; o.ft = performance.now(); walWake(); } return 0; },
  stop: (W, o) => { if (o.tag === 'system') { if (walHand(W)) walAct(W, 'stop'); } else if (o.tag === 'timer') walTimer(W, o, false); else o.run = false; return 0; },
  pause: (W, o) => { if (o.tag === 'system') { if (walHand(W)) walAct(W, 'pause'); } else o.run = false; return 0; }, next: (W, o) => { if (o.tag === 'system' && walHand(W)) walAct(W, 'next'); return 0; }, previous: (W, o) => { if (o.tag === 'system' && walHand(W)) walAct(W, 'prev'); return 0; }, eject: (W, o) => { if (o.tag === 'system' && walHand(W)) walAct(W, 'eject'); return 0; },
  setstartframe: (W, o, a) => { o.f0 = a[0]; return 0; }, setendframe: (W, o, a) => { o.f1 = a[0]; return 0; }, setspeed: (W, o, a) => { o.speed = a[0]; return 0; }, setautoreplay: (W, o, a) => { o.again = !!a[0]; return 0; }, gotoframe: (W, o, a) => { o.frame = +a[0] || 0; return 0; }, getlength: (W, o) => walFrames(o), getcurframe: (W, o) => Math.round(o.frame), isplaying: (W, o) => !!o.run, getstartframe: (W, o) => o.f0 ?? 0, getendframe: (W, o) => o.f1 ?? walFrames(o) - 1,
  getactivated: (W, o) => +!!walStateOf(o, WAL_LIVE), setactivated: (W, o, a) => { if (!!o.on !== !!a[0]) { o.on = a[0] ? 1 : 0; walTell(W, o, 'ontoggle', o.on); } return 0; }, getcurcfgval: (W, o) => +walStateOf(o, WAL_LIVE), leftclick: (W, o) => { if (o.tag) walPress(W, o); return 0; },
  getposition: (W, o) => Math.round(walSlide(o, WAL_LIVE) * 255), setposition: (W, o, a) => { o.val = Math.max(0, Math.min(1, a[0] / 255)); return 0; }, setmode: (W, o, a) => { S.visMode = a[0] === 2 ? 1 : a[0] === 1 ? 0 : 2; LS.set('visMode', S.visMode); return 0; }, getmode: () => [1, 2, 0][S.visMode],
  // timers, menus, lists, maps
  setdelay: (W, o, a) => { o.ms = Math.max(20, +a[0] || 1000); if (o.iv) walTimer(W, o, true); return 0; }, getdelay: (W, o) => o.ms || 0, start: (W, o) => { if (o.tag === 'timer') walTimer(W, o, true); return 0; }, isrunning: (W, o) => !!o.iv, getskipped: () => 0,
  addcommand: (W, o, a) => { if (o.items?.length < 200) o.items.push({ label: String(a[0]), id: a[1], check: !!a[2], disabled: !!a[3] }); return 0; }, addseparator: (W, o) => { o.items?.push('-'); return 0; }, addsubmenu: (W, o, a) => { if (a[0]?.items && o.items?.length < 200) o.items.push({ label: String(a[1]), of: a[0] }); return 0; }, getnumcommands: (W, o) => o.items?.length || 0,
  popatmouse: (W, o) => walMenu(W, o), popatxy: (W, o) => walMenu(W, o),
  additem: (W, o, a) => { if (o.tag === 'list' && o.items.length < 2000) o.items.push(a[0]); return 0; }, enumitem: (W, o, a) => o.items?.[a[0]] ?? 0, getnumitems: (W, o) => o.items?.length || 0, removeall: (W, o) => { if (o.items) o.items = []; return 0; }, removeitem: (W, o, a) => { o.items?.splice(a[0], 1); return 0; }, finditem: (W, o, a) => (o.items ? o.items.indexOf(a[0]) : -1),
  loadmap: (W, o, a) => { const b = walPic(W, a[0]); o.map = b && b.c.getContext('2d').getImageData(0, 0, b.w, b.h); return 0; }, inregion: (W, o, a) => { const m = o.map, x = a[0] | 0, y = a[1] | 0; return m && x >= 0 && y >= 0 && x < m.width && y < m.height && m.data[(y * m.width + x) * 4 + 3] > 0 ? 1 : 0; }, getvalue: (W, o, a) => { const m = o.map, x = a[0] | 0, y = a[1] | 0; return m && x >= 0 && y >= 0 && x < m.width && y < m.height ? m.data[(y * m.width + x) * 4] : 0; },
  // the player
  getvolume: () => Math.round(S.vol * 2.55), setvolume: (W, o, a) => { if (walHand(W)) setVol(a[0] / 2.55); return 0; }, getplayitemlength: () => (S.track ? Math.round(S.dur) : 0), getposition2: () => curPos(), getstatus: () => ({ playing: 1, paused: -1, stopped: 0 })[WAL_LIVE.state()], getplayitemdisplaytitle: () => WAL_LIVE.title(false), getplayitemstring: () => WAL_LIVE.title(false), getplayitemmetadatastring: (W, o, a) => (!S.track ? '' : { title: S.track.name, artist: S.track.artists.map(x => x.name).join(', '), album: S.track.album?.name }[walLow(a[0])] || ''), getsonginfotext: () => WAL_LIVE.info(),
  getleftvumeter: () => Math.round(Math.max(...vis.bars) * 255), getrightvumeter: () => Math.round(Math.max(...vis.bars) * 255), geteqband: (W, o, a) => Math.round((EQS.bands[a[0]] || 0) / 12 * 127), geteqpreamp: () => Math.round(EQS.pre / 12 * 127), geteq: () => +EQS.on, showcurrentlyplayingentry: () => { if (typeof showSongInfo === 'function') showSongInfo(); return 0; }, windowmenu: W => { if (walHand(W) && W.last) mainMenu(W.last); return 0; },
  getplaylistlength: () => S.now?.length || 0, getplaylistindex: () => Math.max(0, S.now?.findIndex(x => x.uri === S.track?.uri) ?? 0),
  // numbers and words
  integertostring: (W, o, a) => String(Math.trunc(+a[0] || 0)), stringtointeger: (W, o, a) => parseInt(a[0], 10) || 0, floattostring: (W, o, a) => (+a[0] || 0).toFixed(Math.max(0, Math.min(10, a[1] | 0))), stringtofloat: (W, o, a) => parseFloat(a[0]) || 0, integertotime: (W, o, a) => fmt(Math.max(0, +a[0] || 0)), integertolongtime: (W, o, a) => fmt(Math.max(0, +a[0] || 0)),
  strlen: (W, o, a) => String(a[0]).length, strleft: (W, o, a) => String(a[0]).slice(0, Math.max(0, a[1])), strright: (W, o, a) => (a[1] > 0 ? String(a[0]).slice(-a[1]) : ''), strmid: (W, o, a) => String(a[0]).substr(a[1], Math.max(0, a[2])), strlower: (W, o, a) => String(a[0]).toLowerCase(), strupper: (W, o, a) => String(a[0]).toUpperCase(), strsearch: (W, o, a) => String(a[0]).toLowerCase().indexOf(String(a[1]).toLowerCase()), gettoken: (W, o, a) => String(a[0]).split(String(a[1]) || '\0')[a[2]] ?? '',
  random: (W, o, a) => Math.floor(Math.random() * Math.max(1, +a[0] || 1)), frac: (W, o, a) => a[0] - Math.trunc(a[0]), sin: (W, o, a) => Math.sin(a[0]), cos: (W, o, a) => Math.cos(a[0]), translate: (W, o, a) => String(a[0] ?? ''), gettimeofday: () => Math.round(performance.now()) | 0,
  // Winamp itself, and what the skin wants kept (numbers and short words, by skin)
  getruntimeversion: () => 5.666, getskinname: W => W.name.replace(/\.\w+$/, ''), isdesktopalphaavailable: () => 1, istransparencyavailable: () => 1, istransparencysafe: () => 1, islayoutanimationsafe: () => 1, isappactive: () => 1, isvideo: () => 0, isvideofullscreen: () => 0, hasvideosupport: () => 0, isminimized: () => 0, iskeydown: () => 0, isloading: () => 0, messagebox: () => 0, debugstring: () => 0,
  getviewportwidth: () => Math.round(innerWidth / walZ()), getviewportheight: () => Math.round(innerHeight / walZ()), getmonitorwidth: () => Math.round(innerWidth / walZ()), getmonitorheight: () => Math.round(innerHeight / walZ()), getviewportleft: () => 0, getviewporttop: () => 0, getmouseposx: W => W.mx || 0, getmouseposy: W => W.my || 0,
  getprivateint: (W, o, a) => { const v = walCfg(W, `${a[0]}/${a[1]}`); return typeof v === 'number' ? v : a[2]; }, setprivateint: (W, o, a) => { walCfg(W, `${a[0]}/${a[1]}`.slice(0, 120), Math.trunc(+a[2] || 0)); return 0; }, getprivatestring: (W, o, a) => { const v = walCfg(W, `${a[0]}/${a[1]}`); return typeof v === 'string' ? v : a[2]; }, setprivatestring: (W, o, a) => { walCfg(W, `${a[0]}/${a[1]}`.slice(0, 120), String(a[2]).slice(0, 200)); return 0; },
  newitem: (W, o, a) => ({ tag: 'cfg', id: String(a[0]), a: Object.create(null), kids: [], W }), getitembyguid: (W, o, a) => WAL_API.newitem(W, o, a), getitem: (W, o, a) => WAL_API.newitem(W, o, a), newattribute: (W, o, a) => ({ tag: 'attr', id: `${o.id}/${a[0]}`, was: String(a[1] ?? ''), a: Object.create(null), kids: [], W }), getattribute: (W, o, a) => WAL_API.newattribute(W, o, [a[0], '']),
  getdata: (W, o) => (o.tag === 'attr' ? String(walCfg(W, o.id) ?? o.was) : ''), setdata: (W, o, a) => { if (o.tag === 'attr') { walCfg(W, o.id, String(a[0]).slice(0, 200)); walTell(W, o, 'ondatachanged'); } return 0; },
  switchtolayout: (W, o, a) => { if (o.win && walHand(W)) walSwitch(W, o.win.cont, a[0]); return 0; },
};
const walTop = o => { while (o?.p) o = o.p; return o; };
const walAim = (o, k, v) => { (o.aim ||= {})[k] = +v || 0; return 0; };
function walShow(W, o, on) { if (o.vis === on || !o.kids) return 0; o.vis = on; walTell(W, o, 'onsetvisible', +on); return 0; }
function walTextW(o) { const f = o.W.fonts.get(walLow(o.a.font)), t = String(walValue(o, WAL_LIVE)), l = f?.bmp && walSpell(o.W, f, t); if (l) return l.w; const [, g] = skinCanvas(1, 1); g.font = `${Math.round(walNum(o.a.fontsize, 11) * .86)}px Arial`; return Math.ceil(g.measureText(t).width); }
// a script's own menu, where the mouse is: it goes on when you have chosen (-1: nothing)
function walMenu(W, o) {
  if (!walHand(W) || !W.last || !o.items?.length) return -1;
  return new Promise(done => {
    let said = false; const end = v => { if (!said) { said = true; done(v); } };
    const items = (m, d) => m.items.map(i => (i === '-' ? '-' : i.of ? { label: i.label, disabled: d > 6, sub: () => items(i.of, d + 1) } : { label: i.label, check: i.check, disabled: i.disabled, fn: () => { W.hand = Date.now(); end(+i.id || 0); } }));
    openMenu(W.last, items(o, 0)); const iv = setInterval(() => { if (!MENU) { clearInterval(iv); setTimeout(() => end(-1), 50); } }, 150);
  });
}

/* ---- Soranix behind it: what is playing, and what the buttons do */
const walLoose = s => String(s || '').replace(/^guid:/i, '').replace(/[{}]/g, '').toLowerCase();
const WAL_GUID = { ml: 'lib', '6b0edf80-c9a5-11d3-9f26-00c04f39ffc6': 'lib', pl: 'pl', '45f3f7c1-a6f3-4ee6-a15e-125e92fc3f8d': 'pl', avs: 'md', vis: 'md', '0000000a-000c-0010-ff7b-01014263450c': 'md', eq: 'eqz', equalizer: 'eqz', thinger: 'wx', video: 'lyr', 'f0816d7b-fffc-4343-80f2-e8199aa15cc3': 'lyr', browser: 'lib' };
const walWinOf = o => WAL_GUID[walLoose(o.a.param)];
const WAL_LIVE = {
  has: () => !!S.track && !S.stopped, state: () => (!S.track || S.stopped ? 'stopped' : S.paused ? 'paused' : 'playing'),
  time: (rest, all) => {
    if (!WAL_LIVE.has()) return all ? '' : '0:00'; if (!rest && !all && S.paused && Math.floor(performance.now() / 500) % 2) return '';
    if (all) return fmt(S.dur); const left = (rest || S.remaining) && S.dur > 0, s = Math.max(0, Math.floor((left ? S.dur - curPos() : curPos()) / 1000)); return `${left ? '-' : ''}${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  },
  title: len => (len ? S.marqBase || '' : String(S.marqBase || '').replace(/ \([\d:]+\)$/, '')), msg: () => (S.msg && performance.now() < S.msgUntil ? S.msg : updateBanner(performance.now()) || ''),
  info: () => { const k = $('#kbps').dataset.txt, z = $('#khz').dataset.txt; return WAL_LIVE.has() && k ? `${k}kbps stereo ${z}khz` : ''; },
  bucket: () => { const o = SKIN.wal?.bucket; return o && o.over2 != null ? tr(WAL_WINS[o.first + o.over2]?.[0] || '') : ''; },
  pos: () => (S.seeking ? S.seekFrac : S.dur ? Math.max(0, Math.min(1, curPos() / S.dur)) : 0), vol: () => S.vol / 100, pan: () => (LS.get('bal', 0) + 100) / 200, eq: i => ((i < 0 ? EQS.pre : EQS.bands[i] ?? 0) + 12) / 24,
  cfg: o => { const c = walLow(o.a.cfgattrib); if (!c) return null; return c.endsWith(';shuffle') ? +!!S.shuffle : c.endsWith(';repeat') ? (S.repeat === 2 ? -1 : S.repeat ? 1 : 0) : +(walCfg(o.W, 'cfg/' + c) || 0); },
  on: o => { const s = walLow(o.a.action); if (s === 'eq_toggle') return EQS.on; if (s === 'eq_auto') return !!EQS.auto; if (s === 'toggle' && o.a.param) { const k = walWinOf(o); return k && winEl(k) ? isShown(k) : false; } return null; },
  shown: k => isShown(k), cover: () => { const u = S.track?.album?.images?.[0]?.url || ''; if (WAL_LIVE.cu !== u) { WAL_LIVE.cu = u; WAL_LIVE.ci = null; if (u) { const i = new Image(); i.onload = () => { WAL_LIVE.ci = i; }; i.src = u; } } return WAL_LIVE.ci; },
  // (the player's own visualizer, in this skin's colours: SKIN.vis)
  vis: (g, o, w, h) => { if (S.visMode === 2) return; const k = Math.max(1, Math.floor(Math.min(w / 72, h / 16))); g.drawImage($('#viscv'), 0, 0, w > 76 * k ? 76 : w / k, 16, 0, h - 16 * k, w > 76 * k ? w : w, 16 * k); },
};
const walSongMenu = e => $('#marquee').dispatchEvent(new MouseEvent('contextmenu', { clientX: e.clientX, clientY: e.clientY }));
function walAct(W, act, o, e) {
  const p = o ? String(o.a.param || '') : ''; act = walLow(act);
  const press = { prev: '#b-prev', previous: '#b-prev', play: '#b-play', pause: '#b-pause', stop: '#b-stop', next: '#b-next', eject: '#b-eject' }[act]; if (press) return $(press).click();
  switch (act) {
    case 'close': return e.box === 'main' ? $('#w-main .tbtn[data-act=close]').click() : showWin(e.box, false);
    case 'minimize': return $('#w-main .tbtn[data-act=minimize]').click();
    case 'toggle': { const k = walWinOf(o); if (k === 'wx') return showWin('wx', !!W.boxes.get('thinger') && !isShown('wx')); if (k) walOpenWin(k); return; }
    case 'eq_toggle': return $('#eq-on').click(); case 'eq_auto': return $('#eq-auto').click();
    case 'menu': return /^preset/i.test(p) ? eqPresetMenu(e.ev) : mainMenu(e.ev); case 'sysmenu': case 'controlmenu': return mainMenu(e.ev);
    case 'cb_prev': case 'cb_next': { const b = W.bucket; if (b) b.first = Math.max(0, Math.min(WAL_WINS.length - (b.show || 1), (b.first || 0) + (act === 'cb_next' ? 1 : -1))); return; }
    case 'switch': return walSwitch(W, walTop(o).win.cont, p); case 'trackinfo': return showSongInfo(); case 'trackmenu': return walSongMenu(e.ev);
    case 'vis_toggle': case 'vis_cfg': case 'vis_menu': return walOpenWin('vz');
  }
}
// a button was clicked (or a script clicks it)
function walPress(W, o, ev) {
  const e = { box: walTop(o)?.win?.box || 'main', ev: ev || W.last };
  const cfg = walLow(o.a.cfgattrib);
  if (cfg.endsWith(';shuffle')) $('#tog-shuf').click(); else if (cfg.endsWith(';repeat')) $('#tog-rep').click();
  else if (cfg) { walCfg(W, 'cfg/' + cfg, walStateOf(o, WAL_LIVE) ? 0 : 1); if (/crossfading$/.test(cfg)) { walCfg(W, 'cfg/' + cfg, 0); showMsg('CROSSFADE: NOT IN SORANIX', 2000); } }
  else if (o.tag === 'togglebutton' && !walWinOf(o)) o.on = o.on ? 0 : 1; else if (o.tag === 'nstatesbutton' && !o.a.action) o.on = ((o.on || 0) + 1) % Math.max(2, walNum(o.a.nstates, 2));
  if (o.a.action && walHand(W)) walAct(W, o.a.action, o, e);
  if (!W.live) return;
  if (o.tag !== 'button') walTell(W, o, 'ontoggle', +!!walStateOf(o, WAL_LIVE)); walTell(W, o, 'onleftclick');
}
function walSlid(W, o, f, end) {
  const s = walLow(o.a.action); f = Math.max(0, Math.min(1, f)); o.hold = f;
  if (s === 'volume') setVol(f * 100); else if (s === 'pan') { let b = Math.round(f * 200 - 100); if (Math.abs(b) < 10) b = 0; setBal(b); }
  else if (s === 'eq_preamp' || s === 'eq_band') { const v = Math.round((f * 24 - 12) * 10) / 10, i = walNum(o.a.param, 1) - 1; if (s === 'eq_preamp') EQS.pre = v; else if (i >= 0 && i < 10) EQS.bands[i] = v; eqChanged(); }
  else if (s === 'seek' && S.track) { S.seeking = !end; S.seekFrac = f; if (!end) showMsg('SEEK TO: ' + fmt(f * S.dur) + '/' + fmt(S.dur)); else if (S.player) { const ms = f * S.dur; S.player.seek(ms); S.pos = ms; S.ts = performance.now(); } }
  else o.val = f;
  walTell(W, o, end ? 'onsetfinalposition' : 'onsetposition', Math.round(f * 255)); if (end) o.hold = null;
}

/* ---- on the screen: the skin's windows in Soranix's (main -> the player, eq -> the equalizer, thinger -> its own small window) */
const WAL_BOX = { main: 'main', eq: 'eqz', thinger: 'wx' };
function walWear(W) {
  if (W.wmz) return wmzWear(W);
  W.live = true; W.boxes = new Map(); W.sys = { tag: 'system', id: '', a: Object.create(null), kids: [], W }; W.set = Math.max(0, W.sets.findIndex(s => s.name === walCfg(W, 'theme'))); W.cuts.clear();
  for (const [cont, box] of Object.entries(WAL_BOX)) { const L = walLayout(W, cont); if (L) walPut(W, L, box); }
  walScripts(W, [...W.boxes.values()].flatMap(b => b.win.scripts).concat(W.scripts.map(s => ({ ...s, group: W.boxes.get('main')?.win.o || null }))));
  document.body.classList.add('modern'); if (W.boxes.has('thinger') && LS.get('shown', {}).wx !== false) { showWin('wx', true); if (!wasMoved('wx')) requestAnimationFrame(walPlace); }   // (closed once: it stays closed until a skin's button opens it)
  walTick(performance.now()); walWake();
}
// the thinger's first place: under the lowest of the two others, as the skin has it
function walPlace() { const w = winEl('wx'), m = isShown('eqz') ? winEl('eqz') : winEl('main'); w.style.left = m.offsetLeft + 'px'; w.style.top = m.offsetTop + m.offsetHeight + 'px'; fitOnScreen(w); reportShape(); }
function walPut(W, L, box) {
  const win = winEl(box), zoom = $('.zoom', win); $('.wal', win)?.remove(); L.box = box; L.o.win = L;
  const cv = document.createElement('canvas'); cv.className = 'wal'; L.cv = cv; L.sig = ''; L.rects = null; zoom.append(cv);
  // (a picture bigger than a player ever was: smaller, so it fits next to other windows)
  L.k = Math.min(1, 480 / L.w, 400 / L.h); win.classList.add('wal-on'); win.style.setProperty('--walw', L.w * L.k + 'px'); win.style.setProperty('--walh', L.h * L.k + 'px');
  W.boxes.set(L.cont, { tag: 'container', id: L.cont, a: Object.create(null), kids: [L.o], win: L, W }); walEach(L.o, o => { if (o.tag === 'componentbucket') W.bucket = o; });
  walMouse(W, L);
}
function walScripts(W, list) {
  const fresh = [];
  for (const s of list) { const f = walFind(W.files, s.node.a.file, s.node.dir), P = walMaki(W.files[f]); if (!P || W.progs.length > 40) continue; P.group = s.group; P.param = s.node.a.param || ''; for (const v of P.vars) if (v.sys) v.v = v.k === P.types.indexOf('640ff5d6') ? W.sys : { tag: 'part', id: '', a: Object.create(null), kids: [], W }; W.progs.push(P); fresh.push(P); }
  for (const P of fresh) for (const b of P.on.onscriptloaded || []) walRun(W, P, b.at, []);
  // (as Winamp does: everything gets its size once)
  for (const P of fresh) for (const b of P.on.onresize || []) { const o = P.vars[b.v].v; if (o?.kids && o.tag !== 'system' && o.W === W) walRun(W, P, b.at, walBox(o)); }
}
// another layout of the same window (its small bar, and back)
function walSwitch(W, cont, which) {
  const b = W.boxes.get(cont), L = walLayout(W, cont, which); if (!b || !L) return false;
  const old = new Set(); walEach(b.win.o, o => old.add(o)); W.progs = W.progs.filter(P => !old.has(P.group));
  walPut(W, L, b.win.box); walScripts(W, L.scripts); walTick(performance.now()); requestAnimationFrame(reportShape); return true;
}
// Winamp's double-click on the title: the skin's own small bar if it has one, or null (then Soranix's own mini bar)
function walShade(w) {
  const W = SKIN.wal; if (W?.wmz) return false; const b = W && [...W.boxes.values()].find(x => winEl(x.win.box) === w), to = b?.win.layouts.find(l => (b.win.o.id === 'shade') !== (l === 'shade'));
  return !!to && b.win.layouts.includes('shade') && !w.matches('.shaded,.minibar') && walSwitch(W, b.win.cont, to);
}
function walStop(W) {
  if (!W.live) return; for (const P of W.progs) for (const b of P.on.onscriptunloading || []) try { walRun(W, P, b.at, []); } catch {}
  W.live = false; for (const t of [...W.timers]) walTimer(W, t, false); W.progs = [];
  for (const b of W.boxes.values()) { const w = winEl(b.win.box); b.win.cv.remove(); w.classList.remove('wal-on', 'wal-cut'); w.style.removeProperty('--walw'); w.style.removeProperty('--walh'); }
  document.body.classList.remove('modern'); winEl('wx').classList.add('hidden'); requestAnimationFrame(reportShape);
}

/* the mouse: what is under it, from the top down. First by what is painted there, then a button's whole box, so thin letters are easy to hit */
const WAL_BTN = new Set(['button', 'togglebutton', 'nstatesbutton', 'slider', 'componentbucket']);
const walSolid = (o, x, y) => { const b = walPic(o.W, o.tag === 'nstatesbutton' ? o.a.image + '0' : o.a.image || o.a.background); if (!b) return !(o.a.image || o.a.background); if (!b.px) b.px = b.c.getContext('2d').getImageData(0, 0, b.w, b.h).data; const [, , w, h] = walBox(o), film = o.tag === 'animatedlayer', side = film && walAcross(o, b, w, h), X = Math.floor(o.tag === 'layer' ? x * b.w / Math.max(1, w) : side ? x + Math.round(o.frame) * w : x % b.w), Y = Math.floor(o.tag === 'layer' ? y * b.h / Math.max(1, h) : film && !side ? y + Math.round(o.frame) * h : y % b.h); return (b.px[(Y * b.w + X) * 4 + 3] || 0) > 8; };
// (a button wins from a plain picture that lies over it; only its empty corners don't)
const walHands = o => { if (o.tag !== 'layer' && o.tag !== 'animatedlayer') return false; const W = o.W; if (o.hn !== W.progs.length) { o.hn = W.progs.length; o.hands = !walIs(o.a.move) && walWants(W, o, 'onleftbuttondown'); } return o.hands; };   // (a script makes it a button)
function walUnder(o, x, y) {
  const a = walHit(o, x, y, true, true); if (a) return (a.tag === 'layer' && !a.a.image && walHit(o, x, y, true, 'slider')) || a;   // (a slider you see wins from a click area you don't)
  const b = walHit(o, x, y, false), c = walHit(o, x, y, true); return b && (!c || b.z > c.z) ? b : c;
}
const walSeen = o => { let a = o.alpha; for (; o; o = o.p) a = o.vis ? Math.min(a, o.alpha) : 0; return a; };
function walHit(o, x, y, exact, press) {
  if (!o.vis || walIs(o.a.ghost) || (o.alpha < 1 && o.tag !== 'slider')) return null;
  const [bx, by, w, h] = walBox(o); x -= bx; y -= by;
  if (o.kids.length) { if (!o.free && (x < 0 || y < 0 || x >= w || y >= h)) return null; for (let i = o.kids.length - 1; i >= 0; i--) { const k = walHit(o.kids[i], x, y, exact, press); if (k) return k; } return null; }
  if (x < 0 || y < 0 || x >= w || y >= h || ['script', 'group', 'vis', 'status', 'hideobject'].includes(o.tag) && o.tag !== 'vis') return null;
  if (press === 'slider' && (o.tag !== 'slider' || walSeen(o) < 1)) return null;
  if (WAL_BTN.has(o.tag) || walHands(o)) return !exact || o.tag === 'slider' || o.tag === 'componentbucket' || walIs(o.a.rectrgn) || walSolid(o, x, y) ? o : null;
  return exact && !press && (o.tag !== 'layer' && o.tag !== 'animatedlayer' || walIs(o.a.rectrgn) || walSolid(o, x, y)) ? o : null;
}
function walMouse(W, L) {
  const cv = L.cv, pos = e => { const r = cv.getBoundingClientRect(), x = (e.clientX - r.left) * L.w / r.width, y = (e.clientY - r.top) * L.h / r.height; W.mx = Math.round(x); W.my = Math.round(y); W.last = e; return [x, y]; };
  const under = (x, y) => walUnder(L.o, x, y), xy = () => [W.mx, W.my]; let hot = null, held = null, grab = 0, menu = 0;
  const along = (o, x, y) => { const [ox, oy] = walAt(o), [, , w, h] = walBox(o), t = walThumb(o) || { w: 0, h: 0 }; return /^v/.test(walLow(o.a.orientation)) ? 1 - (y - oy - t.h / 2) / Math.max(1, h - t.h) : (x - ox - t.w / 2) / Math.max(1, w - t.w); };
  const enter = o => {
    if (o === hot) return; const was = hot; hot = o;
    if (was) { was.hover = false; was.over2 = null; walTell(W, was, 'onleavearea'); } if (o) { o.hover = true; walTell(W, o, 'onenterarea'); }
    const s = o ? o.a.tooltip || (o.tag === 'text' && walLow(o.a.display) === 'time' ? 'Click: elapsed / remaining' : '') : ''; cv.title = s ? tr(s) : ''; cv.style.cursor = o && (WAL_BTN.has(o.tag) || walHands(o)) ? 'pointer' : '';
  };
  const icon = (o, x) => { const i = Math.floor((x - walAt(o)[0] - (walBox(o)[2] - o.show * 34) / 2) / 34); return i >= 0 && i < o.show ? i : null; };
  cv.addEventListener('pointermove', e => {
    const [x, y] = pos(e), o = held || under(x, y);
    if (held) { const [ox, oy] = walAt(held), [, , w, h] = walBox(held); held.over = x >= ox && y >= oy && x < ox + w && y < oy + h; if (held.tag === 'slider') walSlid(W, held, along(held, x, y)); W.hand = Date.now(); } else enter(o);
    if (o?.tag === 'componentbucket') { o.over2 = icon(o, x); cv.title = o.over2 == null ? '' : tr(WAL_WINS[o.first + o.over2][0]); }
    if (o) walTell(W, o, 'onmousemove', ...xy()); walSoon();
  });
  cv.addEventListener('pointerleave', () => { if (!held) { enter(null); walSoon(); } });
  cv.addEventListener('pointerdown', e => {
    if (e.button) return; const [x, y] = pos(e), o = under(x, y); W.hand = Date.now();
    const own = o && (WAL_BTN.has(o.tag) || walHands(o));
    if (o && own) {
      e.preventDefault(); cv.setPointerCapture(e.pointerId); held = o; o.down = true; o.over = true; walTell(W, o, 'onleftbuttondown', ...xy());
      if (o.tag === 'slider') { const f = along(o, x, y), t = walThumb(o), now = walSlide(o, WAL_LIVE); grab = t ? 0 : now - f; walSlid(W, o, f + grab); }
    } else { grab = Date.now(); $('.title', winEl(L.box)).dispatchEvent(new PointerEvent('pointerdown', { clientX: e.clientX, clientY: e.clientY, button: 0, pointerId: e.pointerId })); }
    walSoon();
  });
  const up = e => {
    const o = held; if (!o) return; held = null; const [x, y] = pos(e); W.hand = Date.now(); o.down = false; walTell(W, o, 'onleftbuttonup', ...xy());
    if (o.tag === 'slider') walSlid(W, o, along(o, x, y), true);
    else if (o.over && e.type !== 'pointercancel') { if (o.tag === 'componentbucket') { const i = icon(o, x); if (i != null) walOpenWin(WAL_WINS[o.first + i][1]); } else if (['button', 'togglebutton', 'nstatesbutton'].includes(o.tag)) { menu = Date.now(); walPress(W, o, e); } }
    enter(under(x, y)); walSoon();
  };
  cv.addEventListener('pointerup', up); cv.addEventListener('pointercancel', up);
  cv.addEventListener('click', e => { const o = under(...pos(e)); if (Date.now() - menu < 400) e.stopPropagation(); if (o?.tag === 'text' && walLow(o.a.display) === 'time') $('#timecv').click(); if (o?.tag === 'vis' && !o.a.ghost) $('#viscv').click(); });
  cv.addEventListener('dblclick', e => {
    const o = under(...pos(e)); W.hand = Date.now(); if (o && WAL_BTN.has(o.tag)) return;
    if (o && walTell(W, o, 'onleftbuttondblclk', ...xy()).n) return; if (o?.a.dblclickaction) { const [act, param] = String(o.a.dblclickaction).split(';'); return walAct(W, act, { ...o, a: { ...o.a, param: param ?? o.a.param } }, { box: L.box, ev: e }); }
    if (o?.tag === 'vis') return void $('#viscv').dispatchEvent(new MouseEvent('dblclick')); if (o?.tag === 'text') return walLow(o.a.display) === 'songname' ? showSongInfo() : undefined; if (L.box !== 'wx') toggleShade(winEl(L.box));
  });
  cv.addEventListener('contextmenu', e => {
    e.preventDefault(); e.stopPropagation(); const o = under(...pos(e)); W.hand = Date.now(); if (o) { walTell(W, o, 'onrightbuttondown', ...xy()); if (walTell(W, o, 'onrightbuttonup', ...xy()).done) return; }
    if (MENU) return; if (o?.tag === 'text' && walLow(o.a.display) === 'songname' && S.track) return walSongMenu(e); mainMenu(e);
  });
  cv.addEventListener('wheel', e => { const o = under(...pos(e)); if (o?.tag !== 'slider' || !/^eq_/.test(walLow(o.a.action))) return; e.preventDefault(); e.stopPropagation(); walSlid(W, o, walSlide(o, WAL_LIVE) + (e.deltaY < 0 ? 1 : -1) / 24); o.hold = null; walSoon(); }, { passive: false });
}

/* ---- each look (app.js, frame): what changed is drawn again, and the scripts hear about songs, volume, play and stop */
let walAwake = 0, walNext = 0;
function walSoon() { if (!walNext) walNext = requestAnimationFrame(() => { walNext = 0; walTick(performance.now()); }); }
// while something glides or plays a film: 30 pictures a second, whatever else goes on
function walWake() { if (!walAwake) walAwake = setInterval(() => { if (!SKIN.wal?.live || !walTick(performance.now())) { clearInterval(walAwake); walAwake = 0; } }, 33); }
function walNews(W) {
  const s = WAL_LIVE.state(), was = W.was || (W.was = { s, t: S.marqBase, v: S.vol });
  if (s !== was.s) { const w = was.s; was.s = s; walTell(W, W.sys, s === 'playing' ? (w === 'paused' ? 'onresume' : 'onplay') : s === 'paused' ? 'onpause' : 'onstop'); }
  if (S.marqBase !== was.t) { was.t = S.marqBase; walTell(W, W.sys, 'ontitlechange', WAL_LIVE.title(false)); }
  if (S.vol !== was.v) { was.v = S.vol; walTell(W, W.sys, 'onvolumechanged', Math.round(S.vol * 2.55)); }
}
function walMove(W, o, now) {
  let on = false;
  if (o.go) {
    const g = o.go, f = g.ms ? Math.min(1, (now - g.t0) / g.ms) : 1; for (const k in g.to) { const v = g.from[k] + (g.to[k] - g.from[k]) * f; if (k === 'a') o.alpha = Math.max(0, Math.min(255, v)); else { o.a['relat' + k] = '0'; walGo(o, k, v); } }
    on = true; if (f >= 1) { o.go = null; walTell(W, o, 'ontargetreached'); }
  }
  if (o.tag === 'animatedlayer' && o.run) {
    const n = walFrames(o) - 1, a = o.f0 ?? 0, b = o.f1 ?? n, d = b < a ? -1 : 1, ms = Math.max(20, o.speed); on = n > 0; o.ft ??= now;
    if (now - o.ft >= ms) { const k = Math.floor((now - o.ft) / ms); o.ft += k * ms; o.frame += d * k; if ((o.frame - b) * d > 0) { if (o.again) o.frame = a; else { o.frame = b; o.run = false; } } }
  }
  if (o.roll) { const m = Math.floor(now / 70); if (o.rm !== m) { o.off = ((o.off || 0) + 1) % o.roll; o.rm = m; } }
  return on;
}
function walTick(now) {
  const W = SKIN.wal; if (!W?.live) return false; if (W.wmz) return wmzTick(W, now); let busy = false; walNews(W);
  for (const b of W.boxes.values()) {
    const L = b.win, w = winEl(L.box); if (w.classList.contains('hidden') || w.matches('.shaded,.minibar') || !L.cv.isConnected) continue;
    const sig = [L.k, walZ(), devicePixelRatio, W.set]; let shape = ''; const seen = o => {
      if (walMove(W, o, now)) busy = true; if (!o.vis || o.alpha < 2) { sig.push('-'); shape += '-'; if (!o.go && !o.kids.some(k => k.go)) return; }
      sig.push(o.alpha | 0); if (o.p) { const q = walBox(o); sig.push(q[0], q[1], q[2], q[3]); if (o.tag !== 'text' && o.tag !== 'slider') shape += `${q}|${o.alpha > 100}`; }
      switch (o.tag) {
        case 'text': case 'songticker': sig.push(walValue(o, WAL_LIVE), o.off || 0); break; case 'slider': case 'progressgrid': sig.push(Math.round((o.tag === 'slider' ? walSlide(o, WAL_LIVE) : WAL_LIVE.pos()) * 400), o.down, o.hover); break;
        case 'button': case 'togglebutton': case 'nstatesbutton': sig.push(+walStateOf(o, WAL_LIVE), o.down && o.over, o.hover); break; case 'status': sig.push(WAL_LIVE.state()); break; case 'animatedlayer': sig.push(o.frame, o.a.image); break; case 'layer': sig.push(o.a.image); break;
        case 'vis': sig.push(S.visMode, S.visMode !== 2 && !visIdle ? now : 0); break; case 'eqvis': for (let i = -1; i < 10; i++) sig.push(WAL_LIVE.eq(i)); break; case 'componentbucket': sig.push(o.first, o.over2, ...WAL_WINS.map(x => +isShown(x[1]))); break; case 'albumart': sig.push(!!WAL_LIVE.cover(), WAL_LIVE.cu);
      }
      for (const k of o.kids) seen(k);
    };
    seen(L.o); const key = sig.join('\x01'); if (key === L.sig) continue; L.sig = key;
    const k = Math.max(1, Math.min(4, Math.ceil(L.k * walZ() * devicePixelRatio - .05))), cv = L.cv; if (cv.width !== L.w * k || cv.height !== L.h * k) { cv.width = L.w * k; cv.height = L.h * k; }
    const g = cv.getContext('2d'); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, cv.width, cv.height); g.scale(k, k); g.imageSmoothingEnabled = false; walPaint(g, L.o, WAL_LIVE, true);
    if (shape !== L.shape && (!busy || now - (L.st || 0) > 400)) { L.shape = shape; L.st = now; L.rects = walRects(L); w.classList.toggle('wal-cut', !!L.rects); requestAnimationFrame(reportShape); }
  }
  return busy;
}
// the shape of a window that isn't a rectangle: rows of what is painted, or null
const walRects = L => walShape(L.w, L.h, g => walPaint(g, L.o, { ...WAL_LIVE, vis: () => {} }, true));
function walShape(W, H, paint, all) {
  const L = { w: W, h: H }, [, g] = skinCanvas(W, H); paint(g); const d = g.getImageData(0, 0, W, H).data, out = []; let last = '', area = 0;
  for (let y = 0; y < L.h; y += 2) {
    const runs = [], on = x => d[(y * L.w + x) * 4 + 3] > 16 || (y + 1 < L.h && d[((y + 1) * L.w + x) * 4 + 3] > 16), h = Math.min(2, L.h - y);
    for (let x = 0; x < L.w; x++) if (on(x)) { const s = x; let gap = 0; while (x < L.w && gap < 4) { gap = on(x) ? 0 : gap + 1; x++; } runs.push([s, x - s - gap]); area += (x - s - gap) * h; }
    const key = runs.join('|'); if (key && key === last) for (let i = out.length - runs.length; i < out.length; i++) out[i][3] += h; else for (const [x, w] of runs) out.push([x, y, w, h]); last = key;
  }
  return all ? out : area > L.w * L.h * .985 || !area ? null : out;
}
// the pieces of the screen a window in a modern skin covers (reportShape), or null for a plain one
function walCutRects(el) {
  const L = [...SKIN.wal.boxes?.values() || []].map(b => b.win).find(l => winEl(l.box) === el); if (!L?.rects || el.matches('.shaded,.minibar')) return null;
  const r = L.cv.getBoundingClientRect(), z = r.width / L.w; return L.rects.map(([x, y, w, h]) => { const l = Math.max(0, Math.floor(r.left + x * z)), t = Math.max(0, Math.floor(r.top + y * z)); return { x: l, y: t, width: Math.ceil(r.left + (x + w) * z) - l, height: Math.ceil(r.top + (y + h) * z) - t }; });
}
// the skin's colour themes, for the main menu
const walThemes = () => { const W = SKIN.wal; return W?.live && W.sets.length > 1 ? W.sets.slice(0, 200).map((s, i) => ({ label: s.name || '-', check: i === W.set, fn: () => { walCfg(W, 'theme', s.name); skinApply(SKIN.name).catch(() => {}); } })) : null; };

/* ---- the classic picture set for every other window, made from the skin's own frame, buttons, scrollbars and colours.
   Returns { img (canvases by name), text: { pledit, viscolor }, metal, title }; what the skin doesn't have isn't in it */
function walFrame(W, w, h, tall) {
  const names = tall ? ['wasabi.standardframe.statusbar', 'wasabi.standardframe.nostatusbar'] : ['wasabi.standardframe.nostatusbar', 'wasabi.standardframe.statusbar'], id = names.find(n => W.groups.has(n)); if (!id) return null;
  const root = { tag: 'layout', id: '', a: Object.create(null), p: null, kids: [], vis: true, alpha: 255, lw: w, lh: h, W }, o = walMake(W, { t: 'group', a: { id, x: '0', y: '0', w: '0', h: '0', relatw: '1', relath: '1' }, k: [] }, root, []); if (!o) return null; root.kids.push(o);
  const [c, g] = skinCanvas(w, h); walPaint(g, root, { ...WAL_SAMPLE, plain: true }, true);
  // (its edges have to be there: some skins only name a frame that Winamp has)
  const a = g.getImageData(0, 0, w, h).data, full = (x, y) => a[(y * w + x) * 4 + 3] > 200; if (![[w >> 1, 3], [1, h >> 1], [w - 2, h >> 1], [w >> 1, h - 2]].every(p => full(...p))) return null;
  const t = walGet(o, 'window.titlebar.title'), close = (() => { let b = null; walEach(o, k => { if (walLow(k.a.action) === 'close') b ||= walPic(W, k.a.image); }); return b; })();
  return { c, title: t && walColor(W, t.a.color), close };
}
function walClassic(W, shot) {   // (shot: a picture of the player instead, for a skin without a frame of its own)
  const col = (or, ...ids) => { for (const i of ids) { const c = walColor(W, i); if (c) return c; } return or; }, list = ['wasabi.list.background', 'studio.list.background'], bg = col('rgb(0,0,0)', ...list), hex = c => '#' + skinRgb(c).map(v => v.toString(16).padStart(2, '0')).join('');
  const own = W.colors.size > 5, C = { bg, text: col('rgb(0,255,0)', 'wasabi.list.text', 'pledit.text', 'studio.list.text'), pl: col('', 'pledit.text', 'wasabi.list.text'), cur: col('rgb(255,255,255)', 'pledit.text.current', 'wasabi.list.text.current'), sel: col('rgb(0,0,198)', 'wasabi.list.text.selected.background', 'studio.list.item.selected'), win: col(bg, 'wasabi.window.background'), winText: col('', 'wasabi.window.text', 'wasabi.list.text'), head: col('', 'wasabi.list.column.background', 'studio.list.column.background'), headText: col('', 'wasabi.list.column.text', 'studio.list.column.text'), btn: col('', 'wasabi.button.text'), line: col('', 'wasabi.border.sunken') };
  const out = { img: {}, text: {}, metal: null, title: '' }, L = walLayout(W, 'main'), F = walFrame(W, 300, 180), T = walFrame(W, 300, 180, true) || F;
  let vo = null; for (const c of W.conts.keys()) if (!vo && c === 'main') { const l = L && L.o; if (l) walEach(l, o => { if (o.tag === 'vis') vo ||= o; }); }
  // the metal: the frame's own colour, or the most of the player's picture that isn't nearly black or white
  const most = (cv, x, y, w, h) => { const [, g] = skinCanvas(w, h); g.drawImage(cv, x, y, w, h, 0, 0, w, h); const d = g.getImageData(0, 0, w, h).data, n = {}; for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 200) { const k = `${d[i] >> 4},${d[i + 1] >> 4},${d[i + 2] >> 4}`, m = n[k] ||= [0, 0, 0, 0]; m[0]++; for (let j = 0; j < 3; j++) m[j + 1] += d[i + j]; } return Object.values(n).sort((a, b) => b[0] - a[0]).map(m => [m[0], ...m.slice(1).map(v => Math.round(v / m[0]))]); };
  if (F) out.metal = most(F.c, 60, 1, 180, 12)[0].slice(1);
  else if (L || shot) { let c = shot?.c, g; if (!c) { [c, g] = skinCanvas(L.w, L.h); walPaint(g, L.o, { ...WAL_SAMPLE, vis: () => {}, plain: true }, true); } const all = most(c, 0, 0, c.width, c.height), lum = m => (m[1] * 3 + m[2] * 6 + m[3]) / 10; const m = all.map(x => [x[0] * (lum(x) > 45 && lum(x) < 200 ? 3 : .15) * (1 + (Math.max(...x.slice(1)) - Math.min(...x.slice(1))) / 160), x]).sort((a, b) => b[0] - a[0])[0]?.[1]; if (m) { const up = Math.max(1, 52 / Math.max(1, lum(m))); out.metal = m.slice(1).map(v => Math.min(255, Math.round(v * up))); } }
  // (a frame can be white or black; the pictures that only follow its colour stay readable in something softer)
  const l = out.metal && (out.metal[0] * 3 + out.metal[1] * 6 + out.metal[2]) / 10, k = !out.metal ? 1 : l > 160 ? 160 / l : l < 48 ? 0 : 1, soft = out.metal?.map(v => Math.round(k ? v * k : v + 48 - l));
  const css = c => `rgb(${c})`, metal = css(soft || [90, 90, 100]); out.metal = soft || null;
  if (!own) { const ink = [...W.fonts.values()].find(f => f.bmp && f.key), dark = skinMix(metal, '#000000', .78); Object.assign(C, { bg: dark, win: skinMix(metal, '#000000', .35), text: skinToned(ink ? walInk(W, ink) : metal, dark, 6), sel: skinMix(metal, '#000000', .2) }); C.pl = C.text; C.cur = skinToned(skinMix(C.text, '#ffffff', .6), dark, 7); C.winText = C.text; C.head = metal; C.headText = ''; C.btn = ''; C.line = metal; }
  if (F) {
    out.title = F.title || '';
    const [gen, g] = skinCanvas(194, 87), fr = (cv, sx, sy, w, h, x, y) => g.drawImage(cv, sx, sy, w, h, x, y, w, h); g.fillStyle = C.win; g.fillRect(0, 0, 194, 87);
    for (const y of [0, 21]) { fr(F.c, 0, 0, 25, 20, 0, y); for (const x of [26, 52, 78, 104]) fr(F.c, 60, 0, 25, 20, x, y); fr(F.c, 275, 0, 25, 20, 130, y); if (F.close) g.drawImage(F.close.c, 0, 0, F.close.w, F.close.h, 144, y + 3, 9, 9); }
    const fillH = (sx, n, x, y) => { for (let i = 0; i < n; i += 100) fr(F.c, sx, 166, Math.min(100, n - i), 14, x + i, y); };
    fr(F.c, 0, 166, 60, 14, 0, 42); fillH(60, 65, 60, 42); fillH(60, 65, 0, 57); fr(F.c, 240, 166, 60, 14, 65, 57); fr(F.c, 60, 166, 25, 14, 127, 72); fr(F.c, 0, 80, 11, 29, 127, 42); fr(F.c, 292, 80, 8, 29, 139, 42);
    const open = F.c.getContext('2d').getImageData(0, 0, 300, 180).data; for (const [sx, sy, x, ys] of [[0, 0, 0, [0, 21]], [292, 0, 147, [0, 21]], [0, 172, 0, [48]], [292, 172, 117, [63]]]) for (let i = 0; i < 64; i++) if (open[((sy + (i >> 3)) * 300 + sx + i % 8) * 4 + 3] < 100) for (const y of ys) g.clearRect(x + i % 8, y + (i >> 3), 1, 1);
    if (F.close) g.drawImage(F.close.c, 0, 0, F.close.w, F.close.h, 148, 42, 9, 9); else { g.fillStyle = skinReadable(metal, 3, F.title); for (let i = 1; i < 8; i++) { g.fillRect(148 + i, 42 + i, 1, 1); g.fillRect(156 - i, 42 + i, 1, 1); } }
    out.img.gen = gen;
  }
  const gx = walParts(W, C, metal); if (gx) out.img.genex = gx;
  if (T) out.img.pledit = walPledit(W, T, C, metal);
  // text.bmp: small texts (times, the mini bar) in Soranix's letters and the skin's colours
  const [tx, tg] = skinCanvas(155, 74); tg.fillStyle = C.bg; tg.fillRect(0, 0, 155, 74); const done = new Set(); for (const ch in SKIN_FONT) { const p = SKIN_FONT[ch]; if (PXF[ch.toUpperCase()] && !done.has(p) && done.add(p)) tg.drawImage(walLetters(ch, C.pl || C.text, false)[0], 0, 0, 5, 5, p[0] * 5, p[1] * 6, 5, 5); } out.img.text = tx;
  out.bg = C.bg;
  out.text.pledit = `[Text]\nNormal=${hex(C.pl || C.text)}\nCurrent=${hex(C.cur)}\nNormalBG=${hex(C.bg)}\nSelectedBG=${hex(C.sel)}\nFont=Arial\n`;
  if (vo) out.text.viscolor = walVisColors(vo).map(c => skinRgb(c).join(',')).join('\n');
  return out;
}
// genex.bmp: the colours in its first row, the button in nine pieces, the arrows and thumbs
function walParts(W, C, metal) {
  const [c, g] = skinCanvas(112, 59), dot = (x, v) => { if (v) { g.fillStyle = v; g.fillRect(x, 0, 2, 2); } }, one = (n, x, y, w, h) => { const b = walPic(W, n); if (b) g.drawImage(b.c, 0, 0, b.w, b.h, x, y, w, h); return !!b; };
  const nine = (up, x, y, w, h) => {
    const p = n => walPic(W, `wasabi.button.${up}${n}`), tl = p('top.left'), br = p('bottom.right'), m = p('center') || p('middle'); if (!tl || !br || !m) return false; const l = tl.w, t = tl.h, r = br.w, b = br.h, at = (n, X, Y, Q, H) => { const q = p(n); if (q && Q > 0 && H > 0) g.drawImage(q.c, x + X, y + Y, Q, H); };
    g.fillStyle = metal; g.fillRect(x, y, w, h); g.drawImage(m.c, x + l, y + t, w - l - r, h - t - b); at('top.left', 0, 0, l, t); at('top', l, 0, w - l - r, t); at('top.right', w - r, 0, r, t); at('left', 0, t, l, h - t - b); at('right', w - r, t, r, h - t - b); at('bottom.left', 0, h - b, l, b); at('bottom', l, h - b, w - l - r, b); at('bottom.right', w - r, h - b, r, b); return true;
  };
  const box = (k, down) => { const [x, y, w, h] = SKIN_GX[k], base = k.replace(/d$/, ''); g.drawImage(skinBox(w, h, metal, down, SKIN_ARROWS[k === 'arD' ? 'arD' : base]), x, y); };
  if (!nine('', 0, 0, 47, 15)) box('btn', false); if (!nine('pressed.', 0, 15, 47, 15)) box('btnD', true);
  for (const [k, n] of Object.entries({ arU: 'vertical.left', arD: 'vertical.right', arL: 'horizontal.left', arR: 'horizontal.right', thV: 'vertical.button', thH: 'horizontal.button' })) for (const [d, s] of [['', ''], ['d', '.pressed']]) { const [x, y, w, h] = SKIN_GX[k + d]; if (!one(`studio.scrollbar.${n}${s}`, x, y, w, h)) box(k + d, !!d); }
  [[48, C.bg], [50, C.text], [52, C.win], [54, C.btn || C.text], [56, C.winText || C.text], [58, C.line || C.text], [60, C.sel], [62, C.head || C.bg], [64, C.headText || C.text], [66, C.bg], [68, C.text], [70, C.line || C.text], [72, C.line || C.text], [74, C.line || metal], [76, C.bg]].forEach(([x, v]) => dot(x, v));
  return c;
}
// pledit.bmp: the frame's pieces where Winamp 2 has them, the bottom bar with its five buttons, and the scroll handle
// the Classic playlist's words, once it has another colour: painted again in something you can read (its letters are all one shade)
async function walWords(was, now) {
  const [c, g] = skinCanvas(was.width, was.height), [o, q] = skinCanvas(was.width, was.height); q.drawImage(was, 0, 0); g.drawImage(now, 0, 0);
  const a = q.getImageData(0, 0, was.width, was.height).data, p = g.getImageData(0, 0, was.width, was.height), d = p.data, at = (x, y) => (y * was.width + x) * 4, css = (x, y) => `rgb(${d.slice(at(x, y), at(x, y) + 3).join(',')})`;
  if (was.width < 276 || was.height < 110) return null;
  const word = at(18, 86), face = skinRgb(skinReadable(css(16, 84), 4.5));
  for (const [x, y, w, h] of [[14, 81, 20, 15], [43, 81, 20, 15], [72, 81, 20, 15], [101, 81, 20, 15], [232, 81, 20, 15], [0, 111, was.width, was.height - 111]]) for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) { const k = at(i, j); if (a[k] === a[word] && a[k + 1] === a[word + 1] && a[k + 2] === a[word + 2]) d.set(face, k); }
  for (const [y, top, need] of [[4, 255, 5], [25, 179, 2.8]]) { const ink = skinRgb(skinReadable(css(50, y + 8), need)); for (let j = y; j < y + 8; j++) for (let i = 30; i < 122; i++) { const k = at(i, j), t = Math.min(1, ((a[k] * 3 + a[k + 1] * 6 + a[k + 2]) / 10 - 66) / (top - 66)), b = at(50, y + 8); if (t > .04) for (let n = 0; n < 3; n++) d[k + n] = d[b + n] + (ink[n] - d[b + n]) * t; } }
  g.putImageData(p, 0, 0); const blob = await new Promise(r => c.toBlob(r)); return [await createImageBitmap(blob), URL.createObjectURL(blob)];
}
function walPledit(W, F, C, metal) {
  const [c, g] = skinCanvas(280, 186), f = (sx, sy, w, h, x, y) => g.drawImage(F.c, sx, sy, w, h, x, y, w, h), well = skinMix(metal, '#000000', .75), light = skinMix(metal, '#ffffff', .25), dark = skinMix(metal, '#000000', .5);
  for (const y of [0, 21]) { g.fillStyle = metal; g.fillRect(0, y, 178, 20); f(0, 0, 25, 20, 0, y); for (let x = 26; x < 126; x += 25) f(60, 0, 25, 20, x, y); f(60, 0, 25, 20, 127, y); f(275, 0, 25, 20, 153, y); g.fillStyle = C.win; g.fillRect(25, y + 19, 1, 1); if (F.close) g.drawImage(F.close.c, 0, 0, F.close.w, F.close.h, 153 + 14, y + 3, 9, 9); }
  g.fillStyle = metal; g.fillRect(0, 42, 12, 29); f(0, 80, 6, 29, 0, 42); g.fillStyle = C.bg; g.fillRect(6, 42, 6, 29); g.fillStyle = C.bg; g.fillRect(31, 42, 20, 29); g.fillStyle = skinMix(C.bg, metal, .35); g.fillRect(36, 42, 8, 29); f(294, 80, 6, 29, 45, 42);
  if (F.close) { g.drawImage(F.close.c, 0, 0, F.close.w, F.close.h, 52, 42, 9, 9); } const th = walPic(W, 'studio.scrollbar.vertical.button'), thd = walPic(W, 'studio.scrollbar.vertical.button.pressed') || th; g.drawImage(th ? th.c : skinBox(8, 18, metal, false), 52, 53, 8, 18); g.drawImage(thd ? thd.c : skinBox(8, 18, metal, true), 61, 53, 8, 18);
  // the bottom bar: the frame's metal with its own edge, a piece of button behind each word
  const bar = (x, w, left) => { g.fillStyle = metal; g.fillRect(x, 72, w, 38); g.fillStyle = light; g.fillRect(x, 72, w, 1); for (let i = 0; i < w; i += 100) f(60, 174, Math.min(100, w - i), 6, x + i, 104); if (left) { f(0, 142, 6, 38, x, 72); } else f(294, 142, 6, 38, x + w - 6, 72); };
  bar(0, 125, true); bar(126, 150, false); g.fillStyle = metal; g.fillRect(179, 0, 25, 38); g.fillStyle = light; g.fillRect(179, 0, 25, 1); f(60, 174, 25, 6, 179, 32);
  const gx = walParts(W, C, metal), key = (x, y, t) => {
    // (made like the skin's other buttons, only smaller)
    for (const [sx, sw, dx, dw] of [[0, 4, 0, 4], [4, 39, 4, 14], [43, 4, 18, 4]]) for (const [sy, sh, dy, dh] of [[0, 4, 0, 4], [4, 7, 4, 10], [11, 4, 14, 4]]) g.drawImage(gx, sx, sy, sw, sh, x + dx, y + dy, dw, dh);
    const mid = g.getImageData(x + 4, y + 5, 1, 1).data; g.fillStyle = skinReadable(`rgb(${mid[0]},${mid[1]},${mid[2]})`, 4, C.btn, C.text); const [n, w] = walLetters(t, g.fillStyle, false); g.drawImage(n, x + Math.round((22 - w) / 2), y + 7);
  };
  key(14, 80, 'ADD'); key(43, 80, 'REM'); key(72, 80, 'SEL'); key(101, 80, 'MISC'); key(126 + 150 - 44, 80, 'LIST');
  const hole = (x, y, w, h) => { g.fillStyle = dark; g.fillRect(x - 1, y - 1, w + 2, h + 2); g.fillStyle = light; g.fillRect(x, y, w + 1, h + 1); g.fillStyle = C.bg || well; g.fillRect(x, y, w, h); }; hole(131, 80, 92, 10); hole(189, 95, 34, 8);
  // the title, and the small player buttons, scroll arrows and corner to pull
  const ink = skinReadable(metal, 3.5, C.btn, C.text); g.fillStyle = ink;
  for (const [y, c] of [[0, F.title || ink], [21, skinMix(F.title || ink, metal, .5)]]) { const [n, w] = walLetters('Soranix playlist', c, true); g.drawImage(n, 26 + Math.round((100 - w) / 2), y + 6); }
  const icon = (x, rows) => rows.forEach((r, y) => [...r].forEach((p, i) => { if (p === '#') g.fillRect(x + i, 95 + y, 1, 1); }));
  icon(132, ['#...#', '#..##', '#.###', '####.'.replace('.', '#'), '#.###', '#..##', '#...#']); icon(141, ['#....', '##...', '###..', '####.', '###..', '##...', '#....']); icon(150, ['##.##', '##.##', '##.##', '##.##', '##.##', '##.##', '##.##']);
  icon(160, ['.....', '#####', '#####', '#####', '#####', '#####', '.....']); icon(169, ['#...#', '##..#', '###.#', '#####', '###.#', '##..#', '#...#']); icon(178, ['...#...', '..###..', '.#####.', '#######', '.......', '#######', '.......']);
  for (let i = 0; i < 4; i++) { g.fillRect(265 - i, 74 + i, 1 + i * 2, 1); g.fillRect(265 - i, 83 - i, 1 + i * 2, 1); } for (let i = 0; i < 9; i++) for (let k = i; k < 9; k += 3) g.fillRect(261 + k, 105 - k + i, 1, 1);
  return c;
}
/* the skin in the Skin browser: its player and equalizer where the classic picture has them (cv: skinShotDraw's, twice as big) */
function walShot(W, cv) {
  if (W.wmz) return wmzShot(W, cv);
  const g = cv.getContext('2d'), L = ['main', 'eq'].map(k => walLayout(W, k)).filter(Boolean); g.setTransform(1, 0, 0, 1, 0, 0); g.imageSmoothingEnabled = false;
  const plain = L[0]?.w === 275 && L[0].h === 116 && (!L[1] || (L[1].w === 275 && L[1].h === 116)); let y = 0; g.clearRect(0, 0, cv.width, plain && !L[1] ? 232 : 464);
  const k = plain ? 2 : Math.min(2, 550 / Math.max(...L.map(l => l.w)), 460 / L.reduce((n, l) => n + l.h, 0));
  for (const l of L) { walEach(l.o, o => { if (o.alpha < 2 && o.id !== 'seekerghost' && !walIs(o.a.ghost) && !/equal|^eq\.|volume\.group/.test(o.id)) o.alpha = 255; }); const [t, h] = skinCanvas(Math.ceil(l.w * k), Math.ceil(l.h * k)); h.scale(k, k); walPaint(h, l.o, WAL_SAMPLE, true); g.drawImage(t, Math.round((550 - t.width) / 2), Math.round(y)); y += l.h * k; }
  return cv;
}
const WAL_CSS = `
.wal{display:none} #w-wx .zoom{min-height:20px}
.win.classic.wal-on:not(.shaded):not(.minibar){width:auto}
body.skinned.skinned.skinned .win.classic.wal-on:not(.shaded):not(.minibar) > .zoom{width:var(--walw)!important;height:var(--walh)!important;min-height:0;padding:0;border:0;background:none!important;box-shadow:none;clip-path:none}
.win.classic.wal-on:not(.shaded):not(.minibar) > .zoom > :not(.wal){display:none!important}
.win.classic.wal-on:not(.shaded):not(.minibar) > .zoom > .wal{display:block;width:100%;height:100%;image-rendering:pixelated;touch-action:none}
.win.classic.wal-on:not(.shaded):not(.minibar) > .zoom > .wal.wmz{image-rendering:auto}
html.desktop .win.classic.wal-cut::after{display:none}
`;
