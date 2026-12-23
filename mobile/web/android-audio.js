/* Soranix for Android: loaded right after app.js, so these take the place of its desktop versions. */
/* Sound for the equalizer, visualizers and MilkDrop. On the desktop Soranix captures its own
   window's sound; Android has no such thing, so they're wired to the player itself (eq-frame.js
   runs in this page: the equalizer filters the player, and its output feeds the analyser). */
(() => {
  window.desktop = window.desktop || {};
  // the equalizer: the page's players, the hidden YouTube Music page, and, for Spotify Premium's
  // protected sound, Android's equalizer on the phone's output (on only while Premium is the service)
  const premium = () => typeof YT !== 'undefined' && !YT.on && typeof spfOn === 'function' && !spfOn();
  let lastEq = null;
  window.sxOutputEq = () => { const s = lastEq || (typeof EQS !== 'undefined' ? EQS : null); if (!s) return;
    window.Capacitor?.Plugins?.SoranixNative?.outputEq({ on: !!s.on && premium(), pre: +s.pre || 0, bands: (s.bands || []).map(Number) }).catch(e => console.warn('[eq]', e.message)); };
  // the balance: every player's sound through one left and one right volume, as on a Mac or
  // Linux (eq-frame.js); the page's players and the hidden YouTube Music page. Spotify Premium's
  // protected sound can't be panned here.
  window.desktop.setBalance = b => {
    const p = Math.max(-100, Math.min(100, Number(b) || 0)) / 100, l = p > 0 ? 1 - p : 1, r = p < 0 ? 1 + p : 1;
    window.__sxEq?.setMix(l, r, 0.02); window.sxHiddenMix?.(l, r);
  };
  window.desktop.setEq = s => { lastEq = s; window.__sxEq?.set(s); window.sxHiddenEq?.(s); window.sxOutputEq(); };
  window.audioStart = async function () {
    if (!window.__sxEq) return false;
    const { ctx, tap } = __sxEq.listen();
    AUD.ctx = ctx;
    AUD.mix = ctx.createGain();
    AUD.an = ctx.createAnalyser(); AUD.an.fftSize = 2048; AUD.an.smoothingTimeConstant = 0.55;
    tap.connect(AUD.mix); AUD.mix.connect(AUD.an);
    // The music that plays in the hidden YouTube Music page (Spotify Free, YouTube Music): that page
    // measures it with these same analyser settings and sends the numbers ~25 times a second
    // (android-hidden.js): the visualizers read them as they are, while it plays. MilkDrop and the
    // lyrics listener need sound itself: its waveform plays here, silently, into the same mix.
    let freqR = null, timeR = null, at = 0;
    const fresh = () => freqR && performance.now() - at < 300;
    const gf = AUD.an.getByteFrequencyData.bind(AUD.an), gt = AUD.an.getByteTimeDomainData.bind(AUD.an);
    AUD.an.getByteFrequencyData = a => { if (fresh() && a.length === freqR.length) a.set(freqR); else gf(a); };
    AUD.an.getByteTimeDomainData = a => { if (fresh() && a.length === timeR.length) a.set(timeR); else gt(a); };
    const remote = ctx.createScriptProcessor(2048, 0, 1);
    let pos = 0;
    remote.onaudioprocess = e => {
      const out = e.outputBuffer.getChannelData(0);
      if (!fresh()) { out.fill(0); return; }
      for (let i = 0; i < out.length; i++) { out[i] = (timeR[pos] - 128) / 128; pos = (pos + 1) % timeR.length; }
    };
    remote.connect(AUD.mix);
    const keep = ctx.createGain(); keep.gain.value = 0; remote.connect(keep); keep.connect(ctx.destination);   // (runs only if it leads somewhere: silent)
    window.Capacitor?.Plugins?.SoranixNative?.addListener('hiddenAudio', ev => {
      try {
        const b = atob(ev.data), n = b.length, a = new Uint8Array(n);
        for (let i = 0; i < n; i++) a[i] = b.charCodeAt(i);
        const half = AUD.an.frequencyBinCount;
        freqR = a.subarray(0, half); timeR = a.subarray(half); at = performance.now();
      } catch (e) {}
      if (ctx.state !== 'running') ctx.resume().catch(() => {});
    });
    AUD.freq = new Uint8Array(AUD.an.frequencyBinCount); AUD.time = new Uint8Array(AUD.an.fftSize);
    AUD.ok = true; AUD.src = AUD.mix;
    return true;
  };
})();

/* Skins: Android's file picker only offers the file types it knows, and it doesn't know .wsz, so
   skins in Downloads were greyed out. Here it offers every file; Soranix checks the skin itself
   (skinAdd: the name ends in .wsz, .wal, .wmz or .zip, and it's a ZIP). */
window.skinPickFile = function () {
  const i = document.createElement('input'); i.type = 'file';
  i.onchange = () => i.files[0] && skinAdd(i.files[0]); i.click();
};

/* Spotify Premium: its sound is protected, so neither the page nor the hidden pages can hear it.
   The phone's own output is measured instead (OutputMeter.java: Android's Visualizer), and its
   numbers feed the visualizers like the hidden YouTube Music page's. Android only allows that
   tool with the microphone permission (nothing is recorded): asked once, after saying why. On
   only while Spotify Premium plays (it measures everything the phone plays). */
(() => {
  const N = () => window.Capacitor?.Plugins?.SoranixNative;
  let on = false, busy = false;
  const want = () => typeof YT !== 'undefined' && !YT.on && typeof spfOn === 'function' && !spfOn() && S.player && S.track && !S.paused;
  setInterval(async () => {
    if (busy || !N()) return;
    const w = !!want();
    if (w === on) return;
    busy = true;
    try {
      window.sxOutputEq?.();   // (Premium's equalizer on, or off again)
      if (!w) { await N().meterStop(); on = false; return; }
      if (LS.get('sxMeter', '') === 'no') return;
      if (!LS.get('sxMeter', '')) {
        const ok = await winConfirm('Spotify Premium\'s sound is copy-protected, so Soranix can\'t hear it the way it hears the other services.\n\nAndroid can measure the phone\'s sound output instead, for the visualizers and MilkDrop. For that, Android asks for the microphone permission: nothing is recorded or kept, and Soranix only measures while Spotify Premium plays.',
          { title: 'VISUALIZERS FOR SPOTIFY PREMIUM', ok: 'Allow' });
        LS.set('sxMeter', ok ? 'yes' : 'no');
        if (!ok) return;
      }
      const r = await N().meterStart();
      on = !!r.on;
      if (!r.on && r.why === 'denied') LS.set('sxMeter', 'no');
    } catch (e) { console.warn('[meter]', e.message); }
    finally { busy = false; }
  }, 2000);
})();

/* Silence is silence. On the desktop, when nothing has been heard for a moment the visualizers fall
   back to a simulated beat (in case listening failed). Here every service's sound is heard for
   real, so a quiet moment (before a song starts, between songs, a song's quiet start) shows as
   quiet. The simulated beat only stays when nothing can be heard: Spotify Premium with Android's
   measuring refused. */
(() => {
  if (typeof audioLive !== 'function') return;
  const heard = audioLive;   // (also fills AUD.time, which the visualizers draw)
  const premium = () => typeof YT !== 'undefined' && !YT.on && typeof spfOn === 'function' && !spfOn();
  audioLive = function () {
    const live = heard();
    if (!AUD.ok) return false;
    return live || !(premium() && LS.get('sxMeter', '') !== 'yes');
  };
})();
