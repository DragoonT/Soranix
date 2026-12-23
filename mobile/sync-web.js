// Copies the Soranix page (the same files the desktop app serves to its window) into the app's assets,
// into the Android app's assets (the app serves them to its page). Run before every Android build.
const fs = require('fs'), path = require('path');
// (SORANIX_WWW: somewhere else, for the tests: test/www.test.js)
const ROOT = path.join(__dirname, '..'), OUT = process.env.SORANIX_WWW || path.join(__dirname, 'android', 'app', 'src', 'main', 'assets', 'public');
const FILES = ['ytm-bridge.js', 'navidrome-main.js', 'plex-main.js', 'radio-main.js', 'tunein-main.js', 'eq-frame.js', 'pandora-core.js', 'index.html', 'i18n.js', 'app.js', 'ytm.js', 'spf.js', 'local.js', 'chat.js', 'navidrome.js', 'plex.js', 'radio.js', 'tunein.js', 'search-commands.js', 'services.js', 'remote.js', 'api.js', 'pandora.js',
  'import-dl.js', 'skin.js', 'versions.js', 'style.css', 'manifest.json', 'jellyfin.js', 'yandex.js',
  'display-layout.js', 'skin-windows.js', 'skin-parts.js', 'wal.js', 'wmz-script.js', 'wmz.js', 'viz-more.js', 'list-sort.js', 'text-fonts.js', 'settings-win.js', 'skin-browser.js', 'guide.js'];
fs.rmSync(OUT, { recursive: true, force: true });
fs.mkdirSync(OUT, { recursive: true });
for (const f of FILES) fs.copyFileSync(path.join(ROOT, f), path.join(OUT, f));
fs.copyFileSync(path.join(__dirname, 'soundcloud-main.js'), path.join(OUT, 'soundcloud-main.js'));   // (the Android app's own, for now)
for (const dir of ['icons', 'vendor', 'locales']) fs.cpSync(path.join(ROOT, dir), path.join(OUT, dir), { recursive: true });
// the skins that come with Soranix, and their list (android-skins.js reads it)
fs.mkdirSync(path.join(OUT, 'skins'));
const skins = fs.readdirSync(path.join(ROOT, 'skins')).filter(f => /\.wsz$/i.test(f)).sort((a, b) => a.localeCompare(b));
for (const f of [...skins, 'CREDITS.txt']) if (fs.existsSync(path.join(ROOT, 'skins', f))) fs.copyFileSync(path.join(ROOT, 'skins', f), path.join(OUT, 'skins', f));
fs.writeFileSync(path.join(OUT, 'skins', 'list.json'), JSON.stringify(skins));
// the hidden pages' start scripts (android-hidden.js): the desktop's preload scripts run what's in
// webFrame.executeJavaScript(`...`) before each page; here that text goes in as it is
fs.mkdirSync(path.join(OUT, 'hidden'));
for (const [from, to] of [['spw-preload.js', 'spw-start.js'], ['ytm-preload.js', 'ytm-start.js']]) {
  const src = fs.readFileSync(path.join(ROOT, from), 'utf8');
  const m = /webFrame\.executeJavaScript\(`([\s\S]*)`\);\s*$/.exec(src);
  if (!m) throw new Error(from + ': its page script was not found');
  fs.writeFileSync(path.join(OUT, 'hidden', to), eval('`' + m[1] + '`'));   // (the template's own escapes, as Electron reads them)
}
// the Android pieces (android.js: window.desktop for Android) load before the page's own scripts
for (const f of fs.readdirSync(path.join(__dirname, 'web'))) fs.copyFileSync(path.join(__dirname, 'web', f), path.join(OUT, f));
let html = fs.readFileSync(path.join(OUT, 'index.html'), 'utf8');
html = html.replace('<script src="ytm.js"></script>', ['<script src="android.js"></script>', '<link rel="stylesheet" href="android.css">',
  '<script src="android-skins.js"></script>', '<script src="android-node.js"></script>', '<script src="android-local.js"></script>', '<script src="android-hidden.js"></script>', '<script src="eq-frame.js"></script>', '<script src="pandora-core.js"></script>', '<script src="android-pandora.js"></script>', '<script src="ytm.js"></script>'].join('\n'));
html = html.replace('<script src="radio.js"></script>', '<script src="radio.js"></script>\n<script src="android-radio.js"></script>');
html = html.replace('<script src="tunein.js"></script>', '<script src="tunein.js"></script>\n<script src="android-tunein.js"></script>');
html = html.replace('<script src="app.js"></script>', '<script src="app.js"></script>\n<script src="android-audio.js"></script>');
fs.writeFileSync(path.join(OUT, 'index.html'), html);
console.log('the app\'s page is ready:', fs.readdirSync(OUT).length, 'entries');
