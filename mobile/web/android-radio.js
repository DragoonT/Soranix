/* Soranix for Android: Radio (radio.js), with the phone's stand-ins. Loaded right after radio.js.
   On the desktop the equalizer and visualizers hear the window's sound; here they're wired to the
   player itself, so a station must be read as a cross-site read (the relay allows it: its address
   comes from android-node.js) or Web Audio gets only silence. HLS stations: hls.js asks for the
   playlist and its pieces through the relay (most stations' servers don't allow the read either). */
(() => {
  if (typeof RB_LOCAL === 'undefined') return;
  // hls.js's loader, each request through the relay; hls.js is told the address it asked for, so
  // the pieces' addresses (written next to the playlist's) are found from it, not from the relay's
  let Loader = null;
  const relayLoader = () => Loader ||= class extends Hls.DefaultConfig.loader {
    load(context, config, callbacks) {
      const asked = context.url;
      const done = callbacks.onSuccess;
      const cb = { ...callbacks, onSuccess: (response, stats, ctx, net) => { response.url = asked; ctx.url = asked; done(response, stats, ctx, net); } };
      window.sxRelay(asked).then(url => { if (this.sxGone) return; context.url = url; super.load(context, config, cb); },
        e => callbacks.onError({ code: 0, text: e.message }, context, null, this.stats));
    }
    abort() { this.sxGone = true; super.abort(); }
    destroy() { this.sxGone = true; super.destroy(); }
  };
  window.sxHlsLoader = relayLoader;   // (android-tunein.js)
  RB_LOCAL.load = async function (id) {
    const a = scAudio();
    const s = await rbApi('stream', String(id));
    SCP.hls?.destroy(); SCP.hls = null; SCP.cued = null;
    SCP.id = String(id); SCP.meta = s.track; SCP.ended = false; SCP.err = '';
    a.crossOrigin = 'anonymous';
    if (s.hls) {
      await loadHlsJs();
      if (!window.Hls?.isSupported?.()) throw new Error('This station (HLS) can not play here');
      const h = new Hls({ enableWorker: false, loader: relayLoader() });
      SCP.hls = h;
      h.loadSource(s.url);
      h.attachMedia(a);
      await new Promise((res, rej) => {
        h.once(Hls.Events.MANIFEST_PARSED, res);
        h.once(Hls.Events.ERROR, (_e, d) => { if (d.fatal) rej(new Error('Could not load HLS radio stream')); });
      });
    } else {
      a.src = s.url;
    }
    await a.play().catch(e => { if (!/interrupted|aborted/i.test(e.message)) throw e; });
    if (typeof rbStarted === 'function') rbStarted();   // (radio.js: the song on air)
    return true;
  };
})();
