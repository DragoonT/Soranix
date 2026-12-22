/* Soranix: Pandora, the desktop app's part: the web requests, the Blowfish (Node's crypto) and
   your login, kept in pandora.json in Soranix's settings folder, only encrypted with the system
   keyring (Pandora's tokens run out after a few hours, so your e-mail and password are kept).
   Where there is no keyring (some Linux desktops) nothing is kept: you sign in again each time
   Soranix starts. What Pandora is asked, and how: pandora-core.js. */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { safeStorage } = require('electron');
const { create } = require('./pandora-core');

// Blowfish ECB, one 8-byte block at a time. (Electron's BoringSSL has no usable bf-ecb, but
// bf-cbc with a zero IV over a single block is the same thing.)
function blowfish(bytes, key, enc) {
  const buf = Buffer.from(bytes), out = Buffer.alloc(buf.length), iv = Buffer.alloc(8), k = Buffer.from(key);
  for (let i = 0; i < buf.length; i += 8) {
    const c = enc ? crypto.createCipheriv('bf-cbc', k, iv) : crypto.createDecipheriv('bf-cbc', k, iv);
    c.setAutoPadding(false);
    Buffer.concat([c.update(buf.subarray(i, i + 8)), c.final()]).copy(out, i);
  }
  return new Uint8Array(out);
}
async function post(url, text) {
  let r;
  try { r = await fetch(url, { method: 'POST', headers: { 'Content-Type': 'text/plain' }, body: text, signal: AbortSignal.timeout(30000) }); }
  catch { throw new Error('Could not reach Pandora.'); }
  try { return await r.json(); } catch { throw new Error(`Pandora answered ${r.status}, not an API answer.`); }
}

// (onStream: called before a song plays; main.js lets the page read its sound then, as for Radio's
//  stations: Pandora's song servers don't allow it, and with the equalizer on the song played silent)
function register(ipcMain, app, { onStream = () => {} } = {}) {
  const FILE = path.join(app.getPath('userData'), 'pandora.json');
  const canLock = () => { try { return safeStorage.isEncryptionAvailable(); } catch { return false; } };
  const store = {
    canLock,
    load() {
      const j = JSON.parse(fs.readFileSync(FILE, 'utf8'));
      return j.locked ? JSON.parse(safeStorage.decryptString(Buffer.from(j.data, 'base64'))) : null;
    },
    save(c) {
      const data = safeStorage.encryptString(JSON.stringify(c)).toString('base64');
      fs.writeFileSync(FILE, JSON.stringify({ locked: true, data }), { mode: 0o600 });
    },
    forget() { fs.rmSync(FILE, { force: true }); },
  };
  const pd = create({ post, blowfish, store, onStream });
  ipcMain.handle('pdapi', (_e, fn, args) => pd(fn, args));
}

module.exports = { register, topGenres: require('./pandora-core').topGenres };
