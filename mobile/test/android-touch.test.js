// android.js's touch handling, in a stand-in page (mini-dom.js): Android's Back button, a
// long-press as right-click, one tap to play, and the library's sections full-width.
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');
const { createDom, Ev } = require('./mini-dom');

const wait = ms => new Promise(r => setTimeout(r, ms));

function touchPage() {
  const d = createDom(), { el } = d;
  const log = [], app = { back: null, minimized: 0 }, vibrated = [];
  d.body.append(
    el('div', { id: 'w-main', cls: 'win classic', attrs: { 'data-win': 'main' } }, el('div', { cls: 'title' }, el('span', { cls: 'tbtn' }))),
    el('div', { id: 'w-pl', cls: 'win classic', attrs: { 'data-win': 'pl' } }, el('div', { cls: 'title' }),
      el('div', { id: 'pllist' }, el('div', { cls: 'plrow', attrs: { 'data-i': '0' } }, el('span', { cls: 't', text: '1. Song' })))),
    el('div', { id: 'w-lib', cls: 'win lib', attrs: { 'data-win': 'lib' } },
      el('div', { cls: 'lib-body' }, el('div', { id: 'libmain', cls: 'libmain' }, el('div', { cls: 'treecol' },
        el('div', { id: 'tree' },
          el('div', { cls: 'node', attrs: { 'data-id': 'search' } }, el('span', { text: 'Search' })),
          el('div', { cls: 'node', attrs: { 'data-id': 'login-sp' } }),
          el('div', { cls: 'node', attrs: { 'data-id': 'pl:station1' } })))),
      el('div', { cls: 'searchbar' }, el('button', { id: 'lib-back' }), el('button', { id: 'b-search' }), el('input', { id: 'q' })), el('div', { cls: 'libfoot' }))),
    el('button', { id: 'b-eject' }),
    el('div', { id: 'w-lyr', cls: 'win lib hidden', attrs: { 'data-win': 'lyr' } }),
    el('div', { cls: 'menu' }),
  );
  d.document.querySelector('.menu').style.display = 'none';
  class Navigator {}
  const nav = Object.assign(new Navigator(), { vibrate: ms => vibrated.push(ms) });
  const $ = s => d.document.querySelector(s);
  const p = page({
    globals: {
      document: d.document, MouseEvent: d.MouseEvent, Event: d.Event, dispatchEvent: () => true, MutationObserver: d.MutationObserver, getComputedStyle: d.getComputedStyle,
      requestAnimationFrame: f => setTimeout(f, 0), innerWidth: 400, innerHeight: 800, Navigator, navigator: nav,
      showWin: (k, on) => { log.push(['showWin', k, on]); d.document.querySelector(`.win[data-win="${k}"]`)?.classList.toggle('hidden', !on); },
      closeMenus: () => { log.push(['closeMenus']); $('.menu').style.display = 'none'; },
      mdFullscreen: x => log.push(['mdFullscreen', x]), MD: { fullscreen: false }, YT: { on: false },
    },
    plugins: { App: { addListener: (ev, cb) => { if (ev === 'backButton') app.back = cb; }, minimizeApp: () => { app.minimized++; } } },
  }).load('android.js');
  d.windowListeners = t => p.listeners(t);
  p.fire('load');
  const fire = (target, type, o = {}) => target.dispatchEvent(new Ev(type, o));
  const touch = (target, type, x = 100, y = 100) => fire(target, type, { pointerType: 'touch', clientX: x, clientY: y, pointerId: 1 });
  return { d, p, w: p.window, $, log, app, vibrated, fire, touch };
}

// ======================================================================== Back

test('Back: a sign-in page in front goes first (back to the player)', () => {
  const t = touchPage();
  t.w.sxHiddenBack = () => true;
  t.app.back();
  assert.deepEqual(t.log, []);
  assert.equal(t.app.minimized, 0);
});

test('Back: an open menu closes', () => {
  const t = touchPage();
  t.$('.menu').style.display = 'block';
  t.app.back();
  assert.deepEqual(t.log, [['closeMenus']]);
});

test('Back: MilkDrop full screen leaves full screen', () => {
  const t = touchPage();
  t.w.MD.fullscreen = true;
  t.app.back();
  assert.deepEqual(t.log, [['mdFullscreen', null]]);
});

test('Back: in a library section, back to the list of sections (the library stays)', () => {
  const t = touchPage();
  t.$('#libmain').classList.add('sx-pane');
  t.app.back();
  assert.equal(t.$('#libmain').classList.contains('sx-pane'), false);
  assert.equal(t.$('#w-lib').classList.contains('hidden'), false);
});

test('Back: the full-screen window on top closes first', () => {
  const t = touchPage();
  t.$('#w-lyr').classList.remove('hidden');
  t.$('#w-lyr').style.zIndex = '50'; t.$('#w-lib').style.zIndex = '40';
  t.app.back();
  assert.deepEqual(t.log, [['showWin', 'lyr', false]]);
  t.app.back();
  assert.deepEqual(t.log.pop(), ['showWin', 'lib', false]);
});

test('Back: on the player itself, Soranix goes to the background (it keeps playing)', () => {
  const t = touchPage();
  t.$('#w-lib').classList.add('hidden');
  t.app.back();
  assert.equal(t.app.minimized, 1);
  assert.deepEqual(t.log, []);
});

// ======================================================================== long-press = right-click

test('long-press: half a second held opens the menu where the finger is, with a short buzz', async () => {
  const t = touchPage(), row = t.$('#pllist .plrow');
  const menus = [];
  row.addEventListener('contextmenu', e => menus.push([e.clientX, e.clientY, e.button]));
  t.touch(row.children[0], 'pointerdown', 120, 340);
  await wait(560);
  assert.deepEqual(menus, [[120, 340, 2]]);
  assert.deepEqual(t.vibrated, [15]);
});

test('long-press: the tap that ends it isn\'t also a click', async () => {
  const t = touchPage(), row = t.$('#pllist .plrow');
  const clicks = [];
  row.addEventListener('click', () => clicks.push(1));
  t.touch(row, 'pointerdown');
  await wait(560);
  t.touch(row, 'pointerup');
  t.fire(row, 'click', { isTrusted: true });
  assert.deepEqual(clicks, []);
  t.fire(row, 'click', { isTrusted: true });
  assert.deepEqual(clicks, [1], 'the next one is');
});

test('long-press: a finger that moves (a scroll) or lifts early opens nothing', async () => {
  const t = touchPage(), row = t.$('#pllist .plrow');
  const menus = [];
  row.addEventListener('contextmenu', () => menus.push(1));
  t.touch(row, 'pointerdown', 100, 100);
  t.touch(row, 'pointermove', 100, 130);
  await wait(560);
  t.touch(row, 'pointerdown', 100, 100);
  await wait(200);
  t.touch(row, 'pointerup', 100, 100);
  await wait(400);
  assert.deepEqual(menus, []);
});

test('long-press: a stacked window\'s title bar lifts the window instead (no menu)', async () => {
  const t = touchPage(), title = t.$('#w-pl .title');
  const menus = [];
  title.addEventListener('contextmenu', () => menus.push(1));
  t.touch(title, 'pointerdown');
  await wait(560);
  assert.deepEqual(menus, []);
});

test('long-press: only for a finger (a mouse has its own right-click)', async () => {
  const t = touchPage(), row = t.$('#pllist .plrow');
  const menus = [];
  row.addEventListener('contextmenu', () => menus.push(1));
  t.fire(row, 'pointerdown', { pointerType: 'mouse', clientX: 1, clientY: 1 });
  await wait(560);
  assert.deepEqual(menus, []);
});

test('the browser\'s own long-press menu stays out of the way', () => {
  const t = touchPage(), row = t.$('#pllist .plrow');
  const menus = [];
  row.addEventListener('contextmenu', () => menus.push(1));
  const allowed = t.fire(row, 'contextmenu', { isTrusted: true });
  assert.equal(allowed, false, 'its default (the browser menu) prevented');
  assert.deepEqual(menus, []);
});

// ======================================================================== one tap plays

test('one tap on a song plays it (as a double-click does on the desktop)', async () => {
  const t = touchPage(), row = t.$('#pllist .plrow');
  const plays = [];
  row.addEventListener('dblclick', () => plays.push(1));
  t.touch(row.children[0], 'pointerdown');
  t.fire(row.children[0], 'click', { isTrusted: true });
  await wait(10);
  assert.deepEqual(plays, [1]);
});

test('a mouse click, or a click made by the page, isn\'t a tap', async () => {
  const t = touchPage(), row = t.$('#pllist .plrow');
  const plays = [];
  row.addEventListener('dblclick', () => plays.push(1));
  t.fire(row, 'pointerdown', { pointerType: 'mouse' });
  t.fire(row, 'click', { isTrusted: true });
  t.touch(row, 'pointerdown');
  t.fire(row, 'click', { isTrusted: false });
  await wait(10);
  assert.deepEqual(plays, []);
});

test('Pandora: one tap on a station starts it, and the library stays open', async () => {
  const t = touchPage(), node = t.$('#tree .node[data-id="pl:station1"]');
  t.w.YT = { on: true, svc: 'pd' };
  const starts = [];
  node.addEventListener('click', e => { if (!e.isTrusted) starts.push(1); });
  t.touch(node, 'pointerdown');
  t.fire(node, 'click', { isTrusted: true });
  await wait(60);
  assert.deepEqual(starts, [1], 'clicked again: the same as twice');
  assert.ok(!t.log.some(c => c[0] === 'showWin' && c[1] === 'lib' && c[2] === false), 'the library is not closed');
});

// ======================================================================== the library, phone style

test('library: a section tapped opens full-width; a sign-in entry doesn\'t (it opens a dialog)', () => {
  const t = touchPage();
  t.fire(t.$('#tree .node[data-id="login-sp"]'), 'click');
  assert.equal(t.$('#libmain').classList.contains('sx-pane'), false);
  t.fire(t.$('#tree .node[data-id="search"] span'), 'click');
  assert.equal(t.$('#libmain').classList.contains('sx-pane'), true);
});

test('library: ◀ with nothing to go back to returns to the list of sections', async () => {
  const t = touchPage(), bk = t.$('#lib-back');
  const pageBack = [];
  bk.addEventListener('click', () => pageBack.push(1));
  t.$('#libmain').classList.add('sx-pane');
  bk.disabled = true;   // (the page greys it out: nothing to go back to)
  await wait(0);
  assert.equal(bk.disabled, false, 'kept usable');
  t.fire(bk, 'click');
  assert.equal(t.$('#libmain').classList.contains('sx-pane'), false);
  assert.deepEqual(pageBack, [], 'the page\'s own ◀ not asked');
});

test('library: ◀ with somewhere to go back to is the page\'s own', async () => {
  const t = touchPage(), bk = t.$('#lib-back');
  const pageBack = [];
  bk.addEventListener('click', () => pageBack.push(1));
  t.$('#libmain').classList.add('sx-pane');
  t.fire(bk, 'click');
  assert.equal(t.$('#libmain').classList.contains('sx-pane'), true);
  assert.deepEqual(pageBack, [1]);
});

test('library: with room, sections and their contents side by side (the desktop\'s layout); narrow: one at a time', () => {
  const t = touchPage(), lm = t.$('#libmain');
  assert.equal(lm.classList.contains('sx-split'), false, 'a narrow window: one at a time');
  lm.clientWidth = 900; t.p.fire('resize');
  assert.equal(lm.classList.contains('sx-split'), true, 'room: both');
  // a section tapped doesn't hide the list; Back and ◀ are the page's own
  t.fire(t.$('#tree .node[data-id="search"] span'), 'click');
  t.app.back();
  assert.deepEqual(t.log, [['showWin', 'lib', false]], 'Back closes the library, not a pane');
  const bk = t.$('#lib-back'), asked = [];
  bk.addEventListener('click', () => asked.push(1));
  bk.disabled = true; t.fire(bk, 'click');
  assert.deepEqual(asked, [1], '◀ is the page\'s own');
  lm.clientWidth = 400; t.p.fire('resize');
  assert.equal(lm.classList.contains('sx-split'), false, 'narrow again: one at a time');
});

test('library: Play / Enqueue / More are one bar under both sides', () => {
  const t = touchPage();
  assert.equal(t.$('#w-lib .lib-body').children.includes(t.$('#w-lib .libfoot')), true);
});

test('a panel\'s corner (Winamp\'s own): up and down its height; in landscape right or left the whole width or half (kept)', async () => {
  const t = touchPage();
  await wait(350);   // (the layout sets up its corners a moment after load)
  const g = t.$('#w-lib .sx-grip'), lay = () => JSON.parse(t.w.localStorage.getItem('sx-layout'));
  assert.ok(g, 'a corner on the library');
  t.$('#w-lib').offsetHeight = 300;
  const drag = (dx, dy) => {
    t.fire(g, 'pointerdown', { clientX: 100, clientY: 100, pointerId: 1 });
    t.fire(g, 'pointermove', { clientX: 100 + dx, clientY: 100 + dy });
    t.fire(g, 'pointerup', { clientX: 100 + dx, clientY: 100 + dy });
  };
  drag(0, 50);
  assert.equal(lay().heights['w-lib'], 350, 'dragged down 50: 50 taller');
  drag(100, 0);
  assert.notEqual(lay().wide?.['w-lib'], true, 'portrait: one column, no width to change');
  t.w.innerWidth = 1200; t.w.innerHeight = 700;   // (landscape)
  drag(100, 0);
  assert.equal(lay().wide['w-lib'], true, 'dragged right: the whole width');
  drag(-100, 0);
  assert.equal(lay().wide['w-lib'], false, 'dragged left: half again');
  drag(20, 0);
  assert.equal(lay().wide['w-lib'], false, 'a small slip across changes nothing');
});

test('Eject: the library opens if it was closed; if it was open the page scrolls to it (it isn\'t closed); the page\'s own Eject doesn\'t run', () => {
  const t = touchPage(), scrolls = [], own = [];
  t.$('#desktop') || t.d.body.append(t.d.el('div', { id: 'desktop' }));
  t.$('#desktop').scrollTo = o => scrolls.push(JSON.stringify(o));
  t.$('#b-eject').addEventListener('click', () => own.push(1));
  t.$('#w-lib').classList.add('hidden');
  t.fire(t.$('#b-eject'), 'click', { bubbles: true });
  assert.deepEqual(t.log.filter(x => x[0] === 'showWin'), [['showWin', 'lib', true]], 'closed: opened');
  assert.equal(t.$('#w-lib').classList.contains('hidden'), false);
  assert.deepEqual(scrolls, [], '(the layout scrolls to a window that opens)');
  t.fire(t.$('#b-eject'), 'click', { bubbles: true });
  assert.equal(t.$('#w-lib').classList.contains('hidden'), false, 'open: still open');
  assert.deepEqual(scrolls, [JSON.stringify({ top: 0, behavior: 'smooth' })], 'open: scrolled to');
  assert.deepEqual(own, [], 'the page\'s own Eject (which closes it) is not run');
});

test('library: a search (its button, or Enter) shows its results', () => {
  const a = touchPage();
  a.fire(a.$('#b-search'), 'click');
  assert.equal(a.$('#libmain').classList.contains('sx-pane'), true);
  const b = touchPage();
  b.fire(b.$('#q'), 'keydown', { key: 'a' });
  assert.equal(b.$('#libmain').classList.contains('sx-pane'), false);
  b.fire(b.$('#q'), 'keydown', { key: 'Enter' });
  assert.equal(b.$('#libmain').classList.contains('sx-pane'), true);
});
