// The hidden YouTube Music window's time zone (issue #120).
// YouTube's player check compares the page's time zone with the country of the connection. When they don't fit,
// for example a computer left on UTC, or set to another country's zone, it hands out no valid token, and YouTube
// stops sending the song after its first minute. (Tried on Linux, from a US connection: UTC, Europe/London and
// Asia/Tokyo stopped at 1:00; America/Denver, New_York and Los_Angeles all played. Any zone of the country does.)
// So when the computer's own zone isn't one of the country's, this window alone is given one that is: the one
// whose clock is nearest the computer's. Everything else in Soranix keeps the computer's own zone. The country is
// the one YouTube's page says the connection is in, kept for the next start so the zone is set before the first
// page (the first time, the page is loaded once more with it). Electron sets it the way Chromium's own developer
// tools emulate a time zone (Emulation.setTimezoneOverride), for this window only.
const fs = require('fs');

const isCountry = c => typeof c === 'string' && /^[A-Za-z]{2}$/.test(c);
const canon = zone => { try { return new Intl.DateTimeFormat('en-US', { timeZone: zone }).resolvedOptions().timeZone; } catch { return ''; } };

// the country's zones, as Chromium knows them ('US' → America/Adak … Pacific/Honolulu); [] for anything else
function zonesOf(country) {
  if (!isCountry(country)) return [];
  try {
    const l = new Intl.Locale('und-' + country.toUpperCase());
    const z = typeof l.getTimeZones === 'function' ? l.getTimeZones() : l.timeZones;   // (Chromium / older V8, as in Node 22)
    return Array.isArray(z) ? z : [];
  } catch { return []; }
}

// minutes east of UTC, in that zone at that moment
function offsetOf(zone, at) {
  try {
    const m = /GMT(?:([+-])(\d\d):(\d\d))?/.exec(new Intl.DateTimeFormat('en-US', { timeZone: zone, timeZoneName: 'longOffset' }).format(at));
    return m && m[1] ? (m[1] === '-' ? -1 : 1) * (+m[2] * 60 + +m[3]) : 0;
  } catch { return 0; }
}

// the zone to give the window: '' when the computer's own fits the country (or the country is unknown), else
// the country's zone whose clock is nearest the computer's
function zoneFor(country, systemZone, at = new Date()) {
  const zones = zonesOf(country);
  if (!zones.length) return '';
  const own = canon(systemZone);
  if (own && zones.some(z => canon(z) === own)) return '';
  const mine = own ? offsetOf(own, at) : 0;
  return zones.map(z => [z, Math.abs(offsetOf(z, at) - mine)]).sort((a, b) => a[1] - b[1])[0][0];
}

// keeps the window's zone right: before its first page (the country of the last start) and after each YouTube
// Music page (the country it says now; a change loads the page once more). Resolves `ready` when the first page
// may load. Nothing is attached or set while the computer's own zone fits.
function keepZone(wc, { file, systemZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone, now = () => new Date() }) {
  let given = '', broken = false;
  let country = '';
  try { const c = fs.readFileSync(file, 'utf8').trim(); if (isCountry(c)) country = c.toUpperCase(); } catch {}
  const give = async zone => {
    if (zone === given || broken) return false;
    try {
      if (!wc.debugger.isAttached()) wc.debugger.attach('1.3');
      await wc.debugger.sendCommand('Emulation.setTimezoneOverride', { timezoneId: zone });   // ('' = the computer's own again)
      given = zone;
      return true;
    } catch { broken = true; return false; }   // (another debugger, say: the window works as before)
  };
  wc.on('did-finish-load', async () => {
    if (!/^https:\/\/music\.youtube\.com\//.test(wc.getURL())) return;
    let c;
    try { c = await wc.executeJavaScript("(window.ytcfg && ytcfg.get && ytcfg.get('INNERTUBE_CONTEXT_GL')) || ''"); } catch { return; }
    if (!isCountry(c) || !zonesOf(c).length) return;
    c = c.toUpperCase();
    if (c !== country) { country = c; try { fs.writeFileSync(file, c); } catch {} }
    if (await give(zoneFor(c, systemZone(), now()))) wc.reload();
  });
  const ready = country ? give(zoneFor(country, systemZone(), now())) : Promise.resolve();
  return { ready: ready.then(() => {}, () => {}) };
}

module.exports = { zonesOf, zoneFor, keepZone };
