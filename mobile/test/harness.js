// Loads Soranix's Android page scripts (mobile/web/*.js) in Node, the way the app's web view runs
// them, with stand-ins for what Android gives them:
//   - Capacitor.Plugins.SoranixNative: the app's Java side (the relay, the keystore...), as a
//     record of what was asked of it;
//   - Capacitor.Plugins.CapacitorHttp: the network, answered by the test (http);
//   - fetch: the page's own files (the desktop's *-main.js...), from this repository, or the
//     test's own (files).
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const nodeCrypto = require('crypto');
const url = require('url');

const ROOT = path.join(__dirname, '..', '..');
const WEB = path.join(__dirname, '..', 'web');

// IndexedDB, as much as the page uses: a database of stores of key -> value (values copied, as
// the real one does); requests answer at once, transactions complete just after
function fakeIndexedDB() {
  const dbs = new Map();
  const handle = d => ({
    objectStoreNames: { contains: n => d.has(n) },
    createObjectStore(n) { d.set(n, new Map()); return {}; },
    close() {},
    transaction(n, mode = 'readonly') {
      const st = d.get(n);
      if (!st) throw new Error('NotFoundError: no store ' + n);
      const write = () => { if (mode !== 'readwrite') throw new Error('ReadOnlyError'); };
      const t = { oncomplete: null, onerror: null, error: null };
      t.objectStore = () => ({
        get: k => ({ result: st.has(k) ? structuredClone(st.get(k)) : undefined }),
        getAllKeys: () => ({ result: [...st.keys()] }),
        put: (v, k) => { write(); st.set(k, structuredClone(v)); return { result: k }; },
        delete: k => { write(); st.delete(k); return { result: undefined }; },
      });
      setTimeout(() => t.oncomplete?.());
      return t;
    },
  });
  return {
    dbs,
    open(name) {
      const r = {};
      setTimeout(() => {
        let d = dbs.get(name);
        const fresh = !d;
        if (fresh) { d = new Map(); dbs.set(name, d); }
        r.result = handle(d);
        if (fresh) r.onupgradeneeded?.();
        r.onsuccess?.();
      });
      return r;
    },
  };
}

// (long waits, the page's ten-minute idle timers say, don't keep a test run open)
const timeout = (f, ms, ...a) => { const t = setTimeout(f, ms, ...a); if (ms >= 60000) t.unref(); return t; };

function page({ files = {}, http = null, globals = {}, native: own = {}, plugins = {} } = {}) {
  const listeners = {};                   // SoranixNative.addListener: event -> callbacks
  const winEvents = {};                   // window.addEventListener: type -> callbacks
  const calls = [];                       // what the page asked of the Java side, in order
  const kept = new Map();                 // the keystore (SoranixNative.keep / read / forget)
  const requests = [];                    // what it asked of the network (CapacitorHttp)
  const RELAY = 'http://127.0.0.1:4321/a?u=';
  const native = new Proxy({
    relay: async () => ({ base: RELAY }),
    relayAllow: async () => ({}),
    keep: async ({ name, value }) => { kept.set(name, value); },
    read: async ({ name }) => (kept.has(name) ? { value: kept.get(name) } : {}),
    forget: async ({ name }) => { kept.delete(name); },
    openUrl: async () => ({}),
    addListener: async (event, cb) => { (listeners[event] ||= []).push(cb); return { remove() {} }; },
    ...own,
  }, {
    get(t, k) {
      if (typeof k !== 'string' || k === 'then') return undefined;
      return (...a) => { calls.push([k, a[0]]); return t[k] ? Promise.resolve().then(() => t[k](a[0] ?? {}, ...a.slice(1))) : Promise.resolve({}); };
    },
  });
  const capacitorHttp = {
    async request(req) {
      requests.push(req);
      if (!http) throw new Error('no network in this test');
      return http(req);
    },
  };
  const sandbox = {
    console, URL, URLSearchParams, AbortSignal, AbortController, TextEncoder, TextDecoder, atob, btoa, setTimeout: timeout, clearTimeout,
    setInterval: () => 0, clearInterval: () => {}, performance, structuredClone, DOMException,
    indexedDB: fakeIndexedDB(),
    addEventListener: (type, fn) => { (winEvents[type] ||= []).push(fn); },
    removeEventListener: (type, fn) => { winEvents[type] = (winEvents[type] || []).filter(f => f !== fn); },
    localStorage: (() => { const m = new Map(); return { getItem: k => (m.has(k) ? m.get(k) : null), setItem: (k, v) => m.set(k, String(v)), removeItem: k => m.delete(k) }; })(),
    crypto: nodeCrypto.webcrypto, navigator: { userAgent: 'Mozilla/5.0 (Linux; Android 16) Chrome/140.0.0.0 Mobile Safari/537.36' },
    Capacitor: { Plugins: { SoranixNative: native, CapacitorHttp: capacitorHttp, ...plugins } },
    async fetch(name) {
      const n = decodeURIComponent(String(name));
      const body = n in files ? files[n] : fs.readFileSync(n === 'soundcloud-main.js' ? path.join(__dirname, '..', n) : path.join(ROOT, n));
      const text = () => (typeof body === 'string' ? body : body.toString('utf8'));
      return { ok: true, text: async () => text(), json: async () => JSON.parse(text()),
        arrayBuffer: async () => { const b = Buffer.from(body); return b.buffer.slice(b.byteOffset, b.byteOffset + b.length); } };
    },
    ...globals,
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  return {
    window: sandbox, calls, kept, requests, RELAY,
    /** the page's own event (load...) */
    fire(type, ev = {}) { for (const fn of winEvents[type] || []) fn(ev); },
    /** only the page's listeners for an event whose source mentions a word (one part of a file) */
    fireWhere(type, word, ev = {}) { for (const fn of winEvents[type] || []) if (String(fn).includes(word)) fn(ev); },
    /** an event from the Java side (hiddenNav, media...) to the page's listeners */
    async emit(event, data) { for (const cb of listeners[event] || []) await cb(data); },
    /** the page's own listeners for an event (a stand-in DOM runs them first: they're capturing) */
    listeners(type) { return [...(winEvents[type] || [])]; },
    /** the calls of one kind made so far (their argument) */
    called(k) { return calls.filter(c => c[0] === k).map(c => c[1]); },
    /** runs one of mobile/web's files in this page */
    // (named by its file address, so coverage counts it: npm run coverage)
    load(file) { const f = path.join(WEB, file); vm.runInContext(fs.readFileSync(f, 'utf8'), sandbox, { filename: url.pathToFileURL(f).href }); return this; },
    run(code) { return vm.runInContext(code, sandbox); },
  };
}

/** A desktop service file (what loadMain runs) that hands the test what it was given: its
 *  require, Buffer, fetch and process, and answers each call with what it was asked (so the links in it are fixed as a
 *  service's answer would be). */
const PROBE = `
  function register(ipcMain) {
    ipcMain.handle('rbapi', async (_e, fn, args) => args);
  }
  globalThis.__given = { require, Buffer, fetch, process };
  module.exports = { register };`;

const md5 = s => nodeCrypto.createHash('md5').update(s).digest('hex');

module.exports = { page, PROBE, md5, ROOT, WEB };
