/* Soranix: your own server's certificate (Navidrome / Subsonic, Jellyfin; #100).
   A server at home behind Caddy or nginx often has a certificate no public authority signed. It's
   never accepted by itself: Soranix shows its fingerprint and asks, once. Your yes counts for that
   server name and that certificate only (server-certificates.json in the settings folder); another
   certificate there, or the same one anywhere else, is refused as before.
   What's kept is the certificate that signed the server's own, when the server sends it along, so
   renewing the server's own doesn't ask again; otherwise the server's own one.
   The page's songs and covers come through Chromium, so https answers are asked through Chromium
   here too (net.fetch): one check for both, and certificates you added to the system count. */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const print = pem => new crypto.X509Certificate(pem).fingerprint256;
// the certificates the server sent, its own first (Chromium's shape: { data: pem, issuerCert })
function chainOf(cert) {
  const out = [];
  for (let c = cert; c?.data && out.length < 8; c = c.issuerCert) {
    const x = new crypto.X509Certificate(c.data);
    if (out.some(y => y.fingerprint256 === x.fingerprint256)) break;
    out.push(x);
  }
  return out;
}
const signedBy = (a, b) => { try { return b.ca && a.checkIssued(b) && a.verify(b.publicKey); } catch { return false; } };
// how far up the chain each certificate really signed the one before it
const provenPart = chain => { let n = 1; while (n < chain.length && signedBy(chain[n - 1], chain[n])) n++; return chain.slice(0, n); };
const inDate = (x, now) => now >= Date.parse(x.validFrom) && now <= Date.parse(x.validTo);
const isFor = (x, host) => !!(/^[\d.]+$|:/.test(host) ? x.checkIP(host.replace(/^\[|\]$/g, '')) : x.checkHost(host));

/* Is this the certificate you said yes to? The server's own one: yes as it is (you saw it: also with
   another name in it, or past its date). One that signed it: the signatures have to be right (anyone
   can send a copy of it along), and the server's own has to be for this name, and in date. */
function accepts(pin, host, cert, now = Date.now()) {
  if (!pin) return false;
  try {
    const chain = provenPart(chainOf(cert)); if (!chain.length) return false;
    if (chain[0].fingerprint256 === pin) return true;
    return chain.slice(1).some(x => x.fingerprint256 === pin) && chain.every(x => inDate(x, now)) && isFor(chain[0], host);
  } catch { return false; }
}
// what to ask you about: the certificate that would be kept
function describe(host, cert, now = Date.now()) {
  const chain = provenPart(chainOf(cert)), own = chain[0], top = chain[chain.length - 1];
  const keep = chain.length > 1 && isFor(own, host) && chain.every(x => inDate(x, now)) ? top : own;
  const name = s => (/^CN=(.*)$/m.exec(s) || /^O=(.*)$/m.exec(s) || [])[1] || s.split('\n').pop() || '?';
  return { host, fingerprint: keep.fingerprint256, subject: name(own.subject), issuer: name(own.issuer), until: own.validTo };
}

let FILE = '', pins = {}, session = null, net = null, fresh = null, tries = 0;
/* Chromium remembers its answer about a certificate until Soranix closes, and nothing makes it ask
   again. So a server is looked at in a session of its own, thrown away after, before the app's own
   session meets it: that one only gets to see it after your yes. */
const refused = new Set();   // what the app's own session said no to: server name + certificate
const save = () => fs.writeFileSync(FILE, JSON.stringify(pins, null, 2), { mode: 0o600 });
const leafOf = cert => { try { return print(cert.data); } catch { return ''; } };
const checker = onNo => (req, done) => {
  // (-3: Chromium's own answer. Certificates it accepts are none of our business)
  if (req.verificationResult === 'net::OK' || req.errorCode === 0) return done(-3);
  const host = String(req.hostname).toLowerCase();
  if (accepts(pins[host], host, req.certificate)) return done(0);
  onNo(host, req.certificate);
  done(-3);
};
function start(app, electron) {
  FILE = path.join(app.getPath('userData'), 'server-certificates.json');
  try { pins = JSON.parse(fs.readFileSync(FILE, 'utf8')) || {}; } catch { pins = {}; }
  session = electron.session.defaultSession; net = electron.net;
  fresh = () => electron.session.fromPartition('server-check-' + (++tries));   // (in memory only)
  session.setCertificateVerifyProc(checker((host, cert) => { if (refused.size < 500) refused.add(host + ' ' + leafOf(cert)); }));
}
const hostOf = url => new URL(url).hostname.toLowerCase();
const isCertError = e => /ERR_CERT_/.test(String(e?.message || '') + String(e?.cause?.message || ''));

/* Before a login: what to ask you about the server's certificate, or null when it's fine. Nothing of
   yours is sent. yes: the fingerprint you were shown and said yes to; it counts if the server still
   has that certificate. */
async function look(url, yes = '') {
  if (!fresh || !/^https:/i.test(url)) return null;
  const host = hostOf(url), ses = fresh();
  let bad = null;
  ses.setCertificateVerifyProc(checker((h, cert) => { if (h === host) bad = cert; }));
  try { await ses.fetch(url, { method: 'HEAD', credentials: 'omit', cache: 'no-store', redirect: 'manual', signal: AbortSignal.timeout(15000) }); } catch {}
  ses.closeAllConnections().catch(() => {});
  if (!bad) return null;   // (fine, or not reached: the login says so)
  const ask = describe(host, bad);
  if (!yes) return ask;
  if (ask.fingerprint !== yes) throw new Error('The server\'s certificate changed meanwhile. Connect again.');
  pins[host] = yes; save();
  if (refused.has(host + ' ' + leafOf(bad))) throw new Error('The new certificate is trusted now. Close Soranix completely and start it again to use it.');
  return null;
}
function forget(url) { try { const host = hostOf(url); if (pins[host]) { delete pins[host]; save(); } } catch {} }

// fetch for your own server
async function serverFetch(url, opts = {}) {
  if (!net || !/^https:/i.test(url)) return fetch(url, opts);
  try { return await net.fetch(url, { ...opts, credentials: 'omit', cache: 'no-store', bypassCustomProtocolHandlers: true }); }
  catch (e) {
    if (!isCertError(e)) throw e;
    throw Object.assign(new Error('The server\'s certificate is not the one you trusted, or not from a known authority. Connect again to check it.'), { certificate: true });
  }
}

module.exports = { start, look, forget, serverFetch, accepts, describe, print };
