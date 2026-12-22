/* Download songs (right-click a song > Download, My lists > Download, Import playlist > Download):
   songs are saved as audio files (M4A or MP3) with their title, artist, album, track number and
   cover written in, and a .m3u8 playlist next to them if you like.

   Two free programs do the work, run from here (never from the page):
   - yt-dlp (Unlicense) gets a song's audio from YouTube Music,
   - ffmpeg (GPL) writes the tags and the cover, and makes MP3s.
   Neither comes with Soranix: the first Download fetches them once from their official GitHub
   releases (yt-dlp/yt-dlp and yt-dlp/FFmpeg-Builds), checks each against the SHA-256 published in
   the same release, and keeps them in Soranix's own folder (tools). An ffmpeg already installed on
   the computer is used instead when there is one. yt-dlp can be updated from the Download window
   (it needs updating whenever YouTube changes something).

   Everything comes from YouTube Music, except SoundCloud songs: SoundCloud's rules for apps don't
   allow downloading them, so they're never downloaded.

   Navidrome songs are your own files: they're copied from your server as they are (FLAC stays
   FLAC, with the tags and cover already in it); yt-dlp and ffmpeg aren't needed for them.

   Only YouTube video ids (11 letters, digits, - and _) reach yt-dlp,
   and every program gets its arguments as a list (no shell), so nothing in a song's name can run
   as a command. */
const fs = require('fs'), os = require('os'), path = require('path'), crypto = require('crypto');
const { spawn } = require('child_process');

module.exports = function setupDownloads({ ipcMain, app, shell, getWin }) {
  const IS_WIN = process.platform === 'win32', IS_MAC = process.platform === 'darwin';
  const TOOLS = path.join(app.getPath('userData'), 'tools');
  const SET_FILE = path.join(app.getPath('userData'), 'downloads.json');
  const bin = n => path.join(TOOLS, n + (IS_WIN ? '.exe' : ''));
  const UA = { 'User-Agent': 'Soranix-Downloads' };
  const YT_REL = 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/';
  const YT_ASSET = IS_WIN ? 'yt-dlp.exe' : IS_MAC ? 'yt-dlp_macos' : 'yt-dlp_linux';
  const FF_REL = 'https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/';
  // (there's no official macOS build there: on a Mac, ffmpeg from Homebrew is used)
  const FF_ASSET = IS_WIN ? 'ffmpeg-master-latest-win64-gpl.zip' : IS_MAC ? null : 'ffmpeg-master-latest-linux64-gpl.tar.xz';
  const send = m => { const w = getWin(); if (w && !w.isDestroyed()) w.webContents.send('dl-event', m); };

  // ---------------------------------------------------------------- settings
  // (portable mode, main.js: everything stays in Soranix's own "data" folder)
  const PORTABLE = process.env.SORANIX_PORTABLE === '1';
  const DEF = { folder: PORTABLE ? path.join(app.getPath('userData'), 'Downloads') : path.join(app.getPath('music'), 'Soranix'), format: 'm4a', m3u: true };
  const tmpDir = () => {
    if (!PORTABLE) return os.tmpdir();
    fs.mkdirSync(app.getPath('temp'), { recursive: true, mode: 0o700 });
    return app.getPath('temp');
  };
  let SET = { ...DEF };
  try { Object.assign(SET, JSON.parse(fs.readFileSync(SET_FILE, 'utf8'))); } catch {}
  const saveSet = () => { try { fs.writeFileSync(SET_FILE, JSON.stringify(SET)); } catch {} };

  // ---------------------------------------------------------------- running a program
  // run(file, args, onLine): resolves { code, out, err }; each stdout / stderr line goes to onLine
  const kids = new Set();
  function run(file, args, onLine, owner) {
    return new Promise((resolve, reject) => {
      let p;
      try { p = spawn(file, args, { windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] }); } catch (e) { return reject(e); }
      kids.add(p); owner?.kids.add(p);
      let out = '', err = '', bufO = '', bufE = '';
      const lines = (buf, chunk, keep) => {
        buf += chunk; const parts = buf.split(/\r?\n|\r/); const rest = parts.pop();
        for (const l of parts) { keep(l); if (onLine) try { onLine(l); } catch {} }
        return rest;
      };
      p.stdout.setEncoding('utf8'); p.stderr.setEncoding('utf8');
      p.stdout.on('data', c => { bufO = lines(bufO, c, l => { out += l + '\n'; }); });
      p.stderr.on('data', c => { bufE = lines(bufE, c, l => { if (err.length < 20000) err += l + '\n'; }); });
      p.on('error', e => { kids.delete(p); owner?.kids.delete(p); reject(e); });
      p.on('close', code => { kids.delete(p); owner?.kids.delete(p); out += bufO; err += bufE; resolve({ code, out, err, killed: p.killed }); });
    });
  }

  // ---------------------------------------------------------------- the tools
  let ffPath = null;
  async function findFfmpeg() {
    if (ffPath && fs.existsSync(ffPath)) return ffPath;
    ffPath = null;
    if (fs.existsSync(bin('ffmpeg'))) return (ffPath = bin('ffmpeg'));
    // one already on the computer (PATH, or Homebrew's folders on a Mac)
    for (const c of ['ffmpeg', ...(IS_MAC ? ['/opt/homebrew/bin/ffmpeg', '/usr/local/bin/ffmpeg'] : [])]) {
      try { const r = await run(c, ['-hide_banner', '-version']); if (r.code === 0 && /ffmpeg version/i.test(r.out)) return (ffPath = c); } catch {}
    }
    return null;
  }
  async function ytdlpVersion() {
    if (!fs.existsSync(bin('yt-dlp'))) return '';
    try { const r = await run(bin('yt-dlp'), ['--version']); return r.code === 0 ? r.out.trim().split('\n')[0] : ''; } catch { return ''; }
  }
  async function status() {
    const ff = await findFfmpeg();
    return {
      settings: { ...SET }, ytdlp: await ytdlpVersion(), ffmpeg: !!ff, ffmpegOwn: ff === bin('ffmpeg'),
      // what the first Download fetches (MB, roughly)
      need: { ytdlp: fs.existsSync(bin('yt-dlp')) ? 0 : (IS_WIN ? 23 : 40), ffmpeg: ff ? 0 : FF_ASSET ? (IS_WIN ? 200 : 65) : -1 },
    };
  }
  // a release file, checked against the SHA-256 listed in the release's own checksum file
  async function fetchChecked(base, asset, sumsName, dest, label) {
    const sums = await fetch(base + sumsName, { headers: UA });
    if (!sums.ok) throw new Error(`could not read ${label}'s fingerprints (${sums.status})`);
    const line = (await sums.text()).split('\n').find(l => l.trim().split(/\s+/).pop()?.replace(/^\*/, '') === asset);
    const expect = (line || '').trim().split(/\s+/)[0].toLowerCase();
    if (!/^[0-9a-f]{64}$/.test(expect)) throw new Error(`${label}'s release lists no fingerprint for ${asset}`);
    const r = await fetch(base + asset, { headers: UA });
    if (!r.ok || !r.body) throw new Error(`could not download ${label} (${r.status})`);
    const hash = crypto.createHash('sha256'), out = fs.createWriteStream(dest);
    const total = +r.headers.get('content-length') || 0;
    let got = 0, last = -1;
    for await (const chunk of r.body) {
      hash.update(chunk); got += chunk.length;
      if (!out.write(chunk)) await new Promise(res => out.once('drain', res));
      const pct = total ? Math.floor(got * 100 / total) : 0;
      if (pct !== last) { last = pct; send({ type: 'tool', name: label, pct, mb: Math.round(got / 1048576) }); }
    }
    await new Promise((res, rej) => out.end(e => (e ? rej(e) : res())));
    if (hash.digest('hex') !== expect) { fs.rmSync(dest, { force: true }); throw new Error(`${label} didn't match its published fingerprint, so it wasn't kept`); }
  }
  let installing = null;
  function install(force) {
    if (!installing) installing = (async () => {
      fs.mkdirSync(TOOLS, { recursive: true });
      if (force === 'ytdlp' || !fs.existsSync(bin('yt-dlp'))) {
        const tmp = bin('yt-dlp') + '.new';
        await fetchChecked(YT_REL, YT_ASSET, 'SHA2-256SUMS', tmp, 'yt-dlp');
        if (!IS_WIN) fs.chmodSync(tmp, 0o755);
        fs.renameSync(tmp, bin('yt-dlp'));
      }
      if (!await findFfmpeg()) {
        if (!FF_ASSET) throw new Error('ffmpeg is needed: install it with Homebrew (brew install ffmpeg), then try again');
        const work = fs.mkdtempSync(path.join(TOOLS, 'ff-'));
        try {
          const arc = path.join(work, FF_ASSET);
          await fetchChecked(FF_REL, FF_ASSET, 'checksums.sha256', arc, 'ffmpeg');
          send({ type: 'tool', name: 'ffmpeg', pct: 100, unpack: true });
          // Windows 10 and 11 come with tar, which also opens .zip files
          const tar = IS_WIN ? path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe') : 'tar';
          const r = await run(tar, IS_WIN ? ['-xf', arc, '-C', work] : ['-xJf', arc, '-C', work]);
          if (r.code !== 0) throw new Error('could not unpack ffmpeg: ' + r.err.trim().split('\n').pop());
          const inner = path.join(work, FF_ASSET.replace(/\.(zip|tar\.xz)$/, ''), 'bin', IS_WIN ? 'ffmpeg.exe' : 'ffmpeg');
          if (!fs.existsSync(inner)) throw new Error('the ffmpeg download had no ffmpeg in it');
          fs.copyFileSync(inner, bin('ffmpeg'));
          if (!IS_WIN) fs.chmodSync(bin('ffmpeg'), 0o755);
          ffPath = null;
        } finally { fs.rmSync(work, { recursive: true, force: true }); }
      }
      return status();
    })().finally(() => { installing = null; });
    return installing;
  }

  // ---------------------------------------------------------------- file names
  const RESERVED = /^(con|prn|aux|nul|com\d|lpt\d)$/i;
  const safeName = s => {
    let n = String(s || '').replace(/[<>:"/\\|?*\u0000-\u001f]/g, '_').replace(/\s+/g, ' ').trim().replace(/[. ]+$/, '');
    if (n.length > 150) n = n.slice(0, 150).trim();
    return !n ? 'Untitled' : RESERVED.test(n) ? '_' + n : n;
  };
  // a song's file name (without its extension): the same for downloading and for the playlist
  const baseOf = it => safeName(`${it.artist || 'Unknown artist'} - ${it.title || it.id || 'Untitled'}`);
  // (Mac and Windows don't tell "Song" from "song", nor the two ways to write an accented letter)
  const sameName = n => n.normalize('NFC').toLowerCase();
  const isUnder = (child, parent) => { const r = path.relative(parent, child); return !!r && !r.startsWith('..') && !path.isAbsolute(r); };

  // ---------------------------------------------------------------- one song
  const lastError = text => {
    const l = String(text).split('\n').map(x => x.trim()).filter(Boolean);
    return (l.filter(x => /^ERROR:/.test(x)).pop() || l.pop() || 'it failed').replace(/^ERROR:\s*(\[[^\]]+\]\s*)?([\w-]{11}:\s*)?/, '').slice(0, 300);
  };
  async function getCover(url, dest, own = false) {   // (own: from your own server)
    if (!/^https:\/\//i.test(String(url || ''))) return false;
    try {
      const r = await (own ? require('./server-trust.js').serverFetch : fetch)(url, { headers: UA, signal: AbortSignal.timeout(15000) });
      if (!r.ok || !/^image\//.test(r.headers.get('content-type') || '')) return false;
      const b = Buffer.from(await r.arrayBuffer());
      if (b.length < 500 || b.length > 15 * 1048576) return false;
      fs.writeFileSync(dest, b); return true;
    } catch { return false; }
  }
  // what else can be in a download folder (the playlist, half-done files, pictures, lyrics...);
  // a song saved twice in different kinds: the playlist takes the first kind of AUDIO_EXTS
  const NOT_SONGS = /^\.(m3u8?|part|jpe?g|png|webp|gif|txt|lrc|nfo|cue|log|json|srt|vtt)$/i;
  const AUDIO_EXTS = ['m4a', 'mp3', 'flac', 'wav', 'aiff', 'aif', 'ogg', 'opus'];
  // a Navidrome, Plex or Jellyfin song: the original file, straight from your server
  async function ndSong(job, it, i, say) {
    const f = it.px
      ? await require('./plex-main.js').fileFor(it.px)
      : it.jf ? await require('./jellyfin-main.js').fileFor(it.jf)
      : await require('./navidrome-main.js').fileFor(it.nd);
    const ext = /^[a-z0-9]{2,5}$/.test(f.suffix) ? f.suffix : 'audio';
    const file = baseOf(it) + '.' + ext;
    const final = path.join(job.dir, file);
    if (fs.existsSync(final)) { job.files[i] = { file, it }; return say({ state: 'exists' }); }
    say({ state: 'downloading', pct: 0 });
    const r = await require('./server-trust.js').serverFetch(f.url, { signal: AbortSignal.timeout(30 * 60000) }).catch(() => { throw new Error('could not reach your server'); });
    if (!r.ok || !r.body) throw new Error(`your server answered ${r.status}`);
    const total = Number(r.headers.get('content-length')) || f.size || 0;
    fs.mkdirSync(job.dir, { recursive: true });
    const part = final + '.part', out = fs.createWriteStream(part);
    let got = 0, lastPct = -1;
    try {
      for await (const chunk of r.body) {
        if (job.cancelled) throw new Error('cancelled');
        if (!out.write(chunk)) await new Promise(ok => out.once('drain', ok));
        got += chunk.length;
        const pct = total ? Math.min(99, Math.floor(got * 100 / total)) : 0;
        if (pct !== lastPct) { lastPct = pct; say({ state: 'downloading', pct }); }
      }
      await new Promise((ok, no) => out.end(e => (e ? no(e) : ok())));
      fs.renameSync(part, final);
    } catch (e) { out.destroy(); fs.rmSync(part, { force: true }); throw e; }
    job.files[i] = { file, it };
    say({ state: 'done', file });
  }
  async function oneSong(job, it, i) {
    const say = m => send({ type: 'song', job: job.id, i, ...m });
    if (it.nd || it.px || it.jf) {
      try { return await ndSong(job, it, i, say); }
      catch (e) { return say({ state: job.cancelled ? 'cancelled' : 'error', error: String(e?.message || e) }); }
    }
    const ext = job.format === 'mp3' ? 'mp3' : 'm4a';
    const base = baseOf(it);
    const page = 'https://www.youtube.com/watch?v=' + it.id;
    // already in the folder
    const there = base + '.' + ext;
    if (fs.existsSync(path.join(job.dir, there))) { job.files[i] = { file: there, it }; return say({ state: 'exists', file: there }); }
    const work = fs.mkdtempSync(path.join(tmpDir(), 'soranix-dl-'));
    try {
      say({ state: 'downloading', pct: 0 });
      const fmt = ext === 'm4a' ? 'bestaudio[ext=m4a]/bestaudio' : 'bestaudio';
      const args = ['--ignore-config', '--no-playlist', '--no-warnings', '--no-mtime', '--no-part', '-f', fmt,
        '-o', path.join(work, 'a.%(ext)s'), '--no-simulate',
        '--print', 'after_move:SXJ %(.{filepath,format_id,format_note,abr,ext,genre,upload_date})j',
        '--progress', '--newline', '--progress-template', 'download:SXP %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s',
        ...(job.ff && job.ff !== 'ffmpeg' ? ['--ffmpeg-location', job.ff] : []),
        page];
      let lastPct = -1, r, info = null;
      // ("too many requests": one wait and one more try, not a hammering)
      for (let tries = 0; ; tries++) {
        info = null;
        r = await run(bin('yt-dlp'), args, l => {
          if (l.startsWith('SXJ ')) { try { info = JSON.parse(l.slice(4)); } catch {} return; }
          const m = l.match(/^SXP (\d+) (\S+) (\S+)/); if (!m) return;
          const total = +m[2] || +m[3] || 0, pct = total ? Math.min(99, Math.floor(+m[1] * 100 / total)) : 0;
          if (pct !== lastPct) { lastPct = pct; say({ state: 'downloading', pct }); }
        }, job);
        if (job.cancelled) throw new Error('cancelled');
        if (r.code === 0 || tries || !/\b429\b|too many requests/i.test(r.err + r.out)) break;
        say({ state: 'waiting', note: 'YouTube asked to slow down' });
        for (let k = 0; k < 30 && !job.cancelled; k++) await new Promise(res => setTimeout(res, 1000));
        if (job.cancelled) throw new Error('cancelled');
        say({ state: 'downloading', pct: 0 }); lastPct = -1;
      }
      const src = info?.filepath && fs.existsSync(info.filepath) ? info.filepath : null;
      if (r.code !== 0 || !src) throw new Error(lastError(r.err || r.out));
      const srcExt = path.extname(src).slice(1).toLowerCase();
      const outExt = ext;
      const name = base + '.' + outExt;
      const note = (info.abr ? `${Math.round(info.abr)} kbps${srcExt === outExt || (srcExt === 'mp4' && outExt === 'm4a') ? '' : ' (converted)'}` : '');
      fs.mkdirSync(job.dir, { recursive: true });
      say({ state: 'tagging' });
      const cover = path.join(work, 'cover.img');
      const hasCover = await getCover(it.cover, cover, !!(it.nd || it.jf))
        || (await getCover(`https://i.ytimg.com/vi/${it.id}/maxresdefault.jpg`, cover) || await getCover(`https://i.ytimg.com/vi/${it.id}/hqdefault.jpg`, cover));
      const year = it.year || String(info.upload_date || '').slice(0, 4);
      const meta = [['title', it.title], ['artist', it.artist], ['album_artist', it.albumArtist || it.artist], ['album', it.album || job.name || ''],
        ['track', it.n ? String(it.n) : ''], ['genre', it.genre || info.genre || ''], ['date', /^\d{4}$/.test(year) ? year : ''],
        ['comment', 'https://music.youtube.com/watch?v=' + it.id]]
        .filter(([, v]) => v).flatMap(([k, v]) => ['-metadata', `${k}=${String(v).slice(0, 500)}`]);
      // the sound is copied as it is whenever it's already in the kind asked for
      const same = srcExt === outExt || (outExt === 'm4a' && srcExt === 'mp4');
      const out = path.join(work, 'out.' + outExt);
      const fa = ['-hide_banner', '-loglevel', 'error', '-y', '-i', src, ...(hasCover ? ['-i', cover] : []), '-map', '0:a:0',
        ...(hasCover ? ['-map', '1:v:0', '-c:v', 'mjpeg', '-q:v', '3', '-filter:v', "crop='min(iw,ih)':'min(iw,ih)',scale=600:600", '-disposition:v:0', 'attached_pic'] : []),
        ...(same ? ['-c:a', 'copy'] : outExt === 'mp3' ? ['-c:a', 'libmp3lame', '-q:a', '0'] : ['-c:a', 'aac', '-b:a', '256k']),
        ...(outExt === 'mp3' ? ['-id3v2_version', '3'] : []), ...(outExt === 'm4a' ? ['-movflags', '+faststart'] : []), ...meta, out];
      const f = await run(job.ff, fa, null, job);
      if (job.cancelled) throw new Error('cancelled');
      if (f.code !== 0 || !fs.existsSync(out)) throw new Error('ffmpeg: ' + lastError(f.err));
      fs.copyFileSync(out, path.join(job.dir, name));
      job.files[i] = { file: name, it };
      say({ state: 'done', file: name, note });
    } catch (e) {
      say({ state: job.cancelled ? 'cancelled' : 'error', error: String(e?.message || e) });
    } finally { fs.rmSync(work, { recursive: true, force: true }); }
  }

  // ---------------------------------------------------------------- a download (a list of songs)
  const jobs = new Map();
  async function runJob(job) {
    let next = 0;
    const worker = async () => {
      while (!job.cancelled && next < job.items.length) { const i = next++; await oneSong(job, job.items[i], i); }
    };
    await Promise.all([worker(), worker()]);   // two songs at a time
    for (let i = next; i < job.items.length; i++) send({ type: 'song', job: job.id, i, state: 'cancelled' });
    // the .m3u8 playlist: every song of the list that's in the folder, in the list's order: this
    // download's and earlier ones' (some songs at a time, another format), so it's never cut short
    let m3u = '';
    if (job.m3u && job.name && !job.cancelled) {
      const mine = new Map(job.files.filter(Boolean).map(x => [sameName(path.parse(x.file).name), x]));
      const inDir = new Map(), rank = e => { const r = AUDIO_EXTS.indexOf(e.slice(1).toLowerCase()); return r < 0 ? 99 : r; };
      try {
        for (const f of fs.readdirSync(job.dir)) {
          const { name, ext } = path.parse(f), k = sameName(name), had = inDir.get(k);
          if (/^\.[a-z0-9]{2,5}$/i.test(ext) && !NOT_SONGS.test(ext) && (!had || rank(ext) < rank(path.extname(had)))) inDir.set(k, f);
        }
      } catch {}
      const seen = new Set(), done = [];
      for (const it of job.list) {
        const k = sameName(baseOf(it));
        const x = mine.get(k) || (inDir.has(k) ? { file: inDir.get(k), it } : null);
        if (x && !seen.has(x.file)) { seen.add(x.file); done.push(x); }
      }
      for (const x of job.files) if (x && !seen.has(x.file)) { seen.add(x.file); done.push(x); }
      if (done.length) {
        m3u = safeName(job.name) + '.m3u8';
        const body = '#EXTM3U\n' + done.map(({ file, it }) => `#EXTINF:${Math.round((it.dur || 0) / 1000) || -1},${it.artist} - ${it.title}\n${file}`).join('\n') + '\n';
        try { fs.writeFileSync(path.join(job.dir, m3u), body, 'utf8'); } catch { m3u = ''; }
      }
    }
    jobs.delete(job.id);
    send({ type: 'end', job: job.id, cancelled: !!job.cancelled, dir: job.dir, m3u });
  }
  let jobN = 0;
  async function start(d) {
    const s = v => String(v ?? '').replace(/[\u0000-\u001f]/g, ' ').trim().slice(0, 300);
    const dur = v => (Number.isFinite(+v) ? Math.max(0, +v) : 0);
    const ND_ID = /^[\w-]{1,64}$/;
    // (only Navidrome/Plex/Jellyfin songs: no yt-dlp or ffmpeg needed)
    const own = x => ND_ID.test(String(x?.nd || '')) || ND_ID.test(String(x?.px || '')) || ND_ID.test(String(x?.jf || ''));
    const onlyNd = (Array.isArray(d?.items) ? d.items : []).every(own);
    const ff = onlyNd ? null : await findFfmpeg();
    if (!onlyNd && (!fs.existsSync(bin('yt-dlp')) || !ff)) throw new Error('yt-dlp and ffmpeg are not ready yet');
    const items = (Array.isArray(d?.items) ? d.items : []).filter(x => /^[\w-]{11}$/.test(String(x?.id || '')) || own(x)).slice(0, 5000).map(x => ({
      id: /^[\w-]{11}$/.test(String(x.id || '')) ? String(x.id) : '', nd: ND_ID.test(String(x.nd || '')) ? String(x.nd) : '', px: ND_ID.test(String(x.px || '')) ? String(x.px) : '', jf: ND_ID.test(String(x.jf || '')) ? String(x.jf) : '', title: s(x.title), artist: s(x.artist), albumArtist: s(x.albumArtist), album: s(x.album), n: Math.max(0, Math.floor(+x.n || 0)),
      dur: dur(x.dur), cover: /^https:\/\//i.test(String(x.cover || '')) ? String(x.cover).slice(0, 2000) : '',
      genre: s(x.genre).slice(0, 80), year: /^\d{4}$/.test(String(x.year || '')) ? String(x.year) : '',
    }));
    if (!items.length) throw new Error('no songs to download');
    const name = s(d?.name);
    // the whole list in its order (songs not ticked this time too), for the playlist
    const list = (Array.isArray(d?.list) ? d.list : items).slice(0, 5000).map(x => ({ id: /^[\w-]{11}$/.test(String(x?.id || '')) ? String(x.id) : '',
      title: s(x?.title), artist: s(x?.artist), dur: dur(x?.dur) }));
    const root = SET.folder;
    const dir = name ? path.join(root, safeName(name)) : root;
    fs.mkdirSync(dir, { recursive: true });
    const job = { id: ++jobN, items, list, name, dir, ff, format: SET.format, m3u: !!SET.m3u, files: [], cancelled: false, kids: new Set() };
    jobs.set(job.id, job);
    setImmediate(() => runJob(job));
    return { job: job.id, dir };
  }

  ipcMain.handle('dl', async (_e, fn, arg) => {
    if (fn === 'status') return status();
    if (fn === 'install') return install(arg === 'ytdlp' ? 'ytdlp' : '');
    if (fn === 'set') {
      if (arg && (arg.format === 'm4a' || arg.format === 'mp3')) SET.format = arg.format;
      if (arg && typeof arg.m3u === 'boolean') SET.m3u = arg.m3u;
      saveSet(); return { ...SET };
    }
    if (fn === 'pick-folder') {
      const { dialog } = require('electron');
      const w = getWin();
      const r = await dialog.showOpenDialog(w && !w.isDestroyed() ? w : undefined, { title: 'Download songs to', defaultPath: SET.folder, properties: ['openDirectory', 'createDirectory'] });
      if (!r.canceled && r.filePaths[0]) { SET.folder = r.filePaths[0]; saveSet(); }
      return { ...SET };
    }
    // opens the download folder, or a folder inside it (a playlist's)
    if (fn === 'open') {
      const p = path.resolve(String(arg || SET.folder));
      if (p !== path.resolve(SET.folder) && !isUnder(p, path.resolve(SET.folder))) throw new Error('not a download folder');
      fs.mkdirSync(p, { recursive: true });
      return shell.openPath(p);
    }
    if (fn === 'start') return start(arg);
    if (fn === 'cancel') {
      const job = jobs.get(+arg); if (!job) return false;
      job.cancelled = true;
      for (const k of job.kids) { try { k.kill(); } catch {} }
      return true;
    }
    throw new Error('unknown download call');
  });
  app.on('before-quit', () => {
    for (const k of kids) { try { k.kill(); } catch {} }
  });
};
