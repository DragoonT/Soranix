/* Soranix for Android: the page's way to Android, in the page the service owns (PageHost.java adds
   this before the page's own scripts). What Capacitor's JavaScript was, for the three plugins the
   page uses (SoranixNative, CapacitorHttp, App):
     window.Capacitor.Plugins.<plugin>.<method>(args)        -> a promise of Android's answer
     window.Capacitor.Plugins.<plugin>.addListener(ev, fn)   -> something Android tells the page
   Android is the object SxBridge (PageBridge.java): call(id, plugin, method, argsJson) and
   listen(plugin, event); it answers with __sxHost.reply(id, ok, json) and tells with
   __sxHost.emit(plugin, event, json). A call's id starts with a mark of this document alone: the
   page reloads (a service switch), and an answer meant for a call of the page before must not meet
   a call of this one that has the same number. */
(() => {
  const w = window;
  if (w.__sxHost) return;
  const mark = Math.random().toString(36).slice(2, 10);
  let n = 0;
  const waiting = new Map();      // id -> { resolve, reject }
  const listeners = new Map();    // 'plugin.event' -> Set of functions
  const PLUGINS = ['SoranixNative', 'CapacitorHttp', 'App'];

  const fail = e => (e instanceof Error ? e : new Error(String(e)));

  function call(plugin, method, args) {
    return new Promise((resolve, reject) => {
      const id = mark + ':' + (++n);
      waiting.set(id, { resolve, reject });
      try {
        if (!w.SxBridge) throw new Error('Android is not there (SxBridge)');
        w.SxBridge.call(id, plugin, method, JSON.stringify(args === undefined ? {} : args));
      } catch (e) { waiting.delete(id); reject(fail(e)); }
    });
  }

  // (a handle to take the listener away again, that can be awaited too, as Capacitor's was)
  function listen(plugin, event, fn) {
    const key = plugin + '.' + event;
    if (!listeners.has(key)) listeners.set(key, new Set());
    listeners.get(key).add(fn);
    try { w.SxBridge?.listen(plugin, event); } catch { /* the call that needs it will say */ }
    const handle = { remove: async () => { listeners.get(key)?.delete(fn); } };
    const p = Promise.resolve(handle);
    p.remove = handle.remove;
    return p;
  }

  const plugin = name => new Proxy({}, {
    get(_, member) {
      if (typeof member !== 'string' || member === 'then') return undefined;   // (not thenable: awaiting a plugin gives the plugin)
      if (member === 'addListener') return (event, fn) => listen(name, event, fn);
      if (member === 'removeAllListeners') return async () => { for (const k of [...listeners.keys()]) if (k.startsWith(name + '.')) listeners.delete(k); };
      return args => call(name, member, args);
    },
  });

  w.__sxHost = {
    // Android's answer to a call
    reply(id, ok, json) {
      const c = waiting.get(id);
      if (!c) return;   // (not a call of this page, or answered already)
      waiting.delete(id);
      let v;
      try { v = JSON.parse(json); } catch { v = json; }
      if (ok) { c.resolve(v); return; }
      const e = new Error(v && typeof v === 'object' ? v.message || JSON.stringify(v) : String(v));
      if (v && typeof v === 'object' && v.code !== undefined) e.code = v.code;
      c.reject(e);
    },
    // something Android tells the page
    emit(pluginName, event, json) {
      let data;
      try { data = JSON.parse(json); } catch { data = json; }
      for (const fn of [...(listeners.get(pluginName + '.' + event) || [])]) {
        try { fn(data); } catch (e) { try { console.error(e); } catch { /* nowhere to say */ } }
      }
    },
  };

  const Plugins = {};
  for (const name of PLUGINS) Plugins[name] = plugin(name);
  w.Capacitor = {
    Plugins,
    isNativePlatform: () => true,
    getPlatform: () => 'android',
    isPluginAvailable: name => PLUGINS.includes(name),
  };
})();
