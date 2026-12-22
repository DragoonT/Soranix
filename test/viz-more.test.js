// The extra looks of the visualizer (viz-more.js), drawn on a canvas that only remembers where
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const src = fs.readFileSync(path.join(__dirname, '..', 'viz-more.js'), 'utf8').replace(/\r\n/g, '\n');

test('the Spiral is as wide as the window lets it, never wider', () => {
  const body = /^    (spiral\(c, W, H, d\) \{[\s\S]*?\n    \}),/m.exec(src)[1];
  const width = (W, H) => {
    let far = 0;
    for (let now = 0; now < 32000; now += 500) new Function('wipe', 'vzStep', 'performance', 'TAU', `return { ${body} }.spiral;`)(() => {}, n => Array(n).fill(0), { now: () => now }, Math.PI * 2)(
      { beginPath() {}, fill() {}, arc(x) { far = Math.max(far, Math.abs(x - W / 2)); } }, W, H, 1);
    return far;
  };
  for (const [W, H] of [[310, 300], [350, 300], [400, 300], [300, 300], [200, 300]]) assert.ok(width(W, H) <= W / 2, `${W}x${H}: ${width(W, H)}`);
  assert.ok(width(800, 300) > 300 * 0.47 * 1.35, 'a wide window: stretched as before');
});
