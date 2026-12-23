/* ---------- Skins: classic Winamp 2 skins (.wsz) ----------
   A .wsz is a ZIP of pictures (BMP) and a few text files. Soranix's player, equalizer and playlist
   copy Winamp 2's layout, so a skin's pictures go straight onto them, at Winamp's own positions
   (the same sprite map Winamp, Webamp and spotifast use). The other windows (library, lyrics,
   queue...) wear the skin's general window frame (gen.bmp) and colours (genex.bmp, pledit.txt),
   as Winamp's own extra windows did; a skin without those keeps Soranix's frame, in its colours.
   Skins live in the Skins folder (Skin browser > Open the skins folder), or drop a .wsz on Soranix.
   Loaded before app.js; started from boot (skinStart). */
const SKIN = { on: false, name: '', img: {}, url: {}, cut: {}, colors: {}, vis: [], ready: null };

/* ---- reading a .wsz: a ZIP (stored or deflated), names in any case. Skins were made with 25 years of different programs, so the
   reader is forgiving: a damaged or cut-off file loses only what is damaged, a ZIP without its list at the end is read from the
   front, a skin may sit in a folder (or several in one file: the most complete one is worn) and Mac's hidden doubles are left out */
const SKIN_PICS = ['main', 'titlebar', 'cbuttons', 'shufrep', 'posbar', 'volume', 'balance', 'monoster', 'playpaus', 'numbers', 'nums_ex', 'text', 'eqmain', 'eq_ex', 'pledit', 'gen', 'genex'];
const skinBytes = async (blob, a, b) => new Uint8Array(await blob.slice(a, Math.min(b, blob.size)).arrayBuffer());
// what is in a ZIP: [{ name, at (its place), size, method, locked }]. Only the list is read, so a file of a gigabyte is no problem
async function zipList(blob) {
  const out = [], text = d => new TextDecoder().decode(d).replace(/\\/g, '/');
  const from = Math.max(0, blob.size - 65557), tail = await skinBytes(blob, from, blob.size), t = new DataView(tail.buffer);
  let e = tail.length - 22; while (e >= 0 && t.getUint32(e, true) !== 0x06054b50) e--;
  if (e >= 0) {
    const size = t.getUint32(e + 12, true), said = t.getUint32(e + 16, true), real = from + e - size;   // (something in front of the ZIP moves everything)
    for (const start of new Set([said, real])) {
      if (start < 0 || start >= blob.size) continue;
      const d = await skinBytes(blob, start, from + e), v = new DataView(d.buffer), shift = start === said ? 0 : real - said;
      for (let p = 0; p + 46 <= d.length && v.getUint32(p, true) === 0x02014b50;) {
        const len = v.getUint16(p + 28, true);
        out.push({ name: text(d.subarray(p + 46, p + 46 + len)), at: v.getUint32(p + 42, true) + shift, size: v.getUint32(p + 20, true), method: v.getUint16(p + 10, true), locked: !!(v.getUint16(p + 8, true) & 1) });
        p += 46 + len + v.getUint16(p + 30, true) + v.getUint16(p + 32, true);
      }
      if (out.length) return out;
    }
  }
  if (blob.size > 6e7) return out;
  // no list, or a broken one: file after file from the front
  const d = await skinBytes(blob, 0, blob.size), v = new DataView(d.buffer), sig = p => p + 4 <= d.length && d[p] === 0x50 && d[p + 1] === 0x4b && [0x04034b50, 0x02014b50, 0x08074b50, 0x06054b50].includes(v.getUint32(p, true));
  for (let p = 0; p + 30 <= d.length; p++) {
    if (d[p] !== 0x50 || v.getUint32(p, true) !== 0x04034b50) continue;
    const len = v.getUint16(p + 26, true), start = p + 30 + len + v.getUint16(p + 28, true), flags = v.getUint16(p + 6, true); let size = v.getUint32(p + 18, true);
    if (!size || start + size > d.length) { let q = start; while (q < d.length && !sig(q)) q++; size = Math.max(0, q - start); }
    out.push({ name: text(d.subarray(p + 30, p + 30 + len)), at: p, size, method: v.getUint16(p + 8, true), locked: !!(flags & 1) });
    p = Math.max(p, start + size - 1);
  }
  return out;
}
// one file out of it. A damaged one gives what could be read
async function zipRead(blob, x, most = 6e7) {
  let d = await skinBytes(blob, x.at, x.at + x.size + 2048);
  if (d.length < 30) throw new Error('cut off');
  const v = new DataView(d.buffer), here = v.getUint32(0, true) === 0x04034b50 || (!x.at && new TextDecoder().decode(d.subarray(30, 30 + v.getUint16(26, true))).replace(/\\/g, '/') === x.name); if (!here) throw new Error('damaged');
  const start = 30 + v.getUint16(26, true) + v.getUint16(28, true);
  if (start + x.size > d.length) d = await skinBytes(blob, x.at, x.at + start + x.size);
  const raw = d.subarray(start, start + x.size);
  if (x.method === 0) return raw.slice();
  if (x.method !== 8) throw new Error('packed in a way Soranix can\'t read');
  const r = new Blob([raw]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader(), parts = []; let n = 0;
  try { for (;;) { const { done, value } = await r.read(); if (done) break; parts.push(value); n += value.length; if (n > most) { r.cancel().catch(() => {}); break; } } }
  catch (e) { if (!n) throw e; }
  const out = new Uint8Array(n); let p = 0; for (const c of parts) { out.set(c, p); p += c.length; }
  return out;
}
/* a modern skin (.wal: wal.js) has a skin.xml, and its files are named with their folders. Which one is it: the skin.xml nearest the top,
   or -1. (a classic skin with a stray one next to its main.bmp stays a classic skin) */
function skinModern(names) {
  const at = names.map((n, i) => [n.split('/').length, i]).filter(([, i]) => skinBase(names[i]) === 'skin.xml').sort((a, b) => a[0] - b[0])[0]; if (!at) return -1;
  const dir = skinDir(names[at[1]]); return names.some(n => skinDir(n) === dir && skinBase(n) === 'main.bmp') ? -1 : at[1];
}
async function unzipModern(blob, list, at) {
  const dir = skinDir(list[at].name), files = {}, want = list.filter(x => x.name.toLowerCase().startsWith(dir) && !x.locked && /\.(xml|png|bmp|jpe?g|gif|maki|ttf|otf)$/i.test(x.name)).slice(0, 3000); let room = 8e7;
  if (list[at].locked) throw new Error('it is locked with a password');
  for (let i = 0; i < want.length && room > 0; i += 16) await Promise.all(want.slice(i, i + 16).map(async x => { try { const b = await zipRead(blob, x, 3e7); if ((room -= b.length) > 0) files[x.name.slice(dir.length).toLowerCase()] = b; } catch {} }));
  return files;
}
// a Windows Media Player skin (.wmz: wmz.js) has a .wms
async function unzipWmz(blob, list) {
  const files = Object.create(null), want = list.filter(x => !x.locked && /\.(wms|js|png|bmp|jpe?g|gif)$/i.test(x.name)).slice(0, 3000); let room = 1.2e8;
  if (list.find(x => /\.wms$/i.test(x.name)).locked) throw new Error('it is locked with a password');
  for (let i = 0; i < want.length && room > 0; i += 16) await Promise.all(want.slice(i, i + 16).map(async x => { try { const b = await zipRead(blob, x, 3e7); if ((room -= b.length) > 0) files[walPath(x.name)] = b; } catch {} }));
  return files;
}
const skinWmz = files => Object.keys(files).some(k => k.endsWith('.wms'));
const skinReal = x => !x.name.endsWith('/') && !/(^|\/)(__MACOSX\/|\._)/i.test(x.name);
const skinBase = n => n.split('/').pop().toLowerCase(), skinDir = n => n.slice(0, n.lastIndexOf('/') + 1).toLowerCase();
/* which files are the skin: name -> its place in the list. The folder with the player's picture and the most of the others; what it doesn't
   have may come from folders that aren't a skin of their own (cursors/, readme/). null: no skin here */
function skinPick(names) {
  const dirs = {}; names.forEach((n, i) => { (dirs[skinDir(n)] ||= {})[skinBase(n)] = i; });
  const has = (d, k) => (d[k + '.bmp'] ?? d[k + '.png']) != null, score = d => SKIN_PICS.filter(k => has(d, k)).length + (has(d, 'main') ? 100 : 0);
  const all = Object.values(dirs).map(d => [d, score(d)]).sort((a, b) => b[1] - a[1]);
  if (!all.length || all[0][1] < 3) return null;   // (three pictures and no main.bmp: still a skin, the player is borrowed)
  const out = { ...all[0][0] };
  for (const [d, n] of all.slice(1)) if (n < 100) for (const [k, i] of Object.entries(d)) out[k] ??= i;
  return out;
}
async function unzipSkin(buf, inner) {
  const blob = new Blob([buf]), list = (await zipList(blob)).filter(skinReal);
  if (!list.length) throw new Error('not a ZIP file, or a damaged one');
  const modern = skinModern(list.map(x => x.name)); if (modern >= 0) return unzipModern(blob, list, modern);
  if (list.some(x => /\.wms$/i.test(x.name))) return unzipWmz(blob, list);
  const pick = skinPick(list.map(x => x.name)), files = {};
  if (!pick) {   // (a skin inside the ZIP)
    const z = !inner && list.find(x => /\.(wsz|wal|wmz|zip)$/i.test(x.name) && !x.locked);
    return z ? unzipSkin(await zipRead(blob, z), true) : files;
  }
  if (Object.values(pick).every(i => list[i].locked || !/\.(bmp|png)$/i.test(list[i].name))) throw new Error('it is locked with a password');
  await Promise.all(Object.entries(pick).map(async ([k, i]) => { if (!list[i].locked) try { files[k] = await zipRead(blob, list[i]); } catch {} }));
  return files;
}
const skinText = b => b ? new TextDecoder('latin1').decode(b) : '';
// pledit.txt: [Text] Normal=#00FF00 ... (also in quotes, without the #, with a zero missing or an o for a zero)
function skinIni(t) {
  const o = {};
  for (const l of t.split(/\r\n?|\n/)) {
    const m = /^\s*([A-Za-z]+)\s*=\s*["']?\s*#?\s*([0-9a-fo]{3,8})(?![0-9a-z])/i.exec(l); if (!m) continue;
    let h = m[2].replace(/o/gi, '0'); if (h.length === 3) h = [...h].map(c => c + c).join('');
    o[m[1].toLowerCase()] = '#' + h.padStart(6, '0').slice(0, 6);
  }
  return o;
}
/* viscolor.txt: 24 lines "r,g,b" (some with tabs or spaces between, or a word in front). Many skins leave the last ones out: a missing
   peak colour is the last one's, more than that is Winamp's own */
const SKIN_VIS0 = '0,0,0 24,33,41 239,49,16 206,41,16 214,90,0 214,102,0 214,115,0 198,123,8 222,165,24 214,181,33 189,222,41 148,222,33 41,206,16 50,190,16 57,181,16 49,156,8 41,148,0 24,132,8 255,255,255 214,214,222 181,189,189 160,170,175 148,156,165 150,150,150'.split(' ').map(c => `rgb(${c})`);
function skinVisColors(t) {
  const out = t.split(/\r\n?|\n/).map(l => /^[^\d/;]*(\d{1,3})\s*[,.;\s]\s*(\d{1,3})\s*[,.;\s]\s*(\d{1,3})/.exec(l)).filter(Boolean).map(m => `rgb(${m.slice(1, 4).map(v => Math.min(255, +v)).join(',')})`);
  if (out.length < 3) return [];
  while (out.length < 24) out.push(out.length === 23 ? out[22] : SKIN_VIS0[out.length]);
  return out;
}

/* ---- pictures: every BMP as a URL (whole sheets, used with background-position), plus cut-out
   pieces for the frames that repeat (CSS can't crop one sheet into several layers) */
async function skinLoadImages(files) {
  const img = {}, url = {};
  for (const [n, b] of Object.entries(files)) {
    if (!/\.(bmp|png)$/.test(n)) continue;
    const key = n.replace(/\.(bmp|png)$/, '');
    const blob = new Blob([b], { type: n.endsWith('.png') ? 'image/png' : 'image/bmp' });
    try { img[key] = await createImageBitmap(blob); url[key] = URL.createObjectURL(blob); } catch {}
  }
  return { img, url };
}
// (small pictures that are read right back: kept in ordinary memory, not sent to the graphics card and fetched again)
const SKIN_READ = { willReadFrequently: true };
function skinCut(bm, x, y, w, h) {
  if (!bm || x + w > bm.width || y + h > bm.height) return '';
  const c = document.createElement('canvas'); c.width = w; c.height = h;
  c.getContext('2d', SKIN_READ).drawImage(bm, x, y, w, h, 0, 0, w, h);
  return c.toDataURL();
}
function skinPixel(bm, x, y) {
  if (!bm || x >= bm.width || y >= bm.height) return '';
  const c = document.createElement('canvas'); c.width = c.height = 1;
  const g = c.getContext('2d', SKIN_READ); g.drawImage(bm, x, y, 1, 1, 0, 0, 1, 1);
  const [r, gg, b] = g.getImageData(0, 0, 1, 1).data;
  return `rgb(${r},${gg},${b})`;
}
// the colours in a part of a skin picture, most common first (["r,g,b", count])
function skinColors(bm, x, y, w, h) {
  if (!bm || x >= bm.width || y >= bm.height) return [];
  w = Math.min(w, bm.width - x); h = Math.min(h, bm.height - y);
  const c = document.createElement('canvas'); c.width = w; c.height = h;
  const g = c.getContext('2d', SKIN_READ); g.drawImage(bm, x, y, w, h, 0, 0, w, h);
  const d = g.getImageData(0, 0, w, h).data, n = {};
  for (let i = 0; i < d.length; i += 4) { const k = `${d[i]},${d[i + 1]},${d[i + 2]}`; n[k] = (n[k] || 0) + 1; }
  return Object.entries(n).sort((a, b) => b[1] - a[1]);
}
// the colour of the skin's own LCD letters (text.bmp): in its top row of letters the background is
// the most common colour, the letters the most common of the rest that stands apart from it (not a
// second background shade). Soranix draws the title on main.bmp's display, so it has to read there
// too: if it doesn't, another of text.bmp's colours, or green, white or black, that does.
function skinTextColor(bm, main) {
  const n = skinColors(bm, 0, 0, 155, 6);
  const rgb = ([k]) => `rgb(${k})`, rest = n.slice(1).map(rgb);
  // (no text.bmp, or one without letters: Soranix's green, checked the same way)
  let col = n.length ? rest.find(c => skinContrast(c, rgb(n[0])) >= 2) || rest[0] || '#00e000' : '#00e000';
  const under = skinColors(main, 111, 27, 154, 6)[0];
  if (under && !(skinContrast(col, rgb(under)) >= 2))
    col = [...rest, '#00e000', '#ffffff', '#000000'].find(c => skinContrast(c, rgb(under)) >= 3) || col;
  return col;
}

// how well two colours (#rrggbb or rgb()) stand apart: 1 = the same, 21 = black on white
function skinContrast(a, b) {
  const lum = c => {
    const v = /^#[0-9a-f]{6}/i.test(c) ? [1, 3, 5].map(k => parseInt(c.slice(k, k + 2), 16)) : (String(c).match(/\d+/g) || []).slice(0, 3).map(Number);
    const [R, G, B] = v.map(x => (x /= 255) <= .03928 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4);
    return v.length === 3 ? .2126 * R + .7152 * G + .0722 * B : NaN;
  };
  const x = lum(a), y = lum(b);
  return (Math.max(x, y) + .05) / (Math.min(x, y) + .05);
}
// the search tab you're on (Songs / Artists...): in the skin's selection colour, or in the buttons'
// colours turned round when that is too close to the other tabs' colour; its text one that reads there
function skinTabOn(col) {
  const bg = !col.headBg || skinContrast(col.selBg, col.headBg) >= 1.25 ? col.selBg : col.btnText;
  const text = [col.itemFg, col.headBg, '#ffffff', '#000000'].find(t => t && skinContrast(t, bg) >= 3) || col.itemFg;
  return { tabOnBg: bg, tabOnText: text };
}

/* A skin without gen.bmp (many have none) left every window but the player, Equalizer and playlist plain. Settings >
   "Frame the other windows like the playlist" (on by default) makes their frame from the playlist's own (pledit.bmp), as
   skin authors make gen.bmp from it: the playlist without its buttons and scrollbar. pledit.bmp's layout is fixed, so this
   works for any skin:
   - the title: the playlist's corners and its bar's stretch, 20 rows (the bar's 14, and the 6 below it with the top of the
     line round the content). Under the bar, the stretch that continues the corner's line (the plain tile, or the title
     piece: Technics draws the line grey in the tile, its own colour in the corner and the title piece)
   - the sides: the playlist's (12 columns); the right one without the scrollbar's 8 columns (5..12), as Winamp5 Classified
     and Bento draw their gen.bmp's
   - the bottom: the playlist's bottom bar without its buttons (between its first 11 and last 20 columns, the stretch tile's
     rows): the rows with the line under the content (0..3), one row of the band, and the rows from where the resize grip
     starts (its corner's first row that changes from row 13; the scroll arrows above it go) to the bottom, the feet (the
     last 4 rows, within 30 columns of each corner) included. Technics: 19 rows; a skin with a big grip, more */
const skinGenFill = () => LS.get('skinGenFill', true);
// where the grip starts and which stretch goes under the title, from the playlist's pixels (at(x, y) -> [r, g, b])
function skinGenPlan(at) {
  const near = (a, b) => Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), Math.abs(a[2] - b[2])) <= 40;
  let grip = 38;
  for (let y = 14; y < 38 && grip === 38; y++) for (let x = 256; x < 276; x++) if (!near(at(x, 72 + y), at(x, 72 + 13))) { grip = y; break; }
  const rows = [0, 1, 2, 3, 4]; for (let y = grip; y < 38; y++) rows.push(y);
  const off = x0 => { let d = 0; for (let y = 14; y < 20; y++) { const a = at(24, y), b = at(x0, y); d += Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]); } return d; };
  // (a title piece with a drawing that hangs under the bar would be repeated along the window: then the plain stretch)
  const drawn = x0 => { let n = 0; for (let y = 14; y < 20; y++) for (let x = 1; x < 100; x++) if (!near(at(x0 + x, y), at(x0 + x - 1, y))) n++; return n; };
  return { grip, rows, titleUnder: off(26) < off(127) && drawn(26) < 40 };
}
/* Some skins have a drawing in the bottom's stretch tile (Megaman 2 a small Megaman, others the edge of a big picture). It's meant for one
   place in a wide playlist; along a whole window it is the same cut-off figure over and over. at(x, y) -> [r, g, b] of the playlist's
   pixels. Returns null for a plain tile (or a small pattern, made to repeat), or the rows of a calm bottom:
   - the tile's own rows without the drawing: the line under the content, some of the band, the edge at the bottom
   - a tile that is a picture up to its top: the left side turned, so the frame goes round as one
   side: the rows come from the side; rows: [r, g, b] from top to bottom; band: the plain colour */
const skinSideBottom = at => {
  const mid = l => [0, 1, 2].map(k => l.map(c => c[k]).sort((a, b) => a - b)[l.length >> 1]), rows = Array.from({ length: 12 }, (_, i) => mid(Array.from({ length: 29 }, (_, y) => at(11 - i, 42 + y))));
  return { side: true, band: mid(rows), rows };
};
function skinCalmBottom(at) {
  const off = (a, b) => Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), Math.abs(a[2] - b[2])) > 24;
  const mid = l => [0, 1, 2].map(k => l.map(c => c[k]).sort((a, b) => a - b)[l.length >> 1]);
  const tile = Array.from({ length: 38 }, (_, y) => Array.from({ length: 25 }, (_, x) => at(179 + x, y)));
  const mids = tile.map(mid), odd = tile.map((r, y) => r.filter(c => off(c, mids[y])).length);
  if (odd.filter(n => n > 3).length < 10) return null;
  for (let s = 1; s <= 8; s++) { let n = 0; for (const r of tile) for (let x = 0; x + s < 25; x++) if (off(r[x], r[x + s])) n++; if (n < 38 * 25 * .03) return null; }
  const count = {}; for (const c of tile.slice(4, 34).flat()) { const k = c.map(v => v >> 3).join(); (count[k] ||= []).push(c); }   // (the band: the colour most of it has)
  const band = mid(Object.values(count).sort((a, b) => b.length - a.length)[0]), plain = y => (odd[y] <= 12 ? mids[y] : band);
  if ([0, 1, 2, 3].some(y => odd[y] > 12)) return { ...skinSideBottom(at), band };
  return { side: false, band, rows: [0, 1, 2, 3].map(plain).concat(Array(8).fill(band), [34, 35, 36, 37].map(plain)) };
}
/* The bottom's stretch shows only in a playlist wider than Winamp's own, so many authors never drew it: it is still white, or another skin's.
   Then it has nothing to do with the pieces it goes between, on either side */
function skinTileOdd(at) {
  const mid = l => [0, 1, 2].map(k => l.map(c => c[k]).sort((a, b) => a - b)[l.length >> 1]), off = (a, b) => Math.max(...a.map((v, k) => Math.abs(v - b[k])));
  let l = 0, r = 0;
  for (let y = 4; y < 34; y++) {
    const t = mid(Array.from({ length: 25 }, (_, x) => at(179 + x, y)));
    l += off(t, mid([121, 122, 123, 124].map(x => at(x, 72 + y)))); r += off(t, mid([126, 127, 128, 129].map(x => at(x, 72 + y))));
  }
  return Math.min(l, r) / 30 > 48;
}
const skinBottom = at => (skinTileOdd(at) ? { ...skinSideBottom(at), odd: true } : skinCalmBottom(at));
function skinGenFromPlaylist(p) {
  if (!p || !skinGenFill() || p.width < 276 || p.height < 110) return null;
  const canvas = (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; const g = c.getContext('2d', SKIN_READ); g.imageSmoothingEnabled = false; return [c, g]; };
  const [, sg] = canvas(p.width, p.height); sg.drawImage(p, 0, 0);
  const px = sg.getImageData(0, 0, p.width, p.height).data;
  const { grip, rows, titleUnder } = skinGenPlan((x, y) => { const i = (y * p.width + x) * 4; return [px[i], px[i + 1], px[i + 2]]; });
  const draw = (w, h, f) => { const [c, g] = canvas(w, h); f(g); return c.toDataURL(); };
  const put = (g, sx, sy, sw, sh, dx, dy) => g.drawImage(p, sx, sy, sw, sh, dx, dy, sw, sh);
  const stretchRow = (g, y, dy, w) => { for (let x = 0; x < w; x += 25) put(g, 179, y, Math.min(25, w - x), 1, x, dy); };
  const noScroll = (g, sx, sy, h, dx, dy) => { put(g, sx, sy, 5, h, dx, dy); put(g, sx + 13, sy, 7, h, dx + 5, dy); };   // 20 columns of a right edge without 5..12
  const title = y0 => {   // (y0: 0 the active row, 21 the inactive one)
    const w = titleUnder ? 100 : 25, under = titleUnder ? 26 : 127;
    return {
      L: draw(25, 20, g => put(g, 0, y0, 25, 20, 0, 0)),
      F: draw(w, 20, g => { for (let x = 0; x < w; x += 25) put(g, 127, y0, 25, 14, x, 0); put(g, under, y0 + 14, w, 6, 0, 14); }),
      R: draw(25, 20, g => { put(g, 153, y0, 25, 14, 0, 0); put(g, under, y0 + 14, 8, 6, 0, 14); put(g, 153, y0 + 14, 5, 6, 8, 14); noScroll(g, 158, y0 + 14, 6, 13, 14); }),
    };
  };
  const calm = skinBottom((x, y) => { const i = (y * p.width + x) * 4; return [px[i], px[i + 1], px[i + 2]]; });
  const calmCut = () => {
    const H = calm.rows.length, css = c => `rgb(${c.join(',')})`, bar = (g, w) => calm.rows.forEach((c, i) => { g.fillStyle = css(c); g.fillRect(0, i, w, 1); });
    // how much of a side goes down on row i: all of it, and at the bottom's edge up to the corner's diagonal
    const upTo = i => (calm.side || H - i <= 4 ? Math.min(12, H - i) : 11), under = css(calm.rows[H - 5]), hatch = skinMix(under, skinContrast(under, '#ffffff') > 3 ? '#ffffff' : '#000000', .65);
    return {
      gB: draw(25, H, g => bar(g, 25)),
      gBL: draw(31, H, g => { bar(g, 31); for (let i = 0; i < H; i++) put(g, 0, 42 + i % 29, upTo(i), 1, 0, i); }),
      gBR: draw(35, H, g => {
        bar(g, 35); for (let i = 0; i < H; i++) for (let k = 0; k < Math.min(upTo(i), calm.side ? 7 : 12); k++) put(g, k < 7 ? 50 - k : 42 - k, 42 + i % 29, 1, 1, 34 - k, i);
        g.fillStyle = hatch; for (const d of [2, 5, 8]) for (let k = 0; k <= d; k++) g.fillRect(32 - k, H - 3 - d + k, 1, 1);
      }),
    };
  };
  const a = title(0), n = title(21), H = calm ? calm.rows.length : rows.length;
  const cut = {
    gTL: a.L, gTF: a.F, gTR: a.R, gTLE: a.F, gTC: a.F, gTRE: a.F,
    gTLi: n.L, gTFi: n.F, gTRi: n.R, gTLEi: n.F, gTCi: n.F, gTREi: n.F,
    gL: draw(12, 29, g => put(g, 0, 42, 12, 29, 0, 0)),
    gR: draw(12, 29, g => noScroll(g, 31, 42, 29, 0, 0)),
    gB: draw(25, H, g => rows.forEach((y, i) => stretchRow(g, y, i, 25))),
    gBL: draw(31, H, g => rows.forEach((y, i) => {
      stretchRow(g, y, i, 31); put(g, 0, 72 + y, 11, 1, 0, i);
      if (y >= 34) put(g, 11, 72 + y, 20, 1, 11, i);
    })),
    gBR: draw(35, H, g => rows.forEach((y, i) => {
      stretchRow(g, y, i, 35);
      if (y >= 34) put(g, 241, 72 + y, 15, 1, 0, i);
      if (y >= grip) put(g, 256, 72 + y, 20, 1, 15, i);                                         // the grip's corner as drawn
      else { put(g, 256, 72 + y, 5, 1, 23, i); put(g, 44, 42 + y % 29, 7, 1, 28, i); }           // above it: the line's corner, then the right edge
    })),
    gClose: draw(9, 9, g => put(g, 52, 42, 9, 9, 0, 0)),
    ...(calm ? calmCut() : {}),
  };
  // (a wide playlist: its bottom goes on in the colours of the piece before)
  if (calm?.odd) cut.plB = draw(25, 38, g => { for (let x = 0; x < 25; x++) put(g, 124, 72, 1, 38, x, 0); });
  return { cut, rows: H };
}

/* a picture of one skin in another's metal: each grey goes to the shade of `to` that `from` has there; lights and other strong colours
   stay. On dark metal what is written dark becomes light, and light places only a little lighter than the metal */
function skinRamp(d, from, to, deep) {   // (deep: what black, the wells, becomes)
  const lum = (r, g, b) => (r * 3 + g * 6 + b) / 10, mid = Math.max(1, lum(...from)), up = Math.max(1, 255 - mid), dark = lum(...to) < 90;
  for (let i = 0; i < d.length; i += 4) {
    const r = d[i], g = d[i + 1], b = d[i + 2]; if (Math.max(r, g, b) - Math.min(r, g, b) > 100) continue;
    const l = lum(r, g, b); if (deep && l < 4) { d.set(deep, i); continue; } const t = l <= mid ? l / mid : (l - mid) / up;
    for (let k = 0; k < 3; k++) d[i + k] = l > mid ? to[k] + (255 - to[k]) * t * (dark ? .3 : .6) : dark ? to[k] + (255 - to[k]) * (1 - t) * .6 : to[k] * t;
  }
  return d;
}
async function skinRecolor(bm, from, to, deep) {
  const c = document.createElement('canvas'); c.width = bm.width; c.height = bm.height;
  const g = c.getContext('2d', SKIN_READ); g.drawImage(bm, 0, 0); const px = g.getImageData(0, 0, c.width, c.height); skinRamp(px.data, from, to, deep); g.putImageData(px, 0, 0);
  const blob = await new Promise(r => c.toBlob(r)); return [await createImageBitmap(blob), URL.createObjectURL(blob)];
}

/* ---- a skin's files and pictures (for wearing it, and for its picture in the Skin browser) */
async function skinRead(name) {
  const bytes = await window.desktop.skins('read', name);
  let files = await unzipSkin(bytes.buffer ? bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) : bytes), wal = null, metal = '';
  const wmz = skinWmz(files); if (wmz || files['skin.xml']) {   // (a modern skin: its own player and equalizer, and classic pictures in its look for the other windows)
    wal = await (wmz ? wmzOpen : walOpen)(files, name); files = {};
    let like; try { like = wmz ? await wmzClassic(wal) : walClassic(wal); } catch (e) { walClose(wal); throw e; } metal = like.metal ? `rgb(${like.metal})` : ''; wal.look = { metal, title: like.title, bg: like.bg };
    for (const [k, c] of Object.entries(like.img)) files[k + '.png'] = new Uint8Array(await (await new Promise(r => c.toBlob(r))).arrayBuffer());
    for (const [k, t] of Object.entries(like.text)) files[k + '.txt'] = new TextEncoder().encode(t);
  }
  const { img, url } = await skinLoadImages(files);
  if (!wal && SKIN_PICS.filter(k => img[k]).length < 3) throw new Error('this isn\'t a Winamp skin (no main.bmp, skin.xml or .wms)');
  // a picture the skin doesn't have (or only a dot in its place, for the frames of the windows): the balance looks like the volume (as in
  // Winamp), the others are the Classic skin's, in this skin's colours
  const small = { pledit: [276, 110], eqmain: [275, 116] };
  const none = ['main', 'titlebar', 'cbuttons', 'shufrep', 'posbar', 'volume', 'monoster', 'playpaus', 'eqmain', 'pledit'].filter(k => !img[k] || (small[k] && (img[k].width < small[k][0] || img[k].height < small[k][1])));
  if (none.length && name !== 'Classic.wsz') try {
    const b = await window.desktop.skins('read', 'Classic.wsz'), more = await unzipSkin(b.buffer ? b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength) : b);
    const got = await skinLoadImages(Object.fromEntries(none.map(k => [k + '.bmp', more[k + '.bmp']]).filter(x => x[1])));
    const own = metal ? [metal] : img.main && skinColors(img.main, 16, 74, 220, 30)[0], was = own && (await skinLoadImages({ 'main.bmp': more['main.bmp'] })), old = was && skinColors(was.img.main, 16, 74, 220, 30)[0];
    if (was) for (const u of Object.values(was.url)) URL.revokeObjectURL(u);
    for (const k of Object.keys(got.img)) {
      if (own && old) try { const [bm, u] = await skinRecolor(got.img[k], skinRgb(old[0]), skinRgb(own[0]), wal && skinRgb(wal.look.bg)), words = wal && k === 'pledit' && await walWords(got.img[k], bm); URL.revokeObjectURL(got.url[k]); got.img[k] = bm; got.url[k] = u; if (words) { URL.revokeObjectURL(u); [got.img[k], got.url[k]] = words; } } catch {}
      if (url[k]) URL.revokeObjectURL(url[k]);
    }
    Object.assign(img, got.img); Object.assign(url, got.url);
  } catch {}
  if (!img.balance && img.volume) { img.balance = img.volume; url.balance = url.volume; }
  return { files, img, url, wal };
}

/* ---- wearing a skin */
let SKIN_TURN = 0;
/* pictures loaded (a broken one doesn't hold up the rest, and nothing waits longer than a second) */
async function skinReady(urls) {
  const all = [...new Set(urls)].filter(Boolean).map(u => { const i = new Image(); i.src = u; return i; });
  await Promise.race([Promise.allSettled(all.map(i => i.decode())), new Promise(r => setTimeout(r, 1000))]);
  return all;
}
async function skinApply(name) {
  const turn = ++SKIN_TURN, { files, img, url, wal } = await skinRead(name);
  if (turn !== SKIN_TURN) { if (wal) walClose(wal); return false; }   // (another one was picked while this one was read)
  const pl = skinIni(skinText(files['pledit.txt']));
  const gx = img.genex?.width >= 77 ? img.genex : null;   // (some have a dot in its place)
  const col = {
    text: skinTextColor(img.text, img.main) || '#00e000',
    plNormal: pl.normal || '#00ff00', plCurrent: pl.current || '#ffffff', plBg: pl.normalbg || '#000000', plSel: pl.selectedbg || '#0000c6',
    // genex.bmp: the colours of Winamp's general windows (media library) at fixed pixels
    itemBg: skinPixel(gx, 48, 0), itemFg: skinPixel(gx, 50, 0), winBg: skinPixel(gx, 52, 0), btnText: skinPixel(gx, 54, 0),
    winText: skinPixel(gx, 56, 0), divider: skinPixel(gx, 58, 0), selBg: skinPixel(gx, 60, 0), headBg: skinPixel(gx, 62, 0), headText: skinPixel(gx, 64, 0),
    scrollFg: skinPixel(gx, 74, 0), scrollBg: skinPixel(gx, 76, 0),
  };
  // without genex.bmp: the playlist's colours stand in
  if (!gx) Object.assign(col, { itemBg: col.plBg, itemFg: col.plNormal, winBg: col.plBg, btnText: col.plNormal, winText: col.plNormal, divider: col.plNormal, selBg: col.plSel, headBg: col.plBg, headText: col.plNormal, scrollFg: col.plNormal, scrollBg: col.plBg });
  // a skin's button text is meant for its own button picture; Soranix draws buttons in the list
  // header's colour, so text that can't be read on it becomes the header's own text colour (or white / black)
  if (col.headBg && !(skinContrast(col.btnText, col.headBg) >= 3))
    col.btnText = [col.headText, '#ffffff', '#000000'].find(t => t && skinContrast(t, col.headBg) >= 4.5) || col.headText;
  Object.assign(col, skinTabOn(col));
  // (a playlist in its background's colour can't be read: the skin's colours, lighter or darker until they can)
  const seen = (c, bg) => (skinContrast(c, bg) >= 3 ? c : skinToned(c, bg, 4.5));
  col.plNormal = seen(col.plNormal, col.plBg); col.plCurrent = seen(col.plCurrent, col.plBg);
  col.plSelText = seen(col.plNormal, col.plSel); col.plSelCur = seen(col.plCurrent, col.plSel);
  const win = skinWinPieces(img, col);   // (buttons, scrollbars: skin-windows.js)
  Object.assign(col, skinWinColors(col, win.face)); [col.lamp, col.lamp2] = win.lamp || []; col.lampMix = skinLight(col.winBg) ? 'multiply' : 'screen';   // (words under it stay readable)
  const eq = img.eqmain;
  col.eqLine = skinPixel(eq, 115, 294 + 9) || skinToned(col.text, `rgb(${(skinColors(eq, 86, 17, 113, 19)[0] || ['0,0,0'])[0]})`, 3);
  const g = img.gen?.width >= 155 && img.gen.height >= 86 ? img.gen : null, p = img.pledit;
  const fromPl = g ? null : skinGenFromPlaylist(p);
  const cut = {
    // playlist frame (pledit.bmp): active (top row) and inactive pieces
    plTL: skinCut(p, 0, 0, 25, 20), plTitle: skinCut(p, 26, 0, 100, 20), plTop: skinCut(p, 127, 0, 25, 20), plTR: skinCut(p, 153, 0, 25, 20),
    plTLi: skinCut(p, 0, 21, 25, 20), plTitlei: skinCut(p, 26, 21, 100, 20), plTopi: skinCut(p, 127, 21, 25, 20), plTRi: skinCut(p, 153, 21, 25, 20),
    plL: skinCut(p, 0, 42, 12, 29), plR: skinCut(p, 31, 42, 20, 29), plBL: skinCut(p, 0, 72, 125, 38), plBR: skinCut(p, 126, 72, 150, 38), plB: skinCut(p, 179, 0, 25, 38),
    plThumb: skinCut(p, 52, 53, 8, 18), plThumbOn: skinCut(p, 61, 53, 8, 18),
    // general windows (gen.bmp)
    ...(g ? {
      gTL: skinCut(g, 0, 0, 25, 20), gTLE: skinCut(g, 26, 0, 25, 20), gTC: skinCut(g, 52, 0, 25, 20), gTRE: skinCut(g, 78, 0, 25, 20), gTF: skinCut(g, 104, 0, 25, 20), gTR: skinCut(g, 130, 0, 25, 20),
      gTLi: skinCut(g, 0, 21, 25, 20), gTLEi: skinCut(g, 26, 21, 25, 20), gTCi: skinCut(g, 52, 21, 25, 20), gTREi: skinCut(g, 78, 21, 25, 20), gTFi: skinCut(g, 104, 21, 25, 20), gTRi: skinCut(g, 130, 21, 25, 20),
      gBL: skinCut(g, 0, 42, 125, 14), gBR: skinCut(g, 0, 57, 125, 14), gB: skinCut(g, 127, 72, 25, 14),
      gL: skinCut(g, 127, 42, 11, 29), gR: skinCut(g, 139, 42, 8, 29), gClose: skinCut(g, 148, 42, 9, 9),
    } : fromPl ? fromPl.cut : {}),
    ...win.cut,
  };
  // its pictures are ready before the old look goes (else the plain look shows for a moment in between)
  const ready = await skinReady([...Object.values(url), ...Object.values(cut)]);
  if (turn !== SKIN_TURN) { if (wal) walClose(wal); return false; }
  skinOff(true);
  const parts = skinPartsOn(img, files, col);   // (what moves and lights up: skin-parts.js)
  if (wal?.look.title && wal.look.metal) parts.vars['--sk-ttl'] = skinReadable(wal.look.metal, 2.5, wal.look.title);
  Object.assign(cut, parts.cut);
  setTimeout(() => ready.length = 0, 1000);   // (kept until they are on the screen)
  // (its mouse cursors, by name)
  const curs = Object.fromEntries(Object.entries(files).filter(([n]) => /\.(cur|ani)$/.test(n)).map(([n, b]) => [n.replace(/\.\w+$/, ''), b]));
  Object.assign(SKIN, { on: true, name, img, url, cut, curs, colors: col, vis: skinVisColors(skinText(files['viscolor.txt'])) });
  const r = document.documentElement.style;
  for (const [k, u] of Object.entries(url)) r.setProperty('--sk-' + k, `url(${u})`);
  for (const [k, u] of Object.entries(cut)) if (u) r.setProperty('--sc-' + k, `url(${u})`);
  for (const [k, c] of Object.entries(col)) if (c) r.setProperty('--sk-c-' + k, c);
  for (const [k, v] of Object.entries(parts.vars)) r.setProperty(k, v);
  if (SKIN.vis?.length) r.setProperty('--sk-c-visBg', SKIN.vis[0]);
  if (fromPl) r.setProperty('--sk-gfb', fromPl.rows);   // (the bottom's height, in the skin's pixels)
  let st = $('#skin-css'); if (!st) { st = document.createElement('style'); st.id = 'skin-css'; document.head.appendChild(st); }
  st.textContent = skinPressCss(SKIN_CSS + SKIN_WIN_CSS + SKIN_PART_CSS) + WAL_CSS;
  document.body.classList.add('skinned');
  document.body.classList.toggle('sk-gen', !!cut.gTL);
  document.body.classList.toggle('sk-genfill', !!fromPl);   // (the frame is made from the playlist's: skinGenFromPlaylist)
  document.body.classList.toggle('sk-pl', !!p && !!cut.plTL);
  document.body.classList.toggle('sk-glow', !skinLight(col.lcdBg, 40)); document.body.classList.toggle('sk-lamp', !!col.lamp);
  document.body.classList.toggle('sk-eq', !!eq); document.body.classList.toggle('sk-eqk', !!eq && eq.height < 290);   // (no pictures of its sliders)
  document.body.classList.toggle('sk-ownlogo', !LS.get('skinBadge', false));
  if (wal) { SKIN.wal = wal; walWear(wal); }
  skinTitles(); skinCursors(); skinRefresh();
  LS.set('skin', name);
  // the lyrics take the skin's colours too (unless another lyrics theme was picked)
  if (typeof setLyricsTheme === 'function') { const t = LS.get('lyrTheme', 'green'); setLyricsTheme(t === 'green' ? 'skin' : t, true); }
  if (typeof setChatTheme === 'function') { const t = LS.get('chatTheme') || LS.get('lyrTheme', 'green'); setChatTheme(t === 'green' ? 'skin' : t, true); }
}
// Settings > Soranix's logo on skins (off: the skin shows its own). Only the picture changes: a
// click in that corner still switches the music service
function setSkinBadge(on) {
  LS.set('skinBadge', on);
  document.body.classList.toggle('sk-ownlogo', SKIN.on && !on);
  showMsg(on ? 'LOGO: SORANIX' : "LOGO: THE SKIN'S OWN", 1500);
}
// Settings > Frame the other windows like the playlist (for skins without a general-window picture)
function setSkinGenFill(on) {
  LS.set('skinGenFill', on);
  if (SKIN.on) skinApply(LS.get('skin', '')).catch(() => {});
  showMsg(on ? 'OTHER WINDOWS: FRAMED' : 'OTHER WINDOWS: PLAIN', 1500);
}
function skinOff(keepName) {
  if (!keepName) SKIN_TURN++;
  if (!SKIN.on && !$('#skin-css')) return;
  if (SKIN.wal) { const w = SKIN.wal; SKIN.wal = null; walClose(w); }
  for (const u of Object.values(SKIN.url)) URL.revokeObjectURL(u);
  const r = document.documentElement.style;
  for (const k of [...r]) if (k.startsWith('--sk-') || k.startsWith('--sc-')) r.removeProperty(k);
  $('#skin-css')?.remove();
  document.body.classList.remove('skinned', 'sk-gen', 'sk-genfill', 'sk-pl', 'sk-eq', 'sk-eqk', 'sk-ownlogo', 'sk-glow', 'sk-lamp', 'sk-vz', 'sk-vzl');
  skinPartsOff();
  Object.assign(SKIN, { on: false, name: '', img: {}, url: {}, cut: {}, curs: {}, colors: {}, vis: [] });
  skinTitles(); skinCursors();
  if (typeof setLyricsTheme === 'function' && LS.get('lyrTheme', 'green') === 'skin') setLyricsTheme('skin', true);   // (shows Default)
  if (typeof setChatTheme === 'function' && (LS.get('chatTheme') || LS.get('lyrTheme', 'green')) === 'skin') setChatTheme('skin', true);
  if (!keepName) { LS.set('skin', ''); skinRefresh(); }
}
// redraw what JavaScript draws (sliders, time, EQ curve)
function skinRefresh() {
  if (typeof skbMark === 'function') skbMark();   // (the Skin browser shows which one is on)
  try { skinPartsSetup(); skinTexts(); skinShade(); } catch (e) { console.warn('skin:', e); }
  lastTimeKey = ''; try { drawTime(); } catch {}
  try { setVol(S.vol, true, true); } catch {}
  try { setBal(LS.get('bal', 0)); } catch {}
  try { eqDraw(); } catch {}
  try { updateSeek?.(); } catch {}
}
// slider backgrounds follow their value, as in Winamp (28 pictures each)
function skinSliders() {
  if (!SKIN.on) return;
  const vol = $('#vol'), bal = $('#bal');
  vol.style.backgroundPosition = `0 ${-15 * Math.round(S.vol / 100 * 27)}px`;
  bal.style.backgroundPosition = `-9px ${-15 * Math.round(Math.abs(LS.get('bal', 0)) / 100 * 27)}px`;
}
function skinEqSliders() {
  if (!SKIN.on) return;
  $$('#eqz-body .vs').forEach(s => {
    const i = +s.dataset.i, v = i < 0 ? EQS.pre : EQS.bands[i], n = Math.max(0, Math.min(27, Math.round((v + 12) / 24 * 27)));
    s.style.backgroundPosition = `${-(13 + (n % 14) * 15)}px ${-(164 + Math.floor(n / 14) * 65)}px`;
  });
}
// the time in the skin's digits (numbers.bmp, or nums_ex.bmp); false = no digits: Soranix's own
function skinTime(c, m, s, lit, minus) {
  const bm = SKIN.img.nums_ex || SKIN.img.numbers; if (!SKIN.on || !bm) return false;
  c.clearRect(0, 0, c.canvas.width, c.canvas.height);
  if (!lit) return true;   // (paused: blinks, like Winamp)
  const str = String(m).padStart(2, '0') + String(s).padStart(2, '0');
  [12, 24, 42, 54].forEach((x, i) => c.drawImage(bm, +str[i] * 9, 0, 9, 13, x, 1, 9, 13));
  if (minus) { if (SKIN.img.nums_ex) c.drawImage(bm, 99, 0, 9, 13, 0, 1, 9, 13); else c.drawImage(bm, 20, 6, 5, 1, 2, 7, 5, 1); }
  return true;
}
// the equalizer's curve, in the skin's colours over its graph
function skinEqCurve(c, W, H, pts) {
  if (!SKIN.on || !SKIN.img.eqmain) return false;
  c.clearRect(0, 0, W, H);
  const own = SKIN.img.eqmain.height >= 313;   // (older skins have no graph: only the line, over their picture)
  if (own) c.drawImage(SKIN.img.eqmain, 0, 294, 113, 19, 0, 0, W, H); else c.fillStyle = SKIN.colors.eqLine;
  // preamp line
  const pre = Math.round((H - 2) * (12 - EQS.pre) / 24 + 1);
  if (own) c.drawImage(SKIN.img.eqmain, 0, 314, 113, 1, 0, pre, W, 1);
  for (let x = 0; x < W; x++) {
    let k = 0; while (k < 8 && pts[k + 1][0] < x) k++;
    const [x0, y0] = pts[k], [x1, y1] = pts[k + 1], t = Math.max(0, Math.min(1, (x - x0) / (x1 - x0))), sm = t * t * (3 - 2 * t);
    const yy = Math.max(0, Math.min(H - 1, Math.round(y0 + (y1 - y0) * sm)));
    // each height has its own colour in the skin (eqmain.bmp, a 1-pixel column)
    if (own) c.drawImage(SKIN.img.eqmain, 115, 294 + Math.min(18, yy), 1, 1, x, yy, 1, 1); else c.fillRect(x, yy, 1, 1);
  }
  return true;
}

/* ---- the skins you have (shown in the Skin browser: skin-browser.js), and dropping a .wsz on Soranix */
let SKIN_LIST = [], SKIN_BUILTIN = [];
// yours, and the ones that come with Soranix: the classic one and its colours first, then the rest
async function skinNames() {
  let mine = [], own = [];
  try { mine = await window.desktop.skins('list'); } catch {}
  try { own = await window.desktop.skins('builtin'); } catch {}
  const old = n => /^Classic\b/i.test(n);
  SKIN_LIST = mine; SKIN_BUILTIN = [...own.filter(old).sort((a, b) => (b === 'Classic.wsz') - (a === 'Classic.wsz')), ...own.filter(n => !old(n))];
}
async function skinUse(n) {
  try { if (await skinApply(n) !== false) showMsg('SKIN: ' + n.replace(/\.(wsz|wal|wmz|zip)$/i, '').replace(/_/g, ' ').toUpperCase(), 2000); }
  catch (e) { skinOff(); winAlert('This skin could not be used: ' + e.message, { title: 'SKIN' }); }
}
async function skinAdd(...files) {
  files = files.filter(f => /\.(wsz|wal|wmz|zip)$/i.test(f.name)); if (!files.length) return showMsg('NOT A SKIN (.WSZ, .WAL OR .WMZ) FILE', 2500);
  try {
    const all = (await Promise.all(files.map(skinsIn))).flat(); if (!all.length) throw new Error('there is no Winamp skin in it');
    if (all.length === 1) { const b = await skinCheck(await all[0].read()); return await skinUse(await window.desktop.skins('add', await skinNamed(all[0].name, b), b)); }
    if (!await winConfirm(`Add these ${all.length} skins to Soranix?`, { title: 'SKIN', ok: 'Add' })) return;
    let n = 0, bad = 0;
    for (const s of all) { try { const b = await skinCheck(await s.read()); await window.desktop.skins('add', await skinNamed(s.name, b), b); n++; } catch { bad++; } if ((n + bad) % 10 === 0) showMsg(`ADDING SKINS: ${n} / ${all.length}`, 3000); }
    showMsg(`SKINS ADDED: ${n}` + (bad ? ` (${bad} NOT)` : ''), 4000); if (n) toggleSkinBrowser(true);
  } catch (e) { winAlert('This skin could not be added: ' + e.message, { title: 'SKIN' }); }
}
// a modern skin that came as a .zip is kept as a .wal, so it stands with the others of its kind
const skinNamed = async (name, b) => { if (!/\.zip$/i.test(name)) return name; const all = (await zipList(new Blob([b]))).filter(skinReal).map(x => x.name); return name.replace(/\.zip$/i, skinModern(all) >= 0 ? '.wal' : all.some(n => /\.wms$/i.test(n)) ? '.wmz' : '.zip'); };
// the skins in a file: itself, or a ZIP of skins (also a big collection: only the list of it is read) -> [{ name, read() -> bytes }]
async function skinsIn(file) {
  const list = (await zipList(file)).filter(skinReal), names = list.map(x => x.name), own = skinModern(names) >= 0 || names.some(n => /\.wms$/i.test(n)) || skinPick(names);
  const z = own ? [] : list.filter(x => /\.(wsz|wal|wmz|zip)$/i.test(x.name) && !x.locked);
  if (!z.length) return [{ name: file.name, read: async () => new Uint8Array(await file.arrayBuffer()) }];
  return z.map(x => ({ name: x.name.split('/').pop(), read: () => zipRead(file, x) }));
}
// a file that can't be worn isn't added, and the skin you have on stays
async function skinCheck(b) {
  const f = await unzipSkin(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength));
  if (skinWmz(f)) { const W = await wmzOpen(f); try { await wmzClassic(W); } finally { walClose(W); } return b; }
  if (f['skin.xml']) { const W = await walOpen(f); try { if (!walLayout(W, 'main')) throw new Error('there is no player in it'); } finally { walClose(W); } return b; }
  if (SKIN_PICS.filter(k => f[k + '.bmp'] || f[k + '.png']).length < 3) throw new Error('this isn\'t a Winamp skin (no main.bmp, skin.xml or .wms)');
  return b;
}
function skinPickFile() {
  const i = document.createElement('input'); i.type = 'file'; i.accept = '.wsz,.wal,.wmz,.zip'; i.multiple = true;
  i.onchange = () => i.files[0] && skinAdd(...i.files); i.click();
}
async function skinRemove(n = SKIN.name) {
  if (!n) return;
  if (!await winConfirm(`Remove the skin "${n}" from Soranix's skins folder?`, { title: 'SKIN', ok: 'Remove' })) return;
  if (n === SKIN.name) skinOff(); await window.desktop.skins('remove', n).catch(() => {}); showMsg('SKIN REMOVED', 1500);
}
function skinStart() {
  if (!window.desktop?.skins) return;
  // a .wsz dropped on Soranix: installed and worn
  addEventListener('dragover', e => { if ([...(e.dataTransfer?.types || [])].includes('Files')) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } });
  addEventListener('drop', e => {
    const f = [...(e.dataTransfer?.files || [])].filter(f => /\.(wsz|wal|wmz|zip)$/i.test(f.name)); if (!f.length) return;
    e.preventDefault(); e.stopPropagation(); skinAdd(...f);
  }, true);
  // (the windows stay hidden until it's on: no flash of Soranix's own look on start or when
  // switching service, which restarts the page)
  // A new installation starts with Soranix's own look, "Soranix (no skin)": its buttons have their names on
  // them, easier to learn than Winamp's. (Up to 1.0.349 it was the Classic skin; who wears a skin keeps it.)
  // (started with --no-skin: off, once. The page also starts again when you switch service, with the skin you picked since)
  if (window.desktop?.noSkin && !sessionStorage.getItem('noSkin')) { sessionStorage.setItem('noSkin', '1'); LS.set('skin', ''); }
  if (location.hash === '#no-skin') { LS.set('skin', ''); history.replaceState(null, '', location.pathname); }   // (main.js: the page crashed twice)
  const n = LS.get('skin', ''); if (n) SKIN.ready = skinApply(n).catch(e => { console.warn('skin:', e); window.__skinErr = String(e?.stack || e); skinOff(); });
}

/* ---- the skin's look. Positions are Winamp 2's (the body starts under the 14 px title bar). */
const SKIN_CSS = `
body.skinned .classic .zoom, body.skinned .classic .title, body.skinned .classic .body{image-rendering:pixelated}
/* ===== main window (main.bmp, titlebar.bmp, cbuttons.bmp...) ===== */
body.skinned #w-main:not(.minibar):not(.shaded) .zoom{background:var(--sk-main) 0 0 no-repeat;border:none;box-shadow:none;height:116px}
body.skinned #w-main:not(.minibar) .title{position:relative;padding:0;background:var(--sk-titlebar) -27px 0 no-repeat}
body.skinned #w-main:not(.active):not(.minibar) .title{background-position:-27px -15px}
body.skinned #w-main.shaded .title{background-position:-27px -29px}
body.skinned #w-main:not(.active).shaded .title{background-position:-27px -42px}
body.skinned #w-main:not(.minibar) .title .ridge, body.skinned #w-main:not(.minibar) .title .tname{visibility:hidden}
body.skinned #w-main:not(.minibar) .tbtn{position:absolute;top:3px;background:none;border:none;box-shadow:none;color:transparent}
body.skinned #w-main .tbtn[data-act=menu]{left:6px} body.skinned #w-main .tbtn[data-act=menu]:active{background:var(--sk-titlebar) 0 -9px}
body.skinned #w-main .tbtn[data-act=minimize]{left:244px} body.skinned #w-main .tbtn[data-act=minimize]:active{background:var(--sk-titlebar) -9px -9px}
body.skinned #w-main .tbtn[data-act=shade]{left:254px} body.skinned #w-main .tbtn[data-act=shade]:active{background:var(--sk-titlebar) 0 -27px}
body.skinned #w-main .tbtn[data-act=close]{left:264px} body.skinned #w-main .tbtn[data-act=close]:active{background:var(--sk-titlebar) -18px -9px}
body.skinned #w-main .tbtn[data-act=mini]{left:234px;width:9px;opacity:0}
body.skinned #w-main .main-body{height:102px;background:none}
body.skinned #w-main .lcd{background:none;box-shadow:none;border:none}
body.skinned #w-main .clutter{left:1px;top:0;height:43px;background:var(--sk-titlebar) -304px 0 no-repeat;box-shadow:none;border:none}
body.skinned #w-main .clutter i{color:transparent}
/* each letter at its own spot; lit while it's on (A: always on top, D: double size) or pressed,
   from the skin's lit letters (titlebar.bmp, the staircase under the bar) */
body.skinned #w-main .clutter{display:block}
body.skinned #w-main .clutter i{position:absolute;left:0;width:8px;transform:none!important}
body.skinned #w-main .clutter i[data-cl=o]{top:3px;height:8px} body.skinned #w-main .clutter i[data-cl=a]{top:11px;height:7px}
body.skinned #w-main .clutter i[data-cl=i]{top:18px;height:7px} body.skinned #w-main .clutter i[data-cl=d]{top:25px;height:8px}
body.skinned #w-main .clutter i[data-cl=v]{top:33px;height:7px}
body.skinned #w-main .clutter i[data-cl=o]:active{background:var(--sk-titlebar) -304px -47px}
body.skinned #w-main .clutter i[data-cl=a].on,body.skinned #w-main .clutter i[data-cl=a]:active{background:var(--sk-titlebar) -312px -55px}
body.skinned #w-main .clutter i[data-cl=i]:active{background:var(--sk-titlebar) -320px -62px}
body.skinned #w-main .clutter i[data-cl=d].on,body.skinned #w-main .clutter i[data-cl=d]:active{background:var(--sk-titlebar) -328px -69px}
body.skinned #w-main .clutter i[data-cl=v]:active{background:var(--sk-titlebar) -336px -77px}
body.skinned #w-main .playstate{left:17px;top:6px;width:9px;height:9px;border:none;background:var(--sk-playpaus) 0 0 no-repeat}
body.skinned #w-main .playstate.paused{background-position:-9px 0}
body.skinned #w-main .playstate.stopped{background-position:-18px 0}
body.skinned #w-main .marquee{background:none;box-shadow:none;border:none;color:var(--sk-c-text);top:10px}
body.skinned #w-main .marquee *{color:var(--sk-c-text);fill:var(--sk-c-text)}
body.skinned #w-main .lcdbox{background:none;box-shadow:none;border:none;color:var(--sk-c-text);top:28px}
body.skinned #w-main .lcdbox *{fill:var(--sk-c-text)}
body.skinned #w-main #kbps{left:111px;width:15px;padding:0} body.skinned #w-main #khz{left:156px;width:10px;padding:0}
body.skinned #w-main .lbl{visibility:hidden}
body.skinned #w-main .ind{color:transparent;top:27px;height:12px;background:var(--sk-monoster) no-repeat}
body.skinned #w-main .ind *{visibility:hidden}
body.skinned #w-main #ind-stereo{left:239px;width:29px;background-position:0 -12px} body.skinned #w-main #ind-stereo.on{background-position:0 0}
body.skinned #w-main #ind-mono{left:212px;width:27px;background-position:-29px -12px} body.skinned #w-main #ind-mono.on{background-position:-29px 0}
body.skinned #w-main .hslider{border:none;box-shadow:none}
body.skinned #w-main .hslider::before{display:none}
body.skinned #w-main #vol{left:107px;top:43px;width:68px;height:13px;background:var(--sk-volume) 0 0 no-repeat}
body.skinned #w-main #bal{left:177px;top:43px;width:38px;height:13px;background:var(--sk-balance) -9px 0 no-repeat}
body.skinned #w-main #vol .hthumb{top:1px;border:none;box-shadow:none;background:var(--sk-volume) -15px -422px no-repeat}
body.skinned #w-main #vol .hthumb:active{background-position:0 -422px}
body.skinned #w-main #bal .hthumb{top:1px;border:none;box-shadow:none;background:var(--sk-balance) -15px -422px no-repeat}
body.skinned #w-main #bal .hthumb:active{background-position:0 -422px}
body.skinned #w-main .hthumb::after,body.skinned #w-main .posthumb::after{display:none}
body.skinned #w-main .posbar{left:16px;top:58px;width:248px;height:10px;border:none;box-shadow:none;background:var(--sk-posbar) 0 0 no-repeat}
body.skinned #w-main .posthumb{top:0;height:10px;border:none;box-shadow:none;background:var(--sk-posbar) -248px 0 no-repeat}
body.skinned #w-main .posthumb:active{background-position:-278px 0}
body.skinned #w-main .tb{border:none;box-shadow:none;background:var(--sk-cbuttons) no-repeat}
body.skinned #w-main .tb svg{display:none}
body.skinned #w-main #b-prev{left:16px;top:74px;background-position:0 0} body.skinned #w-main #b-prev:active{background-position:0 -18px}
body.skinned #w-main #b-play{left:39px;top:74px;background-position:-23px 0} body.skinned #w-main #b-play:active{background-position:-23px -18px}
body.skinned #w-main #b-pause{left:62px;top:74px;background-position:-46px 0} body.skinned #w-main #b-pause:active{background-position:-46px -18px}
body.skinned #w-main #b-stop{left:85px;top:74px;background-position:-69px 0} body.skinned #w-main #b-stop:active{background-position:-69px -18px}
body.skinned #w-main #b-next{left:108px;top:74px;width:22px;background-position:-92px 0} body.skinned #w-main #b-next:active{background-position:-92px -18px}
body.skinned #w-main #b-eject{left:136px;top:75px;width:22px;height:16px;background-position:-114px 0} body.skinned #w-main #b-eject:active{background-position:-114px -16px}
body.skinned #w-main .led-btn{border:none;box-shadow:none;padding:0;background:var(--sk-shufrep) no-repeat}
body.skinned #w-main .led-btn > *{visibility:hidden}
body.skinned #w-main #tog-shuf{left:164px;top:75px;width:47px;height:15px;background-position:-28px 0}
body.skinned #w-main #tog-shuf:active{background-position:-28px -15px}
body.skinned #w-main #tog-shuf.on{background-position:-28px -30px} body.skinned #w-main #tog-shuf.on:active{background-position:-28px -45px}
body.skinned #w-main #tog-rep{left:210px;top:75px;width:28px;height:15px;background-position:0 0}
body.skinned #w-main #tog-rep:active{background-position:0 -15px}
body.skinned #w-main #tog-rep.on{background-position:0 -30px} body.skinned #w-main #tog-rep.on:active{background-position:0 -45px}
body.skinned #w-main #tog-eqz{left:219px;top:44px;width:23px;height:12px;background-position:0 -61px}
body.skinned #w-main #tog-eqz:active{background-position:-46px -61px}
body.skinned #w-main #tog-eqz.on{background-position:0 -73px} body.skinned #w-main #tog-eqz.on:active{background-position:-46px -73px}
body.skinned #w-main #tog-pl{left:242px;top:44px;width:23px;height:12px;background-position:-23px -61px}
body.skinned #w-main #tog-pl:active{background-position:-69px -61px}
body.skinned #w-main #tog-pl.on{background-position:-23px -73px} body.skinned #w-main #tog-pl.on:active{background-position:-69px -73px}
/* mini mode: the skin's own windowshade bar (titlebar.bmp 27,29; inactive 27,42), one 14px strip.
   Soranix's mini controls sit on the skin's pictures: song + time in its black display, the five
   small buttons, the position slot (thumb: titlebar.bmp 20,36); the shade button goes back to the
   full player. The volume has no place in it (the mouse wheel still sets it). */
body.skinned #w-main:is(.minibar,.shaded) .zoom{border:none;box-shadow:none;background:none;height:14px}
body.skinned #w-main:is(.minibar,.shaded) .title{position:relative;padding:0;background:var(--sk-titlebar) -27px -29px no-repeat}
body.skinned #w-main:is(.minibar,.shaded):not(.active) .title{background-position:-27px -42px}
body.skinned #w-main:is(.minibar,.shaded) .title .ridge,body.skinned #w-main:is(.minibar,.shaded) .title .tname{visibility:hidden}
body.skinned #w-main.minibar .tbtn{position:absolute;top:3px;background:none;border:none;box-shadow:none;color:transparent}
body.skinned #w-main.minibar .tbtn[data-act=shade]{display:none}
body.skinned #w-main.minibar .tbtn[data-act=mini]{left:254px;opacity:1}
body.skinned #w-main.minibar .tbtn[data-act=mini]:active{background:var(--sk-titlebar) -9px -27px}
body.skinned #w-main:is(.minibar,.shaded) .mini-body{display:block;position:absolute;left:0;top:0;width:275px;height:14px;pointer-events:none}
body.skinned #w-main:is(.minibar,.shaded) .mini-body > *{pointer-events:auto}
body.skinned #w-main:is(.minibar,.shaded) .mini-marq{left:80px;top:3px;width:46px;height:8px;background:none}
body.skinned #w-main:is(.minibar,.shaded) .mini-marq span{top:1px;color:var(--sk-c-text);fill:var(--sk-c-text)}
body.skinned #w-main:is(.minibar,.shaded) .mini-marq span.pxfallback{top:0;font-size:7px;line-height:8px}
body.skinned.txtfont #w-main:is(.minibar,.shaded) .mini-marq span.pxfallback{line-height:1}
body.skinned #w-main:is(.minibar,.shaded) .mini-time{left:128px;top:3px;width:30px;height:8px;padding-top:1px;color:var(--sk-c-text);
  background:var(--sk-titlebar) -125px -32px no-repeat}   /* (a blank piece of the same display, over the skin's own colon) */
body.skinned #w-main:is(.minibar,.shaded) .mini-time *{fill:var(--sk-c-text)}
body.skinned #w-main:is(.minibar,.shaded) .mb{top:2px;height:10px;border:none;background:none}
body.skinned #w-main:is(.minibar,.shaded) .mb svg{display:none}
body.skinned #w-main:is(.minibar,.shaded) .mb:active{background:#fff3}
body.skinned #w-main:is(.minibar,.shaded) .mb[data-m=prev]{left:167px;width:9px} body.skinned #w-main:is(.minibar,.shaded) .mb[data-m=play]{left:177px;width:9px}
body.skinned #w-main:is(.minibar,.shaded) .mb[data-m=pause]{left:187px;width:8px} body.skinned #w-main:is(.minibar,.shaded) .mb[data-m=stop]{left:196px;width:8px}
body.skinned #w-main:is(.minibar,.shaded) .mb[data-m=next]{left:205px;width:9px}
body.skinned #w-main:is(.minibar,.shaded) .mini-vol{display:none}
body.skinned #w-main:is(.minibar,.shaded) .mini-seek{left:226px;top:4px;right:auto;bottom:auto;width:17px;height:7px;background:none}
body.skinned #w-main:is(.minibar,.shaded) .mini-seek i{background:none;min-width:3px}
body.skinned #w-main:is(.minibar,.shaded) .mini-seek i::after{content:"";position:absolute;right:0;top:0;width:3px;height:7px;background:var(--sk-titlebar) -20px -36px no-repeat}
/* (Soranix's own Up Next and Discord buttons are in the library's header, in the skin's colours) */
/* the service badge (click: switch Spotify / YouTube Music / SoundCloud / Local) is the skin's
   own logo, or Soranix's in the service's colour drawn over it (Settings > Soranix's logo on skins) */
body.skinned #w-main .badge{left:247px;top:73px}
body.skinned #w-main .badge::after{display:none}
body.skinned.sk-ownlogo #w-main #acct.badge{background:none!important;filter:none}
/* ===== equalizer (eqmain.bmp) ===== */
body.skinned.sk-eq #w-eqz:not(.shaded) .zoom{background:var(--sk-eqmain) 0 0 no-repeat;border:none;box-shadow:none;height:116px}
body.skinned.sk-eq #w-eqz .title{position:relative;padding:0;background:var(--sk-eqmain) 0 -134px no-repeat}
body.skinned.sk-eq #w-eqz:not(.active) .title{background-position:0 -149px}
body.skinned.sk-eq #w-eqz .title .ridge,body.skinned.sk-eq #w-eqz .title .tname{visibility:hidden}
body.skinned.sk-eq #w-eqz .tbtn{position:absolute;top:3px;background:none;border:none;box-shadow:none;color:transparent}
body.skinned.sk-eq #w-eqz .tbtn[data-act=shade]{left:254px}
body.skinned.sk-eq #w-eqz .tbtn[data-act=close]{left:264px} body.skinned.sk-eq #w-eqz .tbtn[data-act=close]:active{background:var(--sk-eqmain) 0 -125px}
body.skinned.sk-eq #w-eqz .eq-body{background:none}
body.skinned.sk-eq #w-eqz .eqguides,body.skinned.sk-eq #w-eqz .db,body.skinned.sk-eq #w-eqz .eqlbl{visibility:hidden}
body.skinned.sk-eq #w-eqz .led-btn,body.skinned.sk-eq #w-eqz .plain-btn{border:none;box-shadow:none;padding:0;background-color:transparent;background-image:var(--sk-eqmain);background-repeat:no-repeat}
/* (picture and repeat only: each button's own rule below sets where in eqmain.bmp it is) */
body.skinned.sk-eq #w-eqz .led-btn > *,body.skinned.sk-eq #w-eqz .plain-btn > *{visibility:hidden}
body.skinned.sk-eq #eq-on{left:14px;top:4px;width:26px;height:12px;background-position:-10px -119px}
body.skinned.sk-eq #eq-on:active{background-position:-128px -119px}
body.skinned.sk-eq #eq-on.on{background-position:-69px -119px} body.skinned.sk-eq #eq-on.on:active{background-position:-187px -119px}
body.skinned.sk-eq #eq-auto{left:40px;top:4px;width:32px;height:12px;background-position:-36px -119px}
body.skinned.sk-eq #eq-auto:active{background-position:-154px -119px}
body.skinned.sk-eq #eq-auto.on{background-position:-95px -119px} body.skinned.sk-eq #eq-auto.on:active{background-position:-213px -119px}
body.skinned.sk-eq #eq-presets{left:217px;top:4px;width:44px;height:12px;background-position:-224px -164px}
body.skinned.sk-eq #eq-presets:active{background-position:-224px -176px}
body.skinned.sk-eq #eqcv{left:86px;top:3px;border:none;box-shadow:none;background:none}
body.skinned.sk-eq #w-eqz .vs{top:24px;width:14px;height:63px;background:var(--sk-eqmain) -13px -164px no-repeat}
body.skinned.sk-eq #w-eqz .vs::before{display:none}
body.skinned.sk-eq #w-eqz .vthumb{left:1px;width:11px;height:11px;border:none;box-shadow:none;background:var(--sk-eqmain) 0 -164px no-repeat}
body.skinned.sk-eq #w-eqz .vthumb::after{display:none}
body.skinned.sk-eq #w-eqz .vs:active .vthumb{background-position:0 -176px}
body.skinned.sk-eqk #w-eqz .vs{background:linear-gradient(var(--sk-c-eqLine),var(--sk-c-eqLine)) 6px 0/1px 100% no-repeat!important;opacity:.85}
body.skinned.sk-eqk #w-eqz .vthumb{background:var(--sc-w_knob) 0 0 no-repeat!important} body.skinned.sk-eqk #w-eqz .vs:active .vthumb{background-image:var(--sc-w_knobD)!important}
/* ===== playlist (pledit.bmp, pledit.txt) ===== */
body.skinned.sk-pl #w-pl .zoom{border:none;box-shadow:none;background:none}
body.skinned.sk-pl #w-pl .title{height:20px;padding:0;position:relative;
  background:var(--sc-plTL) left top no-repeat,var(--sc-plTR) right top no-repeat,var(--sc-plTitle) center top no-repeat,var(--sc-plTop) 0 0 repeat-x}
body.skinned.sk-pl #w-pl:not(.active) .title{background:var(--sc-plTLi) left top no-repeat,var(--sc-plTRi) right top no-repeat,var(--sc-plTitlei) center top no-repeat,var(--sc-plTopi) 0 0 repeat-x}
body.skinned.sk-pl #w-pl .title .ridge,body.skinned.sk-pl #w-pl .title .tname{visibility:hidden}
body.skinned.sk-pl #w-pl .tbtn{position:absolute;top:3px;background:none;border:none;box-shadow:none;color:transparent}
body.skinned.sk-pl #w-pl .tbtn[data-act=shade]{right:12px} body.skinned.sk-pl #w-pl .tbtn[data-act=close]{right:2px}
body.skinned.sk-pl #w-pl .pl-body{padding:0 20px 0 12px;background:var(--sc-plL) left top repeat-y,var(--sc-plR) right top repeat-y}
body.skinned.sk-pl #w-pl .pllist{background:var(--sk-c-plBg);color:var(--sk-c-plNormal);border:none;box-shadow:none;margin-right:-15px;
  scrollbar-color:var(--sk-c-plNormal) transparent}
body.skinned.sk-pl #w-pl .pllist::-webkit-scrollbar{width:8px}
body.skinned.sk-pl #w-pl .pllist::-webkit-scrollbar-track{background:transparent}
body.skinned.sk-pl #w-pl .pllist::-webkit-scrollbar-thumb{background:var(--sc-plThumb) center/8px 18px no-repeat;border:none;min-height:18px}
body.skinned.sk-pl #w-pl .plrow.sel{background:var(--sk-c-plSel);color:var(--sk-c-plSelText)}
body.skinned.sk-pl #w-pl .plrow.cur{color:var(--sk-c-plCurrent)} body.skinned.sk-pl #w-pl .plrow.sel.cur{color:var(--sk-c-plSelCur)}
body.skinned.sk-pl #w-pl .plempty{color:var(--sk-c-plNormal)}
body.skinned.sk-pl #w-pl .plfoot{position:relative;border:none;margin:0 -20px 0 -12px;padding:0;
  background:var(--sc-plBL) left top no-repeat,var(--sc-plBR) right top no-repeat,var(--sc-plB) 0 0 repeat-x}
body.skinned.sk-pl #w-pl .plfoot > *{position:absolute}
body.skinned.sk-pl #w-pl .pb{border:none;box-shadow:none;background:none;color:transparent;width:22px;height:18px;top:10px}
body.skinned.sk-pl #w-pl .pb *{visibility:hidden}
body.skinned.sk-pl #w-pl .pb:active{background:#fff2}
body.skinned.sk-pl #pl-add{left:14px} body.skinned.sk-pl #pl-rem{left:43px} body.skinned.sk-pl #pl-sel{left:72px} body.skinned.sk-pl #pl-misc{left:101px}
body.skinned.sk-pl #pl-list{right:22px;left:auto}
/* (My lists has no picture in a skin: it's in the List menu) */
body.skinned.sk-pl #pl-my{display:none}
body.skinned.sk-pl #w-pl .plmid{right:0;top:0;width:150px;height:38px}
body.skinned.sk-pl #w-pl .pltime{position:absolute;left:7px;top:10px;color:var(--sk-c-text);background:none;border:none;box-shadow:none;font:7px/6px var(--mono)}
body.skinned.sk-pl #w-pl .mini{position:absolute;left:3px;top:22px;width:60px;height:10px;background:none;border:none}
body.skinned.sk-pl #w-pl .mini span{opacity:0}
body.skinned.sk-pl #plcur{right:40px;left:auto;top:23px;color:var(--sk-c-text);background:none;border:none;box-shadow:none;font:7px/6px var(--mono)}
/* ===== every other window (pop-ups too): the skin's general frame (gen.bmp) and colours (genex.bmp) ===== */
body.skinned.sk-gen :is(.win.lib,.win.dlg),body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .zoom{border:none;box-shadow:0 6px 24px #0008;
  background:var(--sc-gBL) left bottom no-repeat,var(--sc-gBR) right bottom no-repeat,var(--sc-gB) 0 100% repeat-x,
    var(--sc-gL) left top repeat-y,var(--sc-gR) right top repeat-y,var(--sk-c-winBg);padding:0 8px 14px 11px}
body.skinned.sk-gen :is(.win.lib,.win.dlg) > .title,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title{height:20px;margin:0 -8px 0 -11px;padding:0 6px 0 25px;position:relative;
  background:var(--sc-gTL) left top no-repeat,var(--sc-gTR) right top no-repeat,var(--sc-gTF) 0 0 repeat-x}
body.skinned.sk-gen :is(.win.lib,.win.dlg):not(.active) > .title,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave):not(.active) .title{
  background:var(--sc-gTLi) left top no-repeat,var(--sc-gTRi) right top no-repeat,var(--sc-gTFi) 0 0 repeat-x}
body.skinned.sk-gen :is(.win.lib,.win.dlg) > .title .ridge,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .ridge{visibility:hidden}
body.skinned.sk-gen :is(.win.lib,.win.dlg) > .title .tname,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname{flex:none;margin:auto;padding:0 25px;color:var(--sk-c-winText);
  background:var(--sc-gTLE) left top no-repeat,var(--sc-gTRE) right top no-repeat,var(--sc-gTC) 0 0 repeat-x;height:20px;line-height:20px;font:bold 8px/20px var(--font)}
body.skinned.sk-gen :is(.win.lib,.win.dlg) > .title .tbtn,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tbtn{position:absolute;top:4px;background:none;border:none;box-shadow:none;color:transparent;width:9px;height:9px}
body.skinned.sk-gen :is(.win.lib,.win.dlg) > .title .tbtn[data-act=close],body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tbtn[data-act=close]{right:3px}
body.skinned.sk-gen :is(.win.lib,.win.dlg) > .title .tbtn[data-act=close]:active,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tbtn[data-act=close]:active{background:var(--sc-gClose)}
body.skinned.sk-gen :is(.win.lib,.win.dlg) > .title .tbtn:not([data-act=close]),body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tbtn:not([data-act=close]){right:14px;opacity:.4}
body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .body{background:none}
/* every window's title bar the size of Winamp's and the Equalizer's (their pictures are 14 rows): this generic frame's pieces are 20 rows,
   of which the first 14 are the bar (rows 4 to 10, the stripes: where theirs are) and the frame's edge lines; cropped, not scaled, so no
   row is dropped or doubled (scaled to .7 the lines were uneven). The panels are scaled like the classic windows, by --z, with the
   same crisp pixels. The bars' ends where theirs are, the text in the middle (measured against them on a tablet, in screen pixels:
   bars 29 to 982 of 1001, the letters 22 tall and 2 below the bars' middle line). Dialogs keep the 20-row frame. */
body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title{height:14px;margin:0 -8.1px 0 -11px;padding:0 14.45px 0 17.05px}
/* the panels' frames scaled by --z like the classic windows' (the frame's pieces z times larger, with crisp pixels), so their corners' resize
   hatch is the size of Up Next's and the visualizer's, and the title bar spans the window as theirs does */
body.skinned.sk-gen .win.lib{padding:0 calc(8px*var(--z,1)) calc(14px*var(--z,1)) calc(11px*var(--z,1));image-rendering:pixelated;
  background-size:calc(125px*var(--z,1)) calc(14px*var(--z,1)),calc(125px*var(--z,1)) calc(14px*var(--z,1)),calc(25px*var(--z,1)) calc(14px*var(--z,1)),calc(11px*var(--z,1)) calc(29px*var(--z,1)),calc(8px*var(--z,1)) calc(29px*var(--z,1)),auto}
body.skinned.sk-gen .win.lib > .title{zoom:var(--z,1);height:14px;margin:0 -8.1px 0 -11px;padding:0 14.45px 0 17.05px}
body.skinned.sk-gen .win.lib > .title .tname,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname{height:14px;line-height:14px}
/* the titles' letters: Tiny5 (vendor/tiny5.ttf, a pixel font, SIL OFL), its weight nearest Winamp's lettering (the page's own 3x5 pixel font
   is thinner and narrower), 8.1 px = 6 rows tall, dimmed and softened as theirs are (their letters: grey 175,175,187 at the core, soft edges: .62 of the skin's text
   colour over the bar, a blur of .2 px); the page's own pixel-font svg (.pxs) is hidden here */
body.skinned.sk-gen .win.lib > .title .tname .pxs,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname .pxs{display:none}
body.skinned.sk-gen .win.lib > .title .tname::after,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname::after{content:attr(data-txt);font:8.1px/1 SxTitle;display:inline-block;vertical-align:middle;position:relative;opacity:.62;filter:blur(.2px)}
body.skinned.sk-gen .win.lib > .title .tname{font-size:0;letter-spacing:0}   /* (these titles are plain text without a skin; here their letters are drawn from data-txt) */
/* only the frame has crisp pixels: covers and other pictures inside are drawn smoothly, as without a skin */
body.skinned.sk-gen .win.lib > :not(.title){image-rendering:auto}
body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname::after{top:1.5px}
body.skinned.sk-gen .win.lib > .title .tname::after{top:0;letter-spacing:1px}
/* the plate round the title's text (its end caps) takes the window's state like the bars do: a window without the focus is dim all through
   (it was bright at the text and dim in the bars) */
body.skinned.sk-gen .win.lib:not(.active) > .title .tname,body.skinned.sk-gen .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave):not(.active) .title .tname{
  background:var(--sc-gTLEi) left top no-repeat,var(--sc-gTREi) right top no-repeat,var(--sc-gTCi) 0 0 repeat-x}
/* the skin's frames draw their own resize hatch: the page's own light marks over it made a double one */
body.skinned.sk-gen :is(.win.lib > .rz-rb,.classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .plgrip),body.skinned.sk-pl #w-pl .plgrip{background:none}
/* the playlist's title: the same 14 rows of its 20 */
body.skinned.sk-pl #w-pl .title{height:14px}
/* a skin without gen.bmp: the frame made from its playlist's (skinGenFromPlaylist, its sizes): 12-column sides, a bottom of --sk-gfb rows
   (the grip's size decides it), and the title's 20 rows: the bar's 14 and the 6 under it with the top of the line round the content. The
   bar's buttons where the playlist's are (its corner piece draws them) */
body.skinned.sk-genfill :is(.win.lib,.win.dlg),body.skinned.sk-genfill .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .zoom{padding:0 12px calc(var(--sk-gfb)*1px) 12px}
body.skinned.sk-genfill :is(.win.lib,.win.dlg) > .title,body.skinned.sk-genfill .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title{height:20px;margin:0 -12px}
body.skinned.sk-genfill .win.lib{padding:0 calc(12px*var(--z,1)) calc(var(--sk-gfb)*1px*var(--z,1)) calc(12px*var(--z,1));
  background-size:calc(31px*var(--z,1)) calc(var(--sk-gfb)*1px*var(--z,1)),calc(35px*var(--z,1)) calc(var(--sk-gfb)*1px*var(--z,1)),calc(25px*var(--z,1)) calc(var(--sk-gfb)*1px*var(--z,1)),calc(12px*var(--z,1)) calc(29px*var(--z,1)),calc(12px*var(--z,1)) calc(29px*var(--z,1)),auto}
body.skinned.sk-genfill :is(.win.lib,.win.dlg) > .title .tname,body.skinned.sk-genfill .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname{margin:0 auto;align-self:flex-start;height:14px;line-height:14px}
/* this frame has only the bar's stripes, no plate for a title: one in the playlist's own colours, so the letters can be read */
body.skinned.sk-genfill :is(.win.lib,.win.dlg) > .title .tname,body.skinned.sk-genfill .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tname{padding:0 5px;background:linear-gradient(var(--sk-c-plBg),var(--sk-c-plBg)) 0 2px/100% 10px no-repeat!important;color:var(--sk-c-plNormal)}
body.skinned.sk-genfill .title .tname::after{opacity:.85!important}
body.skinned.sk-genfill :is(.win.lib,.win.dlg) > .title .tbtn,body.skinned.sk-genfill .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tbtn{top:3px}
body.skinned.sk-genfill :is(.win.lib,.win.dlg) > .title .tbtn[data-act=close],body.skinned.sk-genfill .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tbtn[data-act=close],body.skinned.sk-genfill .win.dlg > .title .tbtn[data-x]{right:2px}
body.skinned.sk-genfill :is(.win.lib,.win.dlg) > .title .tbtn:not([data-act=close]):not([data-x]),body.skinned.sk-genfill .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .title .tbtn:not([data-act=close]){right:12px}
/* colours inside: lists, tables, buttons, boxes */
body.skinned :is(.win.lib,.win.dlg),body.skinned :is(.win.lib,.win.dlg) .body{color:var(--sk-c-winText)}
body.skinned .tree,body.skinned .tablewrap,body.skinned .treehead,body.skinned .upn-list,body.skinned .lyr-body .lyr-text,body.skinned .chat-body:not([class*="lyrth-"]) .chat-log,body.skinned .chat-body.lyrth-green .chat-log{background:var(--sk-c-itemBg);color:var(--sk-c-itemFg);border-color:var(--sk-c-divider)}
body.skinned .chat-body:not([class*="lyrth-"]) .chat-topic,body.skinned .chat-body.lyrth-green .chat-topic{background:var(--sk-c-headBg);color:var(--sk-c-headText);border-color:var(--sk-c-divider)}
body.skinned .grid{color:var(--sk-c-itemFg)}
body.skinned .grid th{background:var(--sk-c-headBg);color:var(--sk-c-headText);border-color:var(--sk-c-divider)}
body.skinned .grid tr.sel td,body.skinned .tree .node.sel{background:var(--sk-c-selBg);color:var(--sk-c-itemFg)}
body.skinned .tree .node:hover{background:color-mix(in srgb,var(--sk-c-selBg) 40%,transparent)}
body.skinned .tree .grp{color:var(--sk-c-itemFg)}
body.skinned .viewhead,body.skinned .viewhead .sub{color:var(--sk-c-winText)}
body.skinned :is(.win.lib,.win.dlg) .btn,body.skinned .classic:is(#w-eq,#w-qu,#w-vz,#w-ymwave) .pb{background:var(--sk-c-headBg);color:var(--sk-c-btnText);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .win.lib .tabs .btn.on{background:var(--sk-c-tabOnBg);color:var(--sk-c-tabOnText);border-color:var(--sk-c-tabOnText)}
body.skinned :is(.win.lib,.win.dlg) input{background:var(--sk-c-itemBg);color:var(--sk-c-itemFg);border-color:var(--sk-c-divider)}
body.skinned :is(.win.lib,.win.dlg) ::-webkit-scrollbar-thumb{background:var(--sk-c-scrollFg)}
body.skinned :is(.win.lib,.win.dlg) ::-webkit-scrollbar-track{background:var(--sk-c-scrollBg)}
/* pop-ups (Search lyrics, Edit playlist, messages...): the same frame; their close button is data-x */
body.skinned.sk-gen .win.dlg > .title .tbtn[data-x]{right:3px;opacity:1}
body.skinned.sk-gen .win.dlg > .title .tbtn[data-x]:active{background:var(--sc-gClose)}
body.skinned .win.dlg{background-color:var(--sk-c-winBg);color:var(--sk-c-winText)}
body.skinned .dlg-f,body.skinned .dlg-note,body.skinned .lyrs-for,body.skinned .svc-remember{color:var(--sk-c-winText)}
body.skinned .dlg-msg,body.skinned .lyrs-list{background:var(--sk-c-itemBg);color:var(--sk-c-itemFg);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .win.dlg .btn:not(.yellow){background:var(--sk-c-headBg);color:var(--sk-c-btnText);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .win.dlg .btn:not(.yellow):active{filter:brightness(1.3)}
body.skinned .win.dlg .btn.yellow{background:var(--sk-c-selBg);color:var(--sk-c-itemFg);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .win.dlg .lyru-text{background:var(--sk-c-itemBg);color:var(--sk-c-itemFg);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .win.dlg input:not([type]){background:var(--sk-c-itemBg);color:var(--sk-c-itemFg);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .win.dlg input:not([type]):focus{box-shadow:inset 0 0 0 1px var(--sk-c-selBg)}
body.skinned .lyrs-row{color:var(--sk-c-itemFg);border-bottom-color:color-mix(in srgb,var(--sk-c-divider) 50%,transparent)}
body.skinned .lyrs-row:hover,body.skinned .lyrs-row:focus{background:color-mix(in srgb,var(--sk-c-selBg) 45%,transparent)}
body.skinned .lyrs-row.on{background:var(--sk-c-selBg)}
body.skinned .lyrs-a,body.skinned .lyrs-d,body.skinned .lyrs-k,body.skinned .lyrs-msg{color:color-mix(in srgb,var(--sk-c-itemFg) 75%,var(--sk-c-itemBg))}
body.skinned .lyrs-k.synced{color:var(--sk-c-itemFg)}
body.skinned .lyrs-list::-webkit-scrollbar-thumb,body.skinned .dlg-msg::-webkit-scrollbar-thumb{background:var(--sk-c-scrollFg)}
body.skinned .lyrs-list::-webkit-scrollbar-track,body.skinned .dlg-msg::-webkit-scrollbar-track{background:var(--sk-c-scrollBg)}
body.skinned .lyrs-list,body.skinned .dlg-msg{scrollbar-color:var(--sk-c-scrollFg) var(--sk-c-scrollBg)}
/* About Soranix: tabs and boxes in the skin's colours */
body.skinned .about-tab{background:var(--sk-c-headBg);color:var(--sk-c-btnText);border-color:var(--sk-c-divider)}
body.skinned .about-tab.on{background:var(--sk-c-selBg);color:var(--sk-c-itemFg)}
body.skinned .about-box{background:var(--sk-c-itemBg);color:var(--sk-c-itemFg);border-color:var(--sk-c-divider);box-shadow:none;scrollbar-color:var(--sk-c-scrollFg) var(--sk-c-scrollBg)}
body.skinned .about-box h4,body.skinned .about-ver,body.skinned .about-keys tr.kh td{color:var(--sk-c-winText)}
body.skinned .about-keys td:first-child,body.skinned .about-box code{color:var(--sk-c-itemFg)}
body.skinned .about-date{color:var(--sk-c-winText)}
body.skinned .mdg-status,body.skinned .mdg-row.have .lyrs-t{color:var(--sk-c-winText)}
/* lyrics, Skin theme: the skin's playlist colours (pledit.txt): its background, its normal text,
   the playing line in its "current" colour */
body.skinned .lyrth-skin .lyr-text{background:var(--sk-c-plBg);border-color:#000;scrollbar-color:var(--sk-c-plNormal) var(--sk-c-plBg)}
body.skinned .lyrth-skin .lyr-line{color:var(--sk-c-plNormal);opacity:.8}
body.skinned .lyrth-skin .lyr-line.past{color:var(--sk-c-plNormal);opacity:.6}
body.skinned .lyrth-skin .lyr-line.next{color:var(--sk-c-plNormal);opacity:.9}
body.skinned .lyrth-skin .lyr-line:hover{color:var(--sk-c-plCurrent);opacity:1}
body.skinned .lyrth-skin .lyr-line.on span,body.skinned .lyrth-skin .lyr-line.on.words > span,body.skinned .lyrth-skin .lyr-line.on.words .w,body.skinned .lyrth-skin .lyr-line.on.words .w.ar{
  color:var(--sk-c-plCurrent);background:none;filter:none;text-shadow:0 0 6px color-mix(in srgb,var(--sk-c-plCurrent) 35%,transparent)}
body.skinned .lyrth-skin .lyr-plain{color:var(--sk-c-plNormal)}
body.skinned .lyrth-skin .lyr-msg{color:color-mix(in srgb,var(--sk-c-plNormal) 70%,var(--sk-c-plBg))}
body.skinned .lyr-song{color:var(--sk-c-winText)}
body.skinned .lyr-src{color:color-mix(in srgb,var(--sk-c-winText) 70%,transparent)}
body.skinned .lcdtag{background:var(--sk-c-plBg);color:var(--sk-c-plNormal);box-shadow:none;border-color:#000}
/* Up Next / Discord in the library header: the skin's button colours, its text colour for the light */
body.skinned .th-tog i{background:var(--sk-c-itemBg);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .th-tog.on i{background:var(--sk-c-itemFg);box-shadow:0 0 3px var(--sk-c-itemFg)}
/* Now Playing's Cover art / Lyrics / Video / Comments switches and the download icon: the skin's buttons too */
body.skinned .npbtn{background:var(--sk-c-headBg);color:var(--sk-c-btnText);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .npbtn:active{background:var(--sk-c-selBg)}
body.skinned .npbtn i{background:var(--sk-c-itemBg);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .npbtn.on i{background:var(--sk-c-itemFg);box-shadow:0 0 3px var(--sk-c-itemFg)}
body.skinned .np-dl{background:var(--sk-c-headBg);color:var(--sk-c-btnText);border-color:var(--sk-c-divider);box-shadow:none}
body.skinned .np-dl:hover{color:var(--sk-c-itemFg)}
body.skinned .np-dl:active{background:var(--sk-c-selBg)}
/* MilkDrop fullscreen: no skin frame at the edges, just the picture */
body.skinned .win.mdwin.md-full{background:#000!important;padding:0!important;box-shadow:none!important;border:none!important}
/* the logo's service switch: the skin's window colours (each service keeps its own lit colour) */
body.skinned .svcfly-in{background:var(--sk-c-winBg);border-color:#000;box-shadow:inset 1px 1px 0 var(--sk-c-divider),0 6px 18px #000a}
body.skinned .svcfly-title{color:var(--sk-c-winText)}
body.skinned .svc-toggle{background:var(--sk-c-itemBg);box-shadow:inset 1px 1px 0 #000,1px 1px 0 var(--sk-c-divider)}
body.skinned .svc-toggle span{color:color-mix(in srgb,var(--sk-c-itemFg) 55%,var(--sk-c-itemBg))}
body.skinned .svc-toggle span:hover{color:var(--sk-c-itemFg)}
body.skinned .svc-toggle .knob{background:var(--sk-c-selBg);box-shadow:inset 1px 1px 0 color-mix(in srgb,var(--sk-c-selBg),#fff 30%)}
`;
