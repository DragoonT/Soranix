// Mac and Linux versions of what Soranix does with small helpers or the registry on Windows:
// balance, lowering the music while someone talks, spotify: links and updates.
// main.js loads this file only on Mac and Linux, so the Windows app doesn't include it.
const { app } = require('electron');
const { spawn, execFile } = require('child_process');
const fs = require('fs');
const path = require('path');

const IS_MAC = process.platform === 'darwin';
const run = (cmd, args, opts = {}) => new Promise((res, rej) => execFile(cmd, args, { env: { ...process.env, LC_ALL: 'C' }, ...opts },
  (err, out, errOut) => (err ? rej(Object.assign(new Error(String(errOut || err.message).trim().split('\n').pop()), { code: err.code })) : res(String(out)))));
const quiet = p => p.catch(() => '');

// ---------------------------------------------------------------- balance and ducking
// Windows changes Soranix's volume in its mixer; here eq-frame.js does it, where the music plays.
// setMix(left, right, seconds) is given by main.js.
let setMix = () => {};
let pan = 0, duck = 0, talking = false, voiceAt = 0, timer = 0, scanAt = 0;
function mix(seconds) {
  const gain = talking ? 1 - duck / 100 : 1, p = pan / 100;
  setMix((p > 0 ? 1 - p : 1) * gain, (p < 0 ? 1 + p : 1) * gain, seconds);
}
function balance(v) { pan = v; mix(0.02); }
function setDuck(v) {
  duck = v;
  clearInterval(timer);
  if (!duck) { voiceStop(); if (talking) { talking = false; } mix(0.3); return; }
  timer = setInterval(() => {
    if (Date.now() - scanAt > 1000) { scanAt = Date.now(); voiceScan(); }
    // quiet for a moment after the last word, so the music doesn't pump up and down between words
    const now = Date.now() - voiceAt < 800;
    if (now !== talking) { talking = now; mix(now ? 0.08 : 0.35); }
  }, 100);
  if (talking) mix(0.08);
}

// is a voice chat app making sound?
// Linux: PulseAudio / PipeWire says which apps play, and lets one app's sound be listened to alone.
// Mac: helpers/voice-mac does the same with macOS's own sound taps (macOS 14.4 or newer).
const VOICE = /^(discord(ptb|canary)?|vesktop|ts3client.*|teamspeak.*|mumble|ms-?teams|teams.*|zoom.*|guilded|element.*|slack|skype.*)$/i;
const ears = new Map();   // sink input -> the program listening to it
let macEar = null;
function voiceStop() {
  for (const p of ears.values()) p.kill();
  ears.clear();
  try { macEar?.kill(); } catch {}
  macEar = null;
}
async function voiceScan() {
  if (IS_MAC) {
    const exe = path.join(__dirname, 'helpers', 'voice-mac');
    if (macEar || !fs.existsSync(exe)) return;
    const me = macEar = spawn(exe, [], { stdio: ['pipe', 'pipe', 'ignore'] });
    me.stdout.on('data', () => { voiceAt = Date.now(); });
    me.on('error', () => {});   // (an older macOS: tried once, until the setting changes)
    return;
  }
  const list = await quiet(run('pactl', ['list', 'sink-inputs']));
  if (!duck) return;
  const live = new Set();
  for (const block of list.split(/^Sink Input #/m).slice(1)) {
    const id = parseInt(block, 10);
    const names = [...block.matchAll(/application\.(?:name|process\.binary) = "([^"]*)"/g)].map(m => m[1]);
    if (!names.some(n => VOICE.test(n))) continue;
    live.add(id);
    if (ears.has(id)) continue;
    const p = spawn('parec', ['--monitor-stream=' + id, '--format=s16le', '--rate=8000', '--channels=1', '--latency-msec=100'], { stdio: ['ignore', 'pipe', 'ignore'] });
    ears.set(id, p);
    p.stdout.on('data', d => { for (let i = 0; i + 1 < d.length; i += 2) if (Math.abs(d.readInt16LE(i)) > 655) { voiceAt = Date.now(); return; } });
    p.on('error', () => {});
    p.on('exit', () => { if (ears.get(id) === p) ears.delete(id); });
  }
  for (const [id, p] of ears) if (!live.has(id)) { p.kill(); ears.delete(id); }
}

// ---------------------------------------------------------------- spotify: links open in Soranix
// what opened them before is kept and put back when it's turned off
const SP_SAVE = path.join(app.getPath('userData'), 'spotify-links.json');
const SP_TYPE = 'x-scheme-handler/spotify', SP_DESKTOP = 'soranix-links.desktop';
const launcher = (name, args, more = []) => ['[Desktop Entry]', 'Type=Application', 'Name=' + name, 'Icon=soranix',
  'Exec=' + [process.env.APPIMAGE || process.execPath, ...args].map(a => (/^[\w%@+=:,./-]+$/.test(a) ? a : `"${a}"`)).join(' '), ...more, ''].join('\n');
const ownArgs = () => [...(app.isPackaged ? [] : [__dirname]), ...(app.commandLine.hasSwitch('no-sandbox') ? ['--no-sandbox'] : []), '--ozone-platform=x11'];
async function spotifyLinks(on) {
  if (IS_MAC) {
    if (on) { fs.writeFileSync(SP_SAVE, '{}'); app.setAsDefaultProtocolClient('spotify'); }
    else { fs.rmSync(SP_SAVE, { force: true }); app.removeAsDefaultProtocolClient('spotify'); }
    return { on: on && app.isDefaultProtocolClient('spotify') };
  }
  const now = (await quiet(run('xdg-mime', ['query', 'default', SP_TYPE]))).trim();
  const apps = path.join(process.env.XDG_DATA_HOME || path.join(app.getPath('home'), '.local', 'share'), 'applications');
  const file = path.join(apps, SP_DESKTOP);
  if (on) {
    if (now && now !== SP_DESKTOP) fs.writeFileSync(SP_SAVE, JSON.stringify({ prev: now }));
    fs.mkdirSync(apps, { recursive: true });
    fs.writeFileSync(file, launcher('Soranix', [...ownArgs(), '%u'], ['NoDisplay=true', `MimeType=${SP_TYPE};`]));
    try { await run('xdg-mime', ['default', SP_DESKTOP, SP_TYPE]); }
    catch (e) { return { on: false, error: e.message }; }
    return { on: (await quiet(run('xdg-mime', ['query', 'default', SP_TYPE]))).trim() === SP_DESKTOP };
  }
  if (now === SP_DESKTOP) {
    let prev = ''; try { prev = JSON.parse(fs.readFileSync(SP_SAVE, 'utf8')).prev || ''; } catch {}
    if (prev) await quiet(run('xdg-mime', ['default', prev, SP_TYPE]));
  }
  fs.rmSync(file, { force: true });
  return { on: false };
}
// the Mac app says it can open spotify: links, so macOS may pick it by itself: only when asked to
if (IS_MAC) app.whenReady().then(() => { if (!fs.existsSync(SP_SAVE) && app.isDefaultProtocolClient('spotify')) app.removeAsDefaultProtocolClient('spotify'); });

// ---------------------------------------------------------------- soranix: links (Linux)
// The browser comes back from SoundCloud's sign-in page with one. The .deb brings its own menu entry
// for them; an AppImage has none, so it gets one while a sign-in waits.
const SIGN_TYPE = 'x-scheme-handler/soranix', SIGN_DESKTOP = 'soranix-signin.desktop';
async function signInLinks(on) {
  const apps = path.join(process.env.XDG_DATA_HOME || path.join(app.getPath('home'), '.local', 'share'), 'applications');
  const file = path.join(apps, SIGN_DESKTOP);
  if (!on) return fs.rmSync(file, { force: true });
  fs.mkdirSync(apps, { recursive: true });
  fs.writeFileSync(file, launcher('Soranix', [...ownArgs(), '%u'], ['NoDisplay=true', `MimeType=${SIGN_TYPE};`]));
  await run('xdg-mime', ['default', SIGN_DESKTOP, SIGN_TYPE]);
}

// ---------------------------------------------------------------- open when the computer starts (Linux)
const AUTOSTART = path.join(app.getPath('appData'), 'autostart', 'soranix.desktop');
function setLogin(on) {
  if (!on) return fs.rmSync(AUTOSTART, { force: true });
  fs.mkdirSync(path.dirname(AUTOSTART), { recursive: true });
  fs.writeFileSync(AUTOSTART, launcher('Soranix', [...ownArgs(), '--tray']));
}
const loginOn = () => fs.existsSync(AUTOSTART);

// ---------------------------------------------------------------- updates
// the file of a release this copy updates from (GitHub's own SHA-256 of it is checked)
function pickAsset(assets) {
  const end = IS_MAC ? `-${process.arch}.dmg` : process.env.APPIMAGE ? '.AppImage' : '.deb';
  return (assets || []).find(a => a.name.endsWith(end) && /^sha256:[0-9a-f]{64}$/i.test(a.digest || ''));
}
// installs the downloaded (and checked) file; Soranix is started again afterwards by main.js
async function install(file) {
  if (IS_MAC) {
    const dest = process.execPath.replace(/\/Contents\/MacOS\/[^/]+$/, '');
    if (!dest.endsWith('.app') || /^\/Volumes\/|\/AppTranslocation\//.test(dest)) throw new Error('move Soranix to the Applications folder first');
    const mount = fs.mkdtempSync(path.join(path.dirname(file), 'dmg-'));
    await run('hdiutil', ['attach', '-nobrowse', '-readonly', '-mountpoint', mount, file]);
    try { fs.rmSync(dest + '.new', { recursive: true, force: true }); await run('ditto', [path.join(mount, 'Soranix.app'), dest + '.new']); }
    finally { await quiet(run('hdiutil', ['detach', '-force', mount])); }
    fs.rmSync(dest + '.old', { recursive: true, force: true });
    fs.renameSync(dest, dest + '.old');
    try { fs.renameSync(dest + '.new', dest); } catch (e) { fs.renameSync(dest + '.old', dest); throw e; }
    fs.rmSync(dest + '.old', { recursive: true, force: true });
  } else if (process.env.APPIMAGE) {
    const to = process.env.APPIMAGE;
    fs.copyFileSync(file, to + '.new');
    fs.chmodSync(to + '.new', 0o755);
    fs.renameSync(to + '.new', to);
  } else {
    // the system asks for your password
    try { await run('pkexec', ['apt-get', 'install', '-y', file], { maxBuffer: 1e8 }); }
    catch (e) { throw new Error(e.code === 126 ? 'the password was not entered' : e.message); }
  }
  fs.rmSync(file, { force: true });
}

app.on('will-quit', () => { clearInterval(timer); voiceStop(); });
module.exports = { onMix: fn => { setMix = fn; }, balance, setDuck, spotifyLinks, signInLinks, setLogin, loginOn, pickAsset, install };
