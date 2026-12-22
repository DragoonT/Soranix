// Pandora's Discover: your stations, then your top genres (pandora-main.js topGenres): Pandora's
// genre categories that match your stations' genres, the most of your stations first.
const test = require('node:test');
const assert = require('node:assert/strict');
// (Electron is a stand-in: nothing is installed for the tests)
const Module = require('node:module'), realLoad = Module._load;
Module._load = function (req, ...rest) { return req === 'electron' ? { safeStorage: {} } : realLoad.call(this, req, ...rest); };
const { topGenres } = require('../pandora-main');
Module._load = realLoad;

const cats = names => names.map(n => ({ categoryName: n, stations: [] }));
const CATEGORIES = cats(['2010s', 'African', 'Blues', 'Christian and Gospel', 'Classical', 'Classics', 'Country', 'Dance/Electronic', 'Family', 'Jazz', 'New Music', "R&B/Soul/Funk", 'Reggae', 'Rock', "Today's Music", 'Women in Music']);
const st = (genre, more = {}) => ({ stationName: 'x', genre, ...more });
// (like the stations of an account seen in testing: mostly Rock and Country)
const MINE = [
  ...Array(18).fill(st(['Rock'])), ...Array(13).fill(st(['Country'])), ...Array(7).fill(st(['Dance / Electronica'])),
  ...Array(3).fill(st(['Jazz'])), st(['Jazz', 'Holiday']), ...Array(3).fill(st(['Bluegrass'])), ...Array(2).fill(st(['R&B / Soul'])),
  ...Array(2).fill(st(["Children's"])), st(['Reggae']), st(['Christian']), st(['Classical']), st(['Blues']), st([]), st(undefined),
  st(['Rock', 'Country'], { isQuickMix: true }),
];

test('your genres, the most of your stations first; Pandora\'s names matched to its categories', () => {
  assert.deepEqual(topGenres(MINE, CATEGORIES).map(c => c.categoryName),
    ['Rock', 'Country', 'Dance/Electronic', 'Jazz', "R&B/Soul/Funk", 'Blues', 'Christian and Gospel', 'Classical', 'Reggae']);
});

test('the best n; a tie keeps Pandora\'s order', () => {
  assert.deepEqual(topGenres(MINE, CATEGORIES, 3).map(c => c.categoryName), ['Rock', 'Country', 'Dance/Electronic']);
  assert.deepEqual(topGenres([st(['Reggae']), st(['Blues'])], CATEGORIES).map(c => c.categoryName), ['Blues', 'Reggae']);
});

test('nothing guessed: a genre with no category, "music" and "new" alone match nothing; Shuffle doesn\'t count', () => {
  assert.deepEqual(topGenres([st(['Holiday']), st(['Bluegrass']), st(["Children's"]), st(['New Music Mix'])], CATEGORIES), []);
  assert.deepEqual(topGenres([st(['Rock'], { isQuickMix: true })], CATEGORIES), []);
  assert.deepEqual(topGenres([], CATEGORIES), []);
  assert.deepEqual(topGenres(null, null), []);
  assert.equal(topGenres([st(['Classical'])], CATEGORIES).map(c => c.categoryName).join(), 'Classical', 'Classical, not Classics');
});

// (Pandora's song servers don't let the page read the sound: with the equalizer on, a song played
//  silent; the desktop now allows it before a song plays, as for Radio's stations)
test('a Pandora song lets the page read its sound first (the equalizer hears it)', () => {
  const fs = require('fs'), path = require('path');
  // (what Pandora is asked is in pandora-core.js, shared with Android; the desktop's part in pandora-main.js)
  const core = fs.readFileSync(path.join(__dirname, '..', 'pandora-core.js'), 'utf8');
  const src = fs.readFileSync(path.join(__dirname, '..', 'pandora-main.js'), 'utf8');
  const stream = /async stream\(id\) \{[\s\S]*?\n {4}\},/.exec(core)[0];
  assert.match(stream, /onStream\(\);\s*return \{ url: t\.url/, 'just before the song\'s address is given');
  assert.match(core, /function create\(\{ post: httpPost, blowfish, store, onStream = \(\) => \{\} \}\)/);
  assert.match(src, /create\(\{ post, blowfish, store, onStream \}\)/);
  assert.match(src, /function register\(ipcMain, app, \{ onStream = \(\) => \{\} \} = \{\}\)/);
  assert.match(fs.readFileSync(path.join(__dirname, '..', 'main.js'), 'utf8'), /require\('\.\/pandora-main'\)\.register\(ipcMain, app, \{ onStream: allowRadioSound \}\)/);
});
