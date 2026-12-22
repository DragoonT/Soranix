/* Soranix: music files and folders it was started with (double-clicked or "Open with" in the file
   manager, or on the command line; #82). "soranix song.mp3 ~/Music/Album" plays them, and with
   --enqueue they're added to the playlist window without disturbing what plays. */
const fs = require('fs');
const path = require('path');
const { fileURLToPath } = require('url');
const { PLAYABLE_EXT, UNSUPPORTED_EXT } = require('./local-tags.js');

const MAX = 5000;
/* { paths, add } or null. argv: with the program first; cwd: where it was started, for relative
   paths; skip: the app's own folder, which "electron ." names too */
function filesIn(argv, cwd, skip = '') {
  const paths = [], list = (argv || []).slice(1);
  const own = skip && path.resolve(skip);
  for (const a of list) {
    if (!a || a.startsWith('-') || paths.length >= MAX) continue;
    let p = a;
    if (/^file:/i.test(a)) { try { p = fileURLToPath(a); } catch { continue; } }
    else if (/^[a-z][a-z0-9+.-]+:/i.test(a)) continue;   // (a link; one letter and : is a Windows drive)
    p = path.resolve(cwd || '.', p);
    if (p === own || paths.includes(p)) continue;
    let st; try { st = fs.statSync(p); } catch { continue; }
    const ext = path.extname(p).toLowerCase();
    if (st.isDirectory() || (st.isFile() && (PLAYABLE_EXT.has(ext) || UNSUPPORTED_EXT.has(ext)))) paths.push(p);
  }
  return paths.length ? { paths, add: list.includes('--enqueue') } : null;
}
/* Some file managers start Soranix once for every file you picked: what comes within a moment is
   one list. give({ paths, add }) */
function gather(give, ms = 400) {
  let now = null, timer = 0;
  return f => {
    if (!f) return;
    if (now && now.add === f.add) now.paths.push(...f.paths.filter(p => !now.paths.includes(p)));
    else { if (now) give(now); now = { paths: [...f.paths], add: f.add }; }
    clearTimeout(timer);
    timer = setTimeout(() => { const n = now; now = null; give(n); }, ms);
  };
}
module.exports = { filesIn, gather };
