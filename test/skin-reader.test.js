// Reading skin files as they are found in the wild (skin.js): damaged ZIPs, folders, skins inside a ZIP, passwords, sloppy
// colour files. The functions are taken from the file and run on their own.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs'), path = require('path'), zlib = require('zlib');

const src = fs.readFileSync(path.join(__dirname, '..', 'skin.js'), 'utf8').replace(/\r/g, '');
const part = src.slice(src.indexOf('/* ---- reading a .wsz'), src.indexOf('/* ---- pictures: every BMP'));
const ramp = /^function skinRamp\([\s\S]*?\n\}/m.exec(src)[0], odd = /^function skinTileOdd\([\s\S]*?\n\}/m.exec(src)[0];
const K = new Function(`${part}\n${ramp}\n${odd}\nreturn { unzipSkin, zipList, zipRead, skinPick, skinReal, skinIni, skinVisColors, skinRamp, skinTileOdd };`)();

// a small ZIP writer: files [{ name, data, store, locked, bad }]; list: false leaves the list at the end out
function zip(files, { list = true, front = 0 } = {}) {
  const parts = [Buffer.alloc(front, 65)], dir = []; let at = front;
  for (const f of files) {
    const data = Buffer.from(f.data), raw = f.store ? data : zlib.deflateRawSync(data), name = Buffer.from(f.name), h = Buffer.alloc(30);
    if (f.bad != null) raw.fill(0xff, f.bad);
    h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(f.locked ? 1 : 0, 6); h.writeUInt16LE(f.store ? 0 : 8, 8); h.writeUInt32LE(raw.length, 18); h.writeUInt32LE(data.length, 22); h.writeUInt16LE(name.length, 26);
    const c = Buffer.alloc(46); c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE(f.locked ? 1 : 0, 8); c.writeUInt16LE(f.store ? 0 : 8, 10); c.writeUInt32LE(raw.length, 20); c.writeUInt32LE(data.length, 24); c.writeUInt16LE(name.length, 28); c.writeUInt32LE(at - front, 42);
    dir.push(c, name); parts.push(h, name, raw); at += 30 + name.length + raw.length;
  }
  if (list) { const d = Buffer.concat(dir), e = Buffer.alloc(22); e.writeUInt32LE(0x06054b50, 0); e.writeUInt16LE(files.length, 10); e.writeUInt32LE(d.length, 12); e.writeUInt32LE(at - front, 16); parts.push(d, e); }
  const b = Buffer.concat(parts); return b.buffer.slice(b.byteOffset, b.byteOffset + b.length);
}
const bmp = c => c.repeat(3000), skin = (dir = '', c = 'x') => ['main', 'titlebar', 'cbuttons', 'pledit'].map(n => ({ name: dir + n + '.bmp', data: bmp(c) }));
const text = b => Buffer.from(b).toString();

test('skin reader: a plain skin, names in any case, stored or deflated', async () => {
  const f = await K.unzipSkin(zip([{ name: 'MAIN.BMP', data: bmp('m'), store: true }, ...skin().slice(1)]));
  assert.deepEqual(Object.keys(f).sort(), ['cbuttons.bmp', 'main.bmp', 'pledit.bmp', 'titlebar.bmp']);
  assert.equal(text(f['main.bmp']), bmp('m')); assert.equal(text(f['pledit.bmp']), bmp('x'));
});
test('skin reader: one damaged file costs only itself', async () => {
  const f = await K.unzipSkin(zip([...skin(), { name: 'gen.bmp', data: bmp('g'), bad: 0 }]));
  assert.ok(f['main.bmp'] && f['pledit.bmp']); assert.ok(!f['gen.bmp']);
});
test('skin reader: a ZIP without its list, and one with something in front of it', async () => {
  assert.equal(text((await K.unzipSkin(zip(skin(), { list: false })))['titlebar.bmp']), bmp('x'));
  assert.equal(text((await K.unzipSkin(zip(skin(), { front: 100 })))['titlebar.bmp']), bmp('x'));
});
test('skin reader: the most complete of several folders, helped only by folders that are no skin', async () => {
  const f = await K.unzipSkin(zip([...skin('small/', 's').slice(0, 2), ...skin('Full/', 'f'), { name: 'small/gen.bmp', data: 'other skin' }, { name: 'cursors/normal.cur', data: 'cur' }, { name: '__MACOSX/Full/._main.bmp', data: 'mac' }, { name: 'Full/._main.bmp', data: 'mac' }]));
  assert.equal(text(f['main.bmp']), bmp('f')); assert.equal(text(f['normal.cur']), 'cur'); assert.ok(!f['gen.bmp'], 'not a mix of two skins'); assert.ok(!f['._main.bmp']);
});
test('skin reader: a skin inside a ZIP', async () => {
  const inner = Buffer.from(zip(skin('', 'i')));
  assert.equal(text((await K.unzipSkin(zip([{ name: 'readme.txt', data: 'hello' }, { name: 'My skin.wsz', data: inner }])))['main.bmp']), bmp('i'));
});
test('skin reader: a password, no ZIP, and a ZIP without a skin', async () => {
  await assert.rejects(K.unzipSkin(zip(skin().map(f => ({ ...f, locked: true })))), /password/);
  await assert.rejects(K.unzipSkin(new TextEncoder().encode('just some words, more than a few of them').buffer), /not a ZIP/);
  assert.deepEqual(await K.unzipSkin(zip([{ name: 'a.txt', data: 'a' }])), {});
});
test('skin reader: pledit.txt as people wrote it', () => {
  const o = K.skinIni('[Text]\r\nNormal="#00FFFF"\r\nCurrent=#5o5o5o\rNormalBG = 086166 ; dark\nSelectedBG=#00000\nmbFG=#FFF\nFont=Arial');
  assert.deepEqual([o.normal, o.current, o.normalbg, o.selectedbg, o.mbfg, o.font], ['#00FFFF', '#505050', '#086166', '#000000', '#FFFFFF', undefined]);
});
test('skin reader: viscolor.txt with tabs, comments, too few lines or too big numbers', () => {
  const line = i => `${i},${i}\t${i} // colour ${i}`, all = Array.from({ length: 24 }, (_, i) => line(i));
  assert.equal(K.skinVisColors(all.join('\r\n'))[23], 'rgb(23,23,23)');
  const short = K.skinVisColors(all.slice(0, 23).join('\n')); assert.equal(short.length, 24); assert.equal(short[23], 'rgb(22,22,22)', 'the peaks like the last one');
  assert.equal(K.skinVisColors(all.slice(0, 19).join('\n'))[20], 'rgb(181,189,189)', "Winamp's own");
  assert.equal(K.skinVisColors('300 1 2\n1 2 3\n4 5 6')[0], 'rgb(255,1,2)'); assert.deepEqual(K.skinVisColors('no colours here'), []);
});
test('skins: a borrowed picture takes the metal of the skin, lights stay', () => {
  const px = (c, to) => [...K.skinRamp(Uint8ClampedArray.from([...c, 255]), [200, 200, 200], to)].slice(0, 3);
  assert.deepEqual(px([200, 200, 200], [180, 120, 60]), [180, 120, 60]); assert.deepEqual(px([0, 0, 0], [180, 120, 60]), [0, 0, 0]);
  assert.deepEqual(px([0, 230, 0], [180, 120, 60]), [0, 230, 0]);
  assert.ok(px([0, 0, 0], [20, 20, 30])[0] > 120, 'dark words on dark metal become light');
});
test('skins: a stretch of the playlist\'s bottom that was never drawn is noticed', () => {
  const at = tile => (x, y) => (y < 38 && x >= 179 && x < 204 ? tile : [60, 60, 80]);
  assert.equal(K.skinTileOdd(at([255, 255, 255])), true); assert.equal(K.skinTileOdd(at([70, 70, 90])), false);
});
test('skins: a file that can\'t be worn isn\'t added', async () => {
  const check = /^async function skinCheck\([\s\S]*?\n\}/m.exec(src)[0], open = []; // (the modern kind is opened by wal.js: here only whether it has a player)
  const C = new Function('walOpen', 'walLayout', 'walClose', `${part}\n${check}\nreturn skinCheck;`)(async f => { open.push(1); return Buffer.from(f['skin.xml']).toString(); }, (W, id) => W.includes(`id="${id}"`), () => open.pop());
  const u = f => new Uint8Array(zip(f)), good = u(skin());
  assert.equal(await C(good), good);
  await assert.rejects(C(u([{ name: 'a.txt', data: 'a' }])), /no main\.bmp/); 
  const wal = u([{ name: 'skin.xml', data: '<container id="main"/>' }]); assert.equal(await C(wal), wal); await assert.rejects(C(u([{ name: 'skin.xml', data: '<x/>' }])), /no player/); assert.equal(open.length, 0);
  await assert.rejects(C(u(skin().map(f => ({ ...f, locked: true })))), /password/);
});
test('song popup: only a PNG can be its frame, and a skin can\'t slip anything into the page', () => {
  const main = fs.readFileSync(path.join(__dirname, '..', 'main.js'), 'utf8');
  const frame = new RegExp(/const fr = \/(.+?)\/\.test\(s\.frame/.exec(main)[1]), col = new RegExp(/const col = c => \/(.+?)\/i\.test/.exec(main)[1], 'i');
  assert.ok(frame.test('data:image/png;base64,iVBORw0KGgo='));
  for (const x of ['', 'data:image/svg+xml;base64,AAAA', 'data:image/png;base64,AA) url(http://x', 'https://x/a.png', 'data:text/html;base64,AAAA']) assert.ok(!frame.test(x), x);
  assert.ok(col.test('rgb(1,22,255)') && col.test('#00ff00')); for (const x of ['red;}', 'url(x)', 'rgb(1,2,3);x']) assert.ok(!col.test(x), x);
});
test('skin reader: a modern skin (.wal) keeps all its files and folders, also when it lies in a folder of its own', async () => {
  const wal = d => [{ name: d + 'Skin.XML', data: '<WinampAbstractionLayer/>' }, { name: d + 'Player/Main.PNG', data: 'p' }, { name: d + 'scripts/a.maki', data: 'FG' }, { name: d + 'readme.txt', data: 'hi' }];
  for (const d of ['', 'My Skin/']) { const f = await K.unzipSkin(zip(wal(d))); assert.deepEqual(Object.keys(f).sort(), ['player/main.png', 'scripts/a.maki', 'skin.xml'], d); }
  assert.ok(!(await K.unzipSkin(zip(skin())))['skin.xml']);
});
test('skins: no function is written twice in a skin file (the later one would quietly win)', () => {
  for (const f of ['skin.js', 'skin-windows.js', 'skin-parts.js', 'wal.js', 'skin-browser.js']) {
    const names = [...fs.readFileSync(path.join(__dirname, '..', f), 'utf8').matchAll(/^(?:async )?function (\w+)/gm)].map(m => m[1]);
    assert.deepEqual(names.filter((n, i) => names.indexOf(n) !== i), [], f);
  }
});
