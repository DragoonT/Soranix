// The Local player's folders, read in a worker thread (local-scan.js): the same answer as reading them
// here, only new and changed files read again, and a folder's cover looked for once.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { scan, scanInBackground, stamp } = require('../local-scan.js');
const { readTags } = require('../local-tags.js');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sx-scan-'));
const put = (f, data = 'not really audio') => { const p = path.join(dir, f); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, data); return p; };
const a = put('Album/Artist - One.mp3'), b = put('Album/Two.flac'), c = put('Other/Three.wma');
put('Album/cover.jpg'); put('Album/notes.txt'); put('.hidden/Four.mp3');
const single = put('Loose/Five.mp3'); put('Loose/Six.mp3');
const job = { folders: [path.join(dir, 'Album'), path.join(dir, 'Other'), path.join(dir, 'gone')], files: [single, path.join(dir, 'gone.mp3')] };
test.after(() => fs.rmSync(dir, { recursive: true, force: true }));

test('finds the music in the folders and the single files, and nothing else', () => {
  assert.deepEqual(scan(job).map(x => x[0]).sort(), [a, b, c, single].sort());
});
test('the tags are the ones readTags gives, without the cover and the lyrics', () => {
  const { cover, lyrics, ...want } = readTags(a), got = new Map(scan(job)).get(a);
  assert.deepEqual(got, want); assert.equal(got.artist, 'Artist'); assert.equal(got.hasCover, true);
});
test('the worker thread answers the same', async () => {
  assert.deepEqual(await scanInBackground(job), scan(job));
});
test('files read before and not changed are not read again', () => {
  const known = Object.fromEntries(scan(job).map(([fp, t]) => [fp, stamp(t)]));
  assert.ok(scan({ ...job, known }).every(x => x[1] === null));
  assert.ok(scan({ ...job, known, force: true }).every(x => x[1]));
  fs.writeFileSync(b, 'changed, and longer than it was');
  assert.deepEqual(scan({ ...job, known }).filter(x => x[1]).map(x => x[0]), [b]);
});
test('a song that cannot be opened now (another program has it) stays as it was; one that is gone does not', () => {
  const known = Object.fromEntries(scan(job).map(([fp, t]) => [fp, stamp(t)])), real = fs.openSync, lost = put('Album/Gone.mp3');
  known[lost] = known[a]; fs.rmSync(lost);
  fs.openSync = (p, ...rest) => { if (p === a) throw Object.assign(new Error('busy'), { code: 'EBUSY' }); return real(p, ...rest); };
  try {
    const got = new Map(scan({ ...job, known, force: true }));
    assert.equal(got.get(a), null); assert.ok(got.has(a), 'still in the answer'); assert.ok(got.get(b)); assert.ok(!got.has(lost));
    assert.ok(!new Map(scan(job)).has(a), 'never read before: nothing to keep');
  } finally { fs.openSync = real; }
});
test('a cover is looked for once in a folder', () => {
  const covers = new Map(); readTags(a, false, covers); const [one] = covers.values();
  covers.set(path.dirname(b), 'asked before'); assert.equal(readTags(b, false, covers).folderCover, 'asked before'); assert.match(one, /cover\.jpg$/);
});
