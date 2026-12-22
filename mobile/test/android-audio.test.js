// android-audio.js: the balance, the equalizer for Spotify Premium, Premium's visualizers
// (Android measuring the phone's output), and quiet moments shown as quiet.
const test = require('node:test');
const assert = require('node:assert/strict');
const { page } = require('./harness');

// a page with android-audio.js; service: 'ytm' (YouTube Music), 'free' (Spotify Free) or 'premium'
function audioPage({ service = 'ytm', heard = false, ok = true, meter = '', playing = true, confirm = true, meterAnswer = { on: true } } = {}) {
  const store = { sxMeter: meter };
  const mixes = [], hiddenMixes = [], eqs = [], ticks = [], asked = [];
  const p = page({ globals: {
    YT: { on: service === 'ytm' },
    spfOn: () => service === 'free',
    AUD: { ok },
    LS: { get: (k, d) => (k in store ? store[k] : d), set: (k, v) => { store[k] = v; } },
    S: { player: {}, track: { name: 'x' }, paused: !playing },
    audioLive: () => heard,
    winConfirm: async (text, o) => { asked.push(o.title); return confirm; },
    setInterval: fn => { ticks.push(fn); return ticks.length; },
    __sxEq: { setMix: (l, r, s) => mixes.push([l, r, s]), set: s => eqs.push(s) },
    sxHiddenMix: (l, r) => hiddenMixes.push([l, r]),
    sxHiddenEq: () => {},
  } });
  const native = p.window.Capacitor.Plugins.SoranixNative;
  // (the meter's answer, from Android)
  p.window.Capacitor.Plugins.SoranixNative = new Proxy(native, { get: (t, k) => k === 'meterStart' ? async () => { p.calls.push(['meterStart']); return meterAnswer; } : t[k] });
  p.load('android-audio.js');
  const tick = async () => { for (const f of ticks) await f(); };
  return { p, w: p.window, store, mixes, hiddenMixes, eqs, asked, tick };
}

// ---------------------------------------------------------------- balance

test('balance: centre is both sides full', () => {
  const { w, mixes } = audioPage();
  w.desktop.setBalance(0);
  assert.deepEqual(mixes.pop(), [1, 1, 0.02]);
});

test('balance: to the right turns the left side down, and the other way round', () => {
  const { w, mixes } = audioPage();
  w.desktop.setBalance(50);
  assert.deepEqual(mixes.pop(), [0.5, 1, 0.02]);
  w.desktop.setBalance(-25);
  assert.deepEqual(mixes.pop(), [1, 0.75, 0.02]);
  w.desktop.setBalance(100);
  assert.deepEqual(mixes.pop(), [0, 1, 0.02]);
});

test('balance: out-of-range or nonsense values are kept in range', () => {
  const { w, mixes } = audioPage();
  w.desktop.setBalance(250);
  assert.deepEqual(mixes.pop(), [0, 1, 0.02]);
  w.desktop.setBalance(-999);
  assert.deepEqual(mixes.pop(), [1, 0, 0.02]);
  w.desktop.setBalance('abc');
  assert.deepEqual(mixes.pop(), [1, 1, 0.02]);
});

test('balance: the hidden YouTube Music page is panned the same', () => {
  const { w, hiddenMixes } = audioPage();
  w.desktop.setBalance(40);
  assert.deepEqual(hiddenMixes.pop(), [0.6, 1]);
});

// ---------------------------------------------------------------- equalizer

test('equalizer: the page\'s players get it; Android\'s output equalizer stays off', () => {
  const { p, w, eqs } = audioPage({ service: 'ytm' });
  w.desktop.setEq({ on: true, pre: 2, bands: [1, 2, 3] });
  assert.equal(eqs.pop().pre, 2);
  const [, arg] = p.calls.find(([k]) => k === 'outputEq');
  assert.equal(arg.on, false);
});

test('equalizer: Spotify Premium\'s sound is equalized by Android\'s output equalizer', () => {
  const { p, w } = audioPage({ service: 'premium' });
  w.desktop.setEq({ on: true, pre: -3, bands: ['4', 5] });
  const [, arg] = p.calls.find(([k]) => k === 'outputEq');
  assert.equal(arg.on, true);
  assert.equal(arg.pre, -3);
  assert.deepEqual([...arg.bands], [4, 5]);
});

test('equalizer: switched off is off for Premium too', () => {
  const { p, w } = audioPage({ service: 'premium' });
  w.desktop.setEq({ on: false, pre: 0, bands: [] });
  assert.equal(p.calls.find(([k]) => k === 'outputEq')[1].on, false);
});

// ---------------------------------------------------------------- quiet is quiet (the visualizers)
// audioLive(): whether the visualizers draw the real sound (true), quiet or not, or fall back to
// the desktop's simulated beat (false), for when nothing can be heard.

test('a quiet moment shows as quiet, not the simulated beat (YouTube Music, Spotify Free...)', () => {
  for (const service of ['ytm', 'free']) {
    const { w } = audioPage({ service, heard: false });
    assert.equal(w.audioLive(), true, service);
  }
});

test('music heard is music', () => {
  const { w } = audioPage({ service: 'ytm', heard: true });
  assert.equal(w.audioLive(), true);
});

test('Spotify Premium with Android measuring: quiet is quiet too', () => {
  const { w } = audioPage({ service: 'premium', heard: false, meter: 'yes' });
  assert.equal(w.audioLive(), true);
});

test('Spotify Premium with measuring refused: the simulated beat stays (nothing can be heard)', () => {
  for (const meter of ['', 'no']) {
    const { w } = audioPage({ service: 'premium', heard: false, meter });
    assert.equal(w.audioLive(), false, `sxMeter=${meter}`);
  }
});

test('before the sound is set up: the simulated beat', () => {
  const { w } = audioPage({ service: 'premium', heard: true, ok: false });
  assert.equal(w.audioLive(), false);
});

// ---------------------------------------------------------------- Premium: Android measuring the output

test('Premium playing: asks once, why, then measures', async () => {
  const { p, store, asked, tick } = audioPage({ service: 'premium', meter: '' });
  await tick();
  assert.deepEqual(asked, ['VISUALIZERS FOR SPOTIFY PREMIUM']);
  assert.equal(store.sxMeter, 'yes');
  assert.ok(p.calls.some(([k]) => k === 'meterStart'));
  await tick();
  assert.equal(asked.length, 1, 'not asked again');
});

test('Premium: "no" is remembered, and nothing is measured', async () => {
  const { p, store, asked, tick } = audioPage({ service: 'premium', meter: '', confirm: false });
  await tick();
  assert.equal(store.sxMeter, 'no');
  assert.ok(!p.calls.some(([k]) => k === 'meterStart'));
  await tick();
  assert.equal(asked.length, 1);
});

test('Premium: Android\'s permission refused is remembered as "no"', async () => {
  const { store, tick } = audioPage({ service: 'premium', meter: 'yes', meterAnswer: { on: false, why: 'denied' } });
  await tick();
  assert.equal(store.sxMeter, 'no');
});

test('measuring stops when the music stops, and never runs for the other services', async () => {
  const ytm = audioPage({ service: 'ytm', meter: 'yes' });
  await ytm.tick();
  assert.ok(!ytm.p.calls.some(([k]) => k === 'meterStart'));

  const prem = audioPage({ service: 'premium', meter: 'yes' });
  await prem.tick();
  assert.ok(prem.p.calls.some(([k]) => k === 'meterStart'));
  prem.w.S.paused = true;
  await prem.tick();
  assert.ok(prem.p.calls.some(([k]) => k === 'meterStop'));
});
