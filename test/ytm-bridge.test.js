// The YouTube Music window's requests (ytm-bridge.js): which Google account and which of its
// channels they speak for. The bridge only runs inside music.youtube.com, so these pieces are
// taken from the file and run on their own.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

const src = fs.readFileSync(path.join(__dirname, '..', 'ytm-bridge.js'), 'utf8');
function take(re, name) {
  const m = re.exec(src);
  assert.ok(m, `${name} in ytm-bridge.js`);
  return new Function(`${m[0]}\nreturn ${name};`)();
}
const apiHeaders = take(/^  const apiHeaders = [\s\S]*?\n  \};/m, 'apiHeaders');
const apiContext = take(/^  const apiContext = [\s\S]*?\n  \};/m, 'apiContext');

// the page's own settings (window.ytcfg), as YouTube Music fills them in
const ytcfg = vals => ({ get: k => vals[k] });
const CTX = { client: { clientName: 'WEB_REMIX', clientVersion: '1.2' }, user: { lockedSafetyMode: false } };
const ORIGIN = 'https://music.youtube.com';

test('one account, its own channel: the first account, no channel picked', () => {
  const h = apiHeaders(ytcfg({ SESSION_INDEX: 0 }), ORIGIN);
  assert.equal(h['x-goog-authuser'], '0');
  assert.equal(h['x-origin'], ORIGIN);
  assert.equal(h['content-type'], 'application/json');
  assert.ok(!('x-goog-pageid' in h));
});

test('a second channel of the account (issue #86): the requests speak for that channel', () => {
  const h = apiHeaders(ytcfg({ SESSION_INDEX: 0, DELEGATED_SESSION_ID: '1122334455' }), ORIGIN);
  assert.equal(h['x-goog-pageid'], '1122334455');
  const c = apiContext(ytcfg({ INNERTUBE_CONTEXT: CTX, DELEGATED_SESSION_ID: '1122334455' }));
  assert.equal(c.user.onBehalfOfUser, '1122334455');
  assert.equal(c.user.lockedSafetyMode, false, 'the rest of the page\'s context is kept');
  assert.equal(c.client.clientName, 'WEB_REMIX');
  assert.ok(!('onBehalfOfUser' in CTX.user), 'the page\'s own settings are not changed');
});

test('the second Google account signed in: its number, not the first one\'s', () => {
  assert.equal(apiHeaders(ytcfg({ SESSION_INDEX: 1 }), ORIGIN)['x-goog-authuser'], '1');
  assert.equal(apiHeaders(ytcfg({ SESSION_INDEX: '2' }), ORIGIN)['x-goog-authuser'], '2');
});

test('signed out or not known yet: the first account', () => {
  assert.equal(apiHeaders(ytcfg({}), ORIGIN)['x-goog-authuser'], '0');
  const c = apiContext(ytcfg({ INNERTUBE_CONTEXT: CTX }));
  assert.deepEqual(c, CTX, 'no channel: the page\'s context as it is');
});

test('a context without a user part still gets the channel', () => {
  const c = apiContext(ytcfg({ INNERTUBE_CONTEXT: { client: { clientName: 'WEB_REMIX' } }, DELEGATED_SESSION_ID: '99' }));
  assert.equal(c.user.onBehalfOfUser, '99');
});

// a player and its <video>, with the numbers seen on the real page
const clock = take(/^  const clock = [\s\S]*?\n  \};/m, 'clock');
const player = (id, time, dur, of = { videoId: id, lengthSeconds: String(dur) }) => ({
  getCurrentTime: () => time, getDuration: () => dur, getVideoData: () => ({ video_id: id }), getPlayerResponse: () => ({ videoDetails: of }) });

test('autoplay joined its song onto the last one (issue #102): the new song\'s own time and length', () => {
  assert.deepEqual(clock(player('b', 15.858, 229), { currentTime: 254.5, duration: 318.5 }), { pos: 15858, dur: 229000 });
});
test('just before the join: the song keeps its own length', () => {
  const p = player('a', 219.1, 258.594, { videoId: 'a', lengthSeconds: '239' });
  assert.deepEqual(clock(p, { currentTime: 219.1, duration: 258.594 }), { pos: 219100, dur: 239000 });
});
test('one song: the player\'s exact length; details of another song are not used', () => {
  assert.equal(clock(player('a', 3, 238.661, { videoId: 'a', lengthSeconds: '239' }), null).dur, 238661);
  assert.equal(clock(player('b', 3, 229, { videoId: 'a', lengthSeconds: '60' }), null).dur, 229000);
});
test('a player that is still loading: the page\'s video, or 0', () => {
  assert.deepEqual(clock({}, { currentTime: 2, duration: NaN }), { pos: 2000, dur: 0 });
  assert.deepEqual(clock({ getCurrentTime: () => undefined, getDuration: () => NaN }, null), { pos: 0, dur: 0 });
});

// your thumb on a song (issue #102), in the shape of the website's own answer
const thumbOf = new Function(/^  const walk = [\s\S]*?\n  \};/m.exec(src)[0] + '\n' + /^  const thumbOf = .*$/m.exec(src)[0] + '\nreturn thumbOf;')();
const about = (id, likeStatus) => ({ playerOverlays: { playerOverlayRenderer: { actions: [{ likeButtonRenderer: { target: { videoId: id }, likeStatus, likesAllowed: true } }] } } });
test('thumbs: up, down, none, and never another song\'s', () => {
  assert.equal(thumbOf(about('a', 'LIKE'), 'a'), 'LIKE');
  assert.equal(thumbOf(about('a', 'DISLIKE'), 'a'), 'DISLIKE');
  assert.equal(thumbOf(about('a', 'INDIFFERENT'), 'a'), '');
  assert.equal(thumbOf(about('b', 'LIKE'), 'a'), '');
  assert.equal(thumbOf({}, 'a'), '');
});

// what autoplay plays next (issue #102), in the shape of the page's own queue
const comingUp = new Function((/^  const txt = .*$/m.exec(src) || [''])[0] + '\n' + /^  const comingUp = [\s\S]*?\n  \};/m.exec(src)[0] + '\nreturn comingUp;')();
const q1 = id => ({ playlistPanelVideoRenderer: { videoId: id, title: { runs: [{ text: id }] } } });
const ids = (q, playing) => comingUp(q, playing).map(p => p.videoId).join();
const queue = (items, mix, sel, autoplay = true) => ({ items: items.map(q1), automixItems: mix.map(q1), selectedItemIndex: sel, autoplay });
test('autoplay: the songs after the one that plays', () => {
  assert.equal(ids(queue(['a'], ['b', 'c'], 0), 'a'), 'b,c');
  assert.equal(ids(queue(['a', 'b', 'c'], ['d'], 1), 'b'), 'c,d');
  assert.equal(ids(queue(['a', 'b'], ['c'], 0), 'b'), 'c');            // joined already, the page isn't there yet
});
test('autoplay: a song Soranix loaded, one played before, autoplay off, no queue', () => {
  assert.equal(ids(queue(['a', 'b'], ['c'], 1), 'x'), 'c');
  assert.equal(ids(queue(['a', 'b'], ['c'], 1), 'a'), 'c');
  assert.equal(ids(queue(['a', 'b'], ['c'], 0, false), 'a'), 'b');
  assert.equal(ids(undefined, 'a'), '');
});
