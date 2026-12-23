// The playlist window's two uses (app.js): your own list, or Up Next.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs'), path = require('path');
const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\r\n/g, '\n');
const src = read('app.js');
const cut = (a, b) => src.slice(src.indexOf(a), src.indexOf(b, src.indexOf(a)));

function setup(mode, on = true, spf = false) {
  const calls = [];
  const t = (uri) => ({ type: 'track', uri, dur: 1000 });
  const S = { pl: [t('own:1')], lib: [t('yt:1'), t('yt:2'), t('yt:3')], src: 'lib', plSel: new Set(), plCur: 0, shuffle: false,
    get now() { return this.src === 'lib' ? this.lib : this.pl; } };
  const UPN = { items: [t('yt:q'), t('yt:2'), t('yt:3')] }, QU = { items: [t('yt:q')] };
  const names = ['LS', 'S', 'UPN', 'QU', 'YT', 'RADIO', 'svcOfRow', 'curRow', 'addToQueue', 'playFromPl', 'playIndex', 'jumpQueue', 'jumpUpNext', 'renderPL', 'showWin', 'showMsg', 'saveQueue', 'renderQueue', 'saveNow', 'upNextSoon', 'setPx', '$', 'tr', 'spfOn', 'renderUpNext'];
  const log = n => (...a) => { calls.push([n, ...a]); };
  const env = { LS: { get: (k, d) => (k === 'plMode' ? mode : d), set() {} }, S, UPN, QU, YT: { on }, RADIO: {}, svcOfRow: x => x.uri.split(':')[0], curRow: () => 'yt', spfOn: () => spf };
  const code = cut('const plUp = ', 'function setupPL()') + cut('function plUpRemove()', 'function renderPL(') + cut('function plAdd(', '/* ----');
  const f = new Function(...names, code + '\nreturn { plAdd, plPlay, plRemove, plRows };')(...names.map(n => env[n] ?? log(n)));
  return { ...f, S, QU, UPN, calls, t };
}

test('your own list: songs are added to it and played from it', () => {
  const x = setup('mix');
  x.plAdd([x.t('sc:9')], false); assert.deepEqual(x.S.pl.map(s => s.uri), ['own:1', 'sc:9']);
  x.plPlay(1); assert.deepEqual(x.calls.at(-1), ['playFromPl', 1]);
});
test('Up Next: adding queues songs of this service, and your own list is left alone', () => {
  const x = setup('up');
  assert.equal(x.plAdd([x.t('yt:7'), x.t('sc:9')], false), 1);
  assert.deepEqual(x.calls.find(c => c[0] === 'addToQueue')[1].map(s => s.uri), ['yt:7']);
  assert.deepEqual(x.S.pl.map(s => s.uri), ['own:1']);
});
test('Up Next: a queued song is played from the queue, others from the list', () => {
  const x = setup('up');
  x.plPlay(0); assert.deepEqual(x.calls.at(-1), ['jumpQueue', 0]);
  x.plPlay(2); assert.deepEqual(x.calls.at(-1), ['jumpUpNext', 2]);
});
test('Up Next: REM takes songs out of the queue and out of what plays, not out of your own list', () => {
  const x = setup('up');
  x.S.plSel = new Set([0, 1]); x.plRemove();
  assert.equal(x.QU.items.length, 0); assert.deepEqual(x.S.lib.map(s => s.uri), ['yt:1', 'yt:3']); assert.equal(x.S.pl.length, 1);
});
test('Spotify Premium: at most 50 songs are queued at once, and none can be removed', () => {
  const x = setup('up', false);
  const many = [...Array(80)].map((_, i) => ({ type: 'track', uri: 'yt:' + i })); assert.equal(x.plAdd(many, false), 50);
  x.S.plSel = new Set([0]); x.plRemove(); assert.equal(x.QU.items.length, 1);
});
test('every function local.js calls to change the playlist exists', () => { assert.doesNotMatch(read('local.js'), /savePL/); });
test('Up Next: a queued song that is in the playing list too is played from the queue', () => {
  for (const [on, spf, want] of [[true, false, 'jumpQueue'], [false, true, 'jumpQueue'], [false, false, 'jumpUpNext']]) {
    const x = setup('up', on, spf); x.S.lib.push(x.t('yt:q'));
    x.plPlay(0); assert.deepEqual(x.calls.at(-1), [want, 0]);
  }
});
test('a queued song is played by the service you are on, and the ones before it are skipped', async () => {
  const code = cut('async function jumpQueue(', 'function toggleQueueWin(');
  for (const [on, loc, spf, want] of [[true, false, false, 'yt'], [true, true, false, 'lf'], [false, false, true, 'spf']]) {
    const calls = [], QU = { items: ['a', 'a', 'b'].map(uri => ({ uri, name: uri })) }, play = n => () => calls.push([n, QU.items[0].uri]);
    const S = { player: { nextTrack: async () => calls.push(['next']) } };
    await new Function('QU', 'UPN', 'S', 'YT', 'ready', 'saveQueue', 'renderQueue', 'sameSong', 'showMsg', 'sleep', 'locOn', 'spfOn', 'ytPlayQueued', 'lfPlayQueued', 'spfPlayQueued', code + 'return jumpQueue;')(
      QU, { items: QU.items.slice(1) }, S, { on }, () => true, () => {}, () => {}, (a, b) => a.uri === b.uri, () => {}, async () => {}, () => loc, () => spf, play('yt'), play('lf'), play('spf'))(2);
    assert.deepEqual(calls, [[want, 'b']]);
  }
});
test('Up Next: REM takes out one copy: the queued one, then the next one in the list', () => {
  const x = setup('up'), uris = l => l.map(s => s.uri).join();
  x.QU.items.push(x.t('yt:q')); x.S.lib = ['yt:q', 'yt:1', 'yt:2', 'yt:q', 'yt:q'].map(x.t); x.S.plCur = 1;
  const rem = () => { x.S.plSel = new Set([0]); x.plRemove(); };
  rem(); assert.equal(uris(x.QU.items), 'yt:q'); assert.equal(x.S.lib.length, 5);
  assert.equal(x.UPN.items[0].uri, 'yt:q', 'the other copy still comes');
  rem(); assert.equal(x.QU.items.length, 0); assert.equal(x.S.lib.length, 5);
  rem(); assert.equal(uris(x.S.lib), 'yt:q,yt:1,yt:2,yt:q'); assert.equal(x.S.plCur, 1);
  rem(); assert.equal(uris(x.S.lib), 'yt:q,yt:1,yt:2');
  rem(); assert.equal(uris(x.S.lib), 'yt:1,yt:2'); assert.equal(x.S.plCur, 0, 'the place in the list moves along');
  assert.equal(uris(x.UPN.items), 'yt:2,yt:3', 'the row goes with the last copy');
});
test('Up Next: REM works with shuffle on and on Spotify Free, and the row goes at once', () => {
  for (const [on, spf, shuffle] of [[true, false, true], [false, true, false], [false, true, true]]) {
    const x = setup('up', on, spf); x.S.shuffle = shuffle; x.S.src = 'pl'; x.S.pl = ['yt:1', 'yt:2', 'yt:3'].map(x.t);
    x.S.plSel = new Set([1]); x.plRemove();
    assert.deepEqual(x.S.now.map(s => s.uri), ['yt:1', 'yt:3']); assert.deepEqual(x.UPN.items.map(s => s.uri), ['yt:q', 'yt:3']);
    assert.equal(x.S.pl.length, 3, 'your own list stays as it is'); assert.ok(x.calls.some(c => c[0] === 'renderUpNext'));
  }
});
test('Up Next: REM on a row that started playing a moment ago leaves the playing song in the list', () => {
  const x = setup('up'); x.S.plCur = 1; x.S.track = { uri: 'yt:2' }; x.S.plSel = new Set([1]); x.plRemove();
  assert.equal(x.S.lib.length, 3); assert.equal(x.S.plCur, 1);
});
// renderPL itself, on a page that only has its button and list
function drawPl(rows) {
  const els = {}, $ = s => (els[s] ??= { classList: { toggle() {} } });
  new Function('$', 'plUp', 'plRows', 'S', 'updPlTime', 'LS', 'renderStatus', 'svcOfRow', 'esc', 'fmtLen', 'plDraw', cut('function renderPL(', '/* "selected time') + 'renderPL(false);')(
    $, () => true, () => rows, { plSel: new Set() }, () => {}, {}, () => {}, () => 'yt', String, String, () => {});
  return els;
}
test('"Save playlist window" can be pressed as soon as PL has songs', () => {
  assert.equal(drawPl([{ uri: 'a' }])['#mx-save'].disabled, false); assert.equal(drawPl([])['#mx-save'].disabled, true);
});
test('Up Next: when the list moves on, the start of a Shift-click range moves with its song', () => {
  const S = { plSel: new Set([2]), plAnchor: 2 }, UPN = { items: [{ uri: 'b' }, { uri: 'c' }], plShown: ['a', 'b', 'c'] };
  const code = cut('function renderUpNext(', '  const box = ') + '}';
  const run = () => new Function('plUp', 'UPN', 'S', 'renderPL', code + 'renderUpNext();')(() => true, UPN, S, () => {});
  run(); assert.deepEqual([...S.plSel], [1]); assert.equal(S.plAnchor, 1);
  UPN.items = [{ uri: 'b' }]; run(); assert.equal(S.plAnchor, -1, 'gone: the next click starts a new range');
});
test('Up Next: the right-click menu is about PL, not about the list open in the library', async () => {
  const on = {}, calls = []; let menu;
  const known = { S: { playlists: [], plSel: new Set() }, L: { view: { mixId: 'm' } }, YT: { on: true }, UPN: { items: [{ uri: 'a' }, { uri: 'b' }] }, plUp: () => true,
    plRows: () => known.UPN.items, $: s => ({ addEventListener: (_t, f) => { on[s] = f; } }), $$: () => [], openMenu: (_p, items) => { menu = items; }, songs: String,
    webSongMenuItems: (_t, src) => { calls.push(['web', src.from]); return []; }, upPlay: i => calls.push(['upPlay', i]), playList: () => calls.push(['playList']) };
  const any = new Proxy(known, { has: (_t, k) => typeof k === 'string' && !(k in globalThis), get: (t, k) => (k === Symbol.unscopables ? undefined : k in t ? t[k] : () => 0) });
  const code = cut('async function songMenu(', 'function containerMenu(') + cut('function plSongMenu(', 'function setupContextMenus(') + /^function setupContextMenus\(\) \{[\s\S]*?\n\}/m.exec(src)[0];
  new Function('env', `with (env) { ${code}\nsetupContextMenus(); }`)(any);
  on['#pllist']({ target: { closest: () => ({ dataset: { i: '1' } }) }, preventDefault() {}, stopPropagation() {} });
  assert.doesNotMatch(menu.map(m => m.label).join(), /mixed playlist|Move up|Move down/); assert.deepEqual(calls.pop(), ['web', 'up']);
  known.UPN.items = [{ uri: 'b' }];   // (the list moved on while the menu was open)
  menu[0].fn(); assert.deepEqual(calls, [['upPlay', 0]]);
});
