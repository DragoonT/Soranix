// Used by smoke-test.js: tries what mac-linux.js does (balance, lowering the music while someone
// talks, copied links, spotify: links, tray, start-up, the visualizers' sound, updates) in the running app.
const { execFileSync, spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const LINUX = process.platform === 'linux';

// 30 seconds of a plain tone, the same left and right
function tone(file) {
  const rate = 8000, n = rate * 30, b = Buffer.alloc(44 + n * 4);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n * 4, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(2, 22);
  b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate * 4, 28); b.writeUInt16LE(4, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(n * 4, 40);
  for (let i = 0; i < n; i++) { const v = Math.round(12000 * Math.sin(i / rate * 2 * Math.PI * 440)); b.writeInt16LE(v, 44 + i * 4); b.writeInt16LE(v, 46 + i * 4); }
  if (file) fs.writeFileSync(file, b);
  return b;
}

module.exports = async call => {
  const out = [];
  const js = async code => {
    const r = await Promise.race([sleep(25000).then(() => ({ result: { result: { value: { error: 'no answer in 25 seconds' } } } })), call('Runtime.evaluate', { expression: `(async () => { ${code} })()`, awaitPromise: true, returnByValue: true, userGesture: true })]);
    if (r.result?.exceptionDetails) return { error: r.result.exceptionDetails.exception?.description || r.result.exceptionDetails.text };
    return r.result?.result?.value;
  };
  const check = async (what, code, good) => { const got = await js(code); out.push([what, !got?.error && good(got), got]); };
  const near = (a, b) => Array.isArray(a) && a.every((x, i) => Math.abs(x - b[i]) < 0.02);

  // a song playing in the page, with a meter on each side
  const playing = await js(`const b = Uint8Array.from(atob('${tone().toString('base64')}'), c => c.charCodeAt(0));
    const a = window.__tone = new Audio(URL.createObjectURL(new Blob([b], { type: 'audio/wav' }))); a.loop = true; await a.play(); return 'playing';`);
  if (playing !== 'playing') console.log('test tone:', JSON.stringify(playing));
  await check('balance, all the way left', `window.desktop.setBalance(-100); await new Promise(r => setTimeout(r, 1500));
    const E = window.__sxEq; if (!E.out) return 'not in use'; if (E.ctx.state !== 'running') return 'sound is ' + E.ctx.state;
    const s = E.ctx.createChannelSplitter(2); E.out.merge.connect(s);
    const m = [0, 1].map(i => { const n = E.ctx.createAnalyser(); s.connect(n, i); return n; });
    await new Promise(r => setTimeout(r, 1000));
    return m.map(n => { const f = new Float32Array(n.fftSize); n.getFloatTimeDomainData(f); return Math.max(...f.map(Math.abs)); });`,
  g => g[0] > 0.1 && g[1] < 0.01);
  // is it the player or this machine? where the song and the sound system are, and a tone made on the spot
  if (!LINUX) console.log('sound details:', JSON.stringify(await js(`const E = window.__sxEq, t = [__tone.currentTime, E.ctx.currentTime];
    await new Promise(r => setTimeout(r, 1000));
    const o = E.ctx.createOscillator(), n = E.ctx.createAnalyser(), m = E.ctx.createAnalyser();
    o.connect(E.out.at); E.out.l.connect(m); o.connect(n); o.start(); await new Promise(r => setTimeout(r, 1000));
    const peak = x => { const f = new Float32Array(x.fftSize); x.getFloatTimeDomainData(f); return Math.max(...f.map(Math.abs)); };
    const res = { song: [t[0], __tone.currentTime], clock: [t[1], E.ctx.currentTime], state: E.ctx.state, tone: peak(n), left: peak(m), vol: __tone.volume, muted: __tone.muted, media: E.media.size };
    o.stop(); return res;`)));
  await js('window.desktop.setBalance(0)');

  // (they rest while no song plays, and this tone isn't one: woken as a song does)
  await check("the visualizers hear the computer's sound", 'const ok = await startAudioCapture(); audWake(); await new Promise(r => setTimeout(r, 3000)); return ok && !AUD.rest && audioLive();', g => g === true);
  await js('window.__tone.pause()');

  if (LINUX) {
    await js('window.desktop.setDuck(80)');
    const wav = path.join(os.tmpdir(), 'voice.wav'); tone(wav);
    const talk = spawn('paplay', ['--client-name=Discord', wav], { stdio: 'inherit' });
    await sleep(4000);
    await check('music gets lower while someone talks', 'return window.__sxEq.mix', g => near(g, [0.2, 0.2]));
    talk.kill(); await sleep(3000);
    await check('and comes back afterwards', 'return window.__sxEq.mix', g => near(g, [1, 1]));
    await js('window.desktop.setDuck(0)');
  }

  await js('window.desktop.onLink(m => { window.__link = m; }); window.desktop.linkWatch(true)');
  await sleep(2500);
  const link = 'https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC';
  try { execFileSync(LINUX ? 'xclip' : 'pbcopy', LINUX ? ['-selection', 'clipboard'] : [], { input: link, stdio: ['pipe', 'ignore', 'ignore'], timeout: 5000 }); } catch (e) { console.log('copy:', e.message); }
  await sleep(3000);
  await check('copied music links are noticed', 'return window.__link || null', g => g?.type === 'copied' && g.text === link);

  await check('spotify: links can open in Soranix', 'return window.desktop.spotifyLinks(true)', g => g?.on === true);
  if (LINUX) {
    await js('window.__link = null');
    try { execFileSync('xdg-open', ['spotify:track:4uLU6hMCjMI75M1A2tKUQC'], { timeout: 8000, stdio: 'ignore' }); } catch (e) { console.log('xdg-open:', e.message); }
    await sleep(3000);
    await check('and a clicked one arrives', 'return window.__link || null', g => g?.type === 'open' && /^spotify:/.test(g.text));
  }
  await check('and go back to the Spotify app', 'return window.desktop.spotifyLinks(false)', g => g?.on === false);

  await check('tray icon', 'return window.desktop.tray({ tray: true })', g => g?.tray === true);
  await check('open when the computer starts', 'return window.desktop.tray({ startup: true })', g => g?.startup === true);
  await check('and not any more', 'return window.desktop.tray({ startup: false, tray: false })', g => g?.startup === false);
  await check('update check', `return new Promise(r => { window.desktop.onUpdate(r); window.desktop.checkUpdate(); setTimeout(() => r('no answer'), 15000); })`, g => g?.state === 'none' || g?.state === 'available');
  return out;
};
module.exports.tone = tone;
