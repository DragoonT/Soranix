// The hidden YouTube Music window's time zone (ytm-zone.js, issue #120). YouTube's player check refuses a page
// whose time zone doesn't fit the connection's country, and the song stops after one minute: a computer set to
// UTC, or to a zone of another country, from a US connection (tried on Linux: UTC, Europe/London, Asia/Tokyo
// stopped; America/Denver, New_York, Los_Angeles all played). That window alone is then given a zone of the
// country YouTube says the connection is in; the computer's own zone is kept when it fits.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { EventEmitter } = require('events');
const { zonesOf, zoneFor, keepZone } = require('../ytm-zone');

const DEC = new Date('2026-12-22T12:00:00Z');
const offset = (zone, at = DEC) => {
  const m = /GMT(?:([+-])(\d\d):(\d\d))?/.exec(new Intl.DateTimeFormat('en-US', { timeZone: zone, timeZoneName: 'longOffset' }).format(at));
  return m[1] ? (m[1] === '-' ? -1 : 1) * (+m[2] * 60 + +m[3]) : 0;
};

test('a country\'s zones', () => {
  assert.ok(zonesOf('US').includes('America/Denver'));
  assert.ok(zonesOf('US').includes('America/New_York'));
  assert.ok(zonesOf('us').includes('America/Chicago'), 'as YouTube may write it');
  assert.ok(zonesOf('JP').includes('Asia/Tokyo'));
  for (const bad of ['', null, undefined, 'ZZ', 'USA', '1', '<x>']) assert.deepEqual(zonesOf(bad), [], String(bad));
});

test('the computer\'s own zone is kept when it fits the country', () => {
  assert.equal(zoneFor('US', 'America/Denver', DEC), '');
  assert.equal(zoneFor('US', 'America/Los_Angeles', DEC), '');
  assert.equal(zoneFor('US', 'US/Mountain', DEC), '', 'an old name for the same zone');
  assert.equal(zoneFor('GB', 'Europe/London', DEC), '');
  assert.equal(zoneFor('JP', 'Asia/Tokyo', DEC), '');
});

test('a zone that doesn\'t fit: one of the country\'s, the nearest to the computer\'s clock', () => {
  for (const own of ['UTC', 'Etc/UTC', 'Europe/London', 'Asia/Tokyo', 'Etc/GMT']) {
    const z = zoneFor('US', own, DEC);
    assert.ok(zonesOf('US').includes(z), `${own} → ${z}`);
  }
  assert.equal(offset(zoneFor('US', 'UTC', DEC)), -300, 'UTC → a US zone at -5 h, the nearest');
  assert.equal(offset(zoneFor('US', 'Pacific/Tahiti', DEC)), -600, 'Tahiti\'s clock (-10 h): the US zone with the same');
  assert.ok(zonesOf('DE').includes(zoneFor('DE', 'UTC', DEC)));
});

test('no country, or one Chromium doesn\'t know: nothing is changed', () => {
  for (const c of ['', null, 'ZZ', 'U S']) assert.equal(zoneFor(c, 'UTC', DEC), '', String(c));
});

// the window, as far as keepZone uses it
class Window extends EventEmitter {
  constructor({ url = 'https://music.youtube.com/', country = 'US', attachFails = false } = {}) {
    super();
    Object.assign(this, { url, country, sent: [], reloads: 0, attached: false });
    this.debugger = {
      isAttached: () => this.attached,
      attach: () => { if (attachFails) throw new Error('attached already'); this.attached = true; },
      sendCommand: async (method, params) => { this.sent.push([method, params.timezoneId]); return {}; },
    };
  }
  getURL() { return this.url; }
  executeJavaScript() { return Promise.resolve(this.country); }
  reload() { this.reloads++; }
  async loaded() { this.emit('did-finish-load'); await new Promise(r => setTimeout(r, 10)); }
}
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'sx-zone-'));
test.after(() => fs.rmSync(tmp, { recursive: true, force: true }));
let n = 0;
const file = saved => { const f = path.join(tmp, `country-${++n}.txt`); if (saved) fs.writeFileSync(f, saved); return f; };

test('first start on a UTC computer: the country is learned, the zone set, and the page loaded again once', async () => {
  const w = new Window(), f = file();
  await keepZone(w, { file: f, systemZone: () => 'UTC', now: () => DEC }).ready;
  assert.deepEqual(w.sent, [], 'no country known yet: nothing before the first page');
  await w.loaded();
  assert.equal(fs.readFileSync(f, 'utf8'), 'US', 'kept for the next start');
  assert.equal(w.sent.length, 1);
  assert.equal(w.sent[0][0], 'Emulation.setTimezoneOverride');
  assert.ok(zonesOf('US').includes(w.sent[0][1]), w.sent[0][1]);
  assert.equal(w.reloads, 1, 'loaded again, so YouTube\'s check runs with it');
  await w.loaded();
  assert.equal(w.reloads, 1, 'only once');
  assert.equal(w.sent.length, 1);
});

test('the next start: the zone is set before the first page, nothing loads twice', async () => {
  const w = new Window();
  await keepZone(w, { file: file('US'), systemZone: () => 'UTC', now: () => DEC }).ready;
  assert.equal(w.sent.length, 1);
  assert.ok(zonesOf('US').includes(w.sent[0][1]));
  await w.loaded();
  assert.equal(w.reloads, 0);
  assert.equal(w.sent.length, 1);
});

test('a computer whose zone fits (nearly everyone, every system): nothing is touched', async () => {
  for (const [own, c] of [['America/Denver', 'US'], ['Europe/Berlin', 'DE'], ['Asia/Tokyo', 'JP']]) {
    const w = new Window({ country: c }), f = file();
    await keepZone(w, { file: f, systemZone: () => own, now: () => DEC }).ready;
    await w.loaded();
    assert.deepEqual(w.sent, [], own);
    assert.equal(w.attached, false, own + ': no debugger attached');
    assert.equal(w.reloads, 0, own);
    assert.equal(fs.readFileSync(f, 'utf8'), c);
  }
});

test('the connection moves to a country the computer\'s zone fits: the window\'s own zone comes back', async () => {
  const w = new Window({ country: 'GB' });
  await keepZone(w, { file: file('US'), systemZone: () => 'Europe/London', now: () => DEC }).ready;
  assert.ok(zonesOf('US').includes(w.sent[0][1]), 'set for the US at first');
  await w.loaded();
  assert.deepEqual(w.sent[1], ['Emulation.setTimezoneOverride', ''], 'then cleared');
  assert.equal(w.reloads, 1);
});

test('pages other than YouTube Music, and answers that aren\'t a country, are ignored', async () => {
  const w = new Window({ url: 'https://accounts.google.com/v3/signin' }), f = file();
  await keepZone(w, { file: f, systemZone: () => 'UTC', now: () => DEC }).ready;
  await w.loaded();
  assert.equal(fs.existsSync(f), false);
  assert.equal(w.reloads, 0);
  for (const junk of ['', null, 'USA', '<script>', 42]) {
    const v = new Window({ country: junk });
    await keepZone(v, { file: file(), systemZone: () => 'UTC', now: () => DEC }).ready;
    await v.loaded();
    assert.deepEqual(v.sent, [], String(junk));
    assert.equal(v.reloads, 0, String(junk));
  }
});

test('a debugger that can\'t attach: the window loads as before', async () => {
  const w = new Window({ attachFails: true });
  await keepZone(w, { file: file('US'), systemZone: () => 'UTC', now: () => DEC }).ready;
  await w.loaded();
  assert.deepEqual(w.sent, []);
  assert.equal(w.reloads, 0, 'no reloading when the zone could not be set');
});

test('main.js: the YouTube Music window keeps its zone, and its first page waits for it', () => {
  const main = fs.readFileSync(path.join(__dirname, '..', 'main.js'), 'utf8').replace(/\r/g, '');
  const win = /function ytmWindow\(\) \{[\s\S]*?\n  \}\n/.exec(main)[0];
  assert.match(main, /require\('\.\/ytm-zone(\.js)?'\)/);
  assert.match(win, /keepZone\(ytm\.webContents, \{ file: path\.join\(app\.getPath\('userData'\), 'ytm-country\.txt'\) \}\)\.ready\.then\(\(\) => ytm\.loadURL\(YTM_URL\)\)/);
  assert.doesNotMatch(win, /^\s*ytm\.loadURL\(YTM_URL\);/m, 'not loaded before');
  assert.match(fs.readFileSync(path.join(__dirname, '..', 'build.js'), 'utf8'), /const APP_FILES = \[[^\]]*'ytm-zone\.js'/, 'packed into the app');
});
