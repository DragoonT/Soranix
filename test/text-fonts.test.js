// The Text font setting (text-fonts.js) and its CSS rules (style.css)
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const root = path.join(__dirname, '..');
const src = fs.readFileSync(path.join(root, 'text-fonts.js'), 'utf8').replace(/\r\n/g, '\n');
const css = fs.readFileSync(path.join(root, 'style.css'), 'utf8').replace(/\r\n/g, '\n');

function load(saved) {
  const store = saved === undefined ? {} : { textFont: saved };
  const LS = {
    get: (k, d) => (k in store ? store[k] : d),
    set: (k, v) => { store[k] = v; },
  };
  const cls = new Set(), props = {};
  const body = {
    classList: {
      add: (...xs) => xs.forEach(x => cls.add(x)),
      remove: (...xs) => xs.forEach(x => cls.delete(x)),
      toggle: (x, on) => (on ? cls.add(x) : cls.delete(x)),
      contains: x => cls.has(x),
    },
  };
  const doc = {
    body,
    documentElement: {
      style: {
        setProperty: (k, v) => { props[k] = v; },
        removeProperty: k => { delete props[k]; },
      },
    },
    fonts: { load: () => Promise.resolve([]) },
  };
  const msgs = [];
  const fn = new Function('LS', 'document', 'showMsg', src + '\nreturn { TEXT_FONTS, textFont, setTextFont, applyTextFont, textFontItems };');
  return { ...fn(LS, doc, m => msgs.push(m)), store, cls, props, msgs };
}

test('the font list has 11 unique keys and every vendor file has its licence', () => {
  const { TEXT_FONTS } = load();
  assert.equal(TEXT_FONTS.length, 11);
  assert.equal(new Set(TEXT_FONTS.map(f => f.key)).size, 11);
  assert.equal(TEXT_FONTS[0].key, 'classic');
  const files = TEXT_FONTS.filter(f => f.file);
  assert.equal(files.length, 8);
  for (const f of files) {
    assert.ok(fs.existsSync(path.join(root, f.file)), f.file);
    const lic = f.file.replace(/\.ttf$/i, '.LICENSE.txt');
    assert.ok(fs.existsSync(path.join(root, lic)), lic);
  }
  assert.ok(fs.existsSync(path.join(root, 'vendor', 'soranix-pixel.ttf')));
});

test('an unknown saved key falls back to classic', () => {
  assert.equal(load('not-a-font').textFont(), 'classic');
  assert.equal(load('').textFont(), 'classic');
  assert.equal(load(null).textFont(), 'classic');
  assert.equal(load('orbitron').textFont(), 'orbitron');
});

test('applyTextFont and setTextFont toggle txtfont and --tfont', () => {
  const ctx = load('classic');
  assert.equal(ctx.cls.has('txtfont'), false);
  assert.equal(ctx.props['--tfont'], undefined);
  ctx.setTextFont('audiowide');
  assert.equal(ctx.store.textFont, 'audiowide');
  assert.equal(ctx.cls.has('txtfont'), true);
  assert.equal(ctx.cls.has('txtfont-8bit'), false);
  assert.match(ctx.props['--tfont'], /Sx Audiowide/);
  ctx.setTextFont('8bit');
  assert.equal(ctx.cls.has('txtfont-8bit'), true);
  ctx.setTextFont('classic');
  assert.equal(ctx.cls.has('txtfont'), false);
  assert.equal(ctx.cls.has('txtfont-8bit'), false);
  assert.equal(ctx.props['--tfont'], undefined);
  const items = ctx.textFontItems();
  assert.equal(items.length, 11);
  assert.equal(items.filter(i => i.check).length, 1);
  assert.equal(items[0].check, true);
});

test('button and title selectors in style.css get --font0 and --mono0 back', () => {
  assert.match(css, /--font0:/);
  assert.match(css, /--mono0:/);
  assert.match(css, /body\.txtfont\{--font:var\(--tfont\);--mono:var\(--tfont\)\}/);
  const m = /body\.txtfont\s+:is\((.+?)\)\{--font:var\(--font0\);--mono:var\(--mono0\)\}/.exec(css);
  assert.ok(m, 'expected body.txtfont reset rule for buttons');
  const sels = new Set(m[1].split(',').map(s => s.trim()));
  for (const s of ['.btn', '.npbtn', '.about-tab', '.chip', '.th-tog', '.pb', '.tb', '.tbtn', '.np-dl', '.svc-btn', '.svc-toggle', '.led-btn', '.plain-btn', '.title', 'button']) {
    assert.ok([...sels].some(x => x === s || x.startsWith(s + ':not(')), `missing ${s} in button font reset`);
  }
});
