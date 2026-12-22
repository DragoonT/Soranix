// The artist window's details (app.js): a busy MusicBrainz isn't remembered as "no details".
const test = require('node:test');
const assert = require('node:assert/strict');
const src = require('fs').readFileSync(require('path').join(__dirname, '..', 'app.js'), 'utf8').replace(/\r\n/g, '\n');
const code = src.slice(src.indexOf('async function externalArtist('), src.indexOf('function placeArtistWin'));

test('artist details: kept when they were found, asked again when MusicBrainz was busy', async () => {
  let busy = true, asked = 0; const kept = {}, ART = { cache: new Map() };
  const mbGet = async p => { asked++; if (busy) throw new Error('MusicBrainz 503'); return p.startsWith('artist?') ? { artists: [{ id: 'm1', score: 100, name: 'Duo' }] } : { id: 'm1', relations: [] }; };
  const fetch = async () => ({ ok: true, json: async () => ({ type: 'standard', description: 'music duo', extract: 'A band.', content_urls: { desktop: { page: 'https://en.wikipedia.org/wiki/Duo' } } }) });
  const externalArtist = new Function('ART', 'DB', 'mbGet', 'sleep', 'fetch', 'LINK_KINDS', 'MUSIC_RE', code + '\nreturn externalArtist;')(
    ART, { get: async k => kept[k], set: (k, v) => { kept[k] = v; } }, mbGet, async () => {}, fetch, [], /music|band/i);
  const a = { id: 'name:duo', name: 'Duo', spotify: false };
  const first = await externalArtist(a);
  assert.equal(first.wiki.text, 'A band.'); assert.equal(first.mb, null); assert.deepEqual(kept, {}); assert.equal(ART.cache.size, 0);
  busy = false;
  assert.equal((await externalArtist(a)).mb.id, 'm1'); assert.equal(Object.keys(kept).length, 1);
  const n = asked; await externalArtist(a); assert.equal(asked, n, 'then it comes from what was kept');
});
