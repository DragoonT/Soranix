/* Soranix for Android: skins. On the desktop they're files in a Skins folder (main.js); here the
   ones that come with Soranix are packed into the app (www/skins, listed in list.json by
   sync-web.js), and the ones you load (.wsz, .wal or .wmz, from Android's file picker) are kept in the app's
   own storage (IndexedDB). The same calls as the desktop's window.desktop.skins. */
(() => {
  const open = () => new Promise((res, rej) => {
    const r = indexedDB.open('sx-skins', 1);
    r.onupgradeneeded = () => r.result.createObjectStore('skins');
    r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error);
  });
  const tx = async (mode, fn) => {
    const db = await open();
    return new Promise((res, rej) => {
      const t = db.transaction('skins', mode), q = fn(t.objectStore('skins'));
      t.oncomplete = () => res(q?.result); t.onerror = () => rej(t.error);
    });
  };
  const skinName = n => { const b = String(n || '').split(/[\\/]/).pop(); if (!/\.(wsz|wal|wmz|zip)$/i.test(b)) throw new Error('not a skin file'); return b; };
  let builtin = null;
  const builtins = async () => builtin ||= await fetch('skins/list.json').then(r => r.json()).catch(() => []);
  const FN = {
    list: async () => ((await tx('readonly', s => s.getAllKeys())) || []).map(String).sort((a, b) => a.localeCompare(b)),
    builtin: builtins,
    async read(name) {
      const n = skinName(name);
      const mine = await tx('readonly', s => s.get(n));
      if (mine) return new Uint8Array(mine);
      if (!(await builtins()).includes(n)) throw new Error('no such skin');
      return new Uint8Array(await (await fetch('skins/' + encodeURIComponent(n))).arrayBuffer());
    },
    async add(name, bytes) {
      const b = new Uint8Array(bytes);
      const wmz = /\.wmz$/i.test(String(name)), sig = b.length > 4 ? new DataView(b.buffer, b.byteOffset).getUint32(0, true) : 0;
      if (b.length > (wmz ? 80e6 : 20e6) || (sig !== 0x04034b50 && !(wmz && sig === 0x00010001))) throw new Error('not a skin file (a .wsz, .wal or .wmz is a ZIP)');
      const n = skinName(name);
      await tx('readwrite', s => s.put(b.buffer.slice(b.byteOffset, b.byteOffset + b.length), n));
      return n;
    },
    async remove(name) { await tx('readwrite', s => s.delete(skinName(name))); return true; },
    // (no folder to open on a phone: your skins are loaded with "Load a skin file")
    async folder() { window.showMsg?.('ON ANDROID: MAIN MENU > SKIN BROWSER > LOAD A SKIN FILE', 3500); return true; },
  };
  window.desktop = window.desktop || {};
  window.desktop.skins = (fn, name, bytes) => {
    if (!Object.hasOwn(FN, fn)) return Promise.reject(new Error('unknown skins call'));
    return FN[fn](name, bytes);
  };
})();
