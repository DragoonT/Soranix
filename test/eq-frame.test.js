// The equalizer (eq-frame.js) with a stand-in for Web Audio: what the player's sound goes through,
// also on an output too slow for its top bands (a Bluetooth headset in a call, 16 kHz: issue #107).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const SRC = fs.readFileSync(path.join(__dirname, '..', 'eq-frame.js'), 'utf8');
function player(rate, breakGain = false) {
  const finite = v => { if (!Number.isFinite(v)) throw new TypeError('The provided float value is non-finite.'); };
  const param = (broken = false) => ({ v: 0, get value() { return this.v; }, set value(x) { finite(x); this.v = x; }, setTargetAtTime(x) { if (broken) throw new Error('broken'); finite(x); this.v = x; } });
  const node = (kind, more = {}) => ({ kind, to: [], connect(n) { this.to.push(n); return n; }, disconnect() { this.to = []; }, ...more });
  class AudioContext {
    constructor() { this.sampleRate = rate; this.currentTime = 0; this.state = 'running'; this.destination = node('speakers'); }
    createMediaElementSource() { return (this.src = node('source')); }
    createGain() { return node('gain', { gain: param(breakGain) }); }
    createBiquadFilter() { return node('filter', { frequency: param(), Q: param(), gain: param() }); }
    createDynamicsCompressor() { return node('limiter', Object.fromEntries(['threshold', 'knee', 'ratio', 'attack', 'release'].map(k => [k, param()]))); }
  }
  class HTMLMediaElement { play() {} }
  const el = new HTMLMediaElement();
  const w = { AudioContext, HTMLMediaElement, document: { querySelectorAll: () => [el] }, navigator: {}, console: { warn() {} } };
  w.window = w;
  vm.runInNewContext(SRC, w);
  // the kinds of nodes the sound goes through, up to the speakers
  const chain = () => { const out = []; let n = w.__sxEq.ctx.src; while (n) { out.push(n); n = n.to[0]; } return out; };
  return { eq: w.__sxEq, chain };
}
const BOOST = { on: true, pre: 0, bands: [6, 5, 4, 2, 0, 0, 2, 4, 6, 6] };

test('equalizer: on normal outputs every raised band has its filter', () => {
  for (const rate of [44100, 48000]) {
    const p = player(rate); p.eq.set(BOOST);
    const c = p.chain();
    assert.equal(c.at(-1).kind, 'speakers');
    assert.ok(c.filter(n => n.kind === 'filter').some(f => f.frequency.value === 16000), 'the top band plays at ' + rate);
  }
});

test('equalizer: a 16 kHz output (headset in a call) still plays, without the bands it has no sound for', () => {
  const p = player(16000); p.eq.set(BOOST);
  const c = p.chain(), f = c.filter(n => n.kind === 'filter');
  assert.equal(c.at(-1).kind, 'speakers', 'the sound reaches the speakers');
  assert.ok(f.length > 0 && f.every(n => n.frequency.value < 8000 && Number.isFinite(n.gain.value)));
});

test('equalizer: when it can\'t be set up, the sound goes straight to the speakers', () => {
  const p = player(48000, true); p.eq.set(BOOST);
  assert.deepEqual(p.chain().map(n => n.kind), ['source', 'speakers']);
});
