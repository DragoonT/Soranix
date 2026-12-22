// The Download window's YouTube link box (import-dl.js): what a pasted link stands for. And in the
// YouTube Music window (ytm-bridge.js): another version isn't the same song (#106), and YouTube
// Music's own next song isn't heard before Soranix's (#113). Taken from the files, run on their own.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

function take(file, re, name, deps = {}) {
  const m = re.exec(fs.readFileSync(path.join(__dirname, '..', file), 'utf8'));
  assert.ok(m, `${name} in ${file}`);
  return new Function(...Object.keys(deps), `${m[0]}\nreturn ${name};`)(...Object.values(deps));
}
const LINK_RE = take('ytm.js', /^const LINK_RE = .*;$/m, 'LINK_RE');
const SC_NOT_USER = take('ytm.js', /^const SC_NOT_USER = .*;$/m, 'SC_NOT_USER');
const parseMusicLink = take('ytm.js', /^function parseMusicLink\(text\) \{[\s\S]*?\n\}/m, 'parseMusicLink', { LINK_RE, SC_NOT_USER });
const idlRow = take('import-dl.js', /^const idlRow = [\s\S]*?\}\);$/m, 'idlRow');
const SONG = { videoId: 'dQw4w9WgXcQ', title: 'Song', artists: ['Singer'], dur: 1000 };
const linkOf = answers => {
  const asked = [];
  const webCall = async (svc, fn, id) => { asked.push([svc, fn, id]); return answers[fn]; };
  return { asked, read: take('import-dl.js', /^async function idlYtLink\(text\) \{[\s\S]*?\n\}/m, 'idlYtLink', { parseMusicLink, webCall, idlRow }) };
};

test('a song or video link: that one, also from a playlist', async () => {
  for (const url of ['https://www.youtube.com/watch?v=dQw4w9WgXcQ', 'https://youtu.be/dQw4w9WgXcQ?si=abc', 'https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123', 'youtube.com/shorts/dQw4w9WgXcQ']) {
    const l = linkOf({ song: SONG }), r = await l.read(url);
    assert.deepEqual(l.asked, [['ytm', 'song', 'dQw4w9WgXcQ']], url);
    assert.equal(r.title, '');
    assert.deepEqual(r.rows.map(x => [x.id, x.name, x.artist]), [['dQw4w9WgXcQ', 'Song', 'Singer']]);
  }
});

test('a playlist link: all its songs, with its name', async () => {
  const l = linkOf({ page: { title: 'Mine', songs: [SONG] }, playlist: [SONG, { ...SONG, videoId: 'aaaaaaaaaaa' }] });
  const r = await l.read('https://music.youtube.com/playlist?list=PLabc');
  assert.deepEqual(l.asked, [['ytm', 'page', 'VLPLabc'], ['ytm', 'playlist', 'PLabc']]);
  assert.equal(r.title, 'Mine'); assert.equal(r.rows.length, 2);
});

test('an album link: its songs carry its name and artist', async () => {
  const r = await linkOf({ page: { title: 'Album', sub: 'Band', songs: [SONG, { ...SONG, artists: [] }] } }).read('https://music.youtube.com/browse/MPREb_abc');
  assert.deepEqual(r.rows.map(x => [x.album, x.artist]), [['Album', 'Singer'], ['Album', 'Band']]);
});

test('links that can\'t be downloaded say why', async () => {
  const { read } = linkOf({ song: null, page: { title: 'x', songs: [] }, playlist: [] });
  await assert.rejects(read('hello'), /isn't a YouTube/);
  await assert.rejects(read('https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC'), /isn't a YouTube/);
  await assert.rejects(read('https://www.youtube.com/channel/UCabc'), /not an artist/);
  await assert.rejects(read('https://youtu.be/dQw4w9'), /isn't complete/);
  await assert.rejects(read('https://youtu.be/dQw4w9WgXcQ'), /private, removed/);
  await assert.rejects(read('https://www.youtube.com/playlist?list=PLabc'), /No songs there/);
});

test('official YouTube Music playlists open; a video\'s endless mix is just that video', () => {
  assert.equal(parseMusicLink('https://music.youtube.com/playlist?list=RDCLAK5uy_abc').kind, 'playlist');
  assert.equal(parseMusicLink('https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ').kind, 'song');
});

const videoOf = take('ytm-bridge.js', /^  const videoOf = [\s\S]*?\n  \};/m, 'videoOf');
test('a YouTube video that isn\'t music: its own title, channel and length', () => {
  const v = videoOf({ videoId: 'jNQXAC9IVRw', title: 'Me at the zoo', author: 'jawed', lengthSeconds: '19', thumbnail: { thumbnails: [{ url: 's' }, { url: 'b' }] } });
  assert.deepEqual([v.title, v.artists, v.dur, v.img, v.imgLarge], ['Me at the zoo', ['jawed'], 19000, 's', 'b']);
  assert.equal(videoOf(undefined), null);
});

const sameVersion = take('ytm-bridge.js', /^  const sameVersion = [\s\S]*?\n  \};/m, 'sameVersion');
test('a video of another version doesn\'t match the original song', () => {
  assert.equal(sameVersion('Gotye - Somebody That I Used To Know | Reggae Cover', 'Somebody That I Used To Know'), false);
  assert.equal(sameVersion('Song (Official Live Video)', 'Song'), false);
  assert.equal(sameVersion('Song (Live)', 'Song (Live)'), true);
  assert.equal(sameVersion('Artist - Song (Official Video)', 'Song'), true);
});

test('YouTube Music\'s own next song is silent until Soranix\'s is loaded', async () => {
  const window = {}, el = { muted: false }, now = { id: 'ours' };
  const deps = { window, P: () => ({ getVideoData: () => ({ video_id: now.id }) }), V: () => el };
  const { hold, unhold } = take('ytm-bridge.js', /^  const unhold = [\s\S]*?^  const hold = [\s\S]*?\n  \};/m, '{ hold, unhold }', deps);
  const wait = ms => new Promise(r => setTimeout(r, ms));
  hold('ours'); await wait(100);
  assert.equal(el.muted, false, 'the end of our song is heard');
  now.id = 'theirs'; await wait(100);
  assert.equal(el.muted, true);
  unhold(); assert.equal(el.muted, false, 'heard again for the next song');
  el.muted = true; hold('ours'); await wait(100); unhold();
  assert.equal(el.muted, true, 'muted by you: stays muted');
});
