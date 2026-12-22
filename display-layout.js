// Where the see-through layer goes, where the page thinks the monitors are, and which windows can
// still be grabbed. Used by main.js, the page (app.js) and test/display-layout.test.js.
//
// The layer is one window over every monitor, and a window has one scale: that of the monitor it
// covers most. Windows gives each monitor's place in that monitor's own scale, so with 100% next to
// 150% those numbers don't fit in the page: Soranix windows dropped on the second monitor counted
// as off screen and were put back (#38). So on Windows all of it is worked out in real screen
// pixels, and turned into the page's pixels with the place and scale the layer really has.
const SxDisplayLayout = (() => {
  const union = rects => {
    if (!rects.length) return { x: 0, y: 0, width: 0, height: 0 };   // (no monitor for a moment: asleep, or being switched)
    const x = Math.min(...rects.map(r => r.x)), y = Math.min(...rects.map(r => r.y));
    return { x, y, width: Math.max(...rects.map(r => r.x + r.width)) - x, height: Math.max(...rects.map(r => r.y + r.height)) - y };
  };
  /* What the layer has to cover, and each monitor (x, y, w, h: without its taskbar; fx...: all of
     it) in the page's pixels. layer: { x, y, scale }, where the layer is, in the same units as the
     monitors; without it, the layer starts at the corner of them all, at scale 1. With its size (width,
     height), x, y, w, h leave out what it doesn't reach: nothing can be seen or grabbed there. */
  function computeSpan(ds, primaryId, layer) {
    const bounds = union(ds.map(d => d.bounds)), { x: X, y: Y, scale } = layer || { ...bounds, scale: 1 };
    // (the edges are rounded, not the sizes, so monitors side by side leave no gap)
    const W = layer?.width ? Math.round(layer.width / scale) : Infinity, H = layer?.height ? Math.round(layer.height / scale) : Infinity;
    const clip = (n, max) => max < Infinity ? Math.min(Math.max(n, 0), max) : n;
    const at = (r, W, H) => {
      const x = clip(Math.round((r.x - X) / scale), W), y = clip(Math.round((r.y - Y) / scale), H);
      return [x, y, clip(Math.round((r.x + r.width - X) / scale), W) - x, clip(Math.round((r.y + r.height - Y) / scale), H) - y];
    };
    return {
      bounds,
      displays: ds.map(d => {
        const [x, y, w, h] = at(d.workArea, W, H), [fx, fy, fw, fh] = at(d.bounds, Infinity, Infinity);
        return { id: d.id, primary: d.id === primaryId, scaleFactor: d.scaleFactor, x, y, w, h, fx, fy, fw, fh };
      }),
    };
  }
  const screenPointToPage = (p, layer) => ({ x: (p.x - layer.x) / layer.scale, y: (p.y - layer.y) / layer.scale });
  const pageRectToScreen = (r, layer) => ({
    x: Math.round(layer.x + r.x * layer.scale), y: Math.round(layer.y + r.y * layer.scale),
    width: Math.max(1, Math.round(r.w * layer.scale)), height: Math.max(1, Math.round(r.h * layer.scale)),
  });

  /* Windows only from here (screen: Electron's, win: the layer) */
  const inPixels = screen => screen.getAllDisplays().map(d => ({
    id: d.id, scaleFactor: d.scaleFactor, bounds: screen.dipToScreenRect(null, d.bounds), workArea: screen.dipToScreenRect(null, d.workArea),
  }));
  // where to open the layer, before there is one to measure
  const layerStart = screen => screen.screenToDipRect(null, union(inPixels(screen).map(d => d.bounds)));
  /* Where the layer really is, in screen pixels, and its scale. null while it's minimized:
     Windows parks it at -32000, -32000 then. */
  function measureLayer(screen, win) {
    if (win.isMinimized()) return null;
    const b = win.getBounds(), px = screen.dipToScreenRect(win, b);
    if (px.x <= -30000 || px.y <= -30000) return null;
    // the window's scale isn't told, but 1000 of its pixels show it (rounded: the monitor's exact one is taken)
    const seen = screen.dipToScreenRect(win, { x: b.x, y: b.y, width: 1000, height: 1000 }).width / 1000;
    const known = screen.getAllDisplays().map(d => d.scaleFactor).find(s => Math.abs(s - seen) < 0.005);
    return { x: px.x, y: px.y, width: px.width, height: px.height, scale: known || seen || 1 };
  }
  const needsLayerRefit = (at, want, tol = 2) => ['x', 'y', 'width', 'height'].some(k => Math.abs(at[k] - want[k]) > tol);
  const adjustLayerBounds = (b, at, want) => ({
    x: Math.round(b.x + (want.x - at.x) / at.scale), y: Math.round(b.y + (want.y - at.y) / at.scale),
    width: Math.ceil(want.width / at.scale), height: Math.ceil(want.height / at.scale),
  });
  const readLayer = (screen, win) => {
    const layer = measureLayer(screen, win);
    return layer && { layer, displays: computeSpan(inPixels(screen), screen.getPrimaryDisplay().id, layer).displays };
  };
  /* Puts the layer over every monitor. The move can give it another scale, and with it another
     size: then it's put right once more (once: never a tug of war with Windows). Answers where it
     ended up and the monitors as the page sees them from there; null while it's minimized. */
  function placeLayer(screen, win) {
    if (!screen.getAllDisplays().length || !measureLayer(screen, win)) return null;
    const want = union(inPixels(screen).map(d => d.bounds));
    win.setBounds(screen.screenToDipRect(win, want));
    const at = measureLayer(screen, win);
    if (at && needsLayerRefit(at, want)) win.setBounds(adjustLayerBounds(win.getBounds(), at, want));
    return readLayer(screen, win);
  }

  /* The page's side. rect: a Soranix window { x, y, w, h }; parts: the free stretches of its title
     bar, from its left edge; grab: how much of one has to show to take hold of it. */
  const isTitleOnScreen = ({ x, y, h }, parts, displays, grab) => {
    const H = Math.min(h, 14);
    return displays.some(d => y >= d.y && y + H <= d.y + d.h &&
      parts.some(([a, b]) => Math.min(x + b, d.x + d.w) - Math.max(x + a, d.x) >= grab));
  };
  /* Dropped too far out to grab again: how far to move it back, just enough. null: it's fine there. */
  function pullBackDelta(rect, parts, displays, grab) {
    if (isTitleOnScreen(rect, parts, displays, grab)) return null;
    const { x, y } = rect, H = Math.min(rect.h, 14);
    let best = null;
    for (const d of displays) for (const [a, b] of parts) {
      const nx = Math.min(Math.max(x, Math.ceil(d.x + grab - b)), Math.floor(d.x + d.w - grab - a)), ny = Math.min(Math.max(y, Math.ceil(d.y)), Math.floor(d.y + d.h - H));
      // (whole numbers, inward: a window's place is read back rounded, and must still count as on screen)
      const far = Math.hypot(nx - x, ny - y);
      if (!best || far < best.far) best = { far, dx: nx - x, dy: ny - y };
    }
    return best && { dx: best.dx, dy: best.dy };
  }
  // how high a window can be dragged: the page's top edge, or a monitor's that reaches above it
  // (the layer didn't get all the way up there)
  const minDisplayY = displays => Math.min(0, ...displays.map(d => d.y));

  return { computeSpan, screenPointToPage, pageRectToScreen, layerStart, measureLayer, needsLayerRefit, adjustLayerBounds, readLayer, placeLayer, isTitleOnScreen, pullBackDelta, minDisplayY };
})();
if (typeof module !== 'undefined') module.exports = SxDisplayLayout;
