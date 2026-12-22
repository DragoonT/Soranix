/* Soranix: Jellyfin: your own music server as one more service, in blue. It works like Navidrome
   mode (navidrome.js): Soranix plays the server's stream itself in SoundCloud's audio element, so the
   equalizer, visualizer and MilkDrop hear it; jellyfin-main.js asks the server for everything else.
   Loaded after plex.js. */
// (errors arrive as "Error invoking remote method 'jfapi': Error: ...": only the message itself is kept)
const jfApi = (fn, ...args) => window.desktop.jfapi(fn, args).catch(e => { throw new Error(String(e?.message || e).replace(/^Error invoking remote method '\w+': (Error: )?/, '')); });
const JF = { base: '', scrobbled: '', hooked: false };
const JF_TABS = [['all', 'Songs'], ['albums', 'Albums'], ['artists', 'Artists']];

const JF_LOCAL = {
  ...SC_LOCAL,
  async hello() {
    const [signedIn, base] = await Promise.all([jfApi('signedIn').catch(() => false), jfApi('base').catch(() => '')]);
    JF.base = base;
    if (signedIn) setTimeout(() => jfStarredRefresh().catch(() => {}), 3000);   // (for the Favorite menus)
    return { signedIn, hasPlayer: true };
  },
  async load(id, startMs) {
    const a = scAudio();
    if (!JF.hooked) { JF.hooked = true; a.addEventListener('timeupdate', jfPlayedEnough); }
    const s = await jfApi('stream', String(id));
    SCP.hls?.destroy(); SCP.hls = null; SCP.cued = null;
    SCP.id = String(id); SCP.meta = s.track; SCP.ended = false; SCP.err = ''; JF.scrobbled = '';
    a.crossOrigin = 'anonymous';   // (Jellyfin allows the cross-site read: the equalizer works)
    a.src = s.url;
    if (Number(startMs) > 0) a.addEventListener('loadedmetadata', () => { a.currentTime = Number(startMs) / 1000; }, { once: true });
    await a.play().catch(e => { if (!/interrupted|aborted/i.test(e.message)) throw e; });
    jfApi('scrobble', String(id), false).catch(() => {});   // the server's "now playing"
    return true;
  },
  async cue() { return true; },
};
const jfRoute = (fn, args) => (fn in JF_LOCAL ? Promise.resolve().then(() => JF_LOCAL[fn](...args)) : window.desktop.jfapi(fn, args));

// a song counts as played after half of it or 4 minutes, as Last.fm counts it
function jfPlayedEnough() {
  const a = SCP.a;
  if (!YT.on || YT.svc !== 'jf' || !a || !SCP.id || JF.scrobbled === SCP.id || !(a.duration > 30)) return;
  if (a.currentTime < Math.min(240, a.duration / 2)) return;
  JF.scrobbled = SCP.id;
  jfApi('scrobble', SCP.id, true).catch(() => {});
}

// lyrics: the server's own when they're timed; otherwise the usual ways, and its untimed ones last
async function jfLyrics(t) {
  if (!YT.on || YT.svc !== 'jf' || svcOfRow(t) !== 'jf') return null;
  return ytCached('lyrjf:' + t.id, YT_KEEP.lookup, () => jfApi('lyrics', t.id));
}
async function withJfLyrics(t, others) {
  const own = await jfLyrics(t).catch(() => null);
  if (own?.syncedLyrics) return own;
  let j = null;
  try { j = await others(); } catch (e) { if (!own) throw e; }
  return j || own;
}

// the server's own web page for an album, artist or playlist (Copy link)
function jfLink(r) {
  if (!JF.base || !r?.id || !['album', 'artist', 'playlist'].includes(r.type)) return '';
  return `${JF.base}/web/#/details?id=${encodeURIComponent(r.id)}`;
}

// connect: the server's address, your user name and password (the password isn't kept)
async function jfConnect() {
  const r = await winDialog({ title: 'CONNECT TO JELLYFIN', wide: true, ok: 'Connect',
    message: 'Your Jellyfin server (version 10.9 or newer).\n\nThe address is the one you open Jellyfin with in your browser, for example http://192.168.1.10:8096 or https://jellyfin.example.com.\n\nYour password is only used to log in and is not saved.',
    fields: [
      { label: 'Server address', value: LS.get('jfLastUrl', ''), placeholder: 'http://...:8096', required: true },
      { label: 'User name', value: LS.get('jfLastUser', ''), required: true },
      { label: 'Password', type: 'password' }] });
  if (!r) return;
  const [url, user, pass] = r;
  LS.set('jfLastUrl', url.trim()); LS.set('jfLastUser', user.trim());
  libStatus('Connecting to ' + url.trim() + '...');
  try {
    const a = await ownServerLogin(jfApi, url, user, pass);
    JF.base = a.base || '';
    YT.signedIn = true; YT.account = a.handle || a.name;
    for (const k of await DB.keys()) if (k.startsWith('jf:')) await DB.del(k);   // (another server or user: nothing old shows)
    libStatus('Connected to Jellyfin as ' + YT.account + '.');
    showMsg('JELLYFIN CONNECTED AS ' + YT.account.toUpperCase(), 3000);
    ytAccount(); ytLoadPlaylists(); ytRenderTree(); ytOpenNode('ythome');
  } catch (e) {
    libStatus('Could not connect: ' + e.message);
    showMsg('JELLYFIN: ' + e.message.toUpperCase(), 5000);
  }
}

// Favorite albums / Favorite artists in the library (under Favorite songs), and favouriting a whole
// album or artist from its right-click menu. What's favourited is kept for a few minutes.
const JF_STAR_NODES = { jfstaral: ['album', 'Favorite albums'], jfstarar: ['artist', 'Favorite artists'] };
const jfTreeNodes = () => Object.entries(JF_STAR_NODES).map(([id, [, label]]) => [id, label]);
const jfStarred = (fresh = false) => ytCached('likedmore', 5 * 60000, () => jfApi('starredMore'), fresh);
async function jfOpenStarred(id, push = true) {
  const [kind, title] = JF_STAR_NODES[id];
  const view = { node: id, kind, title, sub: 'Jellyfin', rows: [], loading: true };
  setView(view, push);
  try {
    const s = await jfStarred();
    JF.starredNow = { albums: new Set(s.albums.map(a => a.id)), artists: new Set(s.artists.map(a => a.id)) };
    view.rows = (kind === 'album' ? s.albums : s.artists).map(ytItem).filter(r => r && r.type === kind);
    if (!view.rows.length) view.empty = `No favorite ${kind}s yet. Right-click an ${kind} > Add to Jellyfin favorites.`;
  } catch (e) { view.empty = 'Could not load: ' + e.message; }
  view.loading = false;
  if (L.view === view) renderView();
}
function jfStarItems(r) {
  if (!YT.signedIn || !['album', 'artist'].includes(r.type) || !r.id) return [];
  const item = on => ({ label: on ? 'Add to Jellyfin favorites' : 'Remove from favorites', key: on ? 'L' : undefined, fn: () => jfStarItem(r, on) });
  const list = JF.starredNow?.[r.type + 's'];
  if (!list) return ['-', item(true), item(false)];
  return ['-', item(!list.has(String(r.id)))];
}
async function jfStarItem(r, on) {
  try {
    await jfApi('starItem', r.type, r.id, on);
    showMsg(`${on ? 'ADDED TO FAVORITES' : 'REMOVED FROM FAVORITES'}: ${String(r.name || '').toUpperCase()}`, 2000);
    await jfStarredRefresh();
    const node = { album: 'jfstaral', artist: 'jfstarar' }[r.type];
    if (L.view?.node === node) jfOpenStarred(node, false);
  } catch (e) { showMsg('JELLYFIN: ' + e.message.toUpperCase(), 4500); }
}
async function jfStarredRefresh() {
  const s = await jfStarred(true);
  JF.starredNow = { albums: new Set(s.albums.map(a => a.id)), artists: new Set(s.artists.map(a => a.id)) };
}
