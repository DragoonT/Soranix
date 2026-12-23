/* ---------- Windows Media Player skins (.wmz) ----------
   A .wmz is a ZIP with a .wms file (which windows there are, and what lies where in them), pictures and scripts. This file reads it
   (wmzOpen), builds a window of it (wmzView), draws that on a canvas (wmzPaint) and connects it to Soranix (the player, volume,
   equalizer, playlist, cover). It fills the same places as a modern Winamp skin (SKIN.wal, wal.js): W.wmz says which kind it is.

   Scripts come from strangers: wmz-script.js reads them step by step and they only see the objects made here. Nothing here gives them
   files, the network or the page, and play, stop, volume... only listen to a script while you are clicking on the skin yourself.
   Loaded after wal.js and wmz-script.js, before skin.js. */
const WMZ_MAX = { objs: 4000, side: 4096, w: 1600, h: 1200, timer: 40, side2: 2400 };
const wmzN = (v, d = 0) => { const n = typeof v === 'number' ? v : parseFloat(v); return Number.isFinite(n) ? Math.max(-32768, Math.min(32768, n)) : d; };
const wmzIs = v => v === true || (typeof v === 'number' ? v !== 0 : typeof v === 'string' ? /^\s*(true|yes|-?1)\s*$/i.test(v) : false);
const WMZ_NAMED = { none: '', transparent: '', auto: 'auto' };
const wmzColor = v => { let s = String(v ?? '').trim().toLowerCase(); if (s in WMZ_NAMED) return WMZ_NAMED[s]; if (/^[0-9a-f]{6}$/.test(s)) s = '#' + s; return /^#[0-9a-f]{6}$/.test(s) ? s : /^#[0-9a-f]{1,5}$/.test(s) ? '#' + s.slice(1).padStart(6, '0') : /^[a-z]{3,24}$/.test(s) ? skinRgbHex(s) : ''; };
const skinRgbHex = s => { const g = skinCanvas(1, 1)[1]; g.fillStyle = '#010203'; g.fillStyle = s; return g.fillStyle === '#010203' ? '' : g.fillStyle; };
const wmzRgb = c => [1, 3, 5].map(i => parseInt(c.substr(i, 2), 16));

/* ---- opening: the .wms, the scripts and the pictures it names */
const wmzMoves = b => { let n = 0; for (let i = 13; i < b.length - 7; i++) if (b[i] === 0x21 && b[i + 1] === 0xf9 && b[i + 2] === 4 && !b[i + 7] && ++n > 1) return true; return false; };
async function wmzOpen(files, name = '') {
  // (more than one .wms: the one whose pictures are there)
  const read = f => walXml(walXmlText(files[f])).k.find(n => n.t === 'theme'), known = (n, dir) => n.k.reduce((s, k) => s + known(k, dir), Object.entries(n.a).filter(([k, v]) => /image$/.test(k) && walFind(files, v, dir)).length), folder = f => f.slice(0, f.lastIndexOf('/') + 1);
  const all = Object.keys(files).filter(f => f.endsWith('.wms')); if (!all.length) throw new Error('there is no .wms in it'); let at = all[0], theme = null, best = -1;
  for (const f of all) { const t = read(f), n = t ? known(t, folder(f)) : -1; if (n > best) { best = n; at = f; theme = t; } }
  const views = theme ? theme.k.filter(n => n.t === 'view') : []; if (!views.length) throw new Error('there is no window in it');
  const W = { wmz: true, name, files, dir: at.slice(0, at.lastIndexOf('/') + 1), own: at.replace(/^.*\//, '').replace(/wms$/, 'js'), todo: [], theme, nodes: views, pics: new Map(), cuts: new Map(), moving: new Map(), boxes: new Map(), open: new Map(), conts: new Map(), groups: new Map(), colors: new Map(), fonts: new Map(), bm: new Map(), alias: new Map(), sets: [], media: {}, n: 0, live: false, note: [], E: WAL_LIVE };
  let room = 9e7;   // (pixels, all pictures together)
  const keys = Object.keys(files).filter(f => /\.(png|bmp|jpe?g|gif)$/.test(f));
  for (let i = 0; i < keys.length; i += 24) await Promise.all(keys.slice(i, i + 24).map(async k => {
    let p = null; try { p = await createImageBitmap(new Blob([files[k]])); } catch { p = await walHalf(files[k]); }
    if (!p || p.width > WMZ_MAX.side || p.height > WMZ_MAX.side || (room -= p.width * p.height) < 0) { p?.close?.(); return; } W.pics.set(k, p); if (/\.gif$/.test(k) && typeof ImageDecoder === 'function' && wmzMoves(files[k])) W.moving.set(k, { first: p, data: files[k], pics: [], i: 0 });
  }));
  return W;
}
function wmzClose(W) { wmzStop(W); for (const V of [...W.open.values()]) wmzShut(V); for (const a of W.moving.values()) { a.bad = true; try { a.dec?.close(); } catch {} a.last?.close?.(); } W.moving.clear(); for (const p of W.pics.values()) p.close?.(); W.pics.clear(); W.cuts.clear(); }
// a picture with one colour of it see-through ("auto": the colour of its first corner)
function wmzPic(W, file, clear = '', clear2 = '') {
  if (!file || typeof file !== 'string') return null; const id = file + '\x01' + clear + '\x01' + clear2; if (W.cuts.has(id)) return wmzUsed(W.cuts.get(id));
  const at = /^res:/i.test(file) ? '' : walFind(W.files, file, W.dir), p = at && W.pics.get(at); let out = null;
  if (p) {
    const [c, g] = skinCanvas(p.width, p.height); out = { c, w: p.width, h: p.height }; wmzClear(g, p, clear, clear2);
    const a = W.moving.get(at); if (a) { out.anim = a; a.pics.push({ out, g, clear, clear2 }); if (a.i) wmzClear(g, a.last || p, clear, clear2); }
  }
  W.cuts.set(id, out); return wmzUsed(out);
}
// a button that doesn't name its see-through colour: the usual pink, or else a loud colour in its corner
function wmzButton(d) {
  const loud = d[3] && Math.max(d[0], d[1], d[2]) - Math.min(d[0], d[1], d[2]) > 120, [R, G, B] = d, near = (i, r, g, b) => Math.abs(d[i] - r) < 4 && Math.abs(d[i + 1] - g) < 4 && Math.abs(d[i + 2] - b) < 4; let n = 0;
  if (loud) for (let i = 0; i < d.length; i += 4) if (near(i, R, G, B)) n++;
  const corner = n && n * 4 < d.length * .95; for (let i = 0; i < d.length; i += 4) if (near(i, 255, 0, 255) || (corner && near(i, R, G, B))) d[i + 3] = 0;
}
function wmzClear(g, p, clear, clear2) {
    const c = g.canvas; g.clearRect(0, 0, c.width, c.height); g.drawImage(p, 0, 0);
    for (const k of new Set([clear, clear2])) if (k) {
      const im = g.getImageData(0, 0, c.width, c.height), d = im.data; if (k === 'button') { wmzButton(d); g.putImageData(im, 0, 0); continue; } const [r, gg, b] = k === 'auto' ? d : wmzRgb(k), s = 3;
      for (let i = 0; i < d.length; i += 4) if (Math.abs(d[i] - r) <= s && Math.abs(d[i + 1] - gg) <= s && Math.abs(d[i + 2] - b) <= s) d[i + 3] = 0;
      g.putImageData(im, 0, 0);
    }
}
/* moving pictures (GIF): 90 of 175 skins have them, for a lid that opens or a button that glows. Only the ones on the screen move, one
   frame at a time is kept, and one that comes back starts again */
let wmzOn = null;   // (the window that is being painted: it remembers which moving pictures it shows)
const wmzUsed = b => { if (b?.anim && wmzOn) { const a = b.anim; if (!wmzOn.anims?.has(a) && !wmzOn.next.has(a)) wmzRewind(a); wmzOn.next.add(a); } return b; };
function wmzFrame(a, p) { a.n = (a.n || 0) + 1; for (const x of a.pics) { wmzClear(x.g, p, x.clear, x.clear2); x.out.px = null; } }
function wmzRewind(a) { if (a.i) { a.i = 0; wmzFrame(a, a.first); } a.turn = 0; a.due = 0; a.run = (a.run || 0) + 1; a.done = false; }
async function wmzDecoder(a) { if (a.dec || a.bad) return; try { a.dec = new ImageDecoder({ data: a.data, type: 'image/gif' }); await a.dec.tracks.ready; await a.dec.completed; a.count = a.dec.tracks.selectedTrack.frameCount; a.loops = a.dec.tracks.selectedTrack.repetitionCount; } catch { a.bad = true; } }
async function wmzStep(a, i) { const { image } = await a.dec.decode({ frameIndex: i }); try { a.last?.close?.(); a.last = await createImageBitmap(image); a.i = i; wmzFrame(a, a.last); return Math.max(20, (image.duration || (a.loops === Infinity ? 1e5 : 4e4)) / 1000);   // (an opening film that names no speed: short)
  } finally { image.close(); } }
function wmzMove(V, now) {
  let on = false; for (const a of V.anims || []) {
    if (a.done || a.bad) continue; on = true; if (a.busy || (a.due && now < a.due)) continue; const run = a.run; a.busy = true;
    (async () => {
      await wmzDecoder(a); if (a.bad || a.run !== run) return; let i = a.due ? a.i + 1 : 0; if (i >= a.count) { if (a.count < 2 || a.turn++ >= a.loops) { a.done = true; return; } i = 0; }
      const ms = await wmzStep(a, i); if (a.run !== run) { a.i = a.i || 1; wmzRewind(a); return; } a.due = (a.due && now - a.due < 400 ? a.due : now) + ms; V.dirty = true;
    })().catch(() => { a.bad = true; }).finally(() => { a.busy = false; });
  } return on;
}
// (for a still picture: what a film that plays once ends with)
async function wmzEnd(V) { for (const a of V.anims || []) { await wmzDecoder(a); if (!a.bad && a.loops !== Infinity && a.count > 1) try { await wmzStep(a, a.count - 1); a.done = true; } catch {} } }
const wmzPx = b => (b.px ||= b.c.getContext('2d').getImageData(0, 0, b.w, b.h).data);

/* ---- the things in a window. { tag, id, a: what the .wms says, v: what it is now, kids, p } */
const WMZ_KIND = { playbutton: ['button', 'play'], pausebutton: ['button', 'pause'], stopbutton: ['button', 'stop'], nextbutton: ['button', 'next'], prevbutton: ['button', 'previous'], ffwdbutton: ['button', 'fastforward'], rewbutton: ['button', 'fastreverse'], mutebutton: ['button', 'mute'], returnbutton: ['button', 'return'], shufflebutton: ['button', 'shuffle'], repeatbutton: ['button', 'loop'], imagebutton: ['button', ''], ejectbutton: ['button', 'eject'], minimizebutton: ['button', 'minimize'], closebutton: ['button', 'close'], itemsplaylist: ['playlist', ''], minimizeelement: ['buttonelement', 'minimize'], closeelement: ['buttonelement', 'close'],
  playelement: ['buttonelement', 'play'], pauseelement: ['buttonelement', 'pause'], stopelement: ['buttonelement', 'stop'], nextelement: ['buttonelement', 'next'], prevelement: ['buttonelement', 'previous'], ffwdelement: ['buttonelement', 'fastforward'], rewelement: ['buttonelement', 'fastreverse'], muteelement: ['buttonelement', 'mute'], returnelement: ['buttonelement', 'return'], shuffleelement: ['buttonelement', 'shuffle'], repeatelement: ['buttonelement', 'loop'],
  volumeslider: ['slider', 'volume'], seekslider: ['slider', 'seek'], balanceslider: ['slider', 'balance'], progressbar: ['slider', 'progress'], currentpositiontext: ['text', 'position'], statustext: ['text', 'status'], tracknametext: ['text', 'name'], wmpvideo: ['video', ''], wmpeffects: ['effects', ''], dropdownplaylist: ['text', 'name'] };
const WMZ_BOOL = new Set(['visible', 'enabled', 'down', 'sticky', 'passthrough', 'backgroundtiled', 'tiled', 'slide', 'useforegroundprogress', 'scrolling', 'wordwrap', 'showbackground', 'windowless', 'windowed', 'resizable', 'titlebar', 'radio', 'fullscreen', 'bypass', 'enhancedaudio', 'enable', 'enablesplinetension', 'columnsvisible', 'maintainaspectratio', 'stretchtofit', 'shrinktofit', 'tabstop', 'dropdownvisible']);
const WMZ_NUM = new Set(['left', 'top', 'width', 'height', 'zindex', 'min', 'max', 'value', 'alphablend', 'bordersize', 'fontsize', 'scrollingamount', 'scrollingdelay', 'minwidth', 'minheight', 'maxwidth', 'maxheight', 'timerinterval', 'foregroundprogress']);
const WMZ_TEXT = new Set(['text', 'editbox', 'listbox', 'popup']);
const WMZ_START = { visible: true, enabled: true, down: false, sticky: false, left: 0, top: 0, zindex: 0, alphablend: 255, min: 0, max: 100, bordersize: 0, fontsize: 10, scrollingamount: 6, scrollingdelay: 85, passthrough: false, tabstop: true, direction: 'horizontal', horizontalalignment: 'left', verticalalignment: 'top', uptooltip: '', downtooltip: '', tooltip: '', showbackground: false, foregroundprogress: 0, textwidth: 0, slide: true };
const wmzTypeOf = (o, k, v) => { if (k === 'value' && WMZ_TEXT.has(o.tag)) return v == null ? '' : String(v); if (WMZ_BOOL.has(k)) return wmzIs(v); if (WMZ_NUM.has(k)) return wmzN(v, k === 'alphablend' ? 255 : 0); return v !== null && typeof v === 'object' ? '' : v; };
const wmzEach = (o, f) => { f(o); for (const k of o.kids) wmzEach(k, f); };

function wmzMake(V, node, p) {
  if (++V.n > WMZ_MAX.objs) return null; const kind = WMZ_KIND[node.t], o = { tag: kind ? kind[0] : node.t, does: kind ? kind[1] : '', id: String(node.a.id || ''), a: node.t === 'text' && wmzSpare(node.a) ? Object.assign(Object.create(null), node.a, { visible: 'false' }) : node.a, v: Object.create(null), p, kids: [], V, z: V.n, bind: [], busy: null };
  o.host = new WmsHost(k => wmzGet(o, k), (k, v) => wmzPut(o, k, v), o.id || o.tag); if (o.id && !V.ids.has(o.id.toLowerCase())) V.ids.set(o.id.toLowerCase(), o);
  for (const k of node.k) { const c = wmzMake(V, k, o); if (c) o.kids.push(c); } return o;
}
/* a value: set already, or worked out now from the .wms ("jscript:..." once; "wmpprop:..." is followed all the time) */
// (an on/off value nobody can read, as visible="wmppprop:..." with a letter too many: Media Player leaves such a one as it was)
const wmzOdd = (o, k) => WMZ_BOOL.has(k) && k in WMZ_START && !/^\s*(true|false|yes|no|-?[\d.]*|(jscript|javascript|wmpprop|wmpenabled|wmpdisabled)\s*:[\s\S]*)\s*$/i.test(String(o.a[k]));
/* a text with words but no place, size, colour or anything else is no label: skins keep sentences for their scripts like that ("Insert an
   audio CD..."). Media Player never showed them; drawn, they lay on top of each other in the corner. (What the skin says about it counts) */
const wmzSpare = a => typeof a.value === 'string' && !/^(wmpprop|wmpenabled|wmpdisabled|jscript):/i.test(a.value) && Object.keys(a).every(k => /^(id|value|(up|down)?tooltip|enabled|tabstop)$/.test(k));
function wmzVal(o, k) {
  if (k in o.v) return o.v[k];
  if (k in o.a && !/^on|_onchange$/.test(k)) {
    if (o.busy?.has(k)) return WMZ_START[k]; (o.busy ||= new Set()).add(k);
    try { return (o.v[k] = wmzOdd(o, k) ? WMZ_START[k] : wmzTypeOf(o, k, wmzRaw(o, k))); } finally { o.busy.delete(k); }
  }
  return undefined;
}
function wmzRaw(o, k) {
  const s = String(o.a[k]), m = /^\s*(jscript|javascript|wmpprop|wmpenabled|wmpdisabled)\s*:\s*([\s\S]*)$/i.exec(s); if (!m) return /^\s*res:/i.test(s) ? '' : s;
  const how = m[1].toLowerCase(), src = m[2].trim(); if (how[0] === 'j') return wmzRun(o.V, src, o);
  const b = { k, how, src: src.replace(/;.*$/s, '').trim() }; if (!o.bind.some(x => x.k === k)) o.bind.push(b); return wmzBound(o, b);
}
const wmzBound = (o, b) => {
  if (b.how === 'wmpprop') return wmzRun(o.V, b.src, o); const on = wmzCan(o.V.W, b.src.split('.').pop().toLowerCase()); return b.how === 'wmpenabled' ? on : !on;
};
// what a thing is as wide (high) as when it doesn't say
function wmzPicOf(o, k = '') {
  const W = o.V.W, tc = wmzVal(o, 'transparencycolor'), clear = tc === undefined ? (o.tag === 'button' ? 'button' : '#ff00ff') : wmzColor(tc), clip = wmzColor(wmzVal(o, 'clippingcolor'));
  const file = wmzVal(o, k || (o.tag === 'subview' || o.tag === 'view' || o.tag === 'playlist' ? 'backgroundimage' : 'image')), mask = clip && o.tag !== 'subview' && o.tag !== 'view' && wmzVal(o, 'clippingimage');
  if (!mask) return wmzPic(W, file, clear, clip); const id = 'mask\x01' + [file, mask, clear, clip].join('\x01'); const old = W.cuts.get(id); if (W.cuts.has(id) && !old?.of) return old;   // (cut to the shape of another picture)
  const b = wmzPic(W, file, clear), m = b && wmzPic(W, mask, clip); if (!m) { W.cuts.set(id, b); return b; } if (old && old.n === b.anim?.n) return old; const [c, g] = skinCanvas(b.w, b.h); g.drawImage(b.c, 0, 0); g.globalCompositeOperation = 'destination-in'; g.drawImage(m.c, 0, 0); const out = { c, w: b.w, h: b.h, of: b.anim, n: b.anim?.n }; W.cuts.set(id, out); return out;
}
function wmzSize(o, k) {
  const v = wmzVal(o, k); if (v !== undefined && !(v <= 0 && !(k in o.v && o.set?.has(k)) && !(k in o.a))) return v; const s = k === 'width' ? 'w' : 'h';
  if (o.tag === 'customslider') { const b = wmzPic(o.V.W, wmzVal(o, 'positionimage')); return b ? b[s] : 0; }
  if (o.tag === 'buttonelement') return o.p ? wmzSize(o.p, k) : 0;
  const b = wmzPicOf(o) || (o.tag === 'buttongroup' && wmzPic(o.V.W, wmzVal(o, 'mappingimage'))) || (o.tag === 'slider' && (wmzPicOf(o, 'backgroundimage') || wmzPicOf(o, 'foregroundimage') || wmzPicOf(o, 'thumbimage'))); if (b) return b[s];
  if (o.tag === 'text') return k === 'height' ? Math.ceil(wmzFont(o) * 1.35) : Math.ceil(wmzTextW(o)) + 2;
  if (o.tag === 'button') return 20; if (o.kids.length && (o.tag === 'subview' || o.tag === 'view')) return Math.max(0, ...o.kids.filter(c => WMZ_SEEN.has(c.tag)).map(c => wmzN(wmzVal(c, k === 'width' ? 'left' : 'top')) + wmzSize(c, k)));
  return 0;
}
const WMZ_SEEN = new Set(['subview', 'button', 'buttongroup', 'slider', 'customslider', 'text', 'editbox', 'playlist', 'video', 'effects', 'listbox', 'popup']);
const wmzBox = o => [wmzN(wmzVal(o, 'left')), wmzN(wmzVal(o, 'top')), Math.max(0, wmzSize(o, 'width')), Math.max(0, wmzSize(o, 'height'))];
const wmzAt = o => { let x = 0, y = 0; for (let k = o; k?.p; k = k.p) { x += wmzN(wmzVal(k, 'left')); y += wmzN(wmzVal(k, 'top')); } return [x, y]; };
// some skins hide a part and then show parts inside it: when nothing would be left to see, those are shown (V.loose)
const wmzLoose = o => o.kids.filter(k => k.tag === 'subview' && 'visible' in k.v && wmzVal(k, 'visible') !== false);
const wmzShown = o => { for (; o; o = o.p) if ((wmzVal(o, 'visible') === false && o.p && !(o.V.loose && o.tag === 'subview')) || wmzVal(o, 'alphablend') < 3) return false; return true; };
const wmzOnNow = o => wmzVal(o, 'enabled') !== false && (o.tag !== 'buttonelement' || wmzVal(o.p, 'enabled') !== false);

/* a thing got another size: what stands at its right or bottom moves, what is stretched grows */
function wmzGrow(o, k, d) {
  const al = k === 'width' ? 'horizontalalignment' : 'verticalalignment', pos = k === 'width' ? 'left' : 'top';
  if (d) for (const c of o.kids) { const how = String(wmzVal(c, al) ?? '').toLowerCase(); if (how === 'right' || how === 'bottom') wmzPut(c, pos, wmzN(wmzVal(c, pos)) + d, true); else if (how === 'center') wmzPut(c, pos, wmzN(wmzVal(c, pos)) + d / 2, true); else if (how === 'stretch') wmzPut(c, k, Math.max(0, wmzSize(c, k) + d), true); }
}
/* another value for a thing. The skin hears about it (value_onchange="...") */
function wmzPut(o, k, v, calm) {
  if (o.tag === 'view' && wmzViewSet(o.V, k, v)) return; if (o.tag === 'equalizersettings' && wmzEqSet(o, k, v)) return; if (o.tag === 'effects' && Object.hasOwn(WMZ_FX, k)) return void (k === 'currentpreset' && wmzVisSet(v));
  v = wmzTypeOf(o, k, v); if ((k === 'width' || k === 'height') && v < 0) v = 0;
  const size = k === 'width' || k === 'height', was = size ? wmzSize(o, k) : wmzVal(o, k); (o.set ||= new Set()).add(k); if (o.bind.length) o.bind = o.bind.filter(b => b.k !== k); if (was === v) { o.v[k] = v; return; }
  if (k === 'down' && v && o.p && wmzVal(o.p, 'radio') === true) for (const s of o.p.kids) if (s !== o && wmzVal(s, 'down')) s.v.down = false;
  o.v[k] = v; o.V.dirty = true; if (size) { wmzGrow(o, k, v - was); if (o.tag === 'subview' && !calm) wmzTell(o, 'onresize'); }
  if (o.a[k + '_onchange']) wmzTell(o, k + '_onchange');
}
const wmzRun = (V, src, o, given) => { const r = V.rt.start(src, o?.host || null, given || null); if (r.error && V.W.note.length < 60) V.W.note.push(`${V.id}: ${String(src).slice(0, 60)} -> ${r.error}`); if (r.stopped) V.stops = (V.stops || 0) + 1; return r.v; };
function wmzTell(o, what, given) { const s = o.a[what]; if (!s || o.V.off || o.V.stops > 8) return false; if ((o.told ||= {})[what]) return true; o.told[what] = 1; try { wmzRun(o.V, s, o, given); } finally { o.told[what] = 0; } return true; }

/* ---- what a script can ask of a thing */
const wmzFn = f => new WmsFn((_, a) => f(...a));
const WMZ_METHODS = {
  moveto: o => (x, y, ms) => wmzGlide(o, { left: wmzN(x), top: wmzN(y) }, wmzN(ms), 'onendmove'), slideto: o => (x, y, ms) => wmzGlide(o, { left: wmzN(x), top: wmzN(y) }, wmzN(ms), 'onendmove'),
  movesizeto: o => (x, y, w, h, ms) => wmzGlide(o, { left: wmzN(x), top: wmzN(y), width: wmzN(w), height: wmzN(h) }, wmzN(ms), 'onendmove'),
  alphablendto: o => (a, ms) => wmzGlide(o, { alphablend: Math.max(0, Math.min(255, wmzN(a))) }, wmzN(ms), 'onendalphablend'), setcolumnresizemode: () => () => {}, focus: () => () => {},
};
const WMZ_OWN = {
  effects: { effecttitle: () => () => 'Soranix', presettitle: () => i => String(VZ_STYLES[wmzN(i)]?.[1] ?? ''), effecttype: () => () => 'Bars', next: () => () => wmzVisNext(1), previous: () => () => wmzVisNext(-1), nexteffect: () => () => wmzVisNext(1), previouseffect: () => () => wmzVisNext(-1), nextpreset: () => () => wmzVisNext(1), previouspreset: () => () => wmzVisNext(-1), settings: () => () => wmzHand(() => walOpenWin('vz')) },
  equalizersettings: { presettitle: () => i => String(EQ_PRESETS[wmzN(i)]?.[0] ?? ''), speakername: () => () => 'Normal', reset: () => () => wmzHand(() => { EQS.bands = EQS.bands.map(() => 0); eqChanged(); }), nextpreset: () => () => wmzPreset(1), previouspreset: () => () => wmzPreset(-1), nextspeakertype: () => () => {}, gainlevels: o => i => wmzGet(o, 'gainlevel' + wmzN(i, 1)) },
  videosettings: { reset: () => () => {} }, text: {}, listbox: { appenditem: o => t => { (o.items ||= []).length < 500 && o.items.push(String(t)); }, deleteall: o => () => { o.items = []; }, getitem: o => i => o.items?.[wmzN(i)] ?? '', insertitem: o => (i, t) => { (o.items ||= []).splice(wmzN(i), 0, String(t)); } },
};
WMZ_OWN.popup = { ...WMZ_OWN.listbox, show: () => () => {} };
const WMZ_FX = { currenteffecttitle: () => 'Soranix', currentpresettitle: () => tr(VZ_STYLES[VZ.style][1]), currenteffect: () => 0, currentpreset: () => VZ.style, currenteffecttype: () => 'Bars', currenteffectpresetcount: () => VZ_STYLES.length };
const WMZ_SAID = { videosettings: { brightness: 0, contrast: 0, saturation: 0, hue: 0 }, equalizersettings: { currentspeakername: 'Normal', trubasslevel: 0, wowlevel: 0, crossfade: false, normalization: false, splinetension: 0, enhancedaudio: false, enablesplinetension: false, crossfadewindow: 0 } };
function wmzGet(o, k) {
  const m = Object.hasOwn(WMZ_METHODS, k) ? WMZ_METHODS[k] : WMZ_OWN[o.tag] && Object.hasOwn(WMZ_OWN[o.tag], k) ? WMZ_OWN[o.tag][k] : null; if (m) return wmzFn(m(o));
  if (o.tag === 'view') { const v = wmzViewGet(o.V, k); if (v !== undefined) return v; } if (o.tag === 'equalizersettings') { const v = wmzEqGet(k); if (v !== undefined) return v; }
  if (o.tag === 'effects' && Object.hasOwn(WMZ_FX, k)) return WMZ_FX[k](); if (o.tag === 'playlist' && k === 'itemcount') return o.V.W.E.list().length;
  if (k === 'width' || k === 'height') return wmzSize(o, k); if (k === 'textwidth') return Math.ceil(wmzTextW(o)); if (k === 'id') return o.id; if (k === 'value' && o.tag === 'slider' && !(k in o.v) && !(k in o.a)) return wmzAuto(o);
  const v = wmzVal(o, k); if (v !== undefined) return v; if (WMZ_SAID[o.tag] && Object.hasOwn(WMZ_SAID[o.tag], k)) return WMZ_SAID[o.tag][k];
  if (o.tag === 'listbox' || o.tag === 'popup') { if (k === 'itemcount') return (o.items || []).length; if (k === 'selecteditem') return -1; } return WMZ_START[k];
}
function wmzGlide(o, to, ms, end) {
  const from = {}; for (const k in to) from[k] = k === 'width' || k === 'height' ? wmzSize(o, k) : wmzN(wmzVal(o, k), WMZ_START[k]); (o.glide ||= {})[end] = { from, to, ms: Math.max(0, Math.min(20000, ms)), t0: performance.now(), end }; o.V.gliding = true; if (o.V.W.live) walWake();
}
// play, stop, volume...: only while you are clicking on the skin yourself (and never while its picture is made for the Skin browser)
const wmzHand = f => { const W = SKIN.wal; if (W?.wmz && W.live && W.now && Date.now() - (W.hand || 0) < 900) f(); };

/* ---- the player as Windows Media Player shows it to a script */
const WMZ_CONST = { osundefined: 0, osplaylistchanging: 1, osplaylistlocating: 2, osplaylistconnecting: 3, osplaylistloading: 4, osplaylistopening: 5, osplaylistopennomedia: 6, osplaylistchanged: 7, osmediachanging: 8, osmedialocating: 9, osmediaconnecting: 10, osmedialoading: 11, osmediaopening: 12, osmediaopen: 13, osbegincodecacquisition: 14, osendcodecacquisition: 15, osbeginlicenseacquisition: 16, osendlicenseacquisition: 17, osbeginindividualization: 18, osendindividualization: 19, osmediawaiting: 20, osopeningunknownurl: 21,
  psundefined: 0, psstopped: 1, pspaused: 2, psplaying: 3, psscanforward: 4, psscanreverse: 5, psbuffering: 6, pswaiting: 7, psmediaended: 8, pstransitioning: 9, psready: 10, psreconnecting: 11 };
const wmzCan = (W, what) => { const E = W.E, s = E.state(); return { play: s !== 'playing', pause: s === 'playing', stop: s !== 'stopped', next: true, previous: true, fastforward: s === 'playing', fastreverse: s === 'playing', currentposition: s !== 'stopped', currentitem: true, volume: true, mute: true, balance: true, shuffle: true, loop: true }[what] ?? false; };
const wmzClock = s => { s = Math.max(0, Math.floor(s)); const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, p = n => String(n).padStart(2, '0'); return (h ? p(h) + ':' : '') + p(m) + ':' + p(s % 60); };
const WMZ_LIVE = {
  song: () => (WAL_LIVE.has() ? { name: S.track.name || '', artist: (S.track.artists || []).map(a => a.name).join(', '), album: S.track.album?.name || '', len: (S.dur || 0) / 1000 } : null), at: () => (S.seeking ? S.seekFrac * S.dur : WAL_LIVE.has() ? curPos() : 0) / 1000,
  list: () => { const a = plRows(), cur = S.src === 'pl' && !plUp() ? S.track : null, on = t => !!cur && (t.uri === cur.uri || t.id === cur.id); return { length: a.length, at: i => { const t = a[i]; return t && { name: t.name || '', artist: t.artist || '', len: (t.dur || 0) / 1000, on: on(t) }; }, now: () => (cur ? a.findIndex(on) : -1) }; }, vol: () => S.vol, mute: () => !S.vol, pan: () => LS.get('bal', 0), mode: k => (k === 'shuffle' ? !!S.shuffle : k === 'loop' ? !!S.repeat : false), state: () => WAL_LIVE.state(),
};
const WMZ_SAMPLE = { song: () => ({ name: 'First song', artist: 'Some Artist', album: 'An Album', len: 225 }), at: () => 83, list: () => ({ length: 4, at: i => { const s = [['First song', 225], ['Second song', 252], ['Third song', 178], ['Last one', 320]][i]; return s && { name: s[0], artist: 'Some Artist', len: s[1], on: !i }; }, now: () => 0 }), vol: () => 75, mute: () => false, pan: () => 0, mode: () => false, state: () => 'playing' };
const wmzPress = id => wmzHand(() => $(id).click());
// its minimize button: the mini bar, like the player's own (never back from it: some skins ask more than once)
const wmzSmall = () => { if (!MINI.on) wmzPress('#w-main .tbtn[data-act=minimize]'); };
/* The skin closes the player. Media Player was gone then, but Soranix may only go to the tray. Many skins note "exit" for themselves and close
   when they next look at the note, so once back every click closed the player again: it closes once, and the skin starts afresh */
function wmzLeave(W) { if (W.left) return; W.left = true; W.hand = 0; $('#w-main .tbtn[data-act=close]').click(); setTimeout(() => { if (SKIN.wal === W && W.live) skinApply(W.name).catch(() => {}); }, 700); }
function wmzDo(what) {
  const st = WAL_LIVE.state();
  switch (what) {
    case 'play': return st === 'playing' ? undefined : wmzPress('#b-play'); case 'pause': return st === 'playing' ? wmzPress('#b-pause') : undefined; case 'stop': return wmzPress('#b-stop'); case 'next': return wmzPress('#b-next'); case 'previous': return wmzPress('#b-prev'); case 'eject': return wmzPress('#b-eject'); case 'minimize': return wmzSmall(); case 'close': return wmzHand(() => wmzLeave(SKIN.wal));
    case 'mute': return wmzHand(() => toggleMute()); case 'shuffle': return wmzPress('#tog-shuf'); case 'loop': return wmzPress('#tog-rep'); case 'fastforward': return wmzSeek(WMZ_LIVE.at() + 10); case 'fastreverse': return wmzSeek(WMZ_LIVE.at() - 10); case 'return': return wmzHand(() => walOpenWin('lib'));
  }
}
const wmzSeek = s => wmzHand(() => { if (!S.track || !S.player || !S.dur) return; const ms = Math.max(0, Math.min(S.dur - 500, wmzN(s) * 1000)); S.player.seek(ms); S.pos = ms; S.ts = performance.now(); });
const wmzVisNext = d => wmzHand(() => vzSet(VZ.style + d)), wmzVisSet = v => wmzHand(() => { const n = Math.round(wmzN(v)); if (n >= 0 && n < VZ_STYLES.length && n !== VZ.style) vzSet(n); });
const wmzPreset = d => wmzHand(() => { const n = EQ_PRESETS.length, i = ((SKIN.wal.preset ?? -1) + d + n) % n, p = EQ_PRESETS[i]; SKIN.wal.preset = i; const b = Array.isArray(p) ? p.find(Array.isArray) : p.bands || p.b; if (b?.length >= 10) { EQS.bands = b.slice(0, 10).map(Number); eqChanged(); } });
const wmzEqGet = k => { const m = /^gainlevel(\d+)$/.exec(k); if (m) return Math.round((EQS.bands[m[1] - 1] ?? 0) * 14 / 12 * 10) / 10; if (k === 'bypass') return !EQS.on; if (k === 'enable') return EQS.on; if (k === 'currentpresettitle') { const p = EQ_PRESETS[SKIN.wal?.preset ?? -1]; return p ? String(Array.isArray(p) ? p[0] : p.name || '') : 'Custom'; } if (k === 'currentpreset') return SKIN.wal?.preset ?? 0; if (k === 'presetcount') return EQ_PRESETS.length; };
function wmzEqSet(o, k, v) { const m = /^gainlevel(\d+)$/.exec(k); if (m) { if (m[1] >= 1 && m[1] <= 10) wmzHand(() => { EQS.bands[m[1] - 1] = Math.max(-12, Math.min(12, Math.round(wmzN(v) * 12 / 14 * 10) / 10)); eqChanged(); }); return true; } if (k === 'bypass' || k === 'enable') { wmzHand(() => { if (EQS.on === (k === 'bypass' ? wmzIs(v) : !wmzIs(v))) $('#eq-on').click(); }); return true; } return false; }
function wmzWorld(W) {
  const P = () => W.E, song = () => P().song(), nothing = wmzFn(() => undefined), kit = (get, set) => new WmsHost(k => { const g = Object.hasOwn(get, k) ? get[k] : undefined; return typeof g === 'function' ? g() : g; }, (k, v) => { if (set && Object.hasOwn(set, k)) set[k](v); });
  const info = (t, k) => { k = String(k).toLowerCase().replace(/^wm\//, ''); return !t ? '' : { title: t.name, name: t.name, author: t.artist, artist: t.artist, albumartist: t.artist, displayartist: t.artist, album: t.album || '', albumtitle: t.album || '', duration: t.len, mediatype: 'audio', copyright: '', genre: '' }[k] ?? ''; };
  const media = get => kit({ name: () => get()?.name ?? '', duration: () => get()?.len ?? 0, durationstring: () => wmzClock(get()?.len ?? 0), sourceurl: '', imagesourcewidth: 0, imagesourceheight: 0, attributecount: 0, markercount: 0, getiteminfo: () => wmzFn(k => info(get(), k)), setiteminfo: nothing, getattributename: wmzFn(() => ''), isidentical: wmzFn(() => true), isreadonlyitem: wmzFn(() => true), getiteminfobyatom: wmzFn(() => ''), getmarkername: wmzFn(() => ''), getmarkertime: wmzFn(() => 0) });
  const now = media(song), list = kit({ count: () => P().list().length || (song() ? 1 : 0), name: () => 'Soranix', attributecount: 0, item: () => wmzFn(i => { const n = wmzN(i); return media(() => P().list().at(n) || (n ? null : song())); }), getiteminfo: wmzFn(k => (String(k).toLowerCase() === 'title' ? 'Soranix' : '')), attributename: wmzFn(() => ''), setiteminfo: nothing, clear: nothing, isidentical: wmzFn(() => true) }), empty = kit({ count: 0, name: '', item: nothing, getattributestringcollection: wmzFn(() => empty), getiteminfo: wmzFn(() => '') });
  const act = Object.fromEntries(['play', 'pause', 'stop', 'next', 'previous', 'fastforward', 'fastreverse'].map(k => [k, wmzFn(() => wmzDo(k))])), can = wmzFn(k => wmzCan(W, String(k).toLowerCase()));
  const controls = kit({ ...act, isavailable: can, currentposition: () => P().at(), currentpositionstring: () => wmzClock(P().at()), currentitem: () => now, currentmarker: 0, playitem: nothing, step: nothing }, { currentposition: wmzSeek });
  const settings = kit({ volume: () => P().vol(), mute: () => P().mute(), balance: () => P().pan(), rate: 1, autostart: true, playcount: 1, enableerrordialogs: false, invokeurls: false, baseurl: '', defaultframe: '', isavailable: can, getmode: () => wmzFn(k => P().mode(String(k).toLowerCase())), setmode: wmzFn((k, v) => { k = String(k).toLowerCase(); if (P().mode(k) !== wmzIs(v)) wmzDo(k); }) },
    { volume: v => wmzHand(() => setVol(Math.max(0, Math.min(100, wmzN(v))))), mute: v => { if (P().mute() !== wmzIs(v)) wmzDo('mute'); }, balance: v => wmzHand(() => setBal(Math.max(-100, Math.min(100, Math.round(wmzN(v)))))) });
  const network = kit({ bufferingprogress: 100, downloadprogress: () => (P().state() === 'stopped' ? 0 : 100), bitrate: () => (P().state() === 'playing' ? 320000 : 0), bandwidth: 320000, maxbitrate: 320000, receptionquality: 100, bufferingcount: 0, lostpackets: 0, receivedpackets: 0, recoveredpackets: 0, sourceprotocol: '', framerate: 0, encodedframerate: 0, framesskipped: 0, getproxysettings: wmzFn(() => 0), getproxyname: wmzFn(() => '') });
  const drive = kit({ eject: nothing, playlist: () => empty, drivespecifier: '' }), collection = kit({ count: 0, item: nothing, getall: wmzFn(() => empty), getbyattribute: wmzFn(() => empty), getbyname: wmzFn(() => empty), getmediaatom: wmzFn(() => 0), getbyauthor: wmzFn(() => empty), getbyalbum: wmzFn(() => empty), getbygenre: wmzFn(() => empty), add: nothing, setdeleted: nothing, isdeleted: wmzFn(() => false), newplaylist: wmzFn(() => empty), getbydrivespecifier: nothing });
  const playing = () => ({ stopped: P().song() ? 1 : 10, paused: 2, playing: 3 }[P().state()]);
  const player = kit({ controls, settings, network, currentmedia: () => (song() ? now : null), currentplaylist: () => list, playstate: playing, openstate: () => (song() ? 13 : 0), status: () => { const t = song(), s = P().state(); return s === 'playing' ? `Playing '${t.name}': 320 K bits/second` : s === 'paused' ? 'Paused' : 'Stopped'; }, url: () => (song() ? 'soranix' : ''), fullscreen: false, versioninfo: '11.0.5721.5145', enabled: true, uimode: 'custom', isonline: true, isremote: false, windowlessvideo: false, stretchtofit: false, playerapplication: null,
    cdromcollection: kit({ count: 0, item: wmzFn(() => drive), getbydrivespecifier: wmzFn(() => drive) }), mediacollection: collection, playlistcollection: collection, closedcaption: kit({ samifilename: '', samilang: '', samistyle: '', captioningid: '' }), dvd: kit({ isavailable: wmzFn(() => false), domain: '' }), launchurl: nothing, close: nothing, openplayer: nothing, newplaylist: wmzFn(() => empty), newmedia: wmzFn(() => now), error: kit({ errorcount: 0, clearerrorqueue: nothing, webhelp: nothing, item: nothing }) });
  const kept = new Map(Object.entries({ effecttype: 'Bars', videozoom: 100, videostretchtofit: true, videoshrinktofit: true, contrastmode: false, showeffects: true, showtitles: true })), mediacenter = new WmsHost(k => (k === 'effectpreset' ? VZ.style : kept.get(k)), (k, v) => { if (k === 'effectpreset') return wmzVisSet(v); if (kept.size < 60) kept.set(k, v !== null && typeof v === 'object' ? '' : v); });
  const pref = (k, v) => { if (!W.live) { W.told ||= new Map(); if (v === undefined) return W.told.get(k) ?? '--'; if (W.told.size < 80) W.told.set(k, String(v).slice(0, 300)); return; } const all = LS.get('wmzPrefs', {}), mine = all[W.name] || {}; if (v === undefined) return Object.hasOwn(mine, k) ? mine[k] : '--'; if ((Object.keys(mine).length >= 80 && !Object.hasOwn(mine, k))) return; mine[k] = String(v).slice(0, 300); all[W.name] = mine; LS.set('wmzPrefs', all); };
  const theme = kit({ id: () => String(W.theme.a.id || ''), title: () => String(W.theme.a.title || ''), author: () => String(W.theme.a.author || ''), copyright: '', currentviewid: () => W.base?.id || '', loadpreference: wmzFn(k => pref(String(k).toLowerCase().slice(0, 80))), savepreference: wmzFn((k, v) => { pref(String(k).toLowerCase().slice(0, 80), wmsText(null, v ?? '')); }), openview: wmzFn(id => wmzLater(W, 'open', id)), openviewrelative: wmzFn(id => wmzLater(W, 'open', id)), closeview: wmzFn(id => wmzLater(W, 'close', id)), opendialog: wmzFn(() => { wmzPress('#b-eject'); return ''; }), playsound: nothing, loadstring: wmzFn(() => ''), logstring: nothing, showhelp: nothing, showerrordialog: nothing },
    { currentviewid: v => wmzLater(W, 'go', v) });
  return { player, theme, mediacenter };
}

// many skins leave their visual off until a film has ended. There is never a film here, so they hear that at once
function wmzNoFilm(V) {
  const film = []; let off = 0, on = 0; wmzEach(V.o, o => { if (o.tag === 'effects') wmzVal(o, 'visible') === false ? off++ : on++; else if (o.tag === 'video' && /endvideo|videoend|showvis|\.visible\s*=\s*true/i.test(o.a.onvideoend || '') && !/close|openview|currentview/i.test(o.a.onvideoend)) film.push(o); });
  if (off && !on && film.length) wmzTell(film[0], 'onvideoend');
}
/* ---- a window: made from its <view>, its scripts read, its values worked out */
function wmzView(W, id) {
  const want = String(id ?? '').toLowerCase(), node = W.nodes.find(n => String(n.a.id || '').toLowerCase() === want) || (id == null ? W.nodes[0] : null); if (!node) return null;
  W.world ||= wmzWorld(W); const V = { W, id: String(node.a.id || 'view'), ids: new Map(), n: 0, dirty: true, ev: null, timer: 0, w: 0, h: 0, off: true, stops: 0 };
  const event = new WmsHost(k => { const e = V.ev || {}; return { keycode: e.keyCode || 0, clientx: V.mx || 0, clienty: V.my || 0, x: V.mx || 0, y: V.my || 0, offsetx: V.ox || 0, offsety: V.oy || 0, screenx: e.screenX || 0, screeny: e.screenY || 0, screenwidth: screen.width, screenheight: screen.height, button: 1, shiftkey: !!e.shiftKey, ctrlkey: !!e.ctrlKey, altkey: !!e.altKey, srcelement: V.src?.host ?? null, fromelement: null, toelement: null }[k]; }, () => {});
  V.rt = wmsRuntime(name => { const k = name.toLowerCase(), o = V.ids.get(k); if (o) return o.host; if (k === 'view') return V.o?.host; if (k === 'event') return event; if (Object.hasOwn(W.world, k)) return W.world[k]; return Object.hasOwn(WMZ_CONST, k) ? WMZ_CONST[k] : undefined; });
  V.o = wmzMake(V, node, null); if (!V.o) return null; if (V.o.id) V.ids.set(V.o.id.toLowerCase(), V.o);
  for (const n of W.theme.k) if (n.t === 'player') V.o.kids.push(wmzMake(V, n, V.o)); V.calls = []; wmzEach(V.o, o => { if (o.tag === 'player' || o.tag === 'controls' || o.tag === 'settings' || o.tag === 'network') V.calls.push(o); });
  for (const f of String(node.a.scriptfile || W.own).split(';')) { const k = !/^\s*res:/i.test(f) && walFind(W.files, f.trim(), W.dir); if (k) { const r = V.rt.start(walXmlText(W.files[k]).replace(/^\ufeff/, '')); if (r.error && W.note.length < 60) W.note.push(`${V.id}: ${k} -> ${r.error}`); } }
  V.w = Math.min(WMZ_MAX.w, Math.max(1, Math.round(wmzSize(V.o, 'width')))) || 1; V.h = Math.min(WMZ_MAX.h, Math.max(1, Math.round(wmzSize(V.o, 'height')))) || 1; V.o.v.width = V.w; V.o.v.height = V.h;
  wmzEach(V.o, o => { for (const k in o.a) wmzVal(o, k); }); V.off = false; V.was = wmzNow(W);
  W.open.set(V.id, V); wmzTimer(V); wmzTell(V.o, 'onload'); wmzNoFilm(V); wmzFollow(V); return V;
}
function wmzViewGet(V, k) {
  switch (k) {
    case 'close': return wmzFn(() => wmzHand(() => { if (V === V.W.base || V === V.W.now) wmzLeave(V.W); else wmzLater(V.W, 'close', V.id); })); case 'minimize': return wmzFn(wmzSmall); case 'returntomediacenter': return wmzFn(() => wmzDo('return'));
    case 'size': case 'maximize': case 'restore': case 'focusobject': return wmzFn(() => {}); case 'screenx': case 'screeny': return 0; case 'title': return String(V.o.v.title ?? V.o.a.title ?? ''); case 'theme': return V.W.world.theme; case 'focusobjectid': return ''; case 'maximized': return false;
  }
}
function wmzViewSet(V, k, v) {
  if (k === 'width' || k === 'height') { const s = k === 'width' ? 'w' : 'h', to = Math.max(1, Math.min(WMZ_MAX[s], Math.round(wmzN(v, 1)))), d = to - V[s]; if (!d) return true; V[s] = to; V.o.v[k] = to; V.dirty = true; wmzGrow(V.o, k, d); if (!V.off) wmzTell(V.o, 'onresize'); if (V.L) V.L.shape = ''; return true; }
  if (k === 'timerinterval') { V.o.v[k] = wmzN(v); wmzTimer(V); return true; } return false;
}
function wmzTimer(V) { clearInterval(V.timer); V.timer = 0; const ms = V.o ? wmzN(wmzVal(V.o, 'timerinterval')) : 0; if (V.W.live && ms > 0 && V.o.a.ontimer) V.timer = setInterval(() => { if (V.stops > 8) return clearInterval(V.timer); wmzTell(V.o, 'ontimer'); walSoon(); }, Math.max(WMZ_MAX.timer, ms)); }
function wmzShut(V) { clearInterval(V.timer); V.timer = 0; V.off = true; }
// what the skin follows: values bound with wmpprop, and the player's news
function wmzFollow(V) {
  wmzEach(V.o, o => { for (const b of o.bind) { if (o.hold && b.k === 'value') continue; const v = wmzTypeOf(o, b.k, wmzBound(o, b)); if (v !== o.v[b.k] && v !== undefined) { const was = o.v[b.k]; o.v[b.k] = v; V.dirty = true; if (b.k === 'width' || b.k === 'height') wmzGrow(o, b.k, wmzN(v) - wmzN(was)); if (b.k !== 'value' && o.a[b.k + '_onchange']) wmzTell(o, b.k + '_onchange'); } } });
}
const wmzNow = W => { const t = W.E.song(), s = W.E.state(); return { song: t ? t.name + '\x01' + t.artist : '', state: s, n: W.E.list().length }; };
function wmzNews(V) {
  const n = wmzNow(V.W), was = V.was; if (n.song === was.song && n.state === was.state && n.n === was.n) return; V.was = n; const play = { stopped: n.song ? 1 : 10, paused: 2, playing: 3 }[n.state];
  const all = (names, given) => { for (const o of V.calls) for (const k of names) if (o.a[k]) wmzTell(o, k, given); };
  if (n.song !== was.song) { all(['openstatechange', 'openstate_onchange'], { NewState: n.song ? 13 : 0 }); all(['currentmedia_onchange', 'mediachange', 'currentitemchange', 'url_onchange', 'currentitem_onchange']); }
  if (n.n !== was.n) all(['currentplaylist_onchange', 'currentplaylistchange']); if (n.state !== was.state) all(['playstatechange', 'playstate_onchange'], { NewState: play }); all(['status_onchange'], {}); V.dirty = true;
}

/* ---- drawing */
const wmzFont = o => { const n = wmzN(wmzVal(o, 'fontsize'), 10) || 10; return Math.max(5, Math.min(120, n * 4 / 3)); };
const wmzFace = o => { const s = String(wmzVal(o, 'fontstyle') ?? '').toLowerCase(), f = String(wmzVal(o, 'fontface') ?? wmzVal(o, 'fonttype') ?? 'Arial').replace(/["\\;{}]/g, '').slice(0, 60); return `${/italic/.test(s) ? 'italic ' : ''}${/bold/.test(s) || /bold/i.test(wmzVal(o, 'fontweight') ?? '') ? 'bold ' : ''}${wmzFont(o)}px "${f}", Arial, sans-serif`; };
const wmzWords = o => { if (o.does && !('value' in o.v) && !('value' in o.a)) { const E = o.V.W.E, t = E.song(); return o.does === 'position' ? wmzClock(E.at()) : o.does === 'status' ? { playing: 'Playing', paused: 'Paused', stopped: 'Stopped' }[E.state()] : t ? t.name : ''; } return String(wmzVal(o, 'value') ?? ''); };
const wmzRuler = () => (wmzRuler.g ||= skinCanvas(1, 1)[1]);
const wmzTextW = o => { const g = wmzRuler(); g.font = wmzFace(o); return g.measureText(wmzWords(o).slice(0, 2000)).width; };
function wmzTile(g, b, w, h, tiled) { if (!tiled) return g.drawImage(b.c, 0, 0); g.save(); g.beginPath(); g.rect(0, 0, w, h); g.clip(); if (b.w < 3 && b.h >= h) g.drawImage(b.c, 0, 0, b.w, b.h, 0, 0, w, b.h); else if (b.h < 3 && b.w >= w) g.drawImage(b.c, 0, 0, b.w, b.h, 0, 0, b.w, h); else { const p = g.createPattern(b.c, 'repeat'); g.fillStyle = p; g.fillRect(0, 0, w, h); } g.restore(); }
// which places of a picture belong to one button of a group: those with its colour in the map
function wmzRegion(o) {
  const grp = o.p, c = wmzColor(wmzVal(o, 'mappingcolor')), m = wmzPic(o.V.W, wmzVal(grp, 'mappingimage')); if (!c || !m) return null; const id = 'map\x01' + wmzVal(grp, 'mappingimage') + '\x01' + c, W = o.V.W; if (W.cuts.has(id)) return W.cuts.get(id);
  const d = wmzPx(m), [r, g, b] = wmzRgb(c), [k, q] = skinCanvas(m.w, m.h), im = q.createImageData(m.w, m.h); let n = 0, x0 = m.w, y0 = m.h, x1 = 0, y1 = 0;
  const near = s => { for (let i = 0, p = 0; i < d.length; i += 4, p++) if (Math.abs(d[i] - r) <= s && Math.abs(d[i + 1] - g) <= s && Math.abs(d[i + 2] - b) <= s && d[i + 3]) { im.data[i + 3] = 255; n++; const x = p % m.w, y = Math.floor(p / m.w); x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); } }; near(0); if (!n) near(10);
  q.putImageData(im, 0, 0); const out = n ? { c: k, w: m.w, h: m.h, px: im.data, box: [x0, y0, x1 - x0 + 1, y1 - y0 + 1] } : null; W.cuts.set(id, out); return out;
}
const wmzCutOut = (W, pic, reg, id) => { const key = 'cut\x01' + id, old = W.cuts.get(key); if (old && old.n === pic.anim?.n) return old.c; const [c, g] = old ? [old.c, old.c.getContext('2d')] : skinCanvas(reg.w, reg.h); g.globalCompositeOperation = 'source-over'; g.clearRect(0, 0, reg.w, reg.h); g.drawImage(pic.c, 0, 0); g.globalCompositeOperation = 'destination-in'; g.drawImage(reg.c, 0, 0); W.cuts.set(key, { c, n: pic.anim?.n }); return c; };
const wmzFaceOf = o => { const down = (o.down && o.over) || wmzVal(o, 'down') === true; return !wmzOnNow(o) ? ['disabledimage'] : o.down && o.over ? ['downimage', 'hoverdownimage'] : down ? (o.hover ? ['hoverdownimage', 'downimage'] : ['downimage']) : o.hover ? ['hoverimage'] : []; };
const wmzAuto = o => { const E = o.V.W.E; return o.does === 'volume' ? E.vol() : o.does === 'seek' ? E.at() : o.does === 'balance' ? E.pan() : o.does === 'progress' ? 100 : wmzN(wmzVal(o, 'min')); };
const wmzEnds = o => { const E = o.V.W.E, a = wmzVal(o, 'min'), b = wmzVal(o, 'max'); return [a ?? (o.does === 'balance' ? -100 : 0), b ?? (o.does === 'seek' ? E.song()?.len || 1 : 100)]; };
const wmzFrac = o => { const [a, b] = wmzEnds(o), v = o.hold ? wmzN(o.v.value) : 'value' in o.a || 'value' in o.v ? wmzN(wmzVal(o, 'value')) : wmzN(wmzAuto(o)); return b === a ? 0 : Math.max(0, Math.min(1, (v - a) / (b - a))); };
const wmzUpright = o => /^v/i.test(wmzVal(o, 'direction') ?? '');
function wmzSliderAt(o, w, h) { const b = wmzN(wmzVal(o, 'bordersize')), t = wmzPicOf(o, 'thumbimage'), v = wmzUpright(o), tl = t ? (v ? t.h : t.w) : 0, run = Math.max(0, (v ? h : w) - b * 2 - tl), f = wmzFrac(o); return { b, t, v, tl, run, p: b + run * (v ? 1 - f : f) }; }
function wmzSlider(g, o, w, h) {
  const s = wmzSliderAt(o, w, h), dis = !wmzOnNow(o), bg = (dis && wmzPicOf(o, 'disabledimage')) || wmzPicOf(o, 'backgroundimage'), fg = (o.hover && wmzPicOf(o, 'foregroundhoverimage')) || wmzPicOf(o, 'foregroundimage'), c = wmzColor(wmzVal(o, 'backgroundcolor')), fc = wmzColor(wmzVal(o, 'foregroundcolor')), tiled = wmzVal(o, 'tiled') === true;
  if (c && c !== 'auto') { g.fillStyle = c; g.fillRect(0, 0, w, h); } if (bg) wmzTile(g, bg, w, h, tiled);
  if (fg || (fc && !s.t)) { const part = wmzVal(o, 'useforegroundprogress') === true ? Math.max(0, Math.min(1, wmzN(wmzVal(o, 'foregroundprogress')) / 100)) * (s.v ? h : w) : s.v ? h - s.p - s.tl / 2 : s.p + s.tl / 2; g.save(); g.beginPath(); if (s.v) g.rect(0, h - part, w, part); else g.rect(0, 0, part, h); g.clip(); if (fg) wmzTile(g, fg, w, h, tiled); else { g.fillStyle = fc === 'auto' ? '#808080' : fc; g.fillRect(0, 0, w, h); } g.restore(); }
  const t = (dis && wmzPicOf(o, 'thumbdisabledimage')) || (o.down && wmzPicOf(o, 'thumbdownimage')) || (o.hover && wmzPicOf(o, 'thumbhoverimage')) || s.t; if (t) g.drawImage(t.c, Math.round(s.v ? (w - t.w) / 2 : s.p), Math.round(s.v ? s.p : (h - t.h) / 2));
}
function wmzFilm(o) { const p = wmzPic(o.V.W, wmzVal(o, 'positionimage')), b = (o.down && wmzPicOf(o, 'downimage')) || (o.hover && wmzPicOf(o, 'hoverimage')) || (!wmzOnNow(o) && wmzPicOf(o, 'disabledimage')) || wmzPicOf(o); if (!p || !b) return null; const across = b.w >= p.w * 2 || b.h <= p.h, n = Math.max(1, Math.round(across ? b.w / p.w : b.h / p.h)), i = Math.round(wmzFrac(o) * (n - 1)); return { b, p, n, x: across ? i * p.w : 0, y: across ? 0 : i * p.h }; }
function wmzTextDraw(g, o, w, h) {
  const text = wmzWords(o), bg = wmzColor((o.hover && wmzVal(o, 'hoverbackgroundcolor')) || wmzVal(o, 'backgroundcolor')), size = wmzFont(o), on = wmzOnNow(o), col = wmzColor((!on && wmzVal(o, 'disabledforegroundcolor')) || (o.hover && wmzVal(o, 'hoverforegroundcolor')) || wmzVal(o, 'foregroundcolor')) || '#000000';
  if (bg && bg !== 'auto') { g.fillStyle = bg; g.fillRect(0, 0, w, h); } if (!text) return; g.save(); g.beginPath(); g.rect(0, 0, w, h); g.clip(); g.font = wmzFace(o); g.fillStyle = col === 'auto' ? '#000000' : col; g.textBaseline = 'top'; const how = String(wmzVal(o, 'justification') ?? 'left').toLowerCase(), tw = g.measureText(text).width, y = size * .08;
  if (wmzVal(o, 'wordwrap') === true) { let line = '', Y = y; const put = s => { g.fillText(s, how === 'center' ? (w - g.measureText(s).width) / 2 : how === 'right' ? w - g.measureText(s).width : 0, Y); Y += size * 1.2; }; for (const s of text.slice(0, 3000).split(/\s+/)) { if (line && g.measureText(line + ' ' + s).width > w) { put(line); line = s; if (Y > h) break; } else line += (line ? ' ' : '') + s; } if (line) put(line); }
  else if (tw > w && wmzVal(o, 'scrolling') === true) { const run = tw + 30; o.roll = run; const x = -((o.off || 0) % run); g.fillText(text, x, y); g.fillText(text, x + run, y); }
  else { o.roll = 0; g.fillText(text, tw > w ? 0 : how === 'center' ? (w - tw) / 2 : how === 'right' ? w - tw : 0, y); } if (/underline/i.test(wmzVal(o, 'fontstyle') ?? '')) g.fillRect(0, y + size * 1.02, Math.min(w, tw), 1); g.restore();
}
const wmzRowH = o => Math.round(wmzFont(o) * 1.4);
// (a list that names no text colour: black or white, whichever can be read on what lies behind it)
function wmzInk(o) {
  const [x, y] = wmzAt(o), [, , w, h] = wmzBox(o);
  for (let p = o; p; p = p.p) {
    const b = wmzPicOf(p), c = wmzColor(wmzVal(p, 'backgroundcolor'));
    if (b && !b.anim) { const [a, t] = p === o ? [x, y] : wmzAt(p), d = wmzPx(b), tiled = wmzVal(p, 'backgroundtiled') === true; let s = 0, n = 0; for (let i = 0; i < 25; i++) { let u = Math.floor(x - a + w * (i % 5 + .5) / 5), v = Math.floor(y - t + h * (Math.floor(i / 5) + .5) / 5); if (tiled) { u %= b.w; v %= b.h; } if (u < 0 || v < 0 || u >= b.w || v >= b.h) continue; const q = (v * b.w + u) * 4; if (d[q + 3] > 127) { s += (d[q] * 3 + d[q + 1] * 6 + d[q + 2]) / 10; n++; } } if (n > 8) return s / n > 110 ? '#000000' : '#ffffff'; }
    if (c && c !== 'auto') return skinLight(c) ? '#000000' : '#ffffff';
  }
  return '#ffffff';
}
function wmzListDraw(g, o, w, h) {
  const bg = wmzColor(wmzVal(o, 'backgroundcolor')), col = wmzColor(wmzVal(o, 'foregroundcolor')) || wmzInk(o), pic = wmzPicOf(o), now = wmzColor(wmzVal(o, 'itemplayingcolor')) || col, nowBg = wmzColor(wmzVal(o, 'itemplayingbackgroundcolor'));
  if (bg && bg !== 'auto') { g.fillStyle = bg; g.fillRect(0, 0, w, h); } if (pic) wmzTile(g, pic, w, h, wmzVal(o, 'backgroundtiled') === true); const W = o.V.W, rows = W.E.list(), picked = W.live ? S.plSel : new Set(), pickBg = wmzColor(wmzVal(o, 'itemselectedbackgroundcolor')), pickCol = wmzColor(wmzVal(o, 'itemselectedcolor')), H = wmzRowH(o), room = Math.max(1, Math.floor(h / H)); o.first = Math.max(0, Math.min(rows.length - room, o.first || 0)); if (o.follow !== o.V.was?.song) { o.follow = o.V.was?.song; const i = rows.now(); if (i >= 0 && (i < o.first || i >= o.first + room)) o.first = Math.max(0, Math.min(rows.length - room, i - (room >> 1))); }
  const bar = rows.length > room ? Math.min(9, Math.round(w / 10)) : 0, W0 = w; o.bar = bar && { room, n: Math.max(14, h * room / rows.length), of: rows.length - room }; w -= bar;
  g.save(); g.beginPath(); g.rect(0, 0, W0, h); g.clip(); g.font = wmzFace(o); g.textBaseline = 'middle';
  if (!rows.length && W.live && h >= H) { g.fillStyle = col; g.globalAlpha *= .7; g.fillText(tr(plUp() ? 'Nothing coming up yet.' : 'Playlist is empty.'), 4, H / 2); g.globalAlpha /= .7; }
  for (let i = 0; i <= room && o.first + i < rows.length; i++) { const r = rows.at(o.first + i), y = i * H, pick = picked.has(o.first + i), t = r.len ? wmzClock(r.len) : '', tw = g.measureText(t).width; if (r.on && nowBg && nowBg !== 'auto') { g.fillStyle = nowBg; g.fillRect(0, y, w, H); } if (pick) { const own = pickBg && pickBg !== 'auto', al = g.globalAlpha; g.fillStyle = own ? pickBg : col; if (!own) g.globalAlpha *= .22; g.fillRect(0, y, w, H); g.globalAlpha = al; } g.fillStyle = r.on ? now : (pick && pickBg && pickCol && pickCol !== 'auto' && pickCol) || col; g.fillText(t, w - tw - 6, y + H / 2); g.save(); g.beginPath(); g.rect(0, y, Math.max(0, w - tw - 12), H); g.clip(); g.fillText(`${o.first + i + 1}. ${!r.artist ? r.name : w < 260 ? `${r.name} - ${r.artist}` : `${r.artist} - ${r.name}`}`, 4, y + H / 2); g.restore(); }
  if (bar) { const { n, of } = o.bar, al = g.globalAlpha; g.fillStyle = col; g.globalAlpha = al * .14; g.fillRect(w, 0, bar, h); g.globalAlpha = al * .6; g.fillRect(w + 1, (h - n) * o.first / Math.max(1, of), bar - 2, n); } g.restore();
}
// a film or the bars behind a picture with a hole in it: only the hole shows it, not what is see-through around the picture
function wmzHole(o) {
  if (!o.p || wmzOver(o)) return null; const own = wmzPicOf(o.p); if (own) { const c = wmzVal(o, 'zindex') < 0 ? wmzHoleOf(own) : null; return c && { c, x: 0, y: 0 }; }
  // (the picture can also be a panel next to it, that lies over it)
  const all = wmzOrder(o.p), [x, y, w, h] = wmzBox(o); for (let i = all.indexOf(o) + 1; i < all.length; i++) { const k = all[i]; if (k.tag !== 'subview' || !wmzShown(k) || wmzVal(k, 'backgroundtiled') === true) continue; const b = wmzPicOf(k); if (!b) continue; const [a, t] = wmzBox(k); if (a > x + 1 || t > y + 1 || a + b.w < x + w - 1 || t + b.h < y + h - 1) continue; const c = wmzHoleOf(b); if (c) return { c, x: a, y: t }; }
  return null;
}
function wmzHoleOf(b) {
  if (b.anim) return null; if (b.hole !== undefined) return b.hole;
  const d = wmzPx(b), W = b.w, H = b.h, out = new Uint8Array(W * H), todo = []; const go = (x, y) => { const i = y * W + x; if (x >= 0 && y >= 0 && x < W && y < H && !out[i] && d[i * 4 + 3] < 20) { out[i] = 1; todo.push(i); } };
  for (let x = 0; x < W; x++) { go(x, 0); go(x, H - 1); } for (let y = 0; y < H; y++) { go(0, y); go(W - 1, y); } while (todo.length) { const i = todo.pop(), x = i % W, y = (i - x) / W; go(x + 1, y); go(x - 1, y); go(x, y + 1); go(x, y - 1); }
  let n = 0, holes = 0; for (let i = 0; i < out.length; i++) if (out[i]) n++; else if (d[i * 4 + 3] < 20) holes++; if (!n || !holes) return (b.hole = null);
  const [c, g] = skinCanvas(W, H), im = g.createImageData(W, H); for (let i = 0; i < out.length; i++) if (!out[i]) im.data[i * 4 + 3] = 255; g.putImageData(im, 0, 0); return (b.hole = c);
}
// where Windows Media Player shows its film or its visualization: the look you picked for Soranix's own Visualizer window
function wmzScreen(g, o, w, h) {
  const W = o.V.W, bg = wmzColor(wmzVal(o, 'backgroundcolor')); g.save(); g.beginPath(); g.rect(0, 0, w, h); g.clip(); g.fillStyle = bg && bg !== 'auto' ? bg : '#000000'; g.fillRect(0, 0, w, h); if (wmzShape) return g.restore();
  if (!W.live) { const n = 19, bw = w / n; g.fillStyle = W.tone || '#5ad1ff'; for (let i = 0; i < n; i++) { const v = (4 + 9 * Math.abs(Math.sin(i * 1.7 + 1))) / 16 * h * .8; g.fillRect(i * bw + 1, h - v, Math.max(1, bw - 2), v); } return g.restore(); }   // (a still one for the Skin browser)
  // (as sharp as the screen it goes to, and on the same kind of canvas: moving pictures between two kinds is slow)
  const k = Math.max(1, Math.min(3, Math.round(g.getTransform().a) || 1)), cw = Math.min(2400, Math.ceil(w * k)), ch = Math.min(1800, Math.ceil(h * k)), slow = !!g.getContextAttributes().willReadFrequently; let v = o.vz;
  if (!v || v.slow !== slow) { const c = document.createElement('canvas'); v = o.vz = { slow, c, g: c.getContext('2d', { willReadFrequently: slow }) }; } if (v.c.width !== cw || v.c.height !== ch) { v.c.width = cw; v.c.height = ch; v.key = ''; }
  vzInto(v, v.g, cw, ch, k); g.imageSmoothingEnabled = true; g.drawImage(v.c, 0, 0, cw / k, ch / k); g.restore();
}
// what the skin itself cuts it to (clippingImage), as a round window. (looked up on its own: a moving picture doesn't have to run for this)
function wmzMask(o) {
  const file = wmzVal(o, 'clippingimage'); if (!file) return null; const on = wmzOn; wmzOn = null;
  try { const m = wmzPic(o.V.W, file, wmzColor(wmzVal(o, 'clippingcolor')) || wmzColor(wmzVal(o, 'transparencycolor')) || 'button'); return m && { c: m.c, w: m.w, h: m.h }; } finally { wmzOn = on; }
}
// the visual in the shape the skin gives it
function wmzVisual(g, o, x, y, w, h) {
  if (w < 1 || h < 1 || wmzTwice(o)) return; const hole = wmzHole(o), mask = wmzMask(o); if (!hole && !mask) return wmzScreen(g, o, w, h);
  const W = Math.ceil(w), H = Math.ceil(h); if (!o.sheet || o.sheet[0].width !== W || o.sheet[0].height !== H) o.sheet = skinCanvas(W, H); const [c, q] = o.sheet; q.setTransform(1, 0, 0, 1, 0, 0); q.globalCompositeOperation = 'source-over'; q.globalAlpha = 1; q.clearRect(0, 0, W, H); wmzScreen(q, o, w, h);
  q.globalCompositeOperation = 'destination-in'; if (hole) q.drawImage(hole.c, Math.round(hole.x) - Math.round(x), Math.round(hole.y) - Math.round(y)); if (mask) q.drawImage(mask.c, 0, 0); g.drawImage(c, 0, 0);
}
// a film's window over a visual: there is no film, so the visual under it is the one to see
const wmzTwice = o => { if (o.tag !== 'video') return false; const [x, y] = wmzAt(o), [, , w, h] = wmzBox(o); let n = false; wmzEach(o.V.o, k => { if (n || k.tag !== 'effects' || !wmzShown(k)) return; const [a, b] = wmzAt(k), [, , c, d] = wmzBox(k); n = c > 1 && d > 1 && a < x + w && x < a + c && b < y + h && y < b + d; }); return n; };
const WMZ_SIGN = { play: '\u25b6', pause: '\u275a\u275a', stop: '\u25a0', next: '\u25b6\u2759', previous: '\u2759\u25c0', fastforward: '\u25b6\u25b6', fastreverse: '\u25c0\u25c0', mute: '\u266a', return: '\u25f1', shuffle: '\u21c4', loop: '\u21bb', eject: '\u23cf' };
// a window (or a part of it) cut to a shape: where its clipping picture, or else its background, has the clipping colour there is nothing
function wmzCutter(o) { const c = wmzColor(wmzVal(o, 'clippingcolor')); return c ? wmzPic(o.V.W, wmzVal(o, 'clippingimage') || (wmzVal(o, 'backgroundtiled') === true ? '' : wmzVal(o, 'backgroundimage')), c) : null; }
function wmzInside(g, o, w, h) {
  const kids = wmzOrder(o);
  const c = wmzColor(wmzVal(o, 'backgroundcolor')), b = wmzPicOf(o); if (c && c !== 'auto' && c !== wmzColor(wmzVal(o, 'transparencycolor'))) { g.fillStyle = c; g.fillRect(0, 0, w, h); } const under = k => wmzVal(k, 'zindex') < 0 && !wmzOver(k); for (const k of kids) if (under(k)) wmzPaint(g, k); if (b) wmzTile(g, b, w, h, wmzVal(o, 'backgroundtiled') === true);
  for (const k of kids) if (!under(k)) wmzPaint(g, k);
}
// a part that names no size of its own is as big as its picture, but what hangs over the edge (a drawer) can still be seen
function wmzRoom(o, w, h) {
  const own = k => k in o.a || k in o.v; if (!o.p || o.tag !== 'subview') return [w, h]; const W = !own('width'), H = !own('height'); if (!W && !H) return [w, h];
  for (const k of o.kids) if (k.tag === 'subview' && wmzVal(k, 'visible') !== false) { const [x, y, a, b] = wmzBox(k); if (W) w = Math.max(w, x + a); if (H) h = Math.max(h, y + b); } return [w, h];
}
function wmzPaint(g, o) {
  if (wmzVal(o, 'visible') === false && o.p) { if (o.V.loose && o.tag === 'subview') { const [x, y] = wmzBox(o); g.save(); g.translate(Math.round(x), Math.round(y)); for (const k of wmzLoose(o)) wmzPaint(g, k); g.restore(); } return; } const al = wmzN(wmzVal(o, 'alphablend'), 255); if (al < 3) return; const top = !o.p, [x, y, w, h] = top ? [0, 0, o.V.w, o.V.h] : wmzBox(o); g.save(); g.translate(Math.round(x), Math.round(y)); if (al < 255) g.globalAlpha *= al / 255;
  switch (o.tag) {
    case 'view': case 'subview': {
      if (w <= 0 || h <= 0) break; g.beginPath(); g.rect(0, 0, ...wmzRoom(o, w, h)); g.clip(); const cut = wmzCutter(o); if (!cut) { wmzInside(g, o, w, h); break; }
      const [c, q] = skinCanvas(Math.ceil(w), Math.ceil(h)); wmzInside(q, o, w, h); q.globalCompositeOperation = 'destination-in'; q.globalAlpha = 1;
      const back = o.kids.some(k => WMZ_SEEN.has(k.tag) && wmzVal(k, 'zindex') < 0 && !wmzOver(k) && wmzVal(k, 'visible') !== false) && wmzHoleOf(cut); q.drawImage(back || cut.c, 0, 0); g.drawImage(c, 0, 0); break;   // (a screen behind a hole in the picture stays)
    }
    case 'button': { let b = null; for (const k of wmzFaceOf(o)) b ||= wmzPicOf(o, k); b ||= wmzPicOf(o); if (b) { if (wmzVal(o, 'tiled') === true) wmzTile(g, b, w, h, true); else g.drawImage(b.c, 0, 0); } else if (WMZ_SIGN[o.does] && !('image' in o.a)) { g.fillStyle = '#d8dce4'; g.font = `${Math.round(Math.min(w, h) * .7)}px Arial`; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(WMZ_SIGN[o.does], w / 2, h / 2); } break; }
    case 'buttongroup': { const b = wmzPicOf(o); if (b && wmzVal(o, 'showbackground') === true) g.drawImage(b.c, 0, 0); const tc = wmzVal(o, 'transparencycolor'), clear = tc === undefined ? '#ff00ff' : wmzColor(tc); for (const k of o.kids) { if (k.tag !== 'buttonelement' || wmzVal(k, 'visible') === false) continue; for (const f of [...wmzFaceOf(k), 'image']) { const n = wmzVal(o, f), p = n && wmzPic(o.V.W, n, clear), r = p && wmzRegion(k); if (r) { g.drawImage(wmzCutOut(o.V.W, p, r, n + clear + wmzVal(o, 'mappingimage') + wmzVal(k, 'mappingcolor')), 0, 0); break; } } } break; }
    case 'slider': wmzSlider(g, o, w, h); break; case 'customslider': { const f = wmzFilm(o); if (f) g.drawImage(f.b.c, f.x, f.y, f.p.w, f.p.h, 0, 0, f.p.w, f.p.h); break; }
    case 'text': case 'editbox': wmzTextDraw(g, o, w, h); break; case 'playlist': wmzListDraw(g, o, w, h); break; case 'video': case 'effects': wmzVisual(g, o, x, y, w, h); break;
  }
  g.restore();
}
// (a playlist, and a visual that says so, were windows of their own in Media Player: always over the skin's pictures)
// (and a frame with nothing else in it comes along: some skins have a plain panel over that frame)
const wmzOver = o => o.tag === 'playlist' || (o.tag === 'effects' && (wmzVal(o, 'windowed') === true || wmzBacked(o))) || (o.tag === 'subview' && wmzHolds(o));
// (or that says nothing, and has a plain panel of just its own size over it: that is its back)
const wmzBacked = o => !('windowed' in o.a) && !!o.p && o.p.kids.some(k => k.tag === 'subview' && !k.kids.length && wmzVal(k, 'visible') !== false && 'backgroundimage' in k.a && ['left', 'top', 'width', 'height'].every(s => wmzN(wmzVal(k, s)) === wmzN(wmzVal(o, s))));
const wmzHolds = o => { let n = 0; for (const k of o.kids) if (WMZ_SEEN.has(k.tag)) { if (!wmzOver(k) || wmzVal(k, 'visible') === false) return false; n++; } return n > 0; };
const wmzOrder = o => o.kids.filter(k => WMZ_SEEN.has(k.tag)).sort((a, b) => wmzOver(a) - wmzOver(b) || wmzN(wmzVal(a, 'zindex')) - wmzN(wmzVal(b, 'zindex')) || a.z - b.z);

function wmzDraw(g, V) { wmzOn = V; V.next = new Set(); try { wmzPaint(g, V.o); } finally { wmzOn = null; V.anims = V.next; } }

/* ---- on the screen. A skin can have several windows open at once, also ones that are only there to look after the others and have
   nothing to see: the first with something to see is the player (W.now), the next stands beside it */
function wmzPlaceIn(W, V, box) {
  const win = winEl(box), zoom = $('.zoom', win); $('.wal', win)?.remove(); for (const [k, b] of W.boxes) if (b.win.box === box) { b.win.V.L = null; W.boxes.delete(k); } const cv = document.createElement('canvas'); cv.className = 'wal wmz'; const L = { box, cv, V, x: 0, y: 0, w: 1, h: 1, k: 1, sig: '', rects: null, layouts: [] }; V.L = L; zoom.append(cv); win.classList.add('wal-on'); W.boxes.set(V.id, { win: L }); if (box === 'main') W.now = V; const s = wmzSee(V); wmzFit(V, s.box, true); wmzMouse(W, V); V.dirty = true;
}
// what can be seen of it: its rows (reportShape) and the box around them
let wmzShape = false;   // (only its shape is asked: a visual is a plain box then)
function wmzSee(V) { let r; wmzShape = true; try { r = walShape(V.w, V.h, g => wmzPaint(g, V.o), true); } finally { wmzShape = false; } let x0 = V.w, y0 = V.h, x1 = 0, y1 = 0; for (const [x, y, w, h] of r) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x + w); y1 = Math.max(y1, y + h); } return { rows: r, full: r.length === 1 && r[0][2] === V.w && r[0][3] === V.h, box: x1 > x0 ? [x0, y0, x1 - x0, y1 - y0] : null }; }
/* its place on the screen: only what is painted counts, not the empty room some skins keep around them for a drawer. A drawer that opens
   makes it bigger, and what was there already stays where it is */
function wmzFit(V, box, first) {
  const L = V.L; if (!L || !box) return false; let [x, y, w, h] = box; if (!first) { const x1 = Math.min(V.w, Math.max(x + w, L.x + L.w)), y1 = Math.min(V.h, Math.max(y + h, L.y + L.h)); x = Math.min(x, L.x); y = Math.min(y, L.y); w = x1 - x; h = y1 - y; if (x === L.x && y === L.y && w === L.w && h === L.h) return false; }
  const win = winEl(L.box), dx = x - L.x, dy = y - L.y; Object.assign(L, { x, y, w, h }); if (first) L.k = Math.min(1, 520 / w, 430 / h); else { L.k = Math.min(L.k, 1100 / w, 760 / h); if (dx) win.style.left = win.offsetLeft + dx * L.k * walZ() + 'px'; if (dy) win.style.top = win.offsetTop + dy * L.k * walZ() + 'px'; }
  win.style.setProperty('--walw', L.w * L.k + 'px'); win.style.setProperty('--walh', L.h * L.k + 'px'); V.dirty = true; return true;
}
const wmzLater = (W, what, id) => { if (W.todo.length > 20) return; W.todo.push([what, String(id ?? '').toLowerCase()]); if (W.live && !W.soon) W.soon = setTimeout(() => { W.soon = 0; if (W.live) { wmzQueue(W); walTick(performance.now()); walWake(); } }, 0); };
function wmzQueue(W) {
  const same = id => [...W.open.values()].find(v => v.id.toLowerCase() === id);
  for (let n = 0; W.todo.length && n < 24; n++) {
    const [what, id] = W.todo.shift(), V = same(id);
    if (what === 'open') { if (!V) wmzView(W, id); } else if (what === 'close') { if (V && V !== W.base) wmzGone(W, V); }
    else if (V !== W.base) { const old = W.base; if (!V && !W.nodes.some(k => String(k.a.id || '').toLowerCase() === id)) continue; if (old) { W.base = null; wmzGone(W, old); } W.base = V || wmzView(W, id); }
  }
  if (W.live) wmzArrange(W);
}
function wmzGone(W, V) { wmzTell(V.o, 'onclose'); wmzShut(V); W.open.delete(V.id); if (V.L) { V.L.cv.remove(); W.boxes.delete(V.id); if (V.L.box === 'wx') showWin('wx', false); if (W.now === V) W.now = null; V.L = null; } }
const wmzFull = V => V.w > 8 && V.h > 8 && !!wmzSee(V).box;
// the window with play or pause is the player; the others (playlist, pictures...) open next to it
const wmzPlays = V => { if (V.plays === undefined) { let n = 0; wmzEach(V.o, o => { if (/^(play|pause|stop)$/.test(o.does || '') || (/^button/.test(o.tag) && /controls\s*\.\s*(play|pause|stop)\b/i.test(o.a.onclick || ''))) n = 1; }); V.plays = n; } return V.plays; };
function wmzArrange(W) {
  const free = [...W.open.values()].filter(V => !V.L && (V.dirty || V.seen !== V.w + 'x' + V.h)); for (const V of free) { V.seen = V.w + 'x' + V.h; V.dirty = false; } const face = free.filter(wmzFull).sort((a, b) => wmzPlays(b) - wmzPlays(a));
  for (const V of face) { const old = W.now; if (!old || (wmzPlays(V) && !wmzPlays(old))) { if (old) { old.L = null; old.dirty = true; } wmzPlaceIn(W, V, 'main'); fitOnScreen(winEl('main')); } else { for (const o of [...W.open.values()]) if (o.L?.box === 'wx') wmzGone(W, o); wmzPlaceIn(W, V, 'wx'); showWin('wx', true); requestAnimationFrame(walPlace); } }
}
const wmzFirst = W => { const id = W.theme.a.currentviewid; return (id && !/:/.test(id) && wmzView(W, id)) || wmzView(W, null); };   // (the theme may say which window is the first)
function wmzWear(W) {
  if (W.shot) { for (const V of W.open.values()) wmzShut(V); W.open.clear(); W.todo = []; W.shot = W.base = null; W.world = null; }
  W.E = WMZ_LIVE; W.live = true; W.base = wmzFirst(W); if (!W.base) { W.live = false; throw new Error('its window could not be made'); } wmzQueue(W); document.body.classList.add('modern'); walTick(performance.now()); walWake();
}
function wmzStop(W) {
  if (!W.live) return; for (const V of W.open.values()) wmzTell(V.o, 'onclose'); W.live = false; clearTimeout(W.soon); for (const V of W.open.values()) wmzShut(V); for (const b of ['main', 'wx']) { const w = winEl(b); $('.wal', w)?.remove(); w.classList.remove('wal-on', 'wal-cut'); w.style.removeProperty('--walw'); w.style.removeProperty('--walh'); } W.open.clear(); W.boxes.clear(); W.now = W.base = null; document.body.classList.remove('modern'); winEl('wx').classList.add('hidden'); requestAnimationFrame(reportShape);
}

// (a button that is all see-through lies over a drawn one: all of it can be pressed)
const wmzBlank = b => { if (b.blank === undefined) { const d = wmzPx(b); let n = 0; for (let i = 3; i < d.length; i += 4) if (d[i] > 20) n++; b.blank = n * 50 < b.w * b.h; } return b.blank; };
function wmzHit(o, x, y) {
  if (o.V.loose && o.p && o.tag === 'subview' && wmzVal(o, 'visible') === false) { const [bx, by] = wmzBox(o); for (const k of wmzLoose(o).reverse()) { const r = wmzHit(k, x - Math.round(bx), y - Math.round(by)); if (r) return r; } return null; }
  if ((wmzVal(o, 'visible') === false && o.p) || wmzVal(o, 'alphablend') < 3) return null; const [bx, by, w, h] = o.p ? wmzBox(o) : [0, 0, o.V.w, o.V.h]; x -= Math.round(bx); y -= Math.round(by); const [rw, rh] = wmzRoom(o, w, h); if (x < 0 || y < 0 || x >= rw || y >= rh) return null; const X = Math.floor(x), Y = Math.floor(y), solid = b => { if (!b) return false; if (X >= b.w || Y >= b.h) return false; return wmzPx(b)[(Y * b.w + X) * 4 + 3] > 20; };
  switch (o.tag) {
    case 'view': case 'subview': { for (const k of wmzOrder(o).reverse()) { const r = wmzHit(k, x, y); if (r) return r; } if (wmzVal(o, 'passthrough') === true) return null; const c = wmzColor(wmzVal(o, 'backgroundcolor')), b = wmzPicOf(o); if (x >= w || y >= h) return null; return (c && c !== 'auto') || (b && (wmzVal(o, 'backgroundtiled') === true || solid(b))) || (!b && o.a.onclick) ? o : null; }
    case 'button': { const b = wmzPicOf(o) || wmzPicOf(o, 'hoverimage'); return wmzVal(o, 'passthrough') !== true && (!b || solid(b) || wmzBlank(b) || wmzVal(o, 'tiled') === true) ? o : null; }
    case 'buttongroup': { for (const k of o.kids) if (k.tag === 'buttonelement') { const r = wmzVal(k, 'visible') !== false && wmzRegion(k); if (r && solid(r)) return k; } return solid(wmzPicOf(o)) ? o : null; }
    case 'slider': return wmzVal(o, 'passthrough') === true ? null : o; case 'customslider': { const v = wmzPlace(o, X, Y); return v == null ? null : o; }
    case 'text': return wmzVal(o, 'passthrough') !== true && (o.a.onclick || o.a.ondblclick || o.a.onmousedown || o.a.hoverforegroundcolor) ? o : null; case 'playlist': case 'video': case 'effects': return o;
  } return null;
}
const wmzPlace = (o, X, Y) => { const p = wmzPic(o.V.W, wmzVal(o, 'positionimage')); if (!p || X < 0 || Y < 0 || X >= p.w || Y >= p.h) return null; const d = wmzPx(p), i = (Y * p.w + X) * 4; return d[i + 3] && Math.abs(d[i] - d[i + 1]) < 6 && Math.abs(d[i] - d[i + 2]) < 6 ? d[i] / 255 : null; };
const WMZ_PRESS = new Set(['button', 'buttonelement']);
function wmzMouse(W, V) {
  const L = V.L, cv = L.cv, pos = e => { const r = cv.getBoundingClientRect(); V.mx = Math.round(L.x + (e.clientX - r.left) * L.w / r.width); V.my = Math.round(L.y + (e.clientY - r.top) * L.h / r.height); V.ev = e; return [V.mx, V.my]; }, under = () => wmzHit(V.o, V.mx, V.my); let hot = null, held = null, menu = 0, tap = null, tapT = 0, roll = null;
  const say = (o, what) => { V.src = o; if (o) { const [x, y] = wmzAt(o); V.ox = V.mx - x; V.oy = V.my - y; } return !!o && wmzTell(o, what); }, live = o => o && (WMZ_PRESS.has(o.tag) || o.tag === 'slider' || o.tag === 'customslider' || (o.tag === 'text' && (o.a.onclick || o.a.onmousedown)) || ((o.tag === 'subview' || o.tag === 'view') && !!o.a.onclick));
  const enter = o => { if (o === hot) return; const was = hot; hot = o; if (was) { was.hover = false; say(was, 'onmouseout'); } if (o) { o.hover = true; say(o, 'onmouseover'); } V.dirty = true; tip(o); }, tip = o => { const t = o && String((wmzVal(o, 'down') === true && wmzVal(o, 'downtooltip')) || wmzVal(o, 'uptooltip') || wmzVal(o, 'tooltip') || ''); cv.title = t || ''; cv.style.cursor = live(o) && wmzOnNow(o) ? 'pointer' : ''; };
  const slide = (o, end) => {
    const [ox, oy] = wmzAt(o), [, , w, h] = wmzBox(o), [a, b] = wmzEnds(o); let f; if (o.tag === 'customslider') { f = wmzPlace(o, Math.floor(V.mx - ox), Math.floor(V.my - oy)); if (f == null) { if (!end) return; f = wmzFrac(o); } } else { const s = wmzSliderAt(o, w, h), at = (s.v ? V.my - oy : V.mx - ox) - s.b - s.tl / 2; f = Math.max(0, Math.min(1, s.run ? at / s.run : 0)); if (s.v) f = 1 - f; }
    const v = a + (b - a) * f; o.hold = true; const was = o.v.value; o.v.value = v; V.dirty = true; if (v !== was) { say(o, 'value_onchange'); say(o, 'onpositionchange'); }
    if (o.does === 'volume') wmzHand(() => setVol(Math.max(0, Math.min(100, v)))); else if (o.does === 'balance') wmzHand(() => setBal(Math.round(v))); else if (o.does === 'seek' && end) wmzSeek(v);
    else if (end && /currentposition/i.test(o.a.value || '') && !/currentposition\s*=/i.test([o.a.value_onchange, o.a.onmouseup, o.a.ondragend, o.a.onpositionchange, o.a.onclick].join(' ')) && !o.a.ondragend && !o.a.onmouseup && !o.a.value_onchange) wmzSeek(v); if (end) { o.hold = false; if (o.does) delete o.v.value; }
  };
  const row = o => (o.first || 0) + Math.floor((V.my - wmzAt(o)[1]) / wmzRowH(o)), pick = i => { S.plSel = new Set([i]); S.plAnchor = i; renderPL(false); V.dirty = true; };
  const rolls = () => { const { o, y, at } = roll, b = o.bar, h = wmzBox(o)[3]; if (b) { o.first = Math.round(Math.max(0, Math.min(b.of, at + (V.my - y) * b.of / Math.max(1, h - b.n)))); V.dirty = true; } };
  cv.addEventListener('pointermove', e => { pos(e); if (roll) { rolls(); return walSoon(); } if (held) { W.hand = Date.now(); const [ox, oy] = wmzAt(held), [, , w, h] = wmzBox(held); held.over = held.tag === 'buttonelement' ? under() === held : V.mx >= ox && V.my >= oy && V.mx < ox + w && V.my < oy + h; if (held.tag === 'slider' || held.tag === 'customslider') slide(held); V.dirty = true; } else enter(under()); if (hot) say(hot, 'onmousemove'); walSoon(); });
  cv.addEventListener('pointerleave', () => { if (!held) { enter(null); walSoon(); } });
  cv.addEventListener('pointerdown', e => {
    if (e.button) return; pos(e); const o = under(); W.hand = Date.now(); enter(o); if (o && !wmzOnNow(o)) return void e.preventDefault();
    if (live(o)) { e.preventDefault(); cv.setPointerCapture(e.pointerId); held = o; o.down = o.over = true; V.dirty = true; say(o, 'onmousedown'); if (o.tag === 'slider' || o.tag === 'customslider') { say(o, 'ondragbegin'); slide(o); } }
    else if (o?.tag === 'playlist') {
      e.preventDefault(); const [ox, oy] = wmzAt(o), [, , w, h] = wmzBox(o), b = o.bar;
      if (b && V.mx - ox >= w - 12) { const top = (h - b.n) * (o.first || 0) / Math.max(1, b.of), y = V.my - oy; if (y < top || y > top + b.n) o.first = Math.round(Math.max(0, Math.min(b.of, (y - b.n / 2) * b.of / Math.max(1, h - b.n)))); roll = { o, y: V.my, at: o.first || 0 }; cv.setPointerCapture(e.pointerId); V.dirty = true; }
      else { const i = row(o); if (i < plRows().length) pick(i); }
    }
    else { tap = o && /^(effects|video)$/.test(o.tag) ? { o, x: e.clientX, y: e.clientY } : null; if (o) say(o, 'onmousedown'); $('.title', winEl(L.box)).dispatchEvent(new PointerEvent('pointerdown', { clientX: e.clientX, clientY: e.clientY, button: 0, pointerId: e.pointerId })); } walSoon();
  });
  const up = e => {
    if (roll) { roll = null; return; } const t = tap; tap = null;
    // a click on the visual: what the skin says it does, or else the next look (a drag moves the player, a double-click is something else)
    if (t && !held && e.type === 'pointerup' && Math.abs(e.clientX - t.x) + Math.abs(e.clientY - t.y) < 5) { clearTimeout(tapT); tapT = setTimeout(() => { if (!W.live || !V.L) return; W.hand = Date.now(); if (!say(t.o, 'onclick')) wmzVisNext(1); walSoon(); }, 260); }
    const o = held; if (!o) return; held = null; pos(e); W.hand = Date.now(); o.down = false; V.dirty = true; if (o.tag === 'slider' || o.tag === 'customslider') { slide(o, true); say(o, 'ondragend'); say(o, 'onmouseup'); }
    else { say(o, 'onmouseup'); if (o.over && e.type !== 'pointercancel') { menu = Date.now(); if (wmzVal(o, 'sticky') === true) { if (!(o.p && wmzVal(o.p, 'radio') === true && wmzVal(o, 'down'))) wmzPut(o, 'down', !(wmzVal(o, 'down') === true)); } if (o.does && !(o.a.onclick && /controls\.|settings\.|returnto/i.test(o.a.onclick))) wmzDo(o.does); if (!say(o, 'onclick') && o.tag === 'buttonelement') say(o.p, 'onclick'); tip(o); } }
    enter(under()); walSoon();
  };
  cv.addEventListener('pointerup', up); cv.addEventListener('pointercancel', up); cv.addEventListener('click', e => { if (Date.now() - menu < 400) e.stopPropagation(); });
  cv.addEventListener('dblclick', e => { pos(e); W.hand = Date.now(); const o = under(); if (o?.tag === 'playlist') { const i = row(o); if (!(o.bar && V.mx - wmzAt(o)[0] >= wmzBox(o)[2] - 12) && plRows()[i]) plPlay(i); return; } if (o && /^(effects|video)$/.test(o.tag)) { clearTimeout(tapT); if (!say(o, 'ondblclick')) toggleMilkdrop(); return walSoon(); } if (o) say(o, 'ondblclick'); walSoon(); });
  cv.addEventListener('wheel', e => { pos(e); const o = under(); if (o?.tag !== 'playlist') return; e.preventDefault(); e.stopPropagation(); o.first = Math.max(0, (o.first || 0) + (e.deltaY > 0 ? 3 : -3)); V.dirty = true; walSoon(); }, { passive: false });
  cv.addEventListener('contextmenu', e => {
    e.preventDefault(); e.stopPropagation(); if (MENU) return; pos(e); const o = under();
    if (o?.tag === 'playlist' && plRows()[row(o)]) { if (!S.plSel.has(row(o))) pick(row(o)); return plSongMenu(e); }
    if (o && /^(effects|video)$/.test(o.tag)) return vzMenu(e, { label: 'Visualizer window', check: isShown('vz'), fn: () => toggleVizWin() }); mainMenu(e);
  });
}

/* each look (walTick): what moves goes on, what is followed is asked, and it is drawn again if something changed */
function wmzTick(W, now) {
  let busy = false, moves = 0, listed = false;
  for (const V of W.open.values()) if (V.L && !winEl(V.L.box).classList.contains('hidden') && wmzMove(V, now)) busy = true;
  if (now - (W.asked || 0) > 300) { W.asked = now; wmzArrange(W); }
  for (const V of [...W.open.values()]) {
    wmzNews(V); if (now - (V.asked || 0) > 90) { V.asked = now; wmzFollow(V); }
    if (V.gliding) { V.gliding = false; wmzEach(V.o, o => { for (const [e, g] of Object.entries(o.glide || {})) { const f = g.ms ? Math.min(1, (now - g.t0) / g.ms) : 1; for (const k in g.to) wmzPut(o, k, g.from[k] + (g.to[k] - g.from[k]) * f); if (f >= 1) { delete o.glide[e]; wmzTell(o, e); } if (Object.keys(o.glide || {}).length) V.gliding = true; } }); busy ||= V.gliding; }
    const L = V.L, w = L && winEl(L.box); if (!L || w.classList.contains('hidden') || w.matches('.shaded,.minibar') || !L.cv.isConnected) continue;
    const tick = []; wmzEach(V.o, o => { if (o.roll && wmzShown(o)) { const m = Math.floor(now / Math.max(30, wmzN(wmzVal(o, 'scrollingdelay'), 85))); if (o.rm !== m) { o.rm = m; o.off = (o.off || 0) + Math.max(1, Math.min(6, wmzN(wmzVal(o, 'scrollingamount'), 2))); V.dirty = true; } } if ((o.tag === 'effects' || o.tag === 'video') && wmzShown(o) && !wmzTwice(o)) { const [, , w1, h1] = wmzBox(o); if (w1 > 1 && h1 > 1) { if (vzPlaying() || (o.vz && !o.vz.idle)) { V.dirty = true; moves = 1; } tick.push(VZ.style, vzSkinOn()); } } if (o.tag === 'playlist' && wmzShown(o)) { listed = true; const a = plRows(), n = o.first || 0; tick.push(a.length, n, S.src, plUp()); for (let i = n; i < Math.min(a.length, n + 60); i++) tick.push(a[i]?.uri, S.plSel.has(i)); } if (o.does && (o.tag === 'text' || o.tag === 'slider') && wmzShown(o)) tick.push(o.tag === 'text' ? wmzWords(o) : Math.round(wmzFrac(o) * 500)); });
    let shape = `${V.w}x${V.h}`; wmzEach(V.o, o => { if (o.tag === 'subview' && wmzShown(o)) shape += `|${wmzBox(o)}${wmzVal(o, 'backgroundimage') || ''}`; else if (o.tag === 'view') shape += wmzVal(o, 'backgroundimage') || ''; });
    if (shape !== L.shape) { if (!busy || now - (L.st || 0) > 120) { L.shape = shape; L.st = now; let got = wmzSee(V); if (!got.box && !V.loose) { wmzEach(V.o, o => { if (o.p && o.tag === 'subview' && wmzVal(o, 'visible') === false && wmzLoose(o).length) V.loose = true; }); if (V.loose) got = wmzSee(V); } wmzFit(V, got.box); L.rects = got.full ? null : got.rows.map(([x, y, a, b]) => [x - L.x, y - L.y, a, b]); w.classList.toggle('wal-cut', !!L.rects); requestAnimationFrame(reportShape); } else V.dirty = true; }
    const sig = [walZ(), devicePixelRatio, L.w, L.h, ...tick].join('|'); if (!V.dirty && sig === L.sig) continue; V.dirty = shape !== L.shape; L.sig = sig;
    const k = Math.max(1, Math.min(3, Math.ceil(L.k * walZ() * devicePixelRatio - .05))), cv = L.cv; if (cv.width !== L.w * k || cv.height !== L.h * k) { cv.width = L.w * k; cv.height = L.h * k; } const g = cv.getContext('2d'); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, cv.width, cv.height); g.scale(k, k); g.translate(-L.x, -L.y); g.imageSmoothingEnabled = false; wmzDraw(g, V); V.dirty ||= shape !== L.shape;
  }
  // (the player looks more often while a visual moves, and Up Next is loaded for a skin's playlist too)
  W.vis = moves; if (moves) vzSong(); if (listed && !W.listed && plUp() && Date.now() - UPN.at > 5000) { W.listed = true; upNextSoon(100); } W.listed = listed;
  return busy;
}

/* ---- its picture for the Skin browser, and the look the other windows get from it */
// (its first window with something to see, once its opening film is over)
async function wmzStill(W) {
  if (W.shot) return W.shot; W.E = WMZ_SAMPLE; W.base = wmzFirst(W); wmzQueue(W);
  for (let n = 0; n < 6; n++) { for (const V of [...W.open.values()]) { for (let i = 0; i < 12; i++) { let on = false; wmzEach(V.o, o => { for (const [e, m] of Object.entries(o.glide || {})) { on = true; for (const k in m.to) wmzPut(o, k, m.to[k]); delete o.glide[e]; wmzTell(o, e); } }); if (!on) break; } if (wmzN(wmzVal(V.o, 'timerinterval')) > 0) wmzTell(V.o, 'ontimer'); } wmzQueue(W); }
  for (let n = 0; n < 2; n++) for (const V of W.open.values()) if (V.w > 8) { const [c, g] = skinCanvas(V.w, V.h); wmzDraw(g, V); c.width = 0; await wmzEnd(V); }
  const all = [...W.open.values()].filter(wmzFull); W.shot = all[0] || null; if (!W.shot) throw Object.assign(new Error('there is nothing to see in it'), { note: W.note, open: [...W.open.values()].map(v => v.id + v.w + 'x' + v.h) }); return W.shot;
}
function wmzPicture(V) { const { box: [x, y, w, h] } = wmzSee(V), [c, g] = skinCanvas(w, h); g.translate(-x, -y); wmzPaint(g, V.o); return c; }
function wmzShot(W, cv) {
  const c = wmzPicture(W.shot), g = cv.getContext('2d'), k = Math.min(2, 550 / c.width, 460 / c.height); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, cv.width, 464);
  g.imageSmoothingEnabled = k < 1; g.imageSmoothingQuality = 'high'; g.drawImage(c, (550 - c.width * k) / 2, (464 - c.height * k) / 2, c.width * k, c.height * k); return cv;
}
const wmzClassic = async W => { const c = wmzPicture(await wmzStill(W)); return walClassic(W, { c, w: c.width, h: c.height }); };
