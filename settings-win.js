/* ------------------------------------------------------------------ Settings window
   Every setting in one window: groups on the left, their settings on the right, and a box that
   finds a setting by its name. The settings themselves are the ones of settingsItems() (app.js)
   and the menus they open, so a setting added there shows up here too: each has a group (g).
   Opened from the main menu, or Ctrl+P. */
const SET_GROUPS = [['general', 'General'], ['service', 'Music services'], ['sound', 'Sound and playback'], ['look', 'Look and windows'],
  ['lyrics', 'Lyrics and visualizers'], ['more', 'Advanced and reset']];
const SETW = { cat: LS.get('setCat', 'general'), open: new Set(), q: '', turn: 0 };

/* the settings of every group: [[group, items]] */
function settingsGroups() {
  const by = Object.fromEntries(SET_GROUPS.map(([k]) => [k, []]));
  for (const it of settingsItems()) if (it !== '-') (by[it.g] || by.more).push(it);
  by.look.unshift(
    { label: 'Size', sub: sizeItems },
    { label: 'Skin browser...   (Alt+S)', disabled: !window.desktop?.skins, fn: () => toggleSkinBrowser(true) },
    { label: 'Text font', sub: textFontItems },
    { label: 'Mini mode   (Ctrl+M)', check: MINI.on, fn: () => toggleMini() },
    { label: 'Show the time left instead of the time played', check: !!S.remaining, fn: () => setTimeMode(!S.remaining) });
  by.sound.unshift({ label: 'Equalizer window   (Alt+G)', check: isShown('eqz'), fn: () => toggleEqWin() });
  by.lyrics.unshift(
    { label: 'Lyrics theme', sub: lyrThemeItems },
    ...(YT.on && typeof chatThemeItems === 'function' ? [{ label: 'Comments theme', sub: chatThemeItems }] : []),
    { label: 'Visualizer window', check: isShown('vz'), fn: () => toggleVizWin() },
    { label: 'MilkDrop window', check: isShown('md'), fn: () => toggleMilkdrop() },
    { label: 'Visualizer look', sub: vzLookItems },
    { label: 'New look with every song', check: VZ.auto, fn: vzToggleAuto },
    { label: "The skin's colours", check: vzSkinOn(), disabled: !SKIN.on, fn: vzToggleSkin });
  return SET_GROUPS.map(([k]) => [k, by[k]]);
}
function toggleSettingsWin(on = !isShown('set')) {
  showWin('set', on); if (!on) return;
  const w = winEl('set');
  if (!wasMoved('set')) placeFree(w); else fitOnScreen(w);
  renderSettings();
}
/* 'Sound output: Speakers (some more words)' -> the name, what it's set to, and the note */
function setLabel(it) {
  const all = String(tr(it.label)).replace(/\s{2,}/g, ' ').trim();
  const [, head, note] = /^(.*?)(?:\s*\((?=.{5,}$)((?:[^()]|\([^()]*\))+)\))?$/.exec(all) || [0, all];
  const m = it.sub ? /^([^:]{2,}): (.+)$/.exec(head) : null;
  return { name: m ? m[1] : head, value: m ? m[2] : '', note: note || '' };
}
function setRow(it, key, depth) {
  const row = document.createElement('div'), tick = it.check !== undefined, { name, value, note } = setLabel(it), open = SETW.open.has(key);
  row.className = 'set-row' + (it.disabled ? ' dis' : '') + (depth ? ' in' : '') + (open ? ' open' : '');
  row.tabIndex = it.disabled ? -1 : 0;
  row.setAttribute('role', it.sub ? 'button' : tick ? 'checkbox' : 'button');
  if (tick) row.setAttribute('aria-checked', String(!!isTicked(it)));
  if (it.sub) row.setAttribute('aria-expanded', String(open));
  row.innerHTML = (tick ? `<i class="set-led${isTicked(it) ? ' on' : ''}"></i>` : '<i class="set-gap"></i>') +
    `<span class="set-name"${it.font ? ` style="font-family:${esc(it.font)}"` : ''}>${esc(name)}${note ? `<small>${esc(note)}</small>` : ''}</span>` +
    `<span class="set-val">${esc(value)}</span><span class="set-ar">${it.sub ? (open ? '\u25BC' : '\u25B6') : ''}</span>`;
  const act = async () => {
    if (it.disabled) return;
    if (it.sub) { if (open) SETW.open.delete(key); else SETW.open.add(key); return renderSettings(); }
    try { await it.fn?.(); } finally { settingsSoon(); }
  };
  row.onclick = act;
  row.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); act(); } };
  return row;
}
/* (some settings answer a moment later: shown now, and again when they have) */
function settingsSoon() { for (const ms of [30, 700]) setTimeout(() => { if (isShown('set')) renderSettings(); }, ms); }
async function setRows(items, path, depth, out) {
  for (const raw of items) {
    if (raw === '-') { if (out.length && !out.at(-1).matches('hr')) out.push(document.createElement('hr')); continue; }
    const it = normItem(raw); if (!it) continue;
    // (what a setting is set to can be part of its label: the part before it names it)
    const key = path + '/' + String(it.label).split(/[:(]/)[0].trim();
    out.push(setRow(it, key, depth));
    if (!it.sub || it.disabled || !SETW.open.has(key)) continue;
    let sub = []; try { sub = typeof it.sub === 'function' ? await it.sub() : it.sub; } catch {}
    if (!sub?.length) sub = [{ label: '(empty)', disabled: true }];
    const box = document.createElement('div'), rows = []; box.className = 'set-sub' + (sub.length > 14 ? ' many' : '');
    await setRows(sub, key, depth + 1, rows); box.append(...rows); out.push(box);
  }
}
async function renderSettings() {
  const turn = ++SETW.turn, nav = $('#set-nav'), box = $('#set-list'), q = SETW.q.trim().toLowerCase(), groups = settingsGroups();
  const names = Object.fromEntries(SET_GROUPS), out = [];
  const group = nav.contains(document.activeElement) && document.activeElement.dataset.k;   // (the keyboard's place: kept below too)
  nav.innerHTML = SET_GROUPS.map(([k, n]) => `<div class="mx-list${!q && k === SETW.cat ? ' sel' : ''}" data-k="${k}" tabindex="0" role="tab"><span class="n">${esc(tr(n))}</span></div>`).join('');
  if (group) nav.querySelector(`[data-k="${group}"]`)?.focus({ preventScroll: true });
  for (const [k, items] of groups) {
    const show = q ? items.filter(it => (tr(it.label) + ' ' + it.label).toLowerCase().includes(q)) : k === SETW.cat ? items : [];
    if (!show.length) continue;
    const h = document.createElement('div'); h.className = 'set-head'; h.textContent = tr(names[k]); out.push(h);
    await setRows(show, k, 0, out);
  }
  if (turn !== SETW.turn) return;   // (drawn again meanwhile)
  if (!out.length) { const none = document.createElement('div'); none.className = 'mx-empty'; none.textContent = tr('No setting has that in its name.'); out.push(none); }
  const top = box.scrollTop, at = [...box.querySelectorAll('.set-row')].indexOf(document.activeElement);
  box.replaceChildren(...out); box.scrollTop = top;
  if (at >= 0) box.querySelectorAll('.set-row')[at]?.focus({ preventScroll: true });
}
function setupSettingsWin() {
  const nav = $('#set-nav'), q = $('#set-q');
  const pick = e => { const n = e.target.closest('[data-k]'); if (!n) return; SETW.cat = n.dataset.k; LS.set('setCat', SETW.cat); SETW.q = q.value = ''; $('#set-list').scrollTop = 0; renderSettings(); };
  nav.onclick = pick;
  nav.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); pick(e); } };
  q.oninput = () => { SETW.q = q.value; renderSettings(); };
  q.onkeydown = e => { if (e.key === 'Escape') { e.stopPropagation(); if (q.value) { SETW.q = q.value = ''; renderSettings(); } else toggleSettingsWin(false); } };
  // changed from somewhere else (a menu, a key, the language): right again when you come back to it
  winEl('set').addEventListener('pointerenter', () => { if (!$('#set-list').contains(document.activeElement)) renderSettings(); });
}
setupSettingsWin();
