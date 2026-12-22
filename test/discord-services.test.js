// Discord activity (app.js): only Spotify Premium, YouTube Music and SoundCloud have it.
const test = require('node:test');
const assert = require('node:assert/strict');
const src = require('fs').readFileSync(require('path').join(__dirname, '..', 'app.js'), 'utf8');
const line = re => re.exec(src)[0];

test('Discord: its button and app id only with Spotify Premium, YouTube Music and SoundCloud', () => {
  const ids = { spotify: '1', ytm: '2', sc: '3', nd: '4' };
  const at = (svc, free = false) => new Function('YT', 'spfOn', 'LS',
    [line(/^const dcSvc = .*/m), line(/^const dcOff = .*/m), line(/^const dcAppId = .*/m), 'return [!dcOff(), dcAppId()];'].join('\n'))(
    { on: svc !== 'spotify', svc }, () => free, { get: () => ids });
  assert.deepEqual(at('spotify'), [true, '1']); assert.deepEqual(at('ytm'), [true, '2']); assert.deepEqual(at('sc'), [true, '3']);
  assert.deepEqual(at('spotify', true), [false, ''], 'Spotify Free');
  for (const s of ['lf', 'nd', 'px', 'jf', 'rb', 'pd', 'ti']) assert.deepEqual(at(s), [false, ''], s);
});
