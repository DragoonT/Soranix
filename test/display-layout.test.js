// Where the see-through layer goes and where the page thinks the monitors are (display-layout.js),
// on two monitors with different sizes, scales and places (issue #38). Windows isn't asked: the
// monitors below answer the way Chromium does, where every monitor has its own scale and a window
// has just one, that of the monitor it covers most.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const L = require('../display-layout.js');

const area = (a, b) => Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y));
const gap = (a, b) => Math.hypot(Math.max(a.x - b.x - b.width, b.x - a.x - a.width, 0), Math.max(a.y - b.y - b.height, b.y - a.y - a.height, 0));
const nearest = (list, r, rectOf) => list.reduce((m, n) => (area(rectOf(n), r) > area(rectOf(m), r) || (!area(rectOf(m), r) && gap(rectOf(n), r) < gap(rectOf(m), r)) ? n : m));
// rounded outward, like Chromium's ScaleToEnclosingRect (its own tolerance for 1.1 and the like)
const outward = (x, y, w, h) => { const l = Math.floor(x + 1e-6), t = Math.floor(y + 1e-6); return { x: l, y: t, width: Math.ceil(x + w - 1e-6) - l, height: Math.ceil(y + h - 1e-6) - t }; };

/* mons: [x, y, width, height in screen pixels, scale, x and y in Windows' scaled units], main monitor first */
function desktop(mons, bar = 48) {
  const ms = mons.map(([x, y, width, height, scale, dx, dy], i) => ({ id: i + 1, scale, px: { x, y, width, height }, dip: { x: dx, y: dy, width: Math.round(width / scale), height: Math.round(height / scale) } }));
  const toPx = (m, r) => outward(m.px.x + (r.x - m.dip.x) * m.scale, m.px.y + (r.y - m.dip.y) * m.scale, r.width * m.scale, r.height * m.scale);
  const toDip = (m, r) => outward(m.dip.x + (r.x - m.px.x) / m.scale, m.dip.y + (r.y - m.px.y) / m.scale, r.width / m.scale, r.height / m.scale);
  const screen = {
    getAllDisplays: () => ms.map(m => ({ id: m.id, scaleFactor: m.scale, bounds: m.dip, workArea: { ...m.dip, height: m.dip.height - bar } })),
    getPrimaryDisplay: () => ({ id: 1 }),
    dipToScreenRect: (w, r) => toPx(w ? w.mon : nearest(ms, r, m => m.dip), r),
    screenToDipRect: (w, r) => toDip(w ? w.mon : nearest(ms, r, m => m.px), r),
  };
  const open = px => ({
    px, mon: nearest(ms, px, m => m.px), moves: 0, minimized: false,
    isMinimized() { return this.minimized; },
    getBounds() { return toDip(this.mon, this.px); },
    setBounds(r) {
      this.moves++; this.px = toPx(this.mon, r);
      const now = nearest(ms, this.px, m => m.px);
      if (now.scale !== this.mon.scale) { // Windows' "your scale changed": the same size in the new scale
        const k = now.scale / this.mon.scale;
        this.px = { ...this.px, width: Math.round(this.px.width * k), height: Math.round(this.px.height * k) };
      }
      this.mon = nearest(ms, this.px, m => m.px);
    },
  });
  // as main.js makes it: opened where layerStart says
  const make = () => { const at = L.layerStart(screen); return open(toPx(nearest(ms, at, m => m.dip), at)); };
  return { ms, screen, open, make, bar };
}
const SETUPS = {
  'same size and scale, side by side': [[0, 0, 1920, 1080, 1, 0, 0], [1920, 0, 1920, 1080, 1, 1920, 0]],
  'both at 150%': [[0, 0, 2560, 1440, 1.5, 0, 0], [2560, 0, 2560, 1440, 1.5, 1707, 0]],
  'Full HD 100%, 4K 150% on the right': [[0, 0, 1920, 1080, 1, 0, 0], [1920, 0, 3840, 2160, 1.5, 1920, 0]],
  '4K 150%, Full HD 100% on the right': [[0, 0, 3840, 2160, 1.5, 0, 0], [3840, 0, 1920, 1080, 1, 2560, 0]],
  'laptop 150%, bigger 100% screen on the right': [[0, 0, 1920, 1200, 1.5, 0, 0], [1920, 0, 2560, 1440, 1, 1280, 0]],
  'Full HD 100%, 4K 200% on the left': [[0, 0, 1920, 1080, 1, 0, 0], [-3840, 0, 3840, 2160, 2, -1920, 0]],
  '4K 200%, Full HD 100% on the left': [[0, 0, 3840, 2160, 2, 0, 0], [-1920, 0, 1920, 1080, 1, -1920, 0]],
  'Full HD 100%, 1440p 125% above': [[0, 0, 1920, 1080, 1, 0, 0], [0, -1440, 2560, 1440, 1.25, 0, -1152]],
  'laptop 175%, Full HD 100% lined up at the bottom': [[0, 0, 2880, 1800, 1.75, 0, 0], [2880, 720, 1920, 1080, 1, 1646, 411]],
  'three: 100%, 125% left, 175% right': [[0, 0, 1920, 1080, 1, 0, 0], [-2560, -200, 2560, 1440, 1.25, -2048, -160], [1920, 0, 3840, 2160, 1.75, 1920, 0]],
};
const TITLE = [[0, 275]], GRAB = 24;
// where a page rectangle really shows on the monitors
const shows = (w, r) => ({ x: w.px.x + r.x * w.mon.scale, y: w.px.y + r.y * w.mon.scale, width: r.w * w.mon.scale, height: r.h * w.mon.scale });
const close = (a, b, by, what) => { for (const k of ['x', 'y', 'width', 'height']) assert.ok(Math.abs(a[k] - b[k]) <= by, `${what}: ${k} ${a[k]}, should be ${b[k]}`); };
const real = (D, m) => ({ ...m.px, height: m.px.height - D.bar * m.scale });

for (const [name, mons] of Object.entries(SETUPS)) {
  test(`layer covers every monitor, and the page knows where they are: ${name}`, () => {
    const D = desktop(mons), w = D.make(), { displays } = L.placeLayer(D.screen, w);
    for (const m of D.ms) assert.equal(area(m.px, w.px), m.px.width * m.px.height, `monitor ${m.id} is covered`);
    for (const m of D.ms) {
      const d = displays.find(x => x.id === m.id);
      close(shows(w, d), real(D, m), 4, `monitor ${m.id}'s work area`);
      close(shows(w, { x: d.fx, y: d.fy, w: d.fw, h: d.fh }), m.px, 4, `monitor ${m.id}`);
      assert.equal(d.primary, m.id === 1);
      for (const k of ['x', 'y', 'w', 'h', 'fx', 'fy', 'fw', 'fh']) assert.ok(Number.isInteger(d[k]), `${k} is a whole number`);
    }
  });
  test(`a window dropped on any monitor stays there: ${name}`, () => {
    const D = desktop(mons), w = D.make(), { displays } = L.placeLayer(D.screen, w), s = w.mon.scale;
    for (const m of D.ms) for (const fx of [0.02, 0.3, 0.6, 0.75]) for (const fy of [0.02, 0.4, 0.7, 0.9]) {
      const a = real(D, m), px = { x: a.x + a.width * fx, y: a.y + a.height * fy };
      const r = { x: Math.round((px.x - w.px.x) / s), y: Math.round((px.y - w.px.y) / s), w: 275, h: 116 };
      assert.ok(L.isTitleOnScreen(r, TITLE, displays, GRAB), `monitor ${m.id} at ${fx}, ${fy}`);
    }
  });
}

test('the monitors change while the layer is on another scale: put right with one more move at most', () => {
  const D = desktop(SETUPS['Full HD 100%, 4K 150% on the right']), w = D.open({ x: 0, y: 0, width: 1920, height: 1080 });
  L.placeLayer(D.screen, w);
  assert.deepEqual(w.px, { x: 0, y: 0, width: 5760, height: 2160 });
  assert.ok(w.moves <= 2, `${w.moves} moves`);
});

test('the layer did not get the size it was asked for: the page hears where the monitors are, and what of them it can draw on', () => {
  for (const mons of Object.values(SETUPS)) {
    const D = desktop(mons), w = D.make();
    w.setBounds = () => {}; w.px = { ...w.px, x: w.px.x + 60, y: w.px.y + 90 };
    const { displays } = L.placeLayer(D.screen, w);
    for (const m of D.ms) {
      const d = displays.find(x => x.id === m.id), a = real(D, m), x = Math.max(a.x, w.px.x), y = Math.max(a.y, w.px.y);
      close(shows(w, { x: d.fx, y: d.fy, w: d.fw, h: d.fh }), m.px, 4, `monitor ${m.id}`);
      close(shows(w, d), { x, y, width: Math.min(a.x + a.width, w.px.x + w.px.width) - x, height: Math.min(a.y + a.height, w.px.y + w.px.height) - y }, 4, `monitor ${m.id}'s visible part`);
    }
    assert.equal(L.minDisplayY(displays), 0, "a window can't be dragged to where nothing is drawn");
  }
});

test('no monitor for a moment (asleep, or being switched): nothing is moved, and nothing breaks', () => {
  const D = desktop(Object.values(SETUPS)[0]), w = D.make();
  assert.equal(L.placeLayer({ ...D.screen, getAllDisplays: () => [] }, w), null);
  assert.deepEqual(L.computeSpan([], 1).bounds, { x: 0, y: 0, width: 0, height: 0 });
});

test('a minimized layer (parked at -32000) is not measured or moved', () => {
  const D = desktop(SETUPS['4K 150%, Full HD 100% on the right']), w = D.make();
  w.px = { x: -32000, y: -32000, width: 160, height: 28 };
  assert.equal(L.placeLayer(D.screen, w), null);
  w.px = { x: 0, y: 0, width: 5760, height: 2160 }; w.minimized = true;
  assert.equal(L.placeLayer(D.screen, w), null);
  assert.equal(w.moves, 0);
});

test('mouse and player: from the screen to the page and back', () => {
  const layer = { x: -3840, y: -200, scale: 1.5 };
  assert.deepEqual(L.screenPointToPage({ x: -3840, y: -200 }, layer), { x: 0, y: 0 });
  assert.deepEqual(L.screenPointToPage({ x: 150, y: 100 }, layer), { x: 2660, y: 200 });
  assert.deepEqual(L.pageRectToScreen({ x: 2660, y: 200, w: 275, h: 116 }, layer), { x: 150, y: 100, width: 413, height: 174 });
});

test('macOS and Linux (no layer to measure): the same numbers as before', () => {
  const ds = [{ id: 7, scaleFactor: 2, bounds: { x: 0, y: 0, width: 1440, height: 900 }, workArea: { x: 0, y: 25, width: 1440, height: 875 } },
    { id: 9, scaleFactor: 1, bounds: { x: -1920, y: -180, width: 1920, height: 1080 }, workArea: { x: -1920, y: -180, width: 1920, height: 1080 } }];
  assert.deepEqual(L.computeSpan(ds, 7), {
    bounds: { x: -1920, y: -180, width: 3360, height: 1080 },
    displays: [
      { id: 7, primary: true, scaleFactor: 2, x: 1920, y: 205, w: 1440, h: 875, fx: 1920, fy: 180, fw: 1440, fh: 900 },
      { id: 9, primary: false, scaleFactor: 1, x: 0, y: 0, w: 1920, h: 1080, fx: 0, fy: 0, fw: 1920, fh: 1080 }],
  });
});

test('a window dropped off every monitor comes back just far enough, and then counts as on screen', () => {
  const layouts = [...Object.values(SETUPS).map(mons => { const D = desktop(mons); return L.placeLayer(D.screen, D.make()).displays; }),
    // places that aren't whole numbers, and monitors left of and above the page's corner
    [{ x: 0, y: 0.4, w: 1536.8, h: 823.6 }, { x: -1097.14, y: -617.14, w: 1097.14, h: 589.7 }]];
  for (const displays of layouts) for (const parts of [TITLE, [[12, 80], [120, 230]]])
    for (let x = -3000; x < 7000; x += 313) for (let y = -1500; y < 3000; y += 171) {
      const r = { x, y, w: 275, h: 116 }, by = L.pullBackDelta(r, parts, displays, GRAB);
      if (L.isTitleOnScreen(r, parts, displays, GRAB)) { assert.equal(by, null); continue; }
      const to = { ...r, x: Math.round(x + by.dx), y: Math.round(y + by.dy) };
      assert.ok(L.isTitleOnScreen(to, parts, displays, GRAB), `from ${x}, ${y} to ${to.x}, ${to.y}`);
    }
});

test('dropped past the second monitor: back onto that one, not the main one', () => {
  const D = desktop(SETUPS['4K 150%, Full HD 100% on the right']), { displays } = L.placeLayer(D.screen, D.make());
  const d = displays.find(x => !x.primary), r = { x: d.x + 200, y: d.y + d.h + 5, w: 275, h: 116 };
  assert.deepEqual(L.pullBackDelta(r, TITLE, displays, GRAB), { dx: 0, dy: -19 });
});

test('dragging up stops at the page\'s top edge, or at the top of a monitor above it', () => {
  assert.equal(L.minDisplayY([{ y: 0 }, { y: 400 }]), 0);
  assert.equal(L.minDisplayY([{ y: 40 }, { y: 40 }]), 0, 'a taskbar at the top: as before');
  assert.equal(L.minDisplayY([{ y: 0 }, { y: -617 }]), -617);
});

// main.js's own lines (they only run in Electron): the layer placed again, the mouse over a Soranix
// window, and the player's taskbar window, on the monitors above
test('main.js: mouse, taskbar window and monitors agree on every monitor', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'main.js'), 'utf8').replace(/\r/g, '');
  const cut = re => { const m = re.exec(src); assert.ok(m, String(re)); return m[0]; };
  const code = [/^  let layerAt = null[\s\S]*?\n  const layerTake = .*\n/m, /^  function cursorOverShape\(p\) \{[\s\S]*?\n  \}/m, /^  ipcMain\.on\('player-rect'[\s\S]*?\n  \}\);/m, /^  const fit = \(\) => \{[\s\S]*?\n  \};/m, /^  if \(WIN_LAYER\) \{\n    \/\/ Windows gave[\s\S]*?\n  \}\n  ipcMain\.handle\('get-displays'.*/m].map(cut).join('\n');
  for (const [name, mons] of Object.entries(SETUPS)) {
    const D = desktop(mons), sent = [], ipc = {}, on = {}, w = Object.assign(D.make(), { isDestroyed: () => false, on: (ev, fn) => { on[ev] = fn; }, webContents: { send: (ch, d) => sent.push([ch, d]) } });
    let hostAt = null;
    const host = { isDestroyed: () => false, isMinimized: () => false, setBounds: b => { hostAt = b; } };
    D.screen.dipToScreenPoint = p => { const m = nearest(D.ms, { ...p, width: 1, height: 1 }, m => m.dip); return { x: Math.round(m.px.x + (p.x - m.dip.x) * m.scale), y: Math.round(m.px.y + (p.y - m.dip.y) * m.scale) }; };
    const M = new Function('LAYOUT', 'IS_WIN', 'WIN_LAYER', 'NO_HOST', 'ONE_WINDOW', 'screen', 'win', 'host', 'ipcMain', 'span', 'setTimeout', `let layerDisplay = null, shapeKey = '', shapeRects = [], player, dragging = false, shotTimer = 0, lastShot; const setShape = () => {}, blank = () => {}, snap = () => {};
${code}
return { fit, over: (p, r) => { shapeRects = [r]; return cursorOverShape(p); } };`)(L, true, true, false, false, D.screen, w, host, { on: (n, f) => { ipc[n] = f; }, handle: (n, f) => { ipc[n] = f; } }, () => assert.fail('not on Windows'), fn => { fn(); return 0; });
    M.fit();
    const displays = ipc['get-displays']();
    assert.deepEqual(sent, [['displays', displays]], name);
    for (const m of D.ms) {
      const d = displays.find(x => x.id === m.id), r = { x: d.x + 100, y: d.y + 100, w: 275, h: 116 }, box = { x: r.x, y: r.y, width: r.w, height: r.h };
      ipc['player-rect'](null, r);
      const px = shows(w, r);
      close(D.screen.dipToScreenRect(null, hostAt), px, 4, `${name}: taskbar window on monitor ${m.id}`);
      const mouse = (x, y) => ({ x: Math.round(m.dip.x + (x - m.px.x) / m.scale), y: Math.round(m.dip.y + (y - m.px.y) / m.scale) });
      assert.ok(M.over(mouse(px.x + 6, px.y + 6), box) && M.over(mouse(px.x + px.width - 6, px.y + px.height - 6), box), `${name}: mouse on it, monitor ${m.id}`);
      assert.ok(!M.over(mouse(px.x - 6, px.y + 6), box) && !M.over(mouse(px.x + px.width + 6, px.y + 6), box), `${name}: mouse next to it, monitor ${m.id}`);
    }
    // nothing changed: the page isn't told again; minimized: nothing sent, and done when it's back
    on.resize(); assert.equal(sent.length, 1, name);
    w.minimized = true; M.fit(); assert.equal(sent.length, 1, name);
    w.minimized = false; on.restore(); assert.equal(sent.length, 2, name);
  }
});
