'use strict';
// Windows Media Player skins (wmz.js): reading the .wms, where things go, the scripts and what they may do
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const at = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\r\n/g, '\n');
const S16 = require('../wmz-script.js');

function load() {
  const store = {}, pressed = [], S = { vol: 50, dur: 200000, track: { name: 'Song', artists: [{ name: 'Band' }], uri: 'x' }, pl: [], visMode: 0, player: { seek: ms => pressed.push('seek ' + ms) } }, SKIN = {};
  const ctx = { font: '', measureText: s => ({ width: s.length * 6 }), set fillStyle(v) { this.f = v === 'black' ? '#000000' : v; }, get fillStyle() { return this.f; } };
  const env = {
    ...S16, S, SKIN, LS: { get: (k, d) => store[k] ?? d, set: (k, v) => { store[k] = v; } }, EQS: { bands: Array(10).fill(0), on: true }, EQ_PRESETS: [['Club', Array(10).fill(2)]], MENU: null, eqChanged: () => pressed.push('eq'), toggleMute: () => pressed.push('mute'), setBal: v => pressed.push('bal ' + v),
    $: sel => ({ click: () => pressed.push(sel) }), setVol: v => { S.vol = Math.round(v); }, curPos: () => 65000, vis: { bars: [0] }, screen: { width: 1, height: 1 }, skinCanvas: (w, h) => { const c = { width: w, height: h, getContext: () => ctx }; return [c, ctx]; }, skinLight: () => false,
    walTick: () => {}, walWake: () => {}, walSoon: () => {}, winEl: () => ({ classList: { contains: () => false } }), requestAnimationFrame: () => {},
  };
  const wal = at('wal.js'), cut = (a, b) => wal.slice(wal.indexOf(a), wal.indexOf(b, wal.indexOf(a)));
  const need = ['walXmlText', 'walXml', 'walPath', 'walFind'].map(n => { const m = new RegExp(`^(?:const ${n} = [^\\n]*|function ${n}\\([\\s\\S]*?\\n\\})`, 'm').exec(wal); assert.ok(m, n); return m[0]; }).join('\n');
  const names = Object.keys(env), api = new Function(...names, 'walOpenWin', 'WAL_LIVE', 'walShape', `${need}\n${at('wmz.js')}\nreturn { wmzOpen, wmzView, wmzGet, wmzPut, wmzTell, wmzSize, wmzBox, wmzFollow, wmzNews, wmzColor, wmzMoves, wmzClock, WMZ_LIVE, wmzShut };`)(...names.map(n => env[n]), k => pressed.push('win ' + k), { has: () => true, state: () => (S.st || 'playing') }, () => []);
  void cut; return { ...api, S, SKIN, store, pressed, EQS: env.EQS };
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
