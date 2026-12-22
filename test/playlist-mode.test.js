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
