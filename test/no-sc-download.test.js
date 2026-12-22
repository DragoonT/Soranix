'use strict';
// SoundCloud's rules for apps don't allow downloading its songs: no button or menu entry offers it.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8');

test('SoundCloud songs, your own files and radio have no download', () => {
  const src = read('ytm.js');
  const { canDl } = new Function(`${/^const svcOfRow = .*$/m.exec(src)[0]}\n${/^const canDl = .*$/m.exec(src)[0]}\nreturn { canDl };`)();
  for (const uri of ['sc:tracks:1', 'file:C:/a.mp3', 'ti:s1']) assert.equal(canDl({ uri }), false, uri);
  for (const uri of ['spotify:track:1', 'ytm:abc', 'nd:1', 'px:1', 'jf:1']) assert.equal(canDl({ uri }), true, uri);
});

test('every download button asks canDl', () => {
  const app = read('app.js');
  assert.match(app, /canDl\(r\)\) \? `<button class="np-dl lib-dl"/, 'the library');
  assert.match(app, /tracks\.some\(canDl\) && \{ label: tracks\.length > 1 \? `Download/, 'the right-click menu');
  assert.match(app, /songs\.some\(canDl\)/, 'My playlists');
  assert.match(app, /\$\('#np-dl'\)\.style\.display = t && !canDl\(t\)/, 'Now Playing');
  assert.match(read('style.css'), /body\.svc-sc #np-dl\{display:none\}/, 'Now Playing with nothing playing');
});
