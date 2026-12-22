/* Soranix for Android: TuneIn (tunein.js), with the phone's stand-ins. Loaded right after tunein.js.
   As Radio's stations (android-radio.js): the stream comes through the relay (android-node.js), so
   the equalizer and visualizers can read it; an HLS station or episode is played by hls.js, which
   asks for the playlist and its pieces through the relay too. */
(() => {
  if (typeof TI_LOCAL === 'undefined') return;
  TI_LOCAL.load = async function (id, startMs) {
    const a = scAudio();
    const s = await tiApi('stream', String(id));
    SCP.hls?.destroy(); SCP.hls = null; SCP.cued = null;
    SCP.id = String(id); SCP.meta = s.track; SCP.ended = false; SCP.err = ''; SCP.rbFrom = null;
    SCP.kbps = s.kbps || 128; SCP.khz = 44;
    a.crossOrigin = 'anonymous';
    const live = !!s.track?.live, from = !live && Number(startMs) > 0 ? Number(startMs) / 1000 : 0;
    if (s.hls) {
      await loadHlsJs();
      if (!window.Hls?.isSupported?.()) throw new Error('This station (HLS) can not play here');
      // (an episode starts where it was left)
      const h = new Hls({ enableWorker: false, loader: window.sxHlsLoader(), ...(from ? { startPosition: from } : {}) });
      SCP.hls = h;
      h.loadSource(s.url);
      h.attachMedia(a);
      await new Promise((res, rej) => {
        h.once(Hls.Events.MANIFEST_PARSED, res);
        h.once(Hls.Events.ERROR, (_e, d) => { if (d.fatal) rej(new Error('Could not load this TuneIn stream')); });
      });
      // (after it started: a later failure ends the song, as on the desktop)
      h.on(Hls.Events.ERROR, (_e, d) => { if (d.fatal) { SCP.err = d.details || 'stream failed'; SCP.ended = true; } });
    } else {
      a.src = s.url;
      if (from) a.addEventListener('loadedmetadata', () => { a.currentTime = from; }, { once: true });
    }
    if (SCP.id !== String(id)) return true;   // (another station was picked meanwhile)
    await a.play().catch(e => { if (!/interrupted|aborted/i.test(e.message)) throw e; });
    if (SCP.id === String(id) && SCP.rbFrom == null) SCP.rbFrom = a.currentTime;
    if (typeof rbStarted === 'function') rbStarted();   // (radio.js: the song on air)
    return true;
  };
})();
