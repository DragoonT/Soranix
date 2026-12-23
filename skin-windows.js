/* ---------- Skins on Soranix's own windows ----------
   Winamp's extra windows (its media library, for one) drew their buttons, scrollbars and title letters from
   genex.bmp and gen.bmp. Soranix's library, Settings, Now Playing, lists, dialogs... use the same pictures here.
   A skin without them gets ones drawn in its own colours, so every skin dresses every window.
   Loaded before skin.js, which calls skinWinPieces (the pictures), skinWinColors (colours that can be read on
   them) and skinTitles (the title letters), and adds SKIN_WIN_CSS after its own styles. */

/* genex.bmp's layout (Winamp 5's own): a button 47 x 15, up and pressed; the scroll arrows 14 x 14, up and pressed;
   the scroll thumbs, 14 x 28 (vertical) and 28 x 14 (horizontal), up and pressed */
const SKIN_GX = {
  btn: [0, 0, 47, 15], btnD: [0, 15, 47, 15],
  arU: [0, 31, 14, 14], arD: [14, 31, 14, 14], arL: [0, 45, 14, 14], arR: [14, 45, 14, 14],
  arUd: [28, 31, 14, 14], arDd: [42, 31, 14, 14], arLd: [28, 45, 14, 14], arRd: [42, 45, 14, 14],
  thV: [56, 31, 14, 28], thVd: [70, 31, 14, 28], thH: [84, 31, 28, 14], thHd: [84, 45, 28, 14],
};

const skinRgb = c => /^#[0-9a-f]{6}/i.test(c) ? [1, 3, 5].map(k => parseInt(c.slice(k, k + 2), 16)) : (String(c).match(/\d+/g) || [0, 0, 0]).slice(0, 3).map(Number);
const skinMix = (a, b, t) => { const x = skinRgb(a), y = skinRgb(b); return `rgb(${x.map((v, i) => Math.round(v + (y[i] - v) * t)).join(',')})`; };
// the first of these colours that can be read on bg (its contrast at least min); if none can, white or black, whichever reads better
function skinReadable(bg, min, ...want) {
  const c = want.find(x => x && skinContrast(x, bg) >= min);
  return c || (skinContrast('#ffffff', bg) >= skinContrast('#000000', bg) ? '#ffffff' : '#000000');
}
// a colour, lighter or darker until it can be read on bg
function skinToned(c, bg, min) {
  const to = skinContrast('#ffffff', bg) >= skinContrast('#000000', bg) ? '#ffffff' : '#000000';
  let o = c; for (let i = 1; i <= 10 && skinContrast(o, bg) < min; i++) o = skinMix(c, to, i / 10);
  return o;
}
// the services' colours in mixed lists (style.css), kept, but made readable on the skin's lists
const SKIN_SVC = { sp: '#2fd52f', yt: '#ff3b3b', sc: '#ff9f27', lf: '#4cc9f0', nd: '#b07cff', px: '#e5a00d', jf: '#00a4dc', rb: '#2ee6a8', pd: '#4f7bff', ti: '#14d8cc' };
// the colours the windows need besides the skin's own: text that can be read on each background (a skin's colours were
// meant for places Soranix doesn't always have), and the light and dark edges of a raised or sunken box
function skinWinColors(col, face) {
  const o = {};
  o.itemFg = skinReadable(col.itemBg, 3, col.itemFg, col.plNormal, col.winText);
  o.winText = skinReadable(col.winBg, 3.5, col.winText, col.itemFg, col.btnText);
  o.winDim = skinReadable(col.winBg, 3, skinMix(o.winText, col.winBg, .3), o.winText);
  o.itemDim = skinReadable(col.itemBg, 3, skinMix(o.itemFg, col.itemBg, .35), o.itemFg);
  // (a selection the colour of the list itself can't be seen: the text's colour, thinned)
  o.selBg = skinContrast(col.selBg, col.itemBg) >= 1.15 ? col.selBg : skinMix(col.itemBg, o.itemFg, .3);
  // the line under the mouse: some of the selection's colour, as much as still leaves its words readable
  o.hovBg = [.42, .3, .2, .12].map(t => skinMix(col.itemBg, o.selBg, t)).find(c => skinContrast(c, o.itemFg) >= 3 && skinContrast(c, o.itemDim) >= 2.6) || skinMix(col.itemBg, o.itemFg, .08);
  o.selText = skinReadable(o.selBg, 3.5, o.itemFg, col.plCurrent, col.winText);
  o.headText = skinReadable(col.headBg, 3.5, col.headText, o.itemFg, o.winText);
  // the song playing now: the playlist's colour for it, if it stands apart from the others in this list
  o.curText = [col.plCurrent, col.text, o.winText].find(c => c && skinContrast(c, col.itemBg) >= 4 && skinRgb(c).some((v, i) => Math.abs(v - skinRgb(o.itemFg)[i]) > 40)) || o.itemFg;
  o.lcdBg = col.plBg;
  o.lcdText = skinReadable(col.plBg, 3.5, col.plNormal, col.text, col.plCurrent);
  o.lcdDim = skinReadable(col.plBg, 3, skinMix(o.lcdText, col.plBg, .35), o.lcdText);
  o.lcdOn = skinReadable(col.plBg, 4, col.plCurrent, o.lcdText);
  o.btnText = skinReadable(face.btn, 4, col.btnText, col.headText, o.winText);
  o.btnDText = skinReadable(face.btnD, 4, o.btnText, col.btnText);
  o.btnOnText = skinReadable(face.btnOn, 4.5, col.plCurrent, col.itemFg, o.btnText);
  o.btnBad = skinToned('#c02020', face.btn, 4);
  o.edgeLight = skinMix(col.winBg, '#ffffff', .28); o.edgeDark = skinMix(col.winBg, '#000000', .55);
  o.headLight = skinMix(col.headBg, '#ffffff', .3); o.headDark = skinMix(col.headBg, '#000000', .5);
  for (const [k, c] of Object.entries(SKIN_SVC)) { o['svc_' + k] = skinToned(c, col.itemBg, 3.5); o['svcp_' + k] = skinToned(c, col.plBg, 3.5); o['svcs_' + k] = skinToned(c, o.selBg, 3.5); }
  return o;
}

function skinCanvas(w, h) {
  const c = document.createElement('canvas'); c.width = w; c.height = h;
  const g = c.getContext('2d', { willReadFrequently: true }); g.imageSmoothingEnabled = false; return [c, g];
}
// a box as Winamp draws one: a dark outline, light and dark edges inside it (turned round when pressed)
function skinBox(w, h, face, down, draw) {
  const [c, g] = skinCanvas(w, h), light = skinMix(face, '#ffffff', .45), dark = skinMix(face, '#000000', .45);
  g.fillStyle = skinMix(face, '#000000', .8); g.fillRect(0, 0, w, h);
  g.fillStyle = down ? skinMix(face, '#000000', .25) : face; g.fillRect(1, 1, w - 2, h - 2);
  g.fillStyle = down ? dark : light; g.fillRect(1, 1, w - 2, 1); g.fillRect(1, 1, 1, h - 2);
  g.fillStyle = down ? light : dark; g.fillRect(1, h - 2, w - 2, 1); g.fillRect(w - 2, 1, 1, h - 2);
  if (draw) { g.fillStyle = skinReadable(face, 4, dark); draw(g); }
  return c;
}
const SKIN_ARROWS = { arU: g => [0, 1, 2, 3].forEach(i => g.fillRect(6 - i, 5 + i, 2 + i * 2, 1)), arD: g => [0, 1, 2, 3].forEach(i => g.fillRect(6 - i, 8 - i, 2 + i * 2, 1)),
  arL: g => [0, 1, 2, 3].forEach(i => g.fillRect(5 + i, 6 - i, 1, 2 + i * 2)), arR: g => [0, 1, 2, 3].forEach(i => g.fillRect(8 - i, 6 - i, 1, 2 + i * 2)) };
// the average colour of a picture's middle
function skinFace(c) {
  const [, g] = skinCanvas(1, 1); g.imageSmoothingEnabled = true; g.imageSmoothingQuality = 'high';
  const [t, h] = skinCanvas(c.width, c.height); h.drawImage(c, 0, 0);
  const d = h.getImageData(4, 3, t.width - 8, t.height - 6).data, s = [0, 0, 0];
  for (let i = 0; i < d.length; i += 4) for (let k = 0; k < 3; k++) s[k] += d[i + k];
  return `rgb(${s.map(v => Math.round(v / (d.length / 4))).join(',')})`;
}
/* a button of any size out of one of the skin's own (its picture in the middle left out): its corners, its edges, and
   between them each row's usual colour, so a shaded button stays shaded. null: it isn't a plain box (round knobs, drawings).
   d: its pixels, w x h; W x H: how big it gets; e: how wide its edges are */
function skinBoxFrom(d, w, h, W, H, e = 3) {
  const at = (x, y) => { const i = (y * w + x) * 4; return [d[i], d[i + 1], d[i + 2]]; };
  const far = (a, b) => Math.max(...a.map((v, k) => Math.abs(v - b[k]))), lum = c => (c[0] * 3 + c[1] * 6 + c[2]) / 10;
  const mid = l => [0, 1, 2].map(k => l.map(c => c[k]).sort((a, b) => a - b)[l.length >> 1]);
  // a row's usual colour: near its two ends, where the button's picture isn't
  const rows = Array.from({ length: h }, (_, y) => mid([e, e + 1, e + 2, w - e - 3, w - e - 2, w - e - 1].map(x => at(x, y))));
  // a box: its top and bottom edges look the same all along, and so do its sides
  let off = 0, n = 0;
  for (const y of [0, 1, h - 2, h - 1]) { const m = mid(Array.from({ length: w - 2 * e }, (_, i) => at(i + e, y))); for (let x = e; x < w - e; x++, n++) if (far(at(x, y), m) > 40) off++; rows[y] = m; }
  for (const x of [0, 1, w - 2, w - 1]) { const m = mid(Array.from({ length: h - 2 * e }, (_, i) => at(x, i + e))); for (let y = e; y < h - e; y++, n++) if (far(at(x, y), m) > 60) off++; }
  if (off / n > .18) return null;
  // shaded softly from top to bottom: no line or letters across it
  for (let y = e; y < h - e - 1; y++) if (Math.abs(lum(rows[y]) - lum(rows[y + 1])) > 34) return null;
  // and one that stands out: its edges aren't its middle's colour
  const face = mid(rows.slice(e, h - e));
  if (Math.max(...[0, 1, h - 2, h - 1].map(y => Math.abs(lum(rows[y]) - lum(face)))) < 14) return null;
  const out = new Uint8ClampedArray(W * H * 4);
  for (let y = 0; y < H; y++) {
    const sy = y < e ? y : y >= H - e ? h - (H - y) : Math.min(h - e - 1, e + Math.floor((y - e + .5) * (h - 2 * e) / (H - 2 * e)));
    for (let x = 0; x < W; x++) out.set([...(x < e ? at(x, sy) : x >= W - e ? at(w - (W - x), sy) : rows[sy]), 255], (y * W + x) * 4);
  }
  return out;
}
const skinBoxCut = (bm, x, y, w, h, W, H, e) => {
  if (!bm || bm.width < x + w || bm.height < y + h) return null;
  const [, g] = skinCanvas(w, h); g.drawImage(bm, x, y, w, h, 0, 0, w, h);
  const px = skinBoxFrom(g.getImageData(0, 0, w, h).data, w, h, W, H, e); if (!px) return null;
  const [c, o] = skinCanvas(W, H); o.putImageData(new ImageData(px, W, H), 0, 0); return c;
};
/* lamps: some skins light their display from above. Very light pixels, most of them in the display's top, that fade out softly
   (letters and lines have hard edges). d: the pixels of w x h of main.bmp. [the light's colour, its rim's], or null */
function skinLamp(d, w, h) {
  const n = w * h, l = new Float32Array(n);
  for (let i = 0; i < n; i++) l[i] = (d[i * 4] * 3 + d[i * 4 + 1] * 6 + d[i * 4 + 2]) / 10;
  const base = l.slice().sort()[n >> 1], over = Math.max(base + 8, 226), s = [0, 0, 0]; let lit = 0, soft = 0, top = 0;
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
    const i = y * w + x; if (l[i] < over) continue;
    const step = Math.max(Math.abs(l[i] - l[i - 1]), Math.abs(l[i] - l[i + 1]), Math.abs(l[i] - l[i + w]));
    lit++; if (y < h * .37) top++; if (step > 0 && step < 16) soft++;
    for (let k = 0; k < 3; k++) s[k] += d[i * 4 + k];
  }
  if (!(lit > n * .02 && lit < n * .2 && soft > lit * .5 && top > lit * .6)) return null;
  // its rim: the part of the display's top with the most colour in it
  const rim = []; for (let i = 0; i < w * Math.floor(h * .37); i++) if (l[i] > 120) { const c = [d[i * 4], d[i * 4 + 1], d[i * 4 + 2]]; rim.push([Math.max(...c) - Math.min(...c), c]); }
  const top5 = rim.sort((a, b) => b[0] - a[0]).slice(0, Math.max(1, rim.length / 25 | 0)), rgb = c => `rgb(${c.map(Math.round).join(',')})`;
  const warm = [0, 1, 2].map(k => top5.reduce((t, x) => t + x[1][k], 0) / top5.length);   // (as bright as it gets: light, not a shadow)
  return [rgb(s.map(v => v / lit)), rgb(warm.map(v => v * 255 / Math.max(...warm, 1)))];
}
/* some skins' buttons have the window's own colour and next to no edge: words that don't look like buttons. A thin line round them then.
   (an edge: a ring of the button, the first, second or third, that can be told from the window for more than half of its length) */
function skinRing(d, w, h, bg) {
  for (let r = 0; r < 3; r++) {
    let n = 0, off = 0;
    for (let y = r; y < h - r; y++) for (let x = r; x < w - r; x += y === r || y === h - r - 1 ? 1 : w - 2 * r - 1) { const i = (y * w + x) * 4; n++; if (skinContrast(`rgb(${d[i]},${d[i + 1]},${d[i + 2]})`, bg) >= 1.22) off++; }
    if (off > n * .55) return true;
  }
  return false;
}
function skinEdged(c, bg) {
  const g = c.getContext('2d'), w = c.width, h = c.height; if (!bg || skinRing(g.getImageData(0, 0, w, h).data, w, h, bg)) return;
  g.fillStyle = skinMix(bg, skinReadable(bg, 21), .38); g.fillRect(0, 0, w, 1); g.fillRect(0, h - 1, w, 1); g.fillRect(0, 0, 1, h); g.fillRect(w - 1, 0, 1, h);
}
/* the song popup is a small window of its own (main.js): the skin's frame round its display, as one picture. pad: how wide its edges are */
let skinPopPic = null;
async function skinPopFrame(W, inner) {
  if (!SKIN.on || !SKIN.cut.gTL) return null;
  if (skinPopPic?.of === SKIN.cut) return skinPopPic;
  const load = async k => { const i = new Image(); i.src = SKIN.cut[k]; await i.decode(); return i; }, cut = SKIN.cut, col = SKIN.colors;
  const [TL, TF, TR, TC, L, R, B, BL, BR] = await Promise.all(['gTL', 'gTF', 'gTR', 'gTC', 'gL', 'gR', 'gB', 'gBL', 'gBR'].map(load));
  const top = document.body.classList.contains('sk-genfill') ? 20 : 14, H = top + 3 + inner + 3 + B.height, [c, g] = skinCanvas(W, H);
  g.fillStyle = col.winBg; g.fillRect(0, 0, W, H);
  for (let y = top; y < H; y += L.height) { g.drawImage(L, 0, y); g.drawImage(R, W - R.width, y); }
  for (let x = 0; x < W; x += B.width) g.drawImage(B, x, H - B.height);
  g.drawImage(BL, 0, H - BL.height); g.drawImage(BR, W - BR.width, H - BR.height);
  g.save(); g.beginPath(); g.rect(0, 0, W, top); g.clip();
  for (let x = 0; x < W; x += TF.width) g.drawImage(TF, x, 0);
  if (SKIN.letters) {
    const w = [...'SORANIX'].map(ch => SKIN.letters.on[ch.charCodeAt(0) - 65]), all = w.reduce((n, r) => n + r[1], 0); let x = (W - all) >> 1;
    for (let i = x - 6; i < x + all + 6; i += TC.width) g.drawImage(TC, 0, 0, Math.min(TC.width, x + all + 6 - i), 20, i, 0, Math.min(TC.width, x + all + 6 - i), 20);
    for (const r of w) { g.drawImage(SKIN.img.gen, r[0], 88, r[1], 7, x, 4, r[1], 7); x += r[1]; }
  }
  g.drawImage(TL, 0, 0); g.drawImage(TR, W - TR.width, 0); g.restore();
  const l = L.width + 3, r = R.width + 3;
  g.fillStyle = col.edgeDark; g.fillRect(l - 1, top + 2, W - l - r + 2, inner + 2); g.fillStyle = col.edgeLight; g.fillRect(l, top + 3, W - l - r + 1, inner + 1);
  g.fillStyle = col.lcdBg; g.fillRect(l, top + 3, W - l - r, inner);
  return (skinPopPic = { of: cut, src: c.toDataURL(), pad: [top + 3, r, B.height + 3, l], h: H });
}
/* the buttons, scrollbars and arrows: from genex.bmp, or the skin's own player buttons, or drawn. Returns { cut (as in skin.js), face (the buttons' colours) } */
function skinWinPieces(img, col) {
  const gx = img.genex, has = gx && gx.width >= 112 && gx.height >= 59, pic = {}; let own = {};
  if (has) for (const [k, [x, y, w, h]] of Object.entries(SKIN_GX)) { const [c, g] = skinCanvas(w, h); g.drawImage(gx, x, y, w, h, 0, 0, w, h); pic[k] = c; }
  else {
    // the commonest colour of the playlist's bottom bar: the skin's metal (a black one gets lighter, or the edges can't be seen)
    const n = skinColors(img.pledit, 179, 4, 25, 30)[0] || skinColors(img.main, 16, 74, 220, 30)[0];
    let face = n ? `rgb(${n[0]})` : col.headBg; if (skinRgb(face).every(v => v < 45)) face = skinMix(face, '#ffffff', .2);
    // the player's buttons (stop, pause, play, previous, next, eject): the first that is a plain box, up and pressed
    for (const [x, y, w, h] of [[69, 0, 23, 18], [46, 0, 23, 18], [23, 0, 23, 18], [0, 0, 23, 18], [92, 0, 22, 18], [114, 0, 22, 16]]) {
      const up = skinBoxCut(img.cbuttons, x, y, w, h, 47, 15), down = up && skinBoxCut(img.cbuttons, x, y + h, w, h, 47, 15);
      if (up) { own = { btn: up, btnD: down || up }; face = skinFace(up); break; }
    }
    // the playlist's own scroll handle, as wide as the bar needs
    const hU = skinBoxCut(img.pledit, 52, 53, 8, 18, 14, 28, 2), hD = hU && skinBoxCut(img.pledit, 61, 53, 8, 18, 14, 28, 2);
    if (hU) { own.thV = hU; own.thVd = hD || hU; }
    const grip = (x, y, dx, dy, w, h) => g => { for (let i = 0; i < 3; i++) g.fillRect(x + dx * i, y + dy * i, w, h); };
    for (const [k, [, , w, h]] of Object.entries(SKIN_GX)) {
      const down = /D$|d$/.test(k) && k !== 'arD', base = k.replace(/d$/, '');
      pic[k] = skinBox(w, h, face, down, SKIN_ARROWS[base] || (base === 'thV' ? grip(4, 11, 0, 3, 6, 1) : base === 'thH' ? grip(11, 4, 3, 0, 1, 6) : null));
    }
    Object.assign(pic, own);
  }
  if (has) for (const k of ['btn', 'btnD']) skinEdged(pic[k], col.winBg);
  const metal = skinFace(pic.btn), line = g => g.fillRect(2, 5, 7, 1); pic.knob = skinBox(11, 11, metal, false, line); pic.knobD = skinBox(11, 11, metal, true, line);   // (skin.js: sk-eqk)
  // the button that is on (the tab you're on, the main button of a dialog): the pressed one, in the selection's colour
  const on = skinCanvas(47, 15), sel = col.selBg || col.plSel; on[1].drawImage(pic.btnD, 0, 0);
  on[1].globalCompositeOperation = 'color'; on[1].fillStyle = sel; on[1].fillRect(2, 2, 43, 11);
  on[1].globalCompositeOperation = 'source-over'; on[1].globalAlpha = .55; on[1].fillRect(2, 2, 43, 11); on[1].globalAlpha = 1;
  pic.btnOn = on[0];
  if (skinContrast(skinFace(pic.btnOn), skinFace(pic.btn)) < 1.35) {   // too close to the others
    on[1].globalAlpha = .45; on[1].fillStyle = skinContrast('#000000', skinFace(pic.btn)) > 4 ? '#000' : '#fff'; on[1].fillRect(2, 2, 43, 11); on[1].globalAlpha = 1;
  }
  // a thumb is as long as its list needs: its two ends, its grip in the middle, and a row of it repeated between them
  const part = (k, x, y, w, h) => { const [c, g] = skinCanvas(w, h); g.drawImage(pic[k], x, y, w, h, 0, 0, w, h); return c; };
  for (const [k, u] of [['thV', ''], ['thVd', 'd']]) Object.assign(pic, { ['tvA' + u]: part(k, 0, 0, 14, 4), ['tvM' + u]: part(k, 0, 6, 14, 16), ['tvR' + u]: part(k, 0, 5, 14, 1), ['tvZ' + u]: part(k, 0, 24, 14, 4) });
  for (const [k, u] of [['thH', ''], ['thHd', 'd']]) Object.assign(pic, { ['thA' + u]: part(k, 0, 0, 4, 14), ['thM' + u]: part(k, 6, 0, 16, 14), ['thR' + u]: part(k, 5, 0, 1, 14), ['thZ' + u]: part(k, 24, 0, 4, 14) });
  const cut = {}; for (const [k, c] of Object.entries(pic)) cut['w_' + k] = c.toDataURL();
  let lamp = null; if (img.main?.width >= 275) { const [, g] = skinCanvas(259, 44); g.drawImage(img.main, 8, 14, 259, 44, 0, 0, 259, 44); lamp = skinLamp(g.getImageData(0, 0, 259, 44).data, 259, 44); }
  return { cut, lamp, face: { btn: skinFace(pic.btn), btnD: skinFace(pic.btnD), btnOn: skinFace(pic.btnOn) } };
}

/* gen.bmp's letters, A to Z: row 88 for the window in front, row 96 for the others, 7 rows tall, each as wide as it is, with a column in
   the background's colour (the row's first pixel) between two. at(x, y) gives a pixel as a number; returns [[x, width], ...] or null */
function skinLetters(at, width, y) {
  const sep = at(0, y), out = []; let x = 1;
  for (let i = 0; i < 26; i++) {
    const from = x; while (x < width && at(x, y) !== sep) x++;
    if (x === from || x - from > 14) return null;   // (no letters here, or not Winamp's)
    out.push([from, x - from]); x++;
  }
  return out;
}
function skinReadLetters(bm) {
  if (!bm || bm.height < 103) return null;
  const [, g] = skinCanvas(bm.width, bm.height); g.drawImage(bm, 0, 0);
  const d = new Uint32Array(g.getImageData(0, 0, bm.width, bm.height).data.buffer), at = (x, y) => d[y * bm.width + x];
  const on = skinLetters(at, bm.width, 88), off = skinLetters(at, bm.width, 96);
  if (!on || !off) return null;
  // Z has nothing after it to end it: the plain columns after it aren't part of it
  const plain = (x, y) => { for (let r = 1; r < 7; r++) if (at(x, y + r) !== at(x, y)) return false; return true; };
  for (const [z, y] of [[on[25], 88], [off[25], 96]]) while (z[1] > 4 && plain(z[0] + z[1] - 1, y) && plain(z[0] + z[1] - 2, y)) z[1]--;
  // what is behind the letters, row by row (a space is made of it): the last column of L above its foot, and of F below its arms.
  // A sheet whose cells are empty has no letters
  const rgb = v => `rgb(${v & 255},${v >> 8 & 255},${v >> 16 & 255})`;
  const back = (rows, y) => [0, 1, 2, 3, 4, 5, 6].map(r => { const [x, w] = rows[r < 5 ? 11 : 5]; return at(x + w - 1, y + r); });
  const bOn = back(on, 88), bOff = back(off, 96);
  // (ones hardly darker or lighter than their bar can't be read, lit or not: Soranix's own letters, in colours that can)
  const drawn = on.filter(([x, w]) => { for (let r = 0; r < 7; r++) for (let i = 0; i < w; i++) if (skinContrast(rgb(at(x + i, 88 + r)), rgb(bOn[r])) >= 3) return true; return false; }).length;
  // (the same letters twice: the ones of the windows you don't use are dimmed instead)
  const same = on.every(([x, w], i) => { if (off[i][1] !== w) return false; for (let r = 0; r < 7; r++) for (let k = 0; k < w; k++) if (skinContrast(rgb(at(x + k, 88 + r)), rgb(at(off[i][0] + k, 96 + r))) > 1.15) return false; return true; });
  if (drawn < 24) return null;
  // (the letters of the other windows can hardly be seen: the lit ones, dimmed, there too)
  const seen = off.filter(([x, w]) => { for (let r = 0; r < 7; r++) for (let i = 0; i < w; i++) if (skinContrast(rgb(at(x + i, 96 + r)), rgb(bOff[r])) >= 2) return true; return false; }).length;
  if (seen < 24) return { on, off: on, offY: 88, same: true, bOn: bOn.map(rgb), bOff: bOn.map(rgb) };
  return { on, off, offY: 96, same, bOn: bOn.map(rgb), bOff: bOff.map(rgb) };
}
const SKIN_TITLED = '.win.lib > .title .tname,.win.dlg > .title .tname,#w-eq .title .tname,#w-qu .title .tname,#w-vz .title .tname,#w-ymwave .title .tname';
let skinTitleWatch = null;
// the windows' titles in the skin's own letters; one with anything but A to Z (other alphabets, numbers) keeps the page's
function skinTitle(el) {
  const L = SKIN.letters, st = el.style, text = ((el.closest('.dlg,#w-ymwave') ? el.textContent : el.dataset.txt) || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toUpperCase().trim();
  const ok = !!L && /^[A-Z ]+$/.test(text); el.classList.toggle('sk-ltr', ok);
  if (!ok) { for (const p of ['--sk-tw', '--sk-t1', '--sk-t0']) st.removeProperty(p); return; }
  const make = (rows, y, back) => {
    let w = 0; const at = [...text].map(ch => { const r = ch === ' ' ? null : rows[ch.charCodeAt(0) - 65], x = w; w += r ? r[1] : 5; return [r, x]; });
    const [c, g] = skinCanvas(w, 7); back.forEach((b, i) => { g.fillStyle = b; g.fillRect(0, i, w, 1); });
    for (const [r, x] of at) if (r) g.drawImage(SKIN.img.gen, r[0], y, r[1], 7, x, 0, r[1], 7);
    return [c.toDataURL(), w];
  };
  const [on, w] = make(L.on, 88, L.bOn), [off] = make(L.off, L.offY, L.bOff);
  st.setProperty('--sk-tw', w + 'px'); st.setProperty('--sk-t1', `url(${on})`); st.setProperty('--sk-t0', `url(${off})`);
}
function skinTitles() {
  skinTitleWatch?.disconnect(); skinTitleWatch = null;
  SKIN.letters = SKIN.on ? skinReadLetters(SKIN.img.gen) : null; document.body.classList.toggle('sk-ltr1', !!SKIN.letters?.same);
  const all = $$(SKIN_TITLED); all.forEach(skinTitle);
  if (!SKIN.on) return;
  // (an artist's name, another language; and dialogs, made when they open)
  const look = el => { skinTitle(el); skinTitleWatch.observe(el, el.closest('.dlg,#w-ymwave') ? { childList: true, characterData: true, subtree: true } : { attributes: true, attributeFilter: ['data-txt'] }); };
  skinTitleWatch = new MutationObserver(m => {
    const again = new Set();
    for (const x of m) {
      const own = (x.target.nodeType === 3 ? x.target.parentElement : x.target)?.closest?.('.tname');
      if (own) again.add(own);
      else for (const n of x.addedNodes) if (n.querySelectorAll) for (const w of n.querySelectorAll('.win.dlg')) {
        w.querySelectorAll(':scope > .title .tname').forEach(look);
        // (centred, it can start at half a pixel, and the frame's repeated pieces then show a seam)
        const r = w.getBoundingClientRect(), dx = Math.round(r.x) - r.x, dy = Math.round(r.y) - r.y; if (dx || dy) w.style.translate = `${dx}px ${dy}px`;
      }
    }
    again.forEach(skinTitle);
  });
  all.forEach(look);
  for (const el of [document.body, $('#desktop')]) if (el) skinTitleWatch.observe(el, { childList: true });
}

/* the visualizer's looks in the skin's own colours (viscolor.txt: 2 to 17, the bars from top to bottom): each look keeps its light and
   shade. The looks already drawn in the skin's colours, and a skin without viscolor.txt, stay as they are. */
const vzSkinOn = () => LS.get('vzSkin', true);
let vzSkinGrad = null;
/* the looks are drawn on black: on a skin's display they take its background instead (the styles, sk-vz; sk-vzl on a light one) */
function vzSkinBox(look) {
  const on = SKIN.on && vzSkinOn() && SKIN.vis?.length >= 24 && look !== 'classic', b = document.body.classList;
  b.toggle('sk-vz', on); b.toggle('sk-vzl', on && skinLight(SKIN.vis[0]));
}
const skinLight = (c, over = 110) => { const [r, g, b] = skinRgb(c); return (r * 3 + g * 6 + b) / 10 > over; };
function vzSkinTint(c, W, H) {
  if (!SKIN.on || !vzSkinOn() || !(SKIN.vis?.length >= 24)) return;
  const key = SKIN.name + W + 'x' + H;
  if (vzSkinGrad?.key !== key || vzSkinGrad.c !== c) {
    const g = c.createLinearGradient(0, 0, 0, H); for (let i = 2; i <= 17; i++) g.addColorStop((i - 2) / 15, SKIN.vis[i]);
    vzSkinGrad = { key, c, g };
  }
  c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = 1; c.shadowBlur = 0; c.globalCompositeOperation = 'color'; c.fillStyle = vzSkinGrad.g; c.fillRect(0, 0, W, H); c.restore();
}

/* ---- the skin's mouse cursors (.cur files in the .wsz; Settings > The skin's mouse cursors, off by default).
   Winamp has one for each part of its player, equalizer and playlist; the other windows take the playlist's.
   A part the skin has none for keeps the usual cursor, and so do boxes to type in and the edges to resize. */
const skinCursorsOn = () => LS.get('skinCursors', false);
/* an animated cursor (many skins' .cur files are really Windows .ani): { frames: [bytes of a .cur], steps: [[frame, ms], ...] };
   an ordinary one: a single frame. null: not a cursor */
function skinCurFrames(b) {
  if (!b || b.length < 22) return null;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength), id = p => String.fromCharCode(b[p], b[p + 1], b[p + 2], b[p + 3]);
  if (id(0) !== 'RIFF') return v.getUint16(0, true) === 0 && [1, 2].includes(v.getUint16(2, true)) && v.getUint16(4, true) ? { frames: [b], steps: [[0, 0]] } : null;
  if (id(8) !== 'ACON') return null;
  const frames = []; let count = 0, jif = 6, rate = null, seq = null;
  const list = (p, end) => {
    while (p + 8 <= end) {
      const k = id(p), size = v.getUint32(p + 4, true), at = p + 8, stop = Math.min(at + size, end), nums = () => Array.from({ length: Math.floor((stop - at) / 4) }, (_, i) => v.getUint32(at + i * 4, true));
      if (k === 'LIST') list(at + 4, stop);
      else if (k === 'anih' && size >= 32 && at + 32 <= end) { count = v.getUint32(at + 8, true); jif = v.getUint32(at + 28, true) || 6; }
      else if (k === 'rate') rate = nums();
      else if (k === 'seq ') seq = nums();
      else if (k === 'icon') frames.push(b.slice(at, stop));
      p = at + size + (size & 1);
    }
  };
  list(12, b.length);
  if (!frames.length) return null;
  const steps = Array.from({ length: Math.min(200, seq?.length || count || frames.length) }, (_, i) => [seq ? seq[i] : i, Math.max(50, Math.round((rate?.[i] || jif) * 1000 / 60))]).filter(([f]) => f < frames.length);
  return { frames, steps: steps.length ? steps : [[0, 0]] };
}
/* which cursor goes where: [the skin's files, first one it has; the parts]. Later ones come over earlier ones */
const SKIN_CURSORS = (() => {
  const any = s => `${s},${s} *`, others = ':is(.win:not(#w-main,#w-eqz,#w-pl),.menu)', sh = '#w-main:is(.shaded,.minibar)';
  const t = w => `${w} .title`, btn = (w, a) => `${w} .tbtn[data-act=${a}]`;
  return [
    [['normal'], any('#w-main')], [['eqnormal', 'normal'], any('#w-eqz')], [['pnormal', 'normal'], any('#w-pl')], [['pnormal', 'normal'], any(others)],
    [['titlebar'], any(t('#w-main'))], [['eqtitle', 'titlebar'], any(t('#w-eqz'))], [['ptbar', 'titlebar'], `${any(t('#w-pl'))},${any(t(others))}`],
    [['wsnormal'], `${any(sh)},${any(t(sh))}`],
    [['mainmenu'], btn('#w-main', 'menu')], [['min'], btn('#w-main', 'minimize')], [['winbut'], `${btn('#w-main', 'shade')},${btn('#w-main', 'mini')}`], [['close'], btn('#w-main', 'close')],
    [['wsmin'], btn(sh, 'minimize')], [['wswinbut'], `${btn(sh, 'shade')},${btn(sh, 'mini')}`], [['wsclose'], btn(sh, 'close')],
    [['eqclose', 'close'], btn('#w-eqz', 'close')], [['pwinbut', 'winbut'], btn('#w-pl', 'shade')], [['pclose', 'close'], `${btn('#w-pl', 'close')},${btn(others, 'close')},.dlg .tbtn[data-x]`],
    [['posbar'], any('#w-main .posbar')], [['wsposbar'], any('#w-main .mini-seek')], [['volbal', 'volbar'], `${any('#w-main #vol')},${any('#w-main #bal')}`], [['songname'], any('#w-main .marquee')],
    [['eqslid'], any('#w-eqz .vs')], [['psize', 'pwsize'], '.win .plgrip,.win .rz-rb'],
  ];
})();
const SKIN_CUR = { on: [], urls: [], el: null, timer: 0 };
function skinCursorStop() {
  clearTimeout(SKIN_CUR.timer); SKIN_CUR.timer = 0;
  if (SKIN_CUR.el) { SKIN_CUR.el.style.removeProperty('cursor'); SKIN_CUR.el = null; }
}
// an animated cursor moves only while the mouse is over its part
function skinCursorOver(e) {
  const el = e.target; if (el === SKIN_CUR.el && e.type !== 'mouseout') return;
  skinCursorStop();
  if (!el?.closest || e.type === 'mouseout') return;
  const now = getComputedStyle(el).cursor, c = SKIN_CUR.on.find(c => c.steps.length > 1 && now.includes(c.urls[c.steps[0][0]])); if (!c) return;
  let i = 0; SKIN_CUR.el = el;
  const next = () => { el.style.setProperty('cursor', `url(${c.urls[c.steps[i][0]]}),default`, 'important'); const ms = c.steps[i][1]; i = (i + 1) % c.steps.length; SKIN_CUR.timer = setTimeout(next, ms); };
  next();
}
function skinCursors() {
  skinCursorStop(); document.removeEventListener('mouseover', skinCursorOver); document.removeEventListener('mouseout', skinCursorOver);
  $('#skin-cur')?.remove(); SKIN_CUR.urls.forEach(u => URL.revokeObjectURL(u)); SKIN_CUR.urls = []; SKIN_CUR.on = [];
  if (!SKIN.on || !skinCursorsOn()) return;
  const made = {}, get = k => {
    if (k in made) return made[k];
    const f = skinCurFrames(SKIN.curs?.[k]); if (!f) return (made[k] = null);
    const urls = f.frames.map(b => URL.createObjectURL(new Blob([b], { type: 'image/x-icon' }))); SKIN_CUR.urls.push(...urls);
    SKIN_CUR.on.push(made[k] = { urls, steps: f.steps }); return made[k];
  };
  const keep = ':not(input,textarea,select,.libsplit,.colrz,.rz-r,.rz-b,:disabled,.lyr-syncing *)';
  const css = SKIN_CURSORS.map(([names, where]) => {
    const c = names.map(get).find(Boolean); if (!c) return '';
    // (as strong as two ids, so the order here decides, not the page's own rules)
    return `body.skinned:not(#_a):not(#_b) :is(:where(${where}))${keep}{cursor:url(${c.urls[c.steps[0][0]]}),default}`;
  }).filter(Boolean);
  if (!css.length) return;
  const st = document.createElement('style'); st.id = 'skin-cur'; st.textContent = css.join('\n'); document.head.appendChild(st);
  if (SKIN_CUR.on.some(c => c.steps.length > 1)) { document.addEventListener('mouseover', skinCursorOver); document.addEventListener('mouseout', skinCursorOver); }
}
function setSkinCursors(on) {
  LS.set('skinCursors', on); skinCursors();
  showMsg(!on ? 'CURSORS: THE USUAL ONES' : SKIN.on && !SKIN_CUR.on.length ? 'THIS SKIN HAS NO CURSORS OF ITS OWN' : "CURSORS: THE SKIN'S OWN", 2500);
}

/* ---- the styles. S: "body.skinned" said three times, so these come before the page's own and the service's colours */
const SKIN_WIN_CSS = (() => {
  const S = 'body.skinned.skinned.skinned', W = `${S} :is(.win.lib,.win.dlg)`, C = `${S} .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)`;
  const Y = `${S} .classic#w-ymwave`;
  const v = n => `var(--sk-c-${n})`, p = n => `var(--sc-w_${n})`;
  const mix = (a, n, b) => `color-mix(in srgb,${v(a)} ${n}%,${b})`;
  const bar = (s, w) => `
${s}::-webkit-scrollbar{width:${w}px;height:${w}px;background:${v('scrollBg')}}
${s}::-webkit-scrollbar-track,${s}::-webkit-scrollbar-track:horizontal{background:${v('scrollBg')};border:none;box-shadow:inset 1px 1px 0 ${v('edgeDark')}}
${s}::-webkit-scrollbar-corner{background:${v('winBg')}}
${s}::-webkit-scrollbar-thumb{border:none;border-radius:0;min-height:28px;min-width:28px;image-rendering:pixelated;background:${p('tvA')} top/${w}px 4px no-repeat,${p('tvZ')} bottom/${w}px 4px no-repeat,${p('tvM')} center/${w}px 16px no-repeat,${p('tvR')} top/${w}px 1px repeat-y}
${s}::-webkit-scrollbar-thumb:active{background:${p('tvAd')} top/${w}px 4px no-repeat,${p('tvZd')} bottom/${w}px 4px no-repeat,${p('tvMd')} center/${w}px 16px no-repeat,${p('tvRd')} top/${w}px 1px repeat-y}
${s}::-webkit-scrollbar-thumb:horizontal{background:${p('thA')} left/4px ${w}px no-repeat,${p('thZ')} right/4px ${w}px no-repeat,${p('thM')} center/16px ${w}px no-repeat,${p('thR')} left/1px ${w}px repeat-x}
${s}::-webkit-scrollbar-thumb:horizontal:active{background:${p('thAd')} left/4px ${w}px no-repeat,${p('thZd')} right/4px ${w}px no-repeat,${p('thMd')} center/16px ${w}px no-repeat,${p('thRd')} left/1px ${w}px repeat-x}
${s}::-webkit-scrollbar-button:single-button{display:block;width:${w}px;height:${w}px;background-size:${w}px ${w}px;image-rendering:pixelated}
${s}::-webkit-scrollbar-button:single-button:vertical:decrement{background-image:${p('arU')}} ${s}::-webkit-scrollbar-button:single-button:vertical:decrement:active{background-image:${p('arUd')}}
${s}::-webkit-scrollbar-button:single-button:vertical:increment{background-image:${p('arD')}} ${s}::-webkit-scrollbar-button:single-button:vertical:increment:active{background-image:${p('arDd')}}
${s}::-webkit-scrollbar-button:single-button:horizontal:decrement{background-image:${p('arL')}} ${s}::-webkit-scrollbar-button:single-button:horizontal:decrement:active{background-image:${p('arLd')}}
${s}::-webkit-scrollbar-button:single-button:horizontal:increment{background-image:${p('arR')}} ${s}::-webkit-scrollbar-button:single-button:horizontal:increment:active{background-image:${p('arRd')}}`;
  const face = (k, w) => `border-image:${p(k)} ${w} fill/${w}px stretch`;
  const BTN = ':is(.btn,.npbtn,.np-dl,.chip,.th-tog,.about-tab)';
  // (light from above on the lines that stand out)
  const sheen = 'linear-gradient(#ffffff26,#ffffff00 50%,#0000001a)';
  const well = `border:1px solid;border-color:${v('edgeDark')} ${v('edgeLight')} ${v('edgeLight')} ${v('edgeDark')};box-shadow:none`;
  const lyr = ':is(.lyrth-green,:not([class*="lyrth-"]))';   // (a lyrics or comments theme has colours of its own)
  return `
/* what the page draws with its own accents (green, or the service's colour) takes the skin's */
${W}{--g:${v('itemFg')};--hi:${v('edgeLight')};--ico:${v('btnText')};--btn1:${v('headLight')};--btn2:${v('headBg')}}
/* buttons */
${W} ${BTN}{color:${v('btnText')};background:none;border:2px solid transparent;${face('btn', 4)};box-shadow:none;text-shadow:none;image-rendering:pixelated;border-radius:0}
${W} ${BTN}:hover{filter:brightness(1.08)}
${W} ${BTN}:active{color:${v('btnDText')};${face('btnD', 4)};filter:none}
${W} :is(.tabs .btn.on,.chip.on,.art-actions .btn.on,.btn.yellow,.about-tab.on,.login-tab.on){color:${v('btnOnText')};${face('btnOn', 4)};text-shadow:none}
${W} .btn.danger{color:${v('btnBad')}}
${W} .md-fav.on{color:${v('btnOnText')};${face('btnOn', 4)};text-shadow:none}
/* (their small lights: off, and lit in the skin's display colour) */
${W} :is(.npbtn,.th-tog) i{background:${v('lcdBg')};border:1px solid ${v('edgeDark')};box-shadow:none}
${W} :is(.npbtn,.th-tog).on i{background:${v('lcdOn')};box-shadow:0 0 3px ${v('lcdOn')}}
${C} .pb{color:${v('btnText')};background:none;border:none;${face('btn', 2)};box-shadow:none;image-rendering:pixelated}
${C} .pb:active{color:${v('btnDText')};${face('btnD', 2)}}
${C} .pb .pxs{fill:currentColor}
/* scrollbars */
${bar(`${W} `, 14)}
${bar(`${C} `, 8)}
${S} .classic:is(#w-eq,#w-qu) ::-webkit-scrollbar-button:single-button{display:none}
${W} ${BTN}:focus-visible{outline:1px dotted ${v('btnText')};outline-offset:-5px}
/* title letters: the skin's own (gen.bmp) */
${S}.sk-gen:not(.sk-genfill) .win.dlg > .title .tname{line-height:14px}
${S}.sk-gen:not(.sk-genfill) .win.dlg > .title{padding:0 14px;background-clip:border-box,border-box,content-box}   /* (the bar's stripes stop under its ends) */
${S}.sk-gen .win.dlg > .title .tname.sk-ltr{font-size:0}
${S}.sk-gen .win.dlg > .title .tname.sk-ltr::after{content:"";display:inline-block;width:var(--sk-tw);height:7px;background:var(--sk-t1) 0 0 no-repeat;vertical-align:middle;image-rendering:pixelated}
${S}.sk-gen .win.lib > .title .tname.sk-ltr::after,${S}.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname.sk-ltr::after{content:"";display:inline-block;width:var(--sk-tw);height:7px;background:var(--sk-t1) 0 0 no-repeat;opacity:1;filter:none;top:0;vertical-align:middle;image-rendering:pixelated}
${S}.sk-gen .win.lib:not(.active) > .title .tname.sk-ltr::after,${S}.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave):not(.active) .title .tname.sk-ltr::after{background-image:var(--sk-t0)}
/* lists: sunken into the window, a faint stripe on every other row, the skin's selection */
${W} :is(.tree,.tablewrap,.mx-lists,.mx-songs,.art-body,.login,.dlg-msg,.lyrs-list,.spf-list,.about-box,.lyru-text,#set-list,.np-art,.md-stage),${W} ${lyr} .lyr-text,${W}${lyr} .lyr-text,${C} .upn-list,${C} .vz-box{${well}}
${C} #vz-cv{border:none;box-shadow:none}
${W} :is(.tree,.tablewrap,.mx-lists,.mx-songs,.art-body,.login,.lyrs-list,.spf-list,.about-box,#set-list,.set-sub){background-color:${v('itemBg')};color:${v('itemFg')}}
${C} .upn-list{background:${v('lcdBg')};color:${v('lcdText')}}
${C} .upn-row:is(:first-child,.nx){color:${v('lcdOn')}} ${C} .upn-hd{color:${v('lcdDim')}} ${C} .upn-row.sel{background:var(--sk-c-plSel)} ${C} .upn-empty{color:${v('lcdDim')}} ${C} .upn-row :is(.d,.a){color:inherit}
${C} .upn-count{color:${v('winText')}} ${C} .upn-count .pxs{fill:currentColor}
${W} .grid{color:${v('itemFg')}}
${W} .grid tbody tr:nth-child(even) td{background:${mix('itemFg', 5, 'transparent')}}
${W} .grid tbody tr[data-i]:not(.sel):hover td{background:${v('hovBg')}}
${W} .grid tbody tr.cur:not([class*="svc-"]):not(.sel) td{color:${v('curText')};font-weight:bold}
${W} .grid tbody tr.sel td{background:${v('selBg')} ${sheen};color:${v('selText')}}
${W} .grid .msg td{color:${v('itemDim')};background:none}
${W} .grid th{background:${v('headBg')};color:${v('headText')};border-color:${v('headDark')};box-shadow:inset 1px 1px 0 ${v('headLight')},inset -1px -1px 0 ${v('headDark')}}
${W} .grid th[data-sort]:active{box-shadow:inset 1px 1px 0 ${v('headDark')}}
${W} .grid th .colrz:hover{background:linear-gradient(90deg,transparent 4px,${v('headText')} 4px 6px,transparent 6px)}
/* the library: the sidebar's head and the line over the list are displays, like the player's */
${W} .treehead{background:${v('lcdBg')};color:${v('lcdText')};${well}}
${W} .th-title{color:${v('lcdText')}}
${W} .tree .node:not(.grp){color:${v('itemFg')}}
${W} .tree .node:not(.sel):not(.grp):hover{background:${v('hovBg')}}
${W} .tree .node.sel{background:${v('selBg')} ${sheen};color:${v('selText')}}
${W} .tree .grp{color:${v('headText')};background:${v('headBg')} ${sheen};box-shadow:inset 0 1px 0 ${v('headLight')},inset 0 -1px 0 ${v('headDark')}}
${W} .tree .grp:hover{background:${v('headBg')} ${sheen}} ${W} .tree .grp.dim{color:${v('itemDim')};background:none;box-shadow:none}
${W} .tree .node[data-id="plrefresh"]{color:${v('itemDim')}} ${W} .tree .node[data-id="plrefresh"]:hover{color:${v('itemFg')}}
${W} .libsplit:hover{background:${mix('selBg', 60, 'transparent')}}
${W} .viewhead:not(:empty){background:${v('lcdBg')};color:${v('lcdText')};padding:3px 6px;${well}}
${W} .viewhead .sub{color:${v('lcdDim')}}
${W} .viewhead img{border-color:${v('edgeDark')}}
${W} .libstatus{color:${v('winText')}}
${W} .libstatus:not(:empty){background:${v('lcdBg')};color:${v('lcdText')};padding:3px 6px;${well}}
/* the skin's light. A dark display glows in its own colour (sk-glow); one lit by lamps gets them in every window (sk-lamp).
   Plain shadows and gradients that never move, so they cost nothing while you listen */
${S}.sk-glow :is(.win.lib,.win.dlg) :is(.th-title,.viewhead b,.viewhead .vt,.libstatus,.grid tr.cur td),${S}.sk-glow .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .upn-row:is(:first-child,.nx){text-shadow:0 0 6px ${mix('lcdOn', 45, 'transparent')}}
${S}.sk-glow :is(.win.lib,.win.dlg) :is(.npbtn,.th-tog).on i{box-shadow:0 0 6px 1px ${v('lcdOn')}}
${S}.sk-lamp :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)) .title::after,${S}.sk-lamp :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)) .title::before{content:"";position:absolute;top:calc(100% - 2px);left:6px;right:6px;height:30px;z-index:2;pointer-events:none;mix-blend-mode:${v('lampMix')};background:${[18, 50, 82].map(x => `radial-gradient(ellipse 14% 24px at ${x}% 0,${mix('lamp2', 75, 'transparent')},transparent)`).join()}}
${S}.sk-lamp :is(.win.lib,.win.dlg,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave)) .title::before{height:14px;z-index:3;mix-blend-mode:normal;background:${[18, 50, 82].map(x => `radial-gradient(ellipse 10% 11px at ${x}% 0,${v('lamp')} 25%,transparent)`).join()}}
/* the visualizer sits in the skin's own display: on a light one its bars are dark, as in the player */
${S}.sk-vz #w-vz .vz-box{background:${v('visBg')};isolation:isolate} ${S}.sk-vz #vz-cv{background:none;mix-blend-mode:lighten}
${S}.sk-vz.sk-vzl #vz-cv{filter:invert(1) hue-rotate(180deg);mix-blend-mode:multiply}
/* covers and cards */
${W} .ytcard .t{color:${v('itemFg')}} ${W} .ytcard .s{color:${v('itemDim')}}
${W} .ytcard .art:not(.tile){background:${v('lcdBg')};border:2px solid;border-color:${v('edgeLight')} ${v('edgeDark')} ${v('edgeDark')} ${v('edgeLight')}}
${W} .ytcard:hover .art{outline:1px solid ${v('selBg')}} ${W} .ytcard:hover .t{color:${v('curText')}}
${W} .ytcards > :not(.ytcard){color:${v('itemDim')}}
/* songs of several services in one list: each service's colour, readable here */
${Object.keys(SKIN_SVC).map(k => `${W} :is(.grid tbody tr.svc-${k}:not(.sel) td,.mx-song.svc-${k}:not(.sel),.mx-list:not(.sel) .c .svc-${k}){color:${v('svc_' + k)}} ${W} .grid tbody tr.cur.svc-${k}:not(.sel) td{color:${mix('svc_' + k, 55, v('curText'))};font-weight:bold} ${S} #w-pl .pllist.mixed .plrow.svc-${k}:not(.sel):not(.cur) :is(.t,.d){color:${v('svcp_' + k)}}`).join('\n')}
${W} .mx-list.sel .c b{color:${v('selText')}}
/* the playlist window: the skin's own colours (pledit.txt); a service's only where songs of several are in it */
${S}.sk-pl #w-pl .plrow :is(.t,.d){color:inherit}
/* the logo's service switch: the one you're on, its colour readable on the skin's selection */
${S} .svc-toggle{background:${v('itemBg')};border-color:${v('edgeDark')}} ${S} .svc-toggle span{color:${v('itemDim')}} ${S} .svc-toggle span:hover{color:${v('itemFg')}}
${S} .svc-toggle .knob{background:${v('selBg')} ${sheen};box-shadow:inset 1px 1px 0 color-mix(in srgb,${v('selBg')},#fff 25%)}
${Object.keys(SKIN_SVC).map(k => { const n = { sp: 'spotify', yt: 'ytm' }[k] || k; return `${S} .svc-toggle.on-${n} span[data-s=${n}],${S} .svc-toggle.on-${n} span[data-s=${n}] b{color:${v('svcs_' + k)};text-shadow:none}`; }).join('\n')}
/* My Wave (Yandex Music) */
${Y}{--ym-accent:${v('lcdOn')}} ${Y} .title .tname{font-size:0} ${Y} .ym-w-body{color:${v('winText')}}
${Y} .ym-w-group{background:${v('itemBg')};color:${v('itemFg')};${well}} ${Y} .ym-w-label{color:${v('itemFg')};opacity:1} ${Y} .ym-w-foot{border-top-color:${mix('divider', 60, 'transparent')}}
${Y} :is(.ym-led-opt,.btn){color:${v('btnText')};background:none;border:2px solid transparent;${face('btn', 4)};box-shadow:none;text-shadow:none;image-rendering:pixelated;border-radius:0}
${Y} :is(.ym-led-opt,.btn):active{color:${v('btnDText')};${face('btnD', 4)}}
${Y} .led-btn i{background:${v('lcdBg')};border:1px solid ${v('edgeDark')};box-shadow:none} ${Y} .led-btn.on i{background:${v('lcdOn')}!important;box-shadow:0 0 3px ${v('lcdOn')}!important}
${Y} .ym-rs-se{background:none}
/* small things: the search's switch, the line where a dragged song goes, the player's corner */
${W} .lyrs-smart i{background:${v('lcdBg')};border:1px solid ${v('edgeDark')};box-shadow:none} ${W} .lyrs-smart.on i{background:${v('lcdOn')};box-shadow:0 0 3px ${v('lcdOn')}}
${S} .drop-line{background:${v('lcdOn')};box-shadow:0 0 0 1px ${v('lcdBg')}} ${S} #w-main .maingrip{background:none}
/* boxes to type in */
${W} :is(input:not([type]),input[type=text],input[type=search],textarea,select,.chat-in){background:${v('itemBg')};color:${v('itemFg')};${well};caret-color:${v('itemFg')}}
${W} :is(input:not([type]),input[type=text],input[type=search],textarea,.chat-in):focus{outline:1px solid ${v('selBg')};outline-offset:-2px;box-shadow:none}
${W} :is(input,textarea)::placeholder{color:${v('itemDim')};opacity:1}
${W} :is(input,textarea)::selection{background:${v('selBg')};color:${v('selText')}}
${W} input:is([type=checkbox],[type=radio],[type=range]){accent-color:${v('selBg')}}
/* my playlists and Settings */
${W} .mx-list{color:${v('itemFg')}} ${W} .mx-list:not(.sel):hover{background:${v('hovBg')}}
${W} :is(.mx-list,.mx-song).sel{background:${v('selBg')} ${sheen};color:${v('selText')}}
${W} #skb-list .skb-sec{background:${v('winBg')};color:${v('winText')}} ${W} .mx-head{background:${v('lcdBg')};color:${v('lcdText')};padding:1px 6px;${well}} ${W} .mx-empty{color:${v('itemDim')}} ${W} .mx-note{color:${v('winDim')}}
${W} .set-head{color:${v('headText')};background:${v('headBg')} ${sheen};box-shadow:inset 0 1px 0 ${v('headLight')},inset 0 -1px 0 ${v('headDark')}}
${W} .set-row{color:${v('itemFg')}} ${W} .set-val{color:${v('curText')}}
${W} .set-row:is(:hover,:focus-visible){background:${v('hovBg')}}
${W} .set-row.open{background:${v('selBg')};color:${v('selText')}} ${W} .set-row.open :is(.set-val,.set-ar){color:inherit}
${W} .set-sub{border-color:${v('divider')}} ${W} #set-list hr{border-top-color:${mix('divider', 60, 'transparent')}}
${W} .set-led{background:${v('lcdBg')};border:1px solid ${v('itemDim')};box-shadow:inset 1px 1px 1px #0006}
${W} .set-led.on{background:${v('lcdOn')};box-shadow:inset 0 0 0 1px ${v('lcdBg')}}
${S}.sk-glow :is(.win.lib,.win.dlg) .set-led.on{background:radial-gradient(circle at 35% 30%,#fff9,transparent 45%) ${v('lcdOn')};border-color:${v('edgeDark')};box-shadow:0 0 6px 1px ${v('lcdOn')}}
/* Now Playing, comments, artist, MilkDrop */
${W} .np-art,${W} .np-art.empty{background:${v('lcdBg')}}
${W} .np-info{background:${v('lcdBg')};padding:3px 6px;${well}}
${W} .np-title{color:${v('lcdOn')}} ${W} .np-artist{color:${v('lcdText')}} ${W} .art-name-link:hover{color:${v('lcdOn')}}
${W} .lcdtag{background:${v('lcdBg')};color:${v('lcdText')};${well}}
${W} :is(.lyr-src,.md-name){color:${v('winDim')}} ${W} .lyr-song{color:${v('winText')}}
${W} .lyrth-skin .lyr-text{border-radius:0;${well};background:${v('lcdBg')}} ${W} .lyrth-skin :is(.lyr-line,.lyr-plain){color:${v('lcdText')}} ${W} .lyrth-skin .lyr-msg{color:${v('lcdDim')}}
${W} .lyrth-skin .lyr-line.on,${W} .lyrth-skin .lyr-line.on span,${W} .lyrth-skin .lyr-line.on.words :is(.w,.w.ar){color:${v('lcdOn')}}
${W} .chat-my-ts{color:${v('winDim')}}
${W} .chat-body.lyrth-skin .chat-log{background:${v('lcdBg')};color:${v('lcdText')};${well}} ${W} .chat-body.lyrth-skin .chat-topic{background:${v('headBg')};color:${v('headText')};${well}}
${W} .chat-body.lyrth-skin :is(.chat-ts,.chat-sys,.ytc-time,.ytc-like-btn){color:${v('lcdDim')}} ${W} .chat-body.lyrth-skin :is(.ytc-user,.ytc-head,.chat-jump){color:${v('lcdOn')}} ${W} .chat-body.lyrth-skin .ytc-text{color:${v('lcdText')}}
${W} .art-hname{color:#fff} ${W} .art-hero{background-color:${v('lcdBg')}}
${W} .art-shade{background:linear-gradient(180deg,transparent 40%,#000a 75%,${v('itemBg')} 100%)}
${W} .art-h{color:${v('headText')};background:${v('headBg')};padding:1px 6px;box-shadow:inset 1px 1px 0 ${v('headLight')},inset -1px -1px 0 ${v('headDark')}}
${W} :is(.art-about,.art-rel .t){color:${v('itemFg')}} ${W} :is(.art-msg,.art-src,.art-rel .y){color:${v('itemDim')}}
${W} :is(.art-about,.art-facts,.login,.about-box,.dlg-msg) a{color:${v('curText')};text-decoration:underline}
${W} .art-facts{background:${mix('itemFg', 8, 'transparent')};border-color:${v('divider')};border-radius:0;color:${v('itemFg')}}
${W} .art-genres span{background:${v('lcdBg')};color:${v('lcdText')};border-color:${v('divider')};border-radius:0}
${W} .art-rel img,${W} .art-rel .noimg{border-color:${v('edgeDark')};background:${v('lcdBg')};color:${v('lcdDim')}} ${W} .art-rel:hover img{box-shadow:0 0 0 1px ${v('selBg')}}
/* signing in, dialogs, song search, downloads, About */
${W} .login :is(h2,b){color:${v('itemFg')}} ${W} .login .note{color:${v('itemDim')}} ${W} .login code{background:${v('lcdBg')};color:${v('lcdText')}}
${W} :is(.dlg-f,.dlg-note,.svc-remember){color:${v('winText')}} ${W} .dlg-msg{background:${v('itemBg')};color:${v('itemFg')}}
${W} .dlg-img{background:${v('lcdBg')};${well}}
${W} :is(.spf-pick-t,.lyrs-t){color:${v('itemFg')}} ${W} :is(.spf-pick-s,.spf-pick-d){color:${v('itemDim')}} ${W} .spf-pick-row img{background:${v('lcdBg')}}
${W} .spf-list .idl-empty{color:${v('itemDim')}} ${W} .spf-pick-row{border-bottom-color:${mix('divider', 60, 'transparent')}} ${W} .spf-pick-row:hover{background:${v('hovBg')}}
${W} .spf-pick-row.on{background:${v('selBg')}} ${W} .spf-pick-row.on :is(.spf-pick-t,.spf-pick-s,.spf-pick-d){color:${v('selText')}}
${W} .svc-btn{color:${v('btnText')}} ${W} .svc-btn:focus{outline-color:${v('btnText')}}
/* menus: the window's colours, raised, the selection for the line under the mouse */
${S} .menu{background:${v('winBg')};color:${v('winText')};border:1px solid;border-color:${v('edgeLight')} ${v('edgeDark')} ${v('edgeDark')} ${v('edgeLight')};outline:1px solid #000;box-shadow:3px 3px 0 #0006}
${S} .menu.cols{column-rule-color:${v('divider')}}
${S} .menu .mi.hot{background:${v('selBg')} ${sheen};color:${v('selText')}}
${S} .menu .mi.dis,${S} .menu .mi.dis.hot{color:${mix('winText', 50, v('winBg'))};background:none;text-shadow:none}
${S} .menu hr{border-top:1px solid ${v('edgeDark')};border-bottom:1px solid ${v('edgeLight')}}
${S} .menu .ms{background:${v('winBg')};border-color:${v('divider')}} ${S} .menu .ms.off{color:${mix('winText', 45, v('winBg'))}}
`;
})();
