// Where the see-through layer goes and where the page thinks the monitors are (display-layout.js),
// on two monitors with different sizes, scales and places (issue #38). Windows isn't asked: the
// monitors below answer the way Chromium does, where every monitor has its own scale and a window
// has just one, that of the monitor it covers most.
const test = require('node:test');
const assert = require('node:assert/strict');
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

test('the layer did not get the size it was asked for: the page still hears where the monitors really are', () => {
  for (const mons of Object.values(SETUPS)) {
    const D = desktop(mons), w = D.make();
    w.setBounds = () => {}; w.px = { ...w.px, x: w.px.x + 60, y: w.px.y + 90 };
    const { displays } = L.placeLayer(D.screen, w);
    for (const m of D.ms) close(shows(w, displays.find(x => x.id === m.id)), real(D, m), 4, `monitor ${m.id}`);
  }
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
