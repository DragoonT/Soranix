/* Soranix for Android: Pandora. The same Pandora code as the desktop app (pandora-core.js);
   here Android makes the web requests (no browser limits on which sites the page may ask), the
   Blowfish runs in Java, and your login is locked with a key in Android's keystore. */
(() => {
  const P = () => window.Capacitor?.Plugins || {};
  const post = async (url, text) => {
    let r;
    try {
      r = await P().CapacitorHttp.request({ url, method: 'POST', headers: { 'Content-Type': 'text/plain' }, data: text,
        responseType: 'text', connectTimeout: 30000, readTimeout: 30000 });
    } catch { throw new Error('Could not reach Pandora.'); }
    try { return typeof r.data === 'string' ? JSON.parse(r.data) : r.data; }
    catch { throw new Error(`Pandora answered ${r.status}, not an API answer.`); }
  };
  const toHex = b => Array.from(b, x => x.toString(16).padStart(2, '0')).join('');
  const fromHex = h => new Uint8Array((h.match(/../g) || []).map(x => parseInt(x, 16)));
  const blowfish = async (bytes, key, encrypt) => fromHex((await P().SoranixNative.blowfish({ hex: toHex(bytes), key, encrypt })).hex);
  const NAME = 'pandora';
  const store = {
    canLock: () => true,
    async load() { const r = await P().SoranixNative.read({ name: NAME }); return r.value ? JSON.parse(r.value) : null; },
    save: c => P().SoranixNative.keep({ name: NAME, value: JSON.stringify(c) }),
    forget: () => P().SoranixNative.forget({ name: NAME }),
  };
  const pd = PandoraCore.create({ post, blowfish, store });
  // Pandora's links are plain http, which Android won't load in this https app: pictures go
  // over https, songs through the app's audio relay (it adds what the equalizer and
  // visualizers need to hear them; AudioRelay.java)
  let relay = null;
  const https = v => typeof v === 'string' ? v.replace(/^http:\/\/([^/]*(p-cdn\.(us|com)|pandora\.com))\//, 'https://$1/') :
    Array.isArray(v) ? v.map(https) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, https(x)])) : v;
  window.desktop = window.desktop || {};
  window.desktop.pdapi = async (fn, args) => {
    const r = https(await pd(fn, args));
    if (fn === 'stream' && r?.url) {
      relay ||= (await P().SoranixNative.relay()).base;
      r.url = relay + encodeURIComponent(r.url);
    }
    return r;
  };
  // the services this app has (the logo's switch and the start offer only these)
  window.desktop.services = ['pd', ...(window.desktop.services || [])];
})();
