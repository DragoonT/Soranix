/* Soranix for Android: the Local player, for the phone's own music. On the desktop it reads your
   music folders and serves the files from Soranix's own server (main.js); here Android's media
   library lists every song on the phone (PhoneMusic.java) and the app's relay serves the songs and
   covers at the same addresses (/lf/<id>, /lf-art/<id>). The same calls as the desktop's
   window.desktop.lf. The phone's music folders are listed as they are; there's nothing to add. */
(() => {
  const N = () => window.Capacitor?.Plugins?.SoranixNative;
  let last = null;
  async function list() {
    const r = await N().phoneMusic();
    window.LF_BASE = r.base;   // (local.js: where the songs and covers are)
    last = { folders: r.folders || [], tracks: r.tracks || [], dlFolder: '' };
    return last;
  }
  async function lf(fn, arg) {
    switch (fn) {
      case 'list': case 'rescan': case 'pick-folder': case 'add-dl-folder': case 'remove-folder':
        return list();
      case 'pick-files': case 'add-paths': {
        const r = await list();
        return { ...r, added: [] };
      }
      case 'show-in-folder': return false;
      case 'lyrics': return null;   // (.lrc files next to the songs: not readable this way)
      default: throw new Error('unknown local music call');
    }
  }
  window.desktop = window.desktop || {};
  window.desktop.lf = lf;
  window.desktop.services = [...(window.desktop.services || []), 'lf'];
})();
