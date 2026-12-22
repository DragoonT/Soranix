/* The Local player's folders, read in the background: finds the music files, and reads the tags of
   the new and changed ones. main.js calls scanInBackground(); this same file is the worker thread
   that does the reading, so a big music folder never holds up the windows or the music.
   job: { folders, files, known: { path: 'mtime:size:tags version' }, force }
   answer: [[path, tags]] for every music file found; tags is null when the file is as it was, or
   can't be read just now (another program has it open): it's kept as it was, and tried again next time. */
const fs = require('fs');
const path = require('path');
const { Worker, isMainThread, parentPort, workerData } = require('worker_threads');
const { PLAYABLE_EXT, UNSUPPORTED_EXT, TAGS_V, readTags } = require('./local-tags');

const isMusic = name => { const ext = path.extname(name).toLowerCase(); return PLAYABLE_EXT.has(ext) || UNSUPPORTED_EXT.has(ext); };
const stamp = c => `${c.mtimeMs}:${c.size}:${c.v}`;

function walk(dir, found) {
  let entries;
  try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { return; }
  for (const e of entries) {
    if (e.name.startsWith('.')) continue;
    const full = path.join(dir, e.name);
    if (e.isDirectory()) walk(full, found);
    else if (e.isFile() && isMusic(e.name)) found.add(path.resolve(full));
  }
}
/* told(n, all): how far it is, now and then */
function scan({ folders, files, known = {}, force = false }, told) {
  const found = new Set(), out = [], covers = new Map();
  for (const f of folders) walk(f, found);
  // (a file that is only locked for now stays in the list)
  for (const f of files) { try { if (isMusic(f) && fs.statSync(f).isFile()) found.add(path.resolve(f)); } catch (e) { if (e.code !== 'ENOENT' && known[path.resolve(f)]) found.add(path.resolve(f)); } }
  let last = Date.now(), n = 0;
  for (const fp of found) {
    n++;
    const unread = e => { if (known[fp] && e.code !== 'ENOENT') out.push([fp, null]); };
    let st; try { st = fs.statSync(fp); } catch (e) { unread(e); continue; }
    if (!force && known[fp] === stamp({ mtimeMs: st.mtimeMs, size: st.size, v: TAGS_V })) { out.push([fp, null]); continue; }
    try {
      const c = readTags(fp, false, covers);
      delete c.cover; delete c.lyrics;
      out.push([fp, c]);
    } catch (e) { unread(e); continue; }
    if (told && Date.now() - last > 500) { last = Date.now(); told(n, found.size); }
  }
  return out;
}

/* the same, in a worker thread (if one can't start: here, as before) */
function scanInBackground(job, told) {
  return new Promise(done => {
    let over = false, w;
    const end = v => { if (over) return; over = true; done(v || scan(job)); };
    try { w = new Worker(__filename, { workerData: { localScan: job } }); } catch { return end(); }
    w.on('message', m => (m.found ? end(m.found) : told?.(m.n, m.all)));
    w.on('error', () => end());
    w.on('exit', () => end());
  });
}

if (!isMainThread && workerData?.localScan) parentPort.postMessage({ found: scan(workerData.localScan, (n, all) => parentPort.postMessage({ n, all })) });
module.exports = { scan, scanInBackground, stamp };
