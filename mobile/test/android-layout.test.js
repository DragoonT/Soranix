// android.js: where the stacked windows go in landscape (two halves of the screen). A small
// stand-in page: windows with a height, shown or hidden; the layout writes where each one goes
// (--sx-x, --sx-y), which android.css uses.
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');

function el(id, { h = 0, hidden = false, cls = '' } = {}) {
  const classes = new Set(['win', ...cls.split(' ').filter(Boolean)]);
  if (hidden) classes.add('hidden');
  const props = {};
  const win = {
    id, offsetHeight: h, offsetTop: 0, dataset: {},
    querySelector: () => null, appendChild() {}, matches: () => true,
    getBoundingClientRect: () => ({ top: parseInt(props['--sx-y'] || '0', 10), height: h }),
    classList: { contains: c => classes.has(c), add: c => classes.add(c), remove: c => classes.delete(c), toggle: (c, on) => (on ? classes.add(c) : classes.delete(c)) },
    style: { setProperty: (k, v) => { props[k] = v; }, getPropertyValue: k => props[k] || '', removeProperty: k => { delete props[k]; } },
    props,
  };
  // its title bar, to hold and drag (android.js: reorder)
  win.title = { closest: sel => (sel === '.win .title' ? win.title : sel === '.win' ? win : null) };
  return win;
}

// a tablet in landscape (1333 x 755): windows by id, and which are open
function layoutPage(wins, { W = 1333, H = 755, layout } = {}) {
  const byId = Object.fromEntries(wins.map(w => [w.id, w]));
  const rootProps = {}, rootClasses = {}, scrolls = [];
  const root = { clientWidth: W, clientHeight: H, classList: { add() {}, toggle: (c, on) => { rootClasses[c] = on; } }, style: { setProperty: (k, v) => { rootProps[k] = v; } } };
  byId.desktop = { scrollTop: 0, scrollTo(o) { scrolls.push(o); this.scrollTop = o.top; } };
  class Navigator {}
  const p = page({ globals: {
    Navigator, navigator: new Navigator(), innerWidth: W, innerHeight: H,
    document: {
      documentElement: root,
      getElementById: id => byId[id] || null,
      querySelector: s => (s.startsWith('#') && !s.includes(' ') ? byId[s.slice(1)] || null : null),
      querySelectorAll: s => (s === '.win.lib' ? wins.filter(w => w.classList.contains('lib')) : []),
      createElement: () => ({ addEventListener() {}, appendChild() {}, classList: { add() {} }, style: {} }),
    },
  } });
  if (layout) p.window.localStorage.setItem('sx-layout', JSON.stringify(layout));
  p.load('android.js');
  const at = id => [parseInt(byId[id].props['--sx-x'], 10), parseInt(byId[id].props['--sx-y'], 10)];
  // a finger: held on a window's title bar, dragged, let go at (x, y)
  p.fireWhere('load', 'reorder()');
  const drag = async (id, x, y) => {
    const t = { closest: sel => byId[id].title.closest(sel) };
    p.fire('pointerdown', { target: t, clientX: 600, clientY: 10, pointerType: 'touch', pointerId: 1 });
    await new Promise(r => setTimeout(r, 450));   // (held: it lifts)
    p.fire('pointermove', { clientX: x, clientY: y, pointerType: 'touch' });
    p.fire('pointerup', { clientX: x, clientY: y, pointerType: 'touch' });
  };
  return { p, fit: () => p.window.sxFit(), at, props: id => byId[id].props, byId, drag, rootProps, rootClasses, scrolls, layout: () => JSON.parse(p.window.localStorage.getItem('sx-layout') || '{}') };
}

const HALF = Math.round(1333 / 2);
const MIDDLE = Math.round((1333 - HALF) / 2);

test('landscape: the player\'s windows on the left half, the playlist on the right', () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-eq', { h: 200 }), el('w-pl', { h: 400 })]);
  l.fit();
  assert.deepEqual(l.at('w-main'), [0, 0]);
  assert.deepEqual(l.at('w-eq'), [0, 281]);
  assert.deepEqual(l.at('w-pl'), [1333 - HALF, 0]);
});

test('landscape: every window on one half: the stack sits in the middle', () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-vz', { h: 298 }), el('w-pl', { hidden: true })]);
  l.fit();
  assert.deepEqual(l.at('w-main'), [MIDDLE, 0]);
  assert.deepEqual(l.at('w-vz'), [MIDDLE, 281]);
});

test('landscape: windows in the order kept (sx-layout)', () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-eqz', { h: 120 }), el('w-eq', { h: 200 }), el('w-pl', { h: 400 })],
    { layout: { order: ['w-eq', 'w-main', 'w-eqz', 'w-pl'] } });
  l.fit();
  assert.deepEqual(l.at('w-eq'), [0, 0]);
  assert.deepEqual(l.at('w-main'), [0, 200]);
  assert.deepEqual(l.at('w-eqz'), [0, 481]);
});

// ---------------------------------------------------------------- dragging in landscape

test('a window dragged across from a stack splits the screen', async () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-vz', { h: 298 }), el('w-pl', { hidden: true })]);
  l.fit();
  await l.drag('w-vz', 1150, 300);
  assert.deepEqual(l.at('w-main'), [0, 0]);
  assert.deepEqual(l.at('w-vz'), [1333 - HALF, 0]);
});

// The bug (seen on the tablet): one window alone, dragged to the right, snapped back to the
// middle. A window alone goes where it's let go: the left, middle or right third.
test('a window alone, dragged to the right: it stays on the right', async () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-pl', { hidden: true })]);
  l.fit();
  assert.deepEqual(l.at('w-main'), [MIDDLE, 0]);
  await l.drag('w-main', 1200, 100);
  assert.deepEqual(l.at('w-main'), [1333 - HALF, 0]);
});

test('a window alone, dragged to the left, then back to the middle', async () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-pl', { hidden: true })]);
  l.fit();
  await l.drag('w-main', 100, 100);
  assert.deepEqual(l.at('w-main'), [0, 0]);
  await l.drag('w-main', 660, 100);
  assert.deepEqual(l.at('w-main'), [MIDDLE, 0]);
});

test('where a lone window was put is kept (sx-layout)', async () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-pl', { hidden: true })]);
  l.fit();
  await l.drag('w-main', 1200, 100);
  assert.equal(l.layout().alone, 'r');
  const again = layoutPage([el('w-main', { h: 281 }), el('w-pl', { hidden: true })], { layout: l.layout() });
  again.fit();
  assert.deepEqual(again.at('w-main'), [1333 - HALF, 0]);
});

// ---------------------------------------------------------------- every window in the stack (Winamp's way)

const jl = x => JSON.stringify(x);

test('a window opening goes to the shorter half, at the end, and stays there', () => {
  const lib = el('w-lib', { cls: 'lib', hidden: true });
  const l = layoutPage([el('w-main', { h: 281 }), el('w-eq', { h: 200 }), el('w-pl', { h: 400 }), lib]);
  l.fit();   // (the left half 481 tall, the right 400)
  lib.classList.remove('hidden');
  l.fit();
  assert.deepEqual(l.at('w-lib'), [1333 - HALF, 400], 'under the playlist: the shorter half');
  assert.equal(l.layout().side['w-lib'], 'r', 'and kept');
  assert.equal(l.props('w-lib')['--sx-h'], '755px', 'a screen tall to begin with');
  assert.equal(l.props('w-lib')['--sx-w'], HALF + 'px', 'half the width');
});

test('a window made full width: it starts under both halves, and the halves start again under it', () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-eq', { h: 200 }), el('w-lib', { cls: 'lib' }), el('w-pl', { h: 400 })],
    { layout: { order: ['w-main', 'w-eq', 'w-lib', 'w-pl'], wide: { 'w-lib': true } } });
  l.fit();
  assert.deepEqual(l.at('w-main'), [0, 0]);
  assert.deepEqual(l.at('w-lib'), [0, 481], 'under the taller half');
  assert.equal(l.props('w-lib')['--sx-w'], '1333px', 'the whole width');
  assert.deepEqual(l.at('w-pl'), [1333 - HALF, 481 + 755], 'the playlist after it starts under it');
});

test('a window\'s height is its own (the grab bar): the next goes to the half that\'s shorter', () => {
  const l = layoutPage([el('w-main', { h: 281 }), el('w-eq', { h: 200 }), el('w-pl', { h: 400 }), el('w-lib', { cls: 'lib' }), el('w-lyr', { cls: 'lib' })],
    { layout: { side: { 'w-lib': 'r' }, heights: { 'w-lib': 300 } } });
  l.fit();
  assert.equal(l.props('w-lib')['--sx-h'], '300px');
  assert.deepEqual(l.at('w-lib'), [1333 - HALF, 400]);
  assert.deepEqual(l.at('w-lyr'), [0, 481], 'the left half (481) is shorter than the right (700)');
});

test('a window closing: the gap closes', () => {
  const lib = el('w-lib', { cls: 'lib' });
  const l = layoutPage([el('w-main', { h: 281 }), el('w-pl', { h: 400 }), lib, el('w-lyr', { cls: 'lib' })],
    { layout: { side: { 'w-lib': 'r', 'w-lyr': 'r' }, heights: { 'w-lib': 300 } } });
  l.fit();
  assert.deepEqual(l.at('w-lyr'), [1333 - HALF, 700]);
  lib.classList.add('hidden');
  l.fit();
  assert.deepEqual(l.at('w-lyr'), [1333 - HALF, 400]);
});

test('MilkDrop in full screen isn\'t in the stack; windowed, it is', () => {
  const md = el('w-md', { cls: 'lib mdwin md-full' });
  const l = layoutPage([el('w-main', { h: 281 }), el('w-pl', { hidden: true }), md]);
  l.fit();
  assert.deepEqual(l.at('w-main'), [MIDDLE, 0], 'full screen: the lone stack is where it was');
  md.classList.remove('md-full');
  l.fit();
  assert.deepEqual(l.at('w-main'), [0, 0], 'windowed: a window of the stack, the two halves');
});

test('a window opening: the page scrolls to it; nothing scrolls at the start', () => {
  const lib = el('w-lib', { cls: 'lib', hidden: true });
  const l = layoutPage([el('w-main', { h: 281 }), el('w-eq', { h: 200 }), el('w-pl', { h: 400 }), lib]);
  l.fit();
  assert.equal(l.scrolls.length, 0);
  lib.classList.remove('hidden');
  l.fit();
  assert.equal(jl(l.scrolls), jl([{ top: 400, behavior: 'smooth' }]));
  l.fit();
  assert.equal(l.scrolls.length, 1, 'not again for the same state');
});

test('the view stays on what it showed when a window above it closes', () => {
  const qu = el('w-qu', { h: 342 });
  const l = layoutPage([el('w-main', { h: 281 }), qu, el('w-eq', { h: 200 }), el('w-pl', { hidden: true })],
    { layout: { order: ['w-main', 'w-qu', 'w-eq', 'w-pl'] } });
  l.fit();   // eq is at 623
  l.byId.desktop.scrollTop = 700;   // (looking at eq)
  qu.classList.add('hidden');
  l.fit();
  assert.deepEqual(l.at('w-eq'), [MIDDLE, 281]);
  assert.equal(l.byId.desktop.scrollTop, 358, 'eq is where it was in the view');
  assert.equal(l.scrolls.length, 0, 'no jump');
});

test('portrait (a phone, a tablet upright): one column; a window opening scrolls the page to it', () => {
  const lib = el('w-lib', { cls: 'lib', hidden: true });
  const l = layoutPage([el('w-main', { h: 281 }), el('w-pl', { h: 400 }), lib], { W: 393, H: 852 });
  l.fit();
  lib.classList.remove('hidden');
  lib.offsetTop = 681;   // (the browser put it under the others)
  l.fit();
  assert.equal(l.props('w-lib')['--sx-w'], '393px', 'the column\'s width');
  assert.equal(l.props('w-lib')['--sx-h'], '852px', 'a screen tall');
  assert.equal(jl(l.scrolls), jl([{ top: 681, behavior: 'smooth' }]));
  assert.equal(l.props('w-main')['--sx-x'], undefined, 'no halves');
});

// (a tap on the player's corner shrank it to a corner of the screen, and it stayed that way)
test('the player\'s resize grip is not there on Android: the layout decides its size', () => {
  const css = require('node:fs').readFileSync(require('node:path').join(__dirname, '..', 'web', 'android.css'), 'utf8');
  assert.match(css, /html\.android \.maingrip\s*\{\s*display:\s*none/);
});

// (the D of the player's O A I D V strip is Double size: it set the zoom to a third of what the layout gives it)
test('the desktop\'s zoom (Double size, the Size menu) does nothing on Android: the layout lays out again', () => {
  const t = layoutPage([el('w-main', { h: 116 })]);
  const set = [];
  t.p.window.setZoom = z => set.push(z);   // (app.js's own)
  t.p.window.localStorage.setItem('spotamp.zoom', '0.6667');
  t.p.fireWhere('load', 'setZoom');
  t.p.window.setZoom(2);
  assert.deepEqual(set, [], 'app.js\'s zoom was not run');
  assert.equal(t.p.window.localStorage.getItem('spotamp.zoom'), null, 'a zoom saved before is forgotten');
  assert.ok(parseFloat(t.rootProps['--z']) >= 1, 'the layout\'s size');
});
