/* ------------------------------------------------------------------ the Skin browser window
   Every skin you have: a picture of the chosen one on the left, their names on the right, and Apply to
   wear it. Looking at a skin doesn't put it on: its player, equalizer and playlist are drawn from the
   skin's own pictures (skinShotDraw), at Winamp's positions, the same ones skin.js uses.
   Main menu > Skin browser, or Alt+S. */
const SKB = { sel: null, names: [], shown: [], q: '', turn: 0, shots: new Map(), over: 0 };
const SKB_KEEP = 8;   // (pictures kept for going back and forth, about 1.6 MB each)

/* ---- the picture of a skin, at twice the skin's size so the playlist's text is sharp */
const SKB_W = 275, SKB_PL = 145, SKB_H = 116 + 116 + SKB_PL;
function skinShotDraw(files, img) {
  const c = document.createElement('canvas'); c.width = SKB_W * 2; c.height = SKB_H * 2;
  const g = c.getContext('2d'); g.scale(2, 2); g.imageSmoothingEnabled = false;
  const put = (k, sx, sy, w, h, x, y) => { if (img[k] && sx < img[k].width && sy < img[k].height) g.drawImage(img[k], sx, sy, w, h, x, y, w, h); };
  // a window at height top; cut: its shape in region.txt, when it isn't a rectangle
  const polys = skinRegions(skinText(files['region.txt']));
  const win = (top, cut, draw) => {
    g.save(); g.translate(0, top);
    const r = polys[cut] && skinRegionRects(polys[cut], SKB_W, 116);
    if (r) { g.beginPath(); for (const [x, y, w, h] of r) g.rect(x, y, w, h); g.clip(); }
    draw(); g.restore();
  };
  // the display's letters (text.bmp)
  const tx = img.text, letters = !!tx && tx.width >= 155 && tx.height >= 18;
  const write = (t, x, y, w) => {
    if (!letters) return;
    if (skinPaintedAt(img, x, y, w)) for (let i = 0; i < w; i += 5) g.drawImage(tx, 150, 0, Math.min(5, w - i), 6, x + i, y, Math.min(5, w - i), 6);
    (skinSpell(t) || []).slice(0, Math.floor(w / 5)).forEach(([cx, cy], i) => g.drawImage(tx, cx * 5, cy * 6, 5, 6, x + i * 5, y, 5, 6));
  };
  win(0, 'normal', () => {
    put('main', 0, 0, 275, 116, 0, 0); put('titlebar', 27, 0, 275, 14, 0, 0); put('titlebar', 304, 0, 8, 43, 10, 22);
    put('playpaus', 0, 0, 9, 9, 26, 28);
    const nums = img.nums_ex ? 'nums_ex' : 'numbers'; [0, 1, 2, 3].forEach((d, i) => put(nums, d * 9, 0, 9, 13, [48, 60, 78, 90][i], 26));
    write('1. Some Artist - First song', 111, 27, 154); write('320', 111, 43, 15); write('44', 156, 43, 10);
    put('monoster', 29, 12, 27, 12, 212, 41); put('monoster', 0, 0, 29, 12, 239, 41);
    put('volume', 0, 15 * 21, 68, 13, 107, 57); put('volume', 15, 422, 14, 11, 107 + 40, 58);
    put('balance', 9, 0, 38, 13, 177, 57); put('balance', 15, 422, 14, 11, 177 + 12, 58);
    put('shufrep', 0, 73, 23, 12, 219, 58); put('shufrep', 23, 73, 23, 12, 242, 58);
    put('posbar', 0, 0, 248, 10, 16, 72); put('posbar', 248, 0, 29, 10, 16 + 70, 72);
    [0, 23, 46, 69].forEach((x, i) => put('cbuttons', x, 0, 23, 18, 16 + 23 * i, 88)); put('cbuttons', 92, 0, 22, 18, 108, 88); put('cbuttons', 114, 0, 22, 16, 136, 89);
    put('shufrep', 28, 0, 47, 15, 164, 89); put('shufrep', 0, 0, 28, 15, 210, 89);
  });
  const eq = img.eqmain;
  if (eq) win(116, 'equalizer', () => {
    put('eqmain', 0, 0, 275, 116, 0, 0); put('eqmain', 0, 134, 275, 14, 0, 0);
    put('eqmain', 69, 119, 26, 12, 14, 18); put('eqmain', 36, 119, 32, 12, 40, 18); put('eqmain', 224, 164, 44, 12, 217, 18);
    const v = [.5, .72, .8, .7, .55, .45, .42, .5, .62, .74, .8];   // (preamp, then the ten bands)
    v.forEach((h, i) => { const n = Math.round(h * 27), x = i ? 78 + 18 * (i - 1) : 21; put('eqmain', 13 + n % 14 * 15, 164 + Math.floor(n / 14) * 65, 14, 63, x, 38); put('eqmain', 0, 164, 11, 11, x + 1, 38 + 1 + Math.round((1 - h) * 50)); });
    if (eq.height >= 313) {
      put('eqmain', 0, 294, 113, 19, 86, 17);
      for (let x = 0; x < 113; x++) { const p = x / 112 * 9, i = Math.min(8, Math.floor(p)), t = p - i, h = v[i + 1] + (v[i + 2] - v[i + 1]) * t * t * (3 - 2 * t), y = Math.round((1 - h) * 18); put('eqmain', 115, 294 + y, 1, 1, 86 + x, 17 + y); }
    }
  });
  const p = img.pledit;
  if (p) win(232, '', () => {
    const H = SKB_PL, ini = skinText(files['pledit.txt']), col = skinIni(ini), bg = col.normalbg || '#000000', now = col.current || '#ffffff', font = /^\s*font\s*=\s*([\w \-]+?)\s*$/im.exec(ini)?.[1];
    g.fillStyle = bg; g.fillRect(12, 20, 243, H - 58);
    for (let y = 20; y < H - 38; y += 29) { const h = Math.min(29, H - 38 - y); put('pledit', 0, 42, 12, h, 0, y); put('pledit', 31, 42, 20, h, 255, y); }
    for (let x = 25; x < 250; x += 25) put('pledit', 127, 0, 25, 20, x, 0);
    put('pledit', 0, 0, 25, 20, 0, 0); put('pledit', 26, 0, 100, 20, 87, 0); put('pledit', 153, 0, 25, 20, 250, 0);
    put('pledit', 0, 72, 125, 38, 0, H - 38); put('pledit', 126, 72, 150, 38, 125, H - 38); put('pledit', 52, 53, 8, 18, 260, 24);
    g.font = `9px "${font || 'Arial'}", Arial, sans-serif`; g.textBaseline = 'middle';
    const text = skinReadable(bg, 2, col.normal || '#00ff00', now);
    [['Some Artist - First song', '3:45'], ['Some Artist - Second song', '4:12'], ['Some Artist - Third song', '2:58'], ['Another Band - Last one', '5:20']].forEach(([t, d], i) => {
      const y = 23 + 13 * i;
      if (i === 2) { g.fillStyle = col.selectedbg || '#0000c6'; g.fillRect(12, y, 243, 13); }
      g.fillStyle = i ? text : now; g.textAlign = 'left'; g.fillText(`${i + 1}. ${t}`, 15, y + 7); g.textAlign = 'right'; g.fillText(d, 251, y + 7);
    });
  });
  return c;
}
async function skinShot(name) {
  if (!name) { const i = new Image(); i.src = 'icons/skin-none.png'; await i.decode(); return i; }
  const { files, img, url, wal } = await skinRead(name);
  try { const c = skinShotDraw(files, img); return wal ? walShot(wal, c) : c; }
  finally { if (wal) walClose(wal); for (const u of new Set(Object.values(url))) URL.revokeObjectURL(u); for (const b of new Set(Object.values(img))) b.close?.(); }
}

/* ---- the window */
const skbTitle = n => (n ? n.replace(/\.(wsz|wal|wmz|zip)$/i, '').replace(/_/g, ' ') : tr('Soranix (no skin)'));
const skbFind = (names, q, title) => { const w = q.toLowerCase().split(/\s+/).filter(Boolean); return names.filter(n => { const t = title(n).toLowerCase(); return w.every(x => t.includes(x)); }); };
// where a key goes in a list of n: the new place, or -1 for a key that doesn't move
const skbStep = (i, n, key) => { const to = { ArrowDown: i + 1, ArrowUp: i - 1, PageDown: i + 10, PageUp: i - 10, Home: 0, End: n - 1 }[key]; return to === undefined || !n ? -1 : Math.max(0, Math.min(n - 1, to)); };
const skbModern = n => /\.wal$/i.test(n), skbWmp = n => /\.wmz$/i.test(n);
// the list in its order: no skin, the classic ones (Soranix's own first), then the modern ones, then Windows Media Player's
const skbOrder = (own, mine) => { const more = mine.filter(n => !own.includes(n)); return ['', ...own, ...more.filter(n => !skbModern(n) && !skbWmp(n)), ...more.filter(skbModern), ...more.filter(skbWmp)]; };
const skbOn = () => (SKIN.on ? SKIN.name : '');

async function skbLoad() {
  await skinNames();
  SKB.names = skbOrder(SKIN_BUILTIN, SKIN_LIST);
  if (!SKB.names.includes(SKB.sel)) SKB.sel = SKB.names.includes(skbOn()) ? skbOn() : '';
  skbList();
}
function skbList() {
  const box = $('#skb-list'), top = box.scrollTop; SKB.shown = skbFind(SKB.names, SKB.q, skbTitle);
  // (the same list isn't built again: a click whose row is replaced between press and release would be lost)
  const is = JSON.stringify([SKB.shown, skbOn(), tr('No skin has that in its name.'), tr('Classic skins (.wsz)')]);
  if (is === SKB.is && box.firstChild) { skbRowSel(); return skbInfo(); }
  SKB.is = is;
  const part = n => (!n ? '' : skbWmp(n) ? 'Media Player skins (.wmz)' : skbModern(n) ? 'Modern skins (.wal)' : 'Classic skins (.wsz)'), count = p => SKB.shown.filter(n => part(n) === p).length;
  const head = (p, was) => (p && p !== was ? `<div class="mx-head skb-sec" role="presentation"><span>${esc(tr(p))}</span><b>${count(p)}</b></div>` : '');
  box.innerHTML = SKB.shown.map((n, i) => head(part(n), i ? part(SKB.shown[i - 1]) : '') + `<div class="mx-list${n === SKB.sel ? ' sel' : ''}" data-i="${i}" id="skb-${i}" role="option" aria-selected="${n === SKB.sel}" title="${esc(skbTitle(n))}"><i class="${n === skbOn() ? 'set-led on' : 'set-gap'}"></i><span class="n">${esc(skbTitle(n))}</span></div>`).join('') ||
    `<div class="mx-empty">${esc(tr('No skin has that in its name.'))}</div>`;
  box.scrollTop = top;
  skbInfo();
}
function skbInfo() {
  const n = SKB.sel, on = n === skbOn(), i = SKB.shown.indexOf(n), bad = SKB.shots.get(n)?.err;
  $('#skb-name').textContent = skbTitle(n);
  $('#skb-note').textContent = bad ? tr("This skin can't be shown:") + ' ' + bad : on ? tr('This is the one you have on.') : !n ? tr("Soranix's own look.") : SKIN_LIST.includes(n) ? tr('Added by you.') : tr('Comes with Soranix.');
  const b = $('#skb-apply'); b.disabled = on || !!bad; b.textContent = tr(on ? 'In use' : 'Apply');
  $('#skb-del').disabled = !n || !SKIN_LIST.includes(n);
  $('#skb-list').setAttribute('aria-activedescendant', i >= 0 ? 'skb-' + i : '');
}
function skbRowSel(scroll) {
  $$('#skb-list .mx-list').forEach(el => { const s = SKB.shown[+el.dataset.i] === SKB.sel; el.classList.toggle('sel', s); el.setAttribute('aria-selected', s); if (s && scroll) el.scrollIntoView({ block: 'nearest' }); if (s && scroll && el.dataset.i === '0') $('#skb-list').scrollTop = 0; });
}
function skbPick(n, scroll) {
  if (n === undefined) return;
  SKB.sel = n;
  skbRowSel(scroll);
  skbInfo(); skbShow();
}
// the picture: kept ones at once, others when you stay on one (holding an arrow key doesn't read every skin on the way)
async function skbShow() {
  const n = SKB.sel, turn = ++SKB.turn, cv = $('#skb-cv');
  let got = SKB.shots.get(n);
  if (!got) {
    await sleep(70); if (turn !== SKB.turn) return;
    try { got = { pic: await skinShot(n) }; } catch (e) { got = { err: e.message || String(e) }; }
    if (SKB.shots.size >= SKB_KEEP) SKB.shots.delete(SKB.shots.keys().next().value);
  } else SKB.shots.delete(n);
  SKB.shots.set(n, got);   // (the last one looked at is dropped last)
  if (turn !== SKB.turn) return;
  cv.classList.toggle('hidden', !got.pic);
  if (got.pic) { cv.width = got.pic.naturalWidth || got.pic.width; cv.height = got.pic.naturalHeight || got.pic.height; cv.getContext('2d').drawImage(got.pic, 0, 0); }
  skbInfo();
}
function skbApply() {
  const n = SKB.sel; if (n === skbOn() || SKB.shots.get(n)?.err) return;
  if (n) return skinUse(n);
  skinOff(); showMsg('SKIN: SORANIX', 1500);
}
// the skin was changed, here or in a menu (skinRefresh): its light, and one that's new to the list
function skbMark() {
  if (!isShown('sk')) return;
  if (SKIN.on && !SKB.names.includes(SKIN.name)) { SKB.sel = SKIN.name; SKB.shots.delete(SKIN.name); skbLoad().then(() => skbPick(SKB.sel, true)); } else skbList();
}
function toggleSkinBrowser(on = !isShown('sk')) {
  if (!window.desktop?.skins) return;
  showWin('sk', on); if (!on) return;
  const w = winEl('sk');
  if (!wasMoved('sk')) placeFree(w); else fitOnScreen(w);
  SKB.sel = skbOn(); SKB.q = $('#skb-q').value = '';
  return skbLoad().then(() => { skbPick(SKB.sel, true); $('#skb-list').focus({ preventScroll: true }); });
}
(() => {
  const box = $('#skb-list'), q = $('#skb-q');
  const move = (key, e) => { const i = skbStep(SKB.shown.indexOf(SKB.sel), SKB.shown.length, key); if (i < 0) return false; e.preventDefault(); e.stopPropagation(); skbPick(SKB.shown[i], true); return true; };
  box.onclick = e => { const r = e.target.closest('[data-i]'); if (r) skbPick(SKB.shown[+r.dataset.i]); };
  box.ondblclick = e => { if (e.target.closest('[data-i]')) skbApply(); };
  box.onkeydown = e => { if (e.ctrlKey || e.altKey || e.metaKey) return; if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); skbApply(); } else move(e.key, e); };
  q.oninput = () => { SKB.q = q.value; skbList(); if (SKB.shown.length && !SKB.shown.includes(SKB.sel)) skbPick(SKB.shown[0], true); };
  q.onkeydown = e => {
    if (e.key === 'Escape') { e.stopPropagation(); if (q.value) { q.value = ''; q.oninput(); } else toggleSkinBrowser(false); }
    else if (e.key === 'Enter') { e.stopPropagation(); skbApply(); }
    else if (/^(Arrow(Up|Down)|Page(Up|Down))$/.test(e.key)) move(e.key, e);
  };
  // the mouse wheel over the picture goes through the skins too
  $('#skb-view').addEventListener('wheel', e => { e.preventDefault(); e.stopPropagation(); if (Date.now() - SKB.over < 90) return; SKB.over = Date.now(); move(e.deltaY > 0 ? 'ArrowDown' : 'ArrowUp', e); }, { passive: false });
  $('#skb-apply').onclick = skbApply;
  $('#skb-add').onclick = skinPickFile;
  $('#skb-get').onclick = () => window.open('https://skins.webamp.org/', '_blank');
  $('#skb-dir').onclick = () => window.desktop.skins('folder');
  $('#skb-del').onclick = async () => { const n = SKB.sel, i = SKB.shown.indexOf(n); await skinRemove(n); SKB.shots.delete(n); await skbLoad(); if (SKB.sel !== n) skbPick(SKB.shown[Math.min(i, SKB.shown.length - 1)], true); };
  // skins copied into the folder meanwhile
  winEl('sk').addEventListener('pointerenter', () => { if (isShown('sk')) skbLoad(); });
  addEventListener('keydown', e => { if (e.altKey && !e.ctrlKey && e.code === 'KeyS' && !e.target.closest('input,textarea')) { e.preventDefault(); toggleSkinBrowser(); } });
  if (LS.get('shown', {}).sk) { winEl('sk').classList.add('hidden'); openAgain(Promise.race([S.displaysReady, sleep(1500)]).then(() => toggleSkinBrowser(true))); }
})();
