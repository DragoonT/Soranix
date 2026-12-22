// Linux: soranix: links for an AppImage (mac-linux.js). Without them the browser can't come back from
// SoundCloud's sign-in page.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs'), os = require('os'), path = require('path'), Module = require('module'), cp = require('child_process');

test('an AppImage gets a link entry while a sign-in waits, and it goes afterwards', async () => {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'soranix-links-')), ran = [];
  const load = Module._load, exec = cp.execFile, before = { APPIMAGE: process.env.APPIMAGE, XDG_DATA_HOME: process.env.XDG_DATA_HOME };
  const app = { isPackaged: true, getPath: () => home, on() {}, whenReady: () => new Promise(() => {}), commandLine: { hasSwitch: () => false } };
  Module._load = function (id, ...rest) { return id === 'electron' ? { app } : load.call(this, id, ...rest); };
  cp.execFile = (cmd, args, _o, done) => { ran.push([cmd, ...args]); done(null, '', ''); };
  process.env.APPIMAGE = '/home/bo/My Apps/Soranix.AppImage'; process.env.XDG_DATA_HOME = home;
  try {
    delete require.cache[require.resolve('../mac-linux.js')];
    const { signInLinks } = require('../mac-linux.js'), file = path.join(home, 'applications', 'soranix-signin.desktop');
    await signInLinks(true);
    const text = fs.readFileSync(file, 'utf8');
    assert.match(text, /^Exec="\/home\/bo\/My Apps\/Soranix\.AppImage" --ozone-platform=x11 %u$/m);
    assert.match(text, /^MimeType=x-scheme-handler\/soranix;$/m);
    assert.deepEqual(ran, [['xdg-mime', 'default', 'soranix-signin.desktop', 'x-scheme-handler/soranix']]);
    await signInLinks(false);
    assert.equal(fs.existsSync(file), false);
  } finally {
    Module._load = load; cp.execFile = exec;
    for (const [k, v] of Object.entries(before)) if (v === undefined) delete process.env[k]; else process.env[k] = v;
    fs.rmSync(home, { recursive: true, force: true });
  }
});
