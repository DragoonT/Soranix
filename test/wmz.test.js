'use strict';
// Windows Media Player skins (wmz.js): reading the .wms, where things go, the scripts and what they may do
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const at = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\r\n/g, '\n');
const S16 = require('../wmz-script.js');

function load() {
  const store = {}, pressed = [], S = { vol: 50, dur: 200000, track: { name: 'Song', artists: [{ name: 'Band' }], uri: 'x' }, pl: [], plSel: new Set(), visMode: 0, player: { seek: ms => pressed.push('seek ' + ms) } }, SKIN = {};
  const ctx = { font: '', measureText: s => ({ width: s.length * 6 }), set fillStyle(v) { this.f = v === 'black' ? '#000000' : v; }, get fillStyle() { return this.f; } };
  const env = {
    ...S16, S, SKIN, LS: { get: (k, d) => store[k] ?? d, set: (k, v) => { store[k] = v; } }, EQS: { bands: Array(10).fill(0), on: true }, EQ_PRESETS: [['Club', Array(10).fill(2)]], MENU: null, eqChanged: () => pressed.push('eq'), toggleMute: () => pressed.push('mute'), setBal: v => pressed.push('bal ' + v),
    $: sel => ({ click: () => pressed.push(sel) }), setVol: v => { S.vol = Math.round(v); }, curPos: () => 65000, vis: { bars: [0] }, screen: { width: 1, height: 1 }, skinCanvas: (w, h) => { const c = { width: w, height: h, getContext: () => ctx }; return [c, ctx]; }, skinLight: () => false,
    tr: s => s, plUp: () => !!S.up, plRows: () => (S.up ? S.upRows : S.pl), VZ: { style: 1 }, VZ_STYLES: [['a', 'Bars'], ['b', 'Rings'], ['c', 'Plasma']], vzSet: n => pressed.push('look ' + n), toggleVizWin: () => {}, skinApply: async n => pressed.push('wear ' + n), MINI: { on: false },
    walTick: () => {}, walWake: () => {}, walSoon: () => {}, winEl: () => ({ classList: { contains: () => false } }), requestAnimationFrame: () => {},
  };
  const wal = at('wal.js'), cut = (a, b) => wal.slice(wal.indexOf(a), wal.indexOf(b, wal.indexOf(a)));
  const need = ['walXmlText', 'walXml', 'walPath', 'walFind'].map(n => { const m = new RegExp(`^(?:const ${n} = [^\\n]*|function ${n}\\([\\s\\S]*?\\n\\})`, 'm').exec(wal); assert.ok(m, n); return m[0]; }).join('\n');
  const names = Object.keys(env), api = new Function(...names, 'walOpenWin', 'WAL_LIVE', 'walShape', `${need}\n${at('wmz.js')}\nreturn { wmzOpen, wmzView, wmzGet, wmzPut, wmzTell, wmzSize, wmzBox, wmzFollow, wmzNews, wmzColor, wmzMoves, wmzClock, WMZ_LIVE, wmzShut, wmzOrder, wmzHit, wmzTwice };`)(...names.map(n => env[n]), k => pressed.push('win ' + k), { has: () => true, state: () => (S.st || 'playing') }, () => []);
  void cut; return { ...api, MINI: env.MINI, S, SKIN, store, pressed, EQS: env.EQS };
}
const files = o => Object.assign(Object.create(null), Object.fromEntries(Object.entries(o).map(([k, v]) => [k, new TextEncoder().encode(v)])));
async function open(wms, js = '', more = {}) {
  const K = load(), W = await K.wmzOpen(files({ 'a.wms': wms, 'a.js': js, ...more }), 'A.wmz'); K.SKIN.wal = W; W.live = true; W.E = K.WMZ_LIVE;
  const V = K.wmzView(W, null); W.now = W.base = V; clearInterval(V.timer); return { ...K, W, V, id: n => V.ids.get(n) };
}

test('.wmz: the window, its parts and values worked out by a script', async () => {
  const k = await open(`<THEME><VIEW id="v" width="300" height="100" scriptFile="a.js;res://x" onload="start()">
    <SUBVIEW id="s" left="jscript:view.width/2" top="5" width="40" height="20"><BUTTON id="b" left="2" width="8" height="8" upToolTip="Hi"/></SUBVIEW><TEXT id="t" value="wmpprop:player.currentMedia.name"/></VIEW></THEME>`, 'var n = 1; function start(){ n++; s.top = n * 10; b.visible = false; }');
  assert.deepEqual(k.W.note, []); assert.deepEqual(k.wmzBox(k.id('s')), [150, 20, 40, 20]); assert.equal(k.wmzGet(k.id('b'), 'visible'), false); assert.equal(k.wmzGet(k.id('t'), 'value'), 'Song');
  k.S.track = { ...k.S.track, name: 'Next one' }; k.wmzFollow(k.V); assert.equal(k.wmzGet(k.id('t'), 'value'), 'Next one');
});
test('.wmz: a window that grows takes its parts along (right, bottom, stretch, center)', async () => {
  const k = await open(`<theme><view id="v" width="200" height="100"><subview id="r" left="150" width="50" height="10" horizontalAlignment="right"/><subview id="w" width="200" height="10" horizontalAlignment="stretch"/><subview id="c" left="90" width="20" height="10" horizontalAlignment="center"/><subview id="d" top="90" width="9" height="10" verticalAlignment="bottom"/></view></theme>`);
  k.wmzPut(k.V.o, 'width', 260); k.wmzPut(k.V.o, 'height', 130); assert.deepEqual(['r', 'w', 'c', 'd'].map(n => k.wmzBox(k.id(n)).slice(0, 3)), [[210, 0, 50], [0, 0, 260], [120, 0, 20], [0, 120, 9]]);
});
test('.wmz: scripts press play, stop, volume... only while you click on the skin', async () => {
  const k = await open('<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><equalizersettings id="eq"/></view></theme>', 'function go(){ player.controls.pause(); player.controls.next(); player.settings.volume = 5; player.settings.mute = true; eq.gainLevel1 = 14; player.controls.currentPosition = 10; view.returnToMediaCenter(); player.launchURL("http://x"); theme.playSound("a.wav"); }');
  assert.deepEqual([k.pressed, k.S.vol, k.EQS.bands[0]], [[], 50, 0]);
  k.W.hand = Date.now(); k.wmzTell(k.V.o, 'onload'); assert.deepEqual(k.pressed, ['#b-pause', '#b-next', 'mute', 'eq', 'seek 10000', 'win lib']); assert.deepEqual([k.S.vol, k.EQS.bands[0]], [5, 12]);
});
test('.wmz: the player tells the skin about a new song and about pause', async () => {
  const k = await open('<theme><view id="v" width="9" height="9" scriptFile="a.js"><player openState_onchange="o(NewState)" playState_onchange="p(NewState)"/><text id="t"/></view></theme>', 'function o(s){ t.value += "o" + (s == osMediaOpen); } function p(s){ t.value += " p" + (s == psPaused); }');
  k.wmzNews(k.V); assert.equal(k.wmzGet(k.id('t'), 'value') ?? '', ''); k.S.track = { name: 'B', artists: [] }; k.S.st = 'paused'; k.wmzNews(k.V); assert.match(String(k.wmzGet(k.id('t'), 'value')), /otrue ptrue$/);
});
test('.wmz: what a skin remembers is kept for that skin only, "--" when there is nothing', async () => {
  const k = await open('<theme><view id="v" width="9" height="9" onload="t.value = theme.loadPreference(\'a\'); theme.savePreference(\'A\', true); u.value = theme.loadPreference(\'a\')"><text id="t"/><text id="u"/></view></theme>');
  assert.equal(k.wmzGet(k.id('t'), 'value'), '--'); assert.equal(k.wmzGet(k.id('u'), 'value'), 'true'); assert.deepEqual(k.store.wmzPrefs, { 'A.wmz': { a: 'true' } });
});
test('.wmz: scripts see the skin, never the page', async () => {
  const js = ['window', 'document', 'LS', 'S', 'SKIN', 'fetch', 'process', 'require', 'globalThis', 'constructor'].map((n, i) => `try { t.value += typeof ${n} + " "; } catch (e${i}) { t.value += "x "; }`).join('\n');
  const k = await open('<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><text id="t" value=""/></view></theme>', `function go(){ ${js} try { t.value += view.constructor + "|" + t.__proto__ + "|" + player.constructor; } catch (z) {} }`);
  assert.equal(String(k.wmzGet(k.id('t'), 'value')).replace(/undefined|[ x|]/g, ''), '');
});
test('.wmz: a skin that never stops is stopped, and broken ones say what is wrong', async () => {
  const k = await open('<theme><view id="v" width="9" height="9" onload="while(true){}"/></theme>'); assert.equal(k.V.stops, 1);
  const K = load(); await assert.rejects(K.wmzOpen(files({ 'a.js': '' })), /no \.wms/); await assert.rejects(K.wmzOpen(files({ 'a.wms': '<theme/>' })), /no window/);
});
test('.wmz: of two .wms files the one whose pictures are there; colours, clock, moving GIFs', async () => {
  const K = load(), W = await K.wmzOpen(files({ 'z.wms': '<theme><view id="good" backgroundImage="a.txt"/></theme>', 'a.wms': '<theme><view id="old" backgroundImage="gone.bmp"/></theme>', 'a.txt': '' })); assert.equal(W.nodes[0].a.id, 'good');
  assert.deepEqual(['#FF00ff', 'none', '#ff', 'auto', 'ff00ff', '<b>'].map(K.wmzColor), ['#ff00ff', '', '#0000ff', 'auto', '#ff00ff', '']); assert.deepEqual([K.wmzClock(65), K.wmzClock(3700)], ['01:05', '01:01:40']);
  const frame = [0x21, 0xf9, 4, 0, 9, 0, 0, 0, 0], head = Array(13).fill(0); assert.equal(K.wmzMoves(Uint8Array.from([...head, ...frame])), false); assert.equal(K.wmzMoves(Uint8Array.from([...head, ...frame, ...frame, 0])), true);
});
test('.wmz: its playlist is the playlist window, also when that shows Up Next', async () => {
  const k = await open('<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><text id="t"/><text id="u"/></view></theme>', 'function go(){ t.value = player.currentPlaylist.count; u.value = player.currentPlaylist.item(1) ? player.currentPlaylist.item(1).name : ""; }');
  assert.equal(String(k.wmzGet(k.id('t'), 'value')), '1');   // (a song plays from somewhere else: not an empty player)
  k.S.pl = [{ name: 'A', artist: 'One', dur: 65000, uri: 'x', id: '1' }, { name: 'B', artist: 'Two', dur: 1000, uri: 'y', id: '2' }]; k.S.src = 'pl'; k.wmzTell(k.V.o, 'onload');
  assert.equal(String(k.wmzGet(k.id('t'), 'value')), '2'); assert.equal(k.wmzGet(k.id('u'), 'value'), 'B');
  const l = k.WMZ_LIVE.list(); assert.deepEqual([l.length, l.at(0), l.at(1).on, l.at(5), l.now()], [2, { name: 'A', artist: 'One', len: 65, on: true }, false, undefined, 0]);
  k.S.src = 'lib'; assert.equal(k.WMZ_LIVE.list().now(), -1);   // (the list isn't what plays)
  k.S.up = true; k.S.upRows = [{ name: 'Next', artist: 'Three', dur: 3000, uri: 'z' }]; assert.equal(k.WMZ_LIVE.list().at(0).name, 'Next');
});
test('.wmz: a skin\'s visual is the look you picked, and only your click changes it', async () => {
  const k = await open('<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><effects id="fx" width="5" height="5" currentPreset="0"/><text id="t" value="wmpprop:fx.currentPresetTitle"/></view></theme>', 'function go(){ fx.next(); fx.currentPreset = 2; fx.currentPreset = mediacenter.effectPreset; }');
  assert.deepEqual(k.pressed, []); assert.equal(k.wmzGet(k.id('fx'), 'currentpreset'), 1); assert.equal(k.wmzGet(k.id('t'), 'value'), 'Rings');
  k.W.hand = Date.now(); k.wmzTell(k.V.o, 'onload'); assert.deepEqual(k.pressed, ['look 2', 'look 2']);
});
test('.wmz: the playlist lies over the skin\'s pictures, and a film\'s window gives way to the visual', async () => {
  const k = await open('<theme><view id="v" width="50" height="50"><playlist id="p" width="40" height="40" zIndex="-3"/><subview id="s" width="50" height="50" zIndex="9" backgroundColor="#112233"/><effects id="e" left="20" width="30" height="30"/><video id="f" width="30" height="30"/><video id="g" left="0" top="40" width="9" height="9"/></view></theme>');
  assert.equal(k.wmzOrder(k.V.o).at(-1).id, 'p'); assert.equal(k.wmzHit(k.V.o, 5, 5).id, 'p'); assert.deepEqual(['f', 'g'].map(n => k.wmzTwice(k.id(n))), [true, false]);
  k.wmzPut(k.id('e'), 'visible', false); assert.equal(k.wmzTwice(k.id('f')), false);
  const n = await open('<theme><view id="v" width="50" height="50"><subview id="cover" zIndex="10" width="50" height="50" backgroundColor="#000000"/><subview id="frame" width="40" height="40"><playlist id="p" width="40" height="40"/></subview></view></theme>');   // (in a frame of its own, under a plain panel)
  assert.equal(n.wmzHit(n.V.o, 5, 5).id, 'p'); n.wmzPut(n.id('p'), 'visible', false); assert.equal(n.wmzHit(n.V.o, 5, 5).id, 'cover');
});
test('a Windows Media Player skin: the player moves alone, any other look takes its docked windows along', () => {
  const app = at('app.js'), m = /const group = (w\.dataset\.win === 'main'[^;]*);/.exec(app), group = (wmz, win) => new Function('w', 'SKIN', 'dockedGroup', 'return ' + m[1])({ dataset: { win } }, { wal: wmz === null ? undefined : { wmz } }, () => ['all']);
  assert.deepEqual(group(null, 'main'), ['all']); assert.deepEqual(group(false, 'main'), ['all']); assert.equal(group(true, 'main').length, 1); assert.notEqual(group(true, 'main')[0], 'all');
});
test('.wmz: a visual that waits for a film to end is on at once, one that is on or has a button stays as it is', async () => {
  const film = (end, on) => open(`<theme><view id="v" width="50" height="50" scriptFile="a.js"><effects id="e" width="30" height="30" visible="${on}"/><video id="f" width="30" height="30" onVideoEnd="${end}"/><text id="t" value="-"/></view></theme>`, 'function EndVideo(){ e.visible = true; t.value = "told"; }');
  const a = await film('EndVideo();', false); assert.equal(a.wmzGet(a.id('e'), 'visible'), true);
  const b = await film('EndVideo();', true); assert.equal(b.wmzGet(b.id('t'), 'value'), '-');
  const c = await film("EndVideo(); theme.closeView('v');", false); assert.equal(c.wmzGet(c.id('t'), 'value'), '-');
});
test('.wmz: a drawer that hangs over the edge of its part can be clicked, and a panel of the visual\'s own size is its back', async () => {
  const k = await open('<theme><view id="v" width="90" height="50"><subview id="big" backgroundImage="a.bmp"><subview id="drawer" left="40" width="30" height="30" backgroundColor="#112233"/></subview></view></theme>');
  assert.equal(k.wmzHit(k.V.o, 60, 10)?.id, 'drawer'); assert.equal(k.wmzHit(k.V.o, 80, 10), null);
  const n = await open('<theme><view id="v" width="90" height="50"><effects id="e" width="30" height="30" zIndex="-2"/><subview id="back" zIndex="-1" width="30" height="30" backgroundImage="a.bmp" backgroundColor="#000000"/></view></theme>');
  assert.equal(n.wmzHit(n.V.o, 5, 5).id, 'e');
});
test('.wmz: the visual keeps its speed, however often the skin is drawn (it ran at double speed while something slid or the mouse moved)', () => {
  const src = /^function vzInto\([\s\S]*?\n\}/m.exec(at('app.js'))[0]; let steps = 0; const VZ = { style: 0, bars: [], peaks: [], peakV: [], fx: {} };
  const into = new Function('VZ', 'VZ_STYLES', 'VZ_DRAW', 'SKIN', 'vzSkinOn', 'vzPlaying', 'vzSkinTint', src + '\nreturn vzInto;')(VZ, [['a'], ['b']], { a: () => steps++, b: () => steps++ }, { name: 'x' }, () => false, () => true, () => {});
  const run = (every, more = []) => { const st = {}, at = []; for (let t = 0; t < 3000; t += every) at.push(t, ...more.map(m => t + m)); steps = 0; for (const t of at.sort((a, b) => a - b)) into(st, {}, 90, 40, 1, 1000 + t); return steps / 3; };
  const alone = run(1000 / 30); assert.ok(Math.abs(alone - 30) <= 1, `alone ${alone}`); for (const [what, n] of [['a second timer', run(1000 / 30, [15])], ['the mouse', run(7)], ['a 60 Hz screen', run(1000 / 60)]]) assert.ok(Math.abs(n - 30) <= 1.5, `${what}: ${n}`);
  const st = {}; steps = 0; into(st, {}, 90, 40, 1, 5000); VZ.style = 1; into(st, {}, 90, 40, 1, 5002); assert.equal(steps, 2, 'another look shows at once');
});
test('.wmz: sentences a skin only keeps for its script are not drawn, its labels are', async () => {
  const k = await open(`<theme><view id="v" width="90" height="40" scriptFile="a.js" onload="t.value=spare.value"><subview><text id="spare" value="Insert an audio CD"/><text id="tip" value="Rate" toolTip="x"/></subview>
    <text id="t" left="4" top="5" value="A"/><text id="big" value="Big" fontSize="20"/><text id="now" value="wmpprop:player.currentMedia.name"/><text id="said" value="Yes" visible="true"/></view></theme>`);
  assert.deepEqual(k.W.note, []); assert.deepEqual(['spare', 'tip', 't', 'big', 'now', 'said'].map(n => k.wmzGet(k.id(n), 'visible')), [false, false, true, true, true, true]);
  assert.equal(k.wmzGet(k.id('t'), 'value'), 'Insert an audio CD', 'a script can still read it'); assert.equal(Object.getPrototypeOf(k.id('spare').a), null, 'nothing of the page comes with it'); k.wmzPut(k.id('spare'), 'visible', true); assert.equal(k.wmzGet(k.id('spare'), 'visible'), true);
});
test('.wmz: a skin that shows how many songs are in its playlist gets the number, also after it changed', async () => {
  const k = await open('<theme><view id="v" width="90" height="40" scriptFile="a.js"><player currentPlaylist_onChange="say()"/><playlist id="p" width="80" height="20"/><text id="n" top="20"/></view></theme>', 'function say(){ n.value = "Items: " + p.itemCount; }');
  const say = () => { k.wmzNews(k.V); return k.wmzGet(k.id('n'), 'value'); }; k.S.pl = [{ name: 'a', uri: 'a' }, { name: 'b', uri: 'b' }]; say(); assert.equal(say(), 'Items: 2'); k.S.pl = [...k.S.pl, { name: 'c', uri: 'c' }]; assert.equal(say(), 'Items: 3');
});
test('the minimize button, also a skin\'s own, opens the mini bar; there is no other button for it and nothing is minimized', async () => {
  const app = at('app.js'), html = at('index.html'); assert.match(app, /act === 'minimize'\) toggleMini\(\)/); assert.doesNotMatch(app, /desktop\.minimize\(/); assert.doesNotMatch(html, /data-act="mini"/); assert.equal(html.match(/data-act="minimize"/g).length, 1);
  const k = await open('<theme><view id="v" width="9" height="9" scriptFile="a.js" onTimer="view.minimize()"/></theme>'), X = '#w-main .tbtn[data-act=minimize]', n = () => k.pressed.filter(p => p === X).length;
  k.wmzTell(k.V.o, 'ontimer'); assert.equal(n(), 0, 'never by itself'); k.W.hand = Date.now(); k.wmzTell(k.V.o, 'ontimer'); assert.equal(n(), 1); k.MINI.on = true; k.wmzTell(k.V.o, 'ontimer'); assert.equal(n(), 1, 'not back from it');
});
test('.wmz: a skin that notes "exit" closes the player once, not again at every click after you bring it back', async () => {
  const k = await open('<theme><view id="v" width="9" height="9" scriptFile="a.js" onTimer="look()"/></theme>', 'function look(){ if("true"==theme.loadPreference("exitView")) view.close(); }'), X = '#w-main .tbtn[data-act=close]', closed = () => k.pressed.filter(p => p === X).length;
  k.wmzTell(k.V.o, 'ontimer'); assert.equal(closed(), 0); k.store.wmzPrefs = { 'A.wmz': { exitview: 'true' } }; k.wmzTell(k.V.o, 'ontimer'); assert.equal(closed(), 0, 'never by itself');
  k.W.hand = Date.now(); k.wmzTell(k.V.o, 'ontimer'); assert.equal(closed(), 1); for (let i = 0; i < 3; i++) { k.W.hand = Date.now(); k.wmzTell(k.V.o, 'ontimer'); } assert.equal(closed(), 1); assert.equal(k.W.left, true);
  await new Promise(r => setTimeout(r, 750)); assert.deepEqual(k.pressed.filter(p => /^wear/.test(p)), ['wear A.wmz'], 'and it starts afresh');
});
test('a skin that will not work: --no-skin takes it off, and a page that crashes twice comes back without it', () => {
  const m = at('main.js'), s = at('skin.js'); assert.match(m, /includes\('--no-skin'\) \? \['--soranix-no-skin'\]/); assert.match(at('preload.js'), /noSkin: process\.argv\.includes\('--soranix-no-skin'\)/);
  assert.match(m, /pageGone\.length > 1 \? '#no-skin' : ''/); const i = s.indexOf("location.hash === '#no-skin'"); assert.ok(i > 0 && i < s.indexOf("const n = LS.get('skin', ''); if (n) SKIN.ready"));
});
test('.wmz: an on/off value with a typo in it is left as it was, not off', async () => {
  const k = await open('<theme><view id="v" width="50" height="50"><subview id="a" visible="wmppprop:b.visible"/><subview id="b" visible="False"/><subview id="c" visible="1"/><button id="d" down="player.settings.mute"/></view></theme>');
  assert.deepEqual(['a', 'b', 'c'].map(n => k.wmzGet(k.id(n), 'visible')), [true, false, true]); assert.equal(k.wmzGet(k.id('d'), 'down'), false);
});
