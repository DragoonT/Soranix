'use strict';
// Modern Winamp skins (wal.js): reading skin.xml as people write it, where things go, and the boxed-in scripts
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const src = fs.readFileSync(path.join(__dirname, '..', 'wal.js'), 'utf8').replace(/\r\n/g, '\n');

// the page around it, as little as it needs
function load() {
  const store = {}, pressed = [], S = { vol: 50, stopped: true, visMode: 0 };
  const env = {
    S, LS: { get: (k, d) => store[k] ?? d, set: (k, v) => { store[k] = v; } }, SKIN: {}, EQS: { bands: Array(10).fill(0), pre: 0, on: true }, MENU: null, unseen: () => false, fmt: ms => String(ms), tr: s => s,
    $: sel => ({ click: () => pressed.push(sel), dataset: {} }), setVol: v => { S.vol = Math.round(v); }, showMsg: () => {}, updateBanner: () => '', curPos: () => 0, vis: { bars: [0] }, console: { warn() {} },
    skinRgb: v => { const h = /#([0-9a-f]{6})/i.exec(v); return h ? [0, 2, 4].map(i => parseInt(h[1].substr(i, 2), 16)) : (v.match(/\d+/g) || [0, 0, 0]).slice(0, 3).map(Number); },
  };
  const api = new Function(...Object.keys(env), `${src}\nreturn { walXml, walXmlText, walPath, walFind, walParse, walLayout, walBox, walMoved, walGet, walUnder, walColor, walMaki, walRun, walTell, walCall, walTimer, walWants, WAL_API, WAL_MAX, WAL_ARGC, WAL_WINS, WAL_GUID };`)(...Object.values(env));
  return { ...api, S, store, pressed };
}
const files = o => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, typeof v === 'string' ? new TextEncoder().encode(v) : v]));

test('skin.xml: any case, things not closed, a loose &, comments', () => {
  const { walXml } = load();
  const x = walXml('<?xml version="1.0"?><!-- <layer id="no"/> --><Container ID="Main" name="A & B &amp; C"><layout id=\'normal\'><Layer id="a" x="1"/><group id="g"><text id="t" default="x > y"></layout></CONTAINER><color id="after"/>');
  const c = x.k[0]; assert.equal(c.t, 'container'); assert.equal(c.a.id, 'Main'); assert.equal(c.a.name, 'A & B & C');
  assert.deepEqual(c.k[0].k.map(n => n.t), ['layer', 'group']); assert.equal(c.k[0].k[1].k[0].a.default, 'x > y'); assert.equal(x.k[1].a.id, 'after');
  assert.deepEqual(walXml('< <<>> " <a').k, []);
});
test('files: folders, capitals, \\ and .. ; never outside the skin', () => {
  const { walFind, walPath } = load(), f = { 'pic/bg.png': 1, 'xml/player.xml': 1, 'xml/sub/eq.xml': 1 };
  assert.equal(walFind(f, 'PIC\\BG.png', 'xml/'), 'pic/bg.png'); assert.equal(walFind(f, 'sub/eq.xml', 'xml/'), 'xml/sub/eq.xml'); assert.equal(walFind(f, 'other/bg.png'), 'pic/bg.png');
  assert.equal(walPath('../../../windows/win.ini'), 'windows/win.ini'); assert.equal(walFind(f, 'none.png'), '');
});
const XML = `<WasabiXML><include file="xml/a.xml"/><include file="xml/a.xml"/><color id="c" value="1,2,300"/><color id="d" value="c"/>
  <groupdef id="g"><button id="b" action="PLAY" x="5" y="5" w="10" h="10" rectrgn="1"/><layer id="wide" x="4" y="0" w="-8" h="6" relatw="1" rectrgn="1"/></groupdef>
  <container id="main"><layout id="normal" w="100" h="50"><layer id="bg" x="0" y="0" w="0" h="0" relatw="1" relath="1"/><group id="g" x="10" y="20" w="50" h="25"/><layer id="right" x="-20" relatx="1" y="-1" relaty="1" w="50" relatw="%" h="1"/></layout></container></WasabiXML>`;
test('layout: relative places, groups inside groups, colours by name', () => {
  const K = load(), W = K.walParse(files({ 'skin.xml': XML, 'xml/a.xml': '<include file="../skin.xml"/>' })), L = K.walLayout(W, 'main');
  assert.deepEqual([L.w, L.h], [100, 50]); assert.deepEqual(K.walBox(K.walGet(L.o, 'wide')), [4, 0, 42, 6]); assert.deepEqual(K.walBox(K.walGet(L.o, 'right')), [80, 49, 50, 1]); assert.deepEqual(K.walBox(K.walGet(L.o, 'bg')), [0, 0, 100, 50]);
  assert.equal(K.walColor(W, 'd'), 'rgb(1,2,255)'); assert.equal(K.walColor(W, 'nothing', 'x'), 'x');
  assert.equal(K.walUnder(L.o, 16, 26).id, 'b'); assert.equal(K.walUnder(L.o, 2, 2).id, 'bg');
});
test('layout: a group that holds itself does not hang', () => {
  const K = load(), W = K.walParse(files({ 'skin.xml': '<groupdef id="g"><group id="g"/><group id="g"/></groupdef><container id="main"><layout id="normal"><group id="g"/></layout></container>' }));
  let n = 0; const count = o => { n++; o.kids.forEach(count); }; count(K.walLayout(W, 'main').o); assert.ok(n > 1 && n <= K.WAL_MAX.objs, String(n));
});

/* a small writer of .maki files. vars: [type, value] (0: the system, 2: number, 6: text); code: [instruction, value]; a jump's value is
   the number of the instruction it goes to */
function maki({ calls = [], vars = [], on = {}, code = [] }) {
  const out = []; const u8 = v => out.push(v & 255), u16 = v => { u8(v); u8(v >> 8); }, u32 = v => { u16(v & 65535); u16(v >>> 16); };
  u8(0x46); u8(0x47); u16(0x403); u32(23); u32(1); for (const b of [0x64, 0x0f, 0xf5, 0xd6, ...Array(12).fill(0)]) u8(b);
  u32(calls.length); for (const c of calls) { u16(0); u16(0); u16(c.length); for (const ch of c) u8(ch.charCodeAt(0)); }
  u32(vars.length); for (const [t, v] of vars) { u8(t); u8(t === 0 ? 1 : 0); u16(0); u32(typeof v === 'number' ? v : 0); u32(0); u8(1); u8(t === 0 ? 1 : 0); }
  const texts = vars.map((v, i) => [i, v[1]]).filter(x => typeof x[1] === 'string'); u32(texts.length); for (const [i, s] of texts) { u32(i); u16(s.length); for (const ch of s) u8(ch.charCodeAt(0)); }
  const size = op => ([1, 3, 16, 17, 18, 24, 25, 96].includes(op) ? 5 : op === 112 ? 6 : 1), at = [0]; for (const [op] of code) at.push(at.at(-1) + size(op));
  const binds = Object.entries(on); u32(binds.length); for (const [name, i] of binds) { u32(0); u32(calls.indexOf(name)); u32(at[i]); }
  u32(at.at(-1)); code.forEach(([op, v, n], i) => { u8(op); if (size(op) > 1) u32(op >= 16 && op <= 25 && op !== 24 ? at[v] - at[i + 1] : v); if (op === 112) u8(n); }); return new Uint8Array(out);
}
function put(K, m) {
  const P = K.walMaki(m), W = { progs: [P], timers: new Set(), said: new Set(), live: true, n: 0, name: 't.wal', boxes: new Map() }; W.sys = { tag: 'system', id: '', a: {}, kids: [], W }; for (const v of P.vars) if (v.sys) v.v = W.sys; return { P, W };
}
test('scripts: sums, texts, jumps and own functions', () => {
  const K = load(); // onScriptLoaded: v1 = 0; do v1 = v1 + 7 while (v1 < 30); v2 = "n" + integerToString(f(v1)); f(x): return x * 2
  const { P, W } = put(K, maki({ calls: ['onScriptLoaded', 'integerToString'], vars: [[0], [2, 0], [2, 7], [2, 30], [6, ''], [6, 'n'], [2, 2], [2, 0]], on: { onScriptLoaded: 0 }, code: [
    [1, 1], [1, 1], [1, 2], [64], [48], [2], [1, 1], [1, 3], [12], [17, 0],            // 0-9
    [1, 4], [1, 5], [1, 0], [1, 1], [25, 21], [112, 1, 1], [64], [48], [2], [1, 7], [33], // 10-20
    [3, 7], [1, 7], [1, 6], [66], [33]] }));                                            // 21-25
  K.walTell(W, W.sys, 'onscriptloaded'); assert.equal(P.vars[1].v, 35); assert.equal(P.vars[4].v, 'n70'); assert.ok(!P.dead);
});
test('scripts: one that never ends is stopped, and stays off', () => {
  const K = load(), { P, W } = put(K, maki({ calls: ['onScriptLoaded'], vars: [[0]], on: { onScriptLoaded: 0 }, code: [[0], [18, 0]] })), t = Date.now();
  K.walTell(W, W.sys, 'onscriptloaded'); assert.ok(P.dead); assert.ok(Date.now() - t < 2000); assert.equal(K.walTell(W, W.sys, 'onscriptloaded').n, 0);
  const b = put(K, maki({ calls: ['onScriptLoaded'], vars: [[0]], on: { onScriptLoaded: 0 }, code: [[25, 0]] })); K.walTell(b.W, b.W.sys, 'onscriptloaded'); assert.ok(b.P.dead);
});
test('scripts: play and volume only while you click; unknown calls do nothing', () => {
  const K = load(), { W } = put(K, maki({ calls: ['onScriptLoaded', 'play', 'setVolume', 'navigateUrl', 'constructor'], vars: [[0], [2, 255], [6, 'http://x/']], on: { onScriptLoaded: 0 }, code: [[1, 0], [112, 1, 0], [2], [1, 0], [1, 1], [112, 2, 1], [2], [1, 0], [1, 2], [112, 3, 1], [2], [1, 0], [112, 4, 0], [2], [33]] }));
  K.walTell(W, W.sys, 'onscriptloaded'); assert.deepEqual(K.pressed, []); assert.equal(K.S.vol, 50); assert.deepEqual([...W.said], ['navigateurl', 'constructor']);
  W.hand = Date.now(); K.walTell(W, W.sys, 'onscriptloaded'); assert.deepEqual(K.pressed, ['#b-play']); assert.equal(K.S.vol, 100);
});
test('scripts: only so many timers, none faster than 20 ms, and none left when the skin goes', () => {
  const K = load(), W = { live: true, timers: new Set() }, all = Array.from({ length: 60 }, () => ({ tag: 'timer', ms: 1, W }));
  for (const t of all) K.walTimer(W, t, true); assert.equal(W.timers.size, K.WAL_MAX.timers); for (const t of [...W.timers]) K.walTimer(W, t, false); assert.equal(W.timers.size, 0); assert.ok(all.every(t => !t.iv));
});
test('scripts: a damaged file is refused, never half read', () => {
  const K = load(), good = maki({ calls: ['onScriptLoaded'], vars: [[0]], on: { onScriptLoaded: 0 }, code: [[1, 0], [33]] });
  assert.ok(K.walMaki(good)); assert.equal(K.walMaki(good.slice(0, 40)), null); assert.equal(K.walMaki(new Uint8Array(100)), null); assert.equal(K.walMaki(null), null);
  let x = 7; for (let i = 0; i < 400; i++) { const b = good.slice(); for (let k = 0; k < 4; k++) { x = (x * 1103515245 + 12345) & 0x7fffffff; b[8 + x % (b.length - 8)] = x >> 8; } const P = K.walMaki(b); if (P) { const s = put(K, b); K.walTell(s.W, s.W.sys, 'onscriptloaded'); } }
});
test('scripts: nothing in the list of calls reaches files, the network or the page', () => {
  const { WAL_API } = load(), body = Object.entries(WAL_API).map(([k, f]) => k + ' ' + f).join('\n');
  assert.doesNotMatch(body, /fetch|XMLHttp|window\.desktop|\beval\b|Function\(|innerHTML|import\(|\blocation\b|\bopen\(/);
});
test('the thinger and the skins\' buttons open real windows, and Now Playing is the one with the song (not the artist window)', () => {
  const { WAL_WINS, WAL_GUID } = load(), html = fs.readFileSync(path.join(__dirname, '..', 'index.html'), 'utf8');
  const title = k => new RegExp(`id="w-${k}"[\\s\\S]*?data-txt="([^"]*)"`).exec(html)?.[1];
  assert.equal(title(WAL_WINS.find(x => x[0] === 'Now Playing')[1]), 'SORANIX NOW PLAYING');
  const all = [...WAL_WINS.map(x => x[1]), ...Object.values(WAL_GUID)]; assert.ok(!all.includes('art')); for (const k of all) assert.ok(html.includes(`id="w-${k}"`), k);
  assert.equal(new Set(WAL_WINS.map(x => x[1])).size, WAL_WINS.length); for (const [n, , bits] of WAL_WINS) assert.match(bits, /^[0-9a-f]{36}$/, n);
});
