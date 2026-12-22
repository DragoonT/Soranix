// open-files.js: the music files and folders Soranix is started with (#82)
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { pathToFileURL } = require('url');
const { filesIn, gather } = require('../open-files.js');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'soranix-open-'));
test.after(() => fs.rmSync(dir, { recursive: true, force: true }));
const at = n => path.join(dir, n);
for (const n of ['a song #1.mp3', 'b.flac', 'notes.txt']) fs.writeFileSync(at(n), 'x');
fs.mkdirSync(at('Album'));

test('files, file:// links, folders and relative paths; nothing else', () => {
  const f = filesIn(['soranix', '--ozone-platform=x11', pathToFileURL(at('a song #1.mp3')).href, 'b.flac', at('notes.txt'), at('Album'), at('gone.mp3'), 'spotify:track:1', 'https://x.com/a.mp3', 'file://%zz'], dir);
  assert.deepEqual(f, { paths: [at('a song #1.mp3'), at('b.flac'), at('Album')], add: false });
});
test('--enqueue adds; no files: null; the app\'s own folder is not music', () => {
  assert.equal(filesIn(['soranix', '--enqueue', at('b.flac')], dir).add, true);
  assert.equal(filesIn(['soranix', '--tray'], dir), null);
  assert.equal(filesIn(['electron', at('Album')], dir, at('Album')), null);
  assert.equal(filesIn(['electron', '.'], dir, dir), null);
});
test('one start per file is still one list; adding and playing are kept apart', async () => {
  const got = [], g = gather(f => got.push(f), 20);
  g({ paths: ['a'], add: false }); g({ paths: ['b', 'a'], add: false }); g({ paths: ['c'], add: true }); g(null);
  await new Promise(r => setTimeout(r, 60));
  assert.deepEqual(got, [{ paths: ['a', 'b'], add: false }, { paths: ['c'], add: true }]);
});
