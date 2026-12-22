/* 25 more looks for the Visualizer window. Loaded before app.js, which adds them to its own and
   calls them the same way (VZ, vzStep and the rest used here are app.js's). Each gets: c the canvas context, W and H its size, d the size of one drawn pixel, and
   fresh when it starts over (a new look or size). They keep what they need between frames in
   VZ.fx, which is emptied when the look changes. No pictures, no requests. */
const VZ_MORE = [['spiral', 'Spiral'], ['helix', 'Double helix'], ['ridges', 'Ridge lines'], ['retro', 'Retro grid'], ['honey', 'Honeycomb'],
  ['kaleido', 'Kaleidoscope'], ['bubbles', 'Bubbles'], ['rain', 'Digital rain'], ['works', 'Fireworks'], ['bolt', 'Lightning'],
  ['aurora', 'Northern lights'], ['flower', 'Flower'], ['orbits', 'Orbits'], ['needles', 'VU needles'], ['ripples', 'Ripples'],
  ['city', 'City skyline'], ['piano', 'Piano keys'], ['blocks', '3D bars'], ['web', 'Constellation'], ['lissa', 'Lissajous'],
  ['snow', 'Snowfall'], ['heart', 'Heart'], ['radar', 'Radar'], ['mosaic', 'Mosaic'], ['ribbons', 'Ribbons']];
const VZ_MORE_DRAW = {};

{
  const TAU = Math.PI * 2, rnd = (a = 1, b = 0) => b + Math.random() * (a - b);
  const wipe = (c, W, H, col) => { c.fillStyle = col; c.fillRect(0, 0, W, H); };
  /* moves on with the music, stands still without it */
  const clock = (slow, loud, lvl) => (VZ.fx.t = (VZ.fx.t || 0) + (vzPlaying() ? slow + lvl * loud : 0));
  /* true once per beat: the bass jumps well over its recent average */
  const beat = bass => {
    const fx = VZ.fx, avg = fx.avg ?? bass; fx.avg = avg * 0.92 + bass * 0.08; fx.rest = (fx.rest || 0) - 1;
    if (vzPlaying() && fx.rest <= 0 && bass > 0.25 && bass > avg * 1.12) { fx.rest = 9; return true; }
    return false;
  };
  const line = (c, pts) => { c.beginPath(); pts.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y))); };

  Object.assign(VZ_MORE_DRAW, {
    spiral(c, W, H, d) {
      wipe(c, W, H, '#05030c');
      const n = 96, bars = vzStep(n, 0.03), cx = W / 2, cy = H / 2, R = Math.min(W, H) * 0.47, rot = performance.now() / 5000;
      for (let i = 0; i < n; i++) {
        const f = i / n, a = rot + f * TAU * 3, r = R * (0.08 + f * 0.92), s = (0.8 + bars[i] * 5.5) * d * (0.5 + f * 0.7);
        c.fillStyle = `hsl(${Math.round(f * 300 + rot * 40) % 360},90%,${Math.round(35 + bars[i] * 40)}%)`;
        c.beginPath(); c.arc(cx + Math.cos(a) * r * (W > H ? Math.min(1.4, W / H) : 1), cy + Math.sin(a) * r, s, 0, TAU); c.fill();
      }
    },
    helix(c, W, H, d) {
      wipe(c, W, H, '#020812');
      const n = Math.max(20, Math.floor(W / (9 * d))), bars = vzStep(n, 0.03), t = clock(0.02, 0.06, bars[2] || 0), mid = H / 2;
      for (let i = 0; i < n; i++) {
        const x = (i + 0.5) / n * W, a = i * 0.35 + t * 2, amp = H * (0.12 + bars[i] * 0.32), y1 = mid + Math.sin(a) * amp, y2 = mid - Math.sin(a) * amp, z = Math.cos(a);
        c.strokeStyle = `rgba(120,170,220,${0.15 + bars[i] * 0.4})`; c.lineWidth = Math.max(1, d); line(c, [[x, y1], [x, y2]]); c.stroke();
        for (const [y, k, col] of [[y1, z, '80,220,255'], [y2, -z, '255,90,170']]) {
          c.fillStyle = `rgba(${col},${0.55 + k * 0.4})`; c.beginPath(); c.arc(x, y, (2 + k * 0.9) * d, 0, TAU); c.fill();
        }
      }
    },
    ridges(c, W, H, d, fresh) {
      // the last moments of the spectrum, one line behind the other
      const fx = VZ.fx, n = 64, rows = 22; vzStep(n, 0.05);
      if (fresh || !fx.rows) { fx.rows = []; fx.k = 0; }
      if (fx.k++ % 3 === 0) { fx.rows.unshift(VZ.bars.slice()); fx.rows.length = Math.min(rows, fx.rows.length); }
      wipe(c, W, H, '#000'); c.lineWidth = Math.max(1, d);
      for (let r = fx.rows.length - 1; r >= 0; r--) {
        const y = H * (0.94 - r / rows * 0.68), w = W * (0.86 - r / rows * 0.3), x0 = (W - w) / 2, row = fx.rows[r];
        c.beginPath();
        for (let i = 0; i < n; i++) {
          const m = Math.abs(i / (n - 1) - 0.5) * 2, v = row[Math.min(n - 1, Math.floor(m * n * 0.9))] * (1 - m) ** 1.3;
          const px = x0 + i / (n - 1) * w, py = y - v * H * 0.34; i ? c.lineTo(px, py) : c.moveTo(px, py);
        }
        c.fillStyle = '#000'; c.fill(); c.strokeStyle = `rgba(255,255,255,${1 - r / rows * 0.75})`; c.stroke();
      }
    },
    retro(c, W, H, d) {
      const { lvl, bass } = vzLevel(), t = clock(0.006, 0.02, lvl), hor = Math.round(H * 0.55), bars = VZ.bars;
      c.fillStyle = vzLin(c, 0, hor, [[0, '#12002e'], [0.7, '#5a0f6b'], [1, '#ff4f8b']]); c.fillRect(0, 0, W, hor);
      const R = Math.min(W * 0.2, hor * 0.62) * (1 + bass * 0.12), sy = hor - R * 0.25;
      c.save(); c.beginPath(); c.rect(0, 0, W, hor); c.clip();
      c.fillStyle = vzLin(c, sy - R, sy + R, [[0, '#ffe66a'], [0.6, '#ff7a5a'], [1, '#ff2f8e']]); c.beginPath(); c.arc(W / 2, sy, R, 0, TAU); c.fill();
      c.fillStyle = '#7a1a72'; for (let i = 0; i < 5; i++) c.fillRect(W / 2 - R, sy + R * (i * 0.17 - 0.12), R * 2, Math.max(1, R * (0.025 + i * 0.012)));
      c.fillStyle = '#16052e'; for (let i = 0; i < 32; i++) { const h = bars[i < 16 ? 15 - i : i - 16] * hor * 0.4 * Math.abs(i - 15.5) / 16; c.fillRect(Math.floor(i / 32 * W), hor - h, Math.ceil(W / 32), h); }
      c.restore();
      c.fillStyle = '#0b0218'; c.fillRect(0, hor, W, H - hor);
      c.strokeStyle = `rgba(255,70,200,${0.55 + lvl * 0.45})`; c.lineWidth = Math.max(1, d);
      for (let i = -14; i <= 14; i++) { line(c, [[W / 2 + i * W * 0.035, hor], [W / 2 + i * W * 0.24, H]]); c.stroke(); }
      for (let i = 0; i < 10; i++) { const f = ((i + t * 6) % 10) / 10, y = hor + f ** 2.4 * (H - hor); line(c, [[0, y], [W, y]]); c.stroke(); }
    },
    honey(c, W, H, d) {
      wipe(c, W, H, '#0c0700');
      const r = Math.max(5 * d, Math.min(W, H) / 11), dx = r * 1.74, dy = r * 1.5, cols = Math.ceil(W / dx) + 1, rows = Math.ceil(H / dy) + 1, bars = vzStep(32, 0.03);
      for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
        const px = x * dx + (y % 2 ? dx / 2 : 0), py = y * dy, far = Math.hypot(px - W / 2, (py - H / 2) * 1.4) / Math.hypot(W / 2, H / 2), v = bars[Math.min(31, Math.floor(far * 26))];
        c.beginPath(); for (let k = 0; k < 6; k++) { const a = TAU / 12 + k * TAU / 6; c.lineTo(px + Math.cos(a) * r * 0.9, py + Math.sin(a) * r * 0.9); } c.closePath();
        c.fillStyle = `hsl(${Math.round(24 + v * 28)},100%,${Math.round(6 + v * 52)}%)`; c.fill();
      }
    },
    kaleido(c, W, H, d, fresh) {
      if (fresh) wipe(c, W, H, '#000'); wipe(c, W, H, 'rgba(0,0,0,0.12)');
      const { lvl } = vzLevel(), t = clock(0.008, 0.03, lvl), bars = VZ.bars, R = Math.hypot(W, H) / 2, N = 12;
      for (let k = 0; k < N; k++) {
        c.save(); c.translate(W / 2, H / 2); c.rotate(k * TAU / N + t * 0.4); if (k % 2) c.scale(1, -1);
        for (let i = 0; i < 7; i++) {
          const v = bars[i * 4], r = R * ((i / 7 + t * 0.5) % 1), a = Math.sin(t * 1.7 + i) * 0.25;
          c.fillStyle = `hsla(${Math.round(i * 50 + t * 90) % 360},95%,60%,${v * 0.8})`;
          c.beginPath(); c.moveTo(r, a * r); c.lineTo(r + (4 + v * 26) * d, a * r + v * 12 * d); c.lineTo(r + v * 10 * d, a * r + (3 + v * 18) * d); c.fill();
        }
        c.restore();
      }
    },
    bubbles(c, W, H, d, fresh) {
      const fx = VZ.fx, bars = vzStep(24, 0.04);
      c.fillStyle = vzLin(c, 0, H, [[0, '#06263c'], [1, '#010a14']]); c.fillRect(0, 0, W, H);
      if (fresh || !fx.ps) fx.ps = [];
      if (vzPlaying()) for (let b = 0; b < 24; b++) if (fx.ps.length < 160 && Math.random() < bars[b] * 0.14) fx.ps.push({ x: (b + Math.random()) / 24 * W, y: H + 8 * d, r: (2 + bars[b] * rnd(9, 3)) * d, s: rnd(1, 0.4), w: rnd(TAU) });
      c.lineWidth = Math.max(1, 0.8 * d);
      fx.ps = fx.ps.filter(p => {
        p.y -= (0.5 + p.s) * d * H / (130 * d); p.w += 0.05; const x = p.x + Math.sin(p.w) * 3 * d;
        c.fillStyle = 'rgba(120,220,255,0.12)'; c.strokeStyle = 'rgba(170,240,255,0.65)'; c.beginPath(); c.arc(x, p.y, p.r, 0, TAU); c.fill(); c.stroke();
        c.fillStyle = 'rgba(255,255,255,0.7)'; c.beginPath(); c.arc(x - p.r * 0.35, p.y - p.r * 0.35, p.r * 0.18, 0, TAU); c.fill();
        return p.y > -p.r;
      });
    },
    rain(c, W, H, d, fresh) {
      const fx = VZ.fx, s = Math.max(8, Math.round(8 * d)), n = Math.ceil(W / s), bars = vzStep(n, 0.03);
      if (fresh || fx.y?.length !== n) { wipe(c, W, H, '#000'); fx.y = Array.from({ length: n }, () => rnd(H)); }
      if (vzPlaying()) wipe(c, W, H, 'rgba(0,6,0,0.13)');
      c.font = `bold ${s}px monospace`; c.textAlign = 'left';
      for (let i = 0; i < n; i++) {
        if (!vzPlaying()) break;
        c.fillStyle = bars[i] > 0.55 ? '#d8ffd8' : `hsl(130,100%,${Math.round(22 + bars[i] * 45)}%)`;
        c.fillText(String.fromCharCode(0x30A0 + Math.floor(Math.random() * 90)), i * s, fx.y[i]);
        fx.y[i] += s * (0.15 + bars[i] * 0.9); if (fx.y[i] > H + s) fx.y[i] = -rnd(H * 0.3);
      }
    },
    works(c, W, H, d, fresh) {
      const fx = VZ.fx, { lvl, bass } = vzLevel();
      if (fresh || !fx.ps) { wipe(c, W, H, '#000'); fx.ps = []; }
      wipe(c, W, H, 'rgba(0,0,6,0.2)');
      if (beat(bass)) {
        const x = rnd(W * 0.88, W * 0.12), y = rnd(H * 0.6, H * 0.12), hue = rnd(360), k = 40 + Math.round(lvl * 50), v = Math.min(W, H) / 70 * (0.7 + bass);
        for (let i = 0; i < k; i++) { const a = i / k * TAU, s = v * rnd(1, 0.35); fx.ps.push({ x, y, vx: Math.cos(a) * s, vy: Math.sin(a) * s, hue: hue + rnd(40), life: 1 }); }
        if (fx.ps.length > 700) fx.ps.splice(0, fx.ps.length - 700);
      }
      const z = Math.max(1.5, 1.5 * d);
      fx.ps = fx.ps.filter(p => {
        p.x += p.vx; p.y += p.vy; p.vx *= 0.97; p.vy = p.vy * 0.97 + H / 5500; p.life -= 0.016;
        c.fillStyle = `hsla(${Math.round(p.hue) % 360},100%,${Math.round(50 + p.life * 30)}%,${Math.max(0, p.life)})`; c.fillRect(p.x, p.y, z, z); return p.life > 0;
      });
    },
    bolt(c, W, H, d, fresh) {
      if (fresh) wipe(c, W, H, '#02030c'); wipe(c, W, H, 'rgba(2,3,14,0.3)');
      const { lvl, bass } = vzLevel(), hit = beat(bass);
      if (hit) wipe(c, W, H, `rgba(150,170,255,${0.08 + bass * 0.12})`);
      const n = !vzPlaying() ? 0 : hit ? 3 : Math.random() < lvl * 0.5 ? 1 : 0;
      c.save(); c.shadowColor = '#7a9cff'; c.shadowBlur = 10 * d; c.strokeStyle = '#e6ecff';
      for (let k = 0; k < n; k++) {
        let x = rnd(W); const pts = [[x, 0]];
        for (let y = 0; y < H * (hit ? 1 : 0.6);) { y += rnd(H * 0.12, H * 0.04); x += rnd(W * 0.05, -W * 0.05); pts.push([x, y]); }
        c.lineWidth = Math.max(1, (hit ? 2 : 1) * d); line(c, pts); c.stroke();
        const from = pts[Math.floor(pts.length / 2)], side = Math.random() < 0.5 ? -1 : 1, br = [from];
        for (let i = 0, q = from; i < 4; i++) { q = [q[0] + side * rnd(W * 0.05), q[1] + rnd(H * 0.08)]; br.push(q); }
        c.lineWidth = Math.max(1, 0.8 * d); line(c, br); c.stroke();
      }
      c.restore();
    },
    aurora(c, W, H, d) {
      c.fillStyle = vzLin(c, 0, H, [[0, '#020614'], [1, '#061a20']]); c.fillRect(0, 0, W, H);
      const { lvl } = vzLevel(), t = clock(0.008, 0.02, lvl), bars = VZ.bars, step = Math.max(2, Math.round(3 * d));
      c.globalCompositeOperation = 'lighter';
      for (const [hue, ph, y0] of [[150, 0, 0.62], [175, 2.1, 0.5], [285, 4.2, 0.42]]) for (let x = 0; x < W; x += step) {
        const f = x / W, y = H * (y0 + 0.1 * Math.sin(f * 5 + t * 2 + ph) + 0.05 * Math.sin(f * 13 - t * 3 + ph)), h = H * (0.12 + bars[Math.floor(f * 24)] * 0.5);
        const g = c.createLinearGradient(0, y - h, 0, y); g.addColorStop(0, `hsla(${hue},90%,55%,0)`); g.addColorStop(1, `hsla(${hue},90%,55%,${0.16 + lvl * 0.4})`);
        c.fillStyle = g; c.fillRect(x, y - h, step, h);
      }
      c.globalCompositeOperation = 'source-over';
    },
    flower(c, W, H, d) {
      wipe(c, W, H, '#0a0410');
      const { lvl, bass } = vzLevel(), t = clock(0.006, 0.02, lvl), bars = VZ.bars, m = Math.min(W, H) * 0.46;
      for (let ring = 4; ring >= 1; ring--) {
        const petals = 5 + ring, r = m * ring / 4 * (0.6 + bars[ring * 3] * 0.45), w = r * 0.34;
        for (let i = 0; i < petals; i++) {
          c.save(); c.translate(W / 2, H / 2); c.rotate(i / petals * TAU + t * (ring % 2 ? 1 : -1));
          c.fillStyle = `hsla(${(320 + ring * 28 + Math.round(t * 30)) % 360},85%,${Math.round(38 + bars[(i * 2 + ring) % 24] * 30)}%,0.72)`;
          c.beginPath(); c.moveTo(0, 0); c.quadraticCurveTo(r * 0.5, -w, r, 0); c.quadraticCurveTo(r * 0.5, w, 0, 0); c.fill(); c.restore();
        }
      }
      c.fillStyle = '#ffe27a'; c.beginPath(); c.arc(W / 2, H / 2, m * (0.07 + bass * 0.07), 0, TAU); c.fill();
    },
    orbits(c, W, H, d, fresh) {
      if (fresh) wipe(c, W, H, '#000'); wipe(c, W, H, 'rgba(0,0,8,0.16)');
      const { lvl, bass } = vzLevel(), t = clock(0.01, 0.03, lvl), bars = VZ.bars, sx = W > H ? Math.min(1.8, W / H) : 1, m = Math.min(W, H) * 0.46;
      for (let i = 0; i < 9; i++) {
        const v = bars[i * 3], r = m * (0.2 + i / 9 * 0.8), a = t * (3.2 - i * 0.28) + i * 1.9;
        c.fillStyle = `hsl(${i * 40},90%,${Math.round(45 + v * 30)}%)`; c.beginPath(); c.arc(W / 2 + Math.cos(a) * r * sx, H / 2 + Math.sin(a) * r, (1.4 + v * 6) * d, 0, TAU); c.fill();
      }
      const s = m * (0.08 + bass * 0.1), g = c.createRadialGradient(W / 2, H / 2, 0, W / 2, H / 2, s * 2);
      g.addColorStop(0, '#fff6c0'); g.addColorStop(0.5, '#ffb020'); g.addColorStop(1, 'rgba(255,120,0,0)'); c.fillStyle = g; c.beginPath(); c.arc(W / 2, H / 2, s * 2, 0, TAU); c.fill();
    },
    needles(c, W, H, d) {
      // two old needle meters: the low half of the sound and the high half
      wipe(c, W, H, '#17120c');
      const fx = VZ.fx, b = vzStep(32, 0.05), avg = (a, z) => { let s = 0; for (let i = a; i < z; i++) s += b[i]; return s / (z - a); };
      fx.n = fx.n || [0, 0]; const side = W > H * 1.3, w = side ? W / 2 : W, h = side ? H : H / 2;
      [[0, 16, 'LOW'], [16, 32, 'HIGH']].forEach(([a, z, name], k) => {
        fx.n[k] += (Math.min(1, avg(a, z) * 1.45) - fx.n[k]) * 0.22;
        const x0 = side ? k * w : 0, y0 = side ? 0 : k * h, p = 5 * d, cx = x0 + w / 2, cy = y0 + h * 1.02, r = Math.min(w * 0.52, h * 0.78);
        c.save(); c.beginPath(); c.rect(x0 + p, y0 + p, w - 2 * p, h - 2 * p); c.clip();
        c.fillStyle = vzLin(c, y0, y0 + h, [[0, '#ffefc0'], [1, '#e2b765']]); c.fillRect(x0, y0, w, h);
        const at = f => -Math.PI / 2 + (f - 0.5) * 1.75;
        for (let i = 0; i <= 20; i++) { const g = at(i / 20), l = i % 5 ? 0.94 : 0.88; c.strokeStyle = i > 14 ? '#c02010' : '#2a2015'; c.lineWidth = Math.max(1, d); line(c, [[cx + Math.cos(g) * r * l, cy + Math.sin(g) * r * l], [cx + Math.cos(g) * r, cy + Math.sin(g) * r]]); c.stroke(); }
        c.strokeStyle = '#c02010'; c.lineWidth = 2 * d; c.beginPath(); c.arc(cx, cy, r, at(0.72), at(1)); c.stroke();
        c.fillStyle = '#2a2015'; c.font = `bold ${Math.round(8 * d)}px Tahoma,sans-serif`; c.textAlign = 'center'; c.fillText(name, cx, cy - r * 0.42);
        const g = at(fx.n[k]); c.strokeStyle = '#101010'; c.lineWidth = Math.max(1, 1.4 * d); line(c, [[cx, cy], [cx + Math.cos(g) * r * 0.97, cy + Math.sin(g) * r * 0.97]]); c.stroke(); c.restore();
      });
      c.textAlign = 'left';
    },
    ripples(c, W, H, d, fresh) {
      const fx = VZ.fx, { lvl, bass } = vzLevel(); if (fresh || !fx.rs) fx.rs = [];
      c.fillStyle = vzLin(c, 0, H, [[0, '#04263a'], [1, '#021018']]); c.fillRect(0, 0, W, H);
      if (beat(bass) || (vzPlaying() && Math.random() < lvl * 0.06)) fx.rs.push({ x: rnd(W), y: rnd(H), r: 0, p: 0.4 + bass * 0.6 });
      const R = Math.max(W, H) * 0.45;
      fx.rs = fx.rs.filter(q => {
        q.r += R / 90;
        for (let k = 0; k < 3; k++) { const r = q.r - k * 7 * d; if (r > 0) { c.strokeStyle = `rgba(150,230,255,${Math.max(0, (1 - q.r / R) * q.p * (1 - k * 0.3))})`; c.lineWidth = Math.max(1, 1.4 * d); c.beginPath(); c.ellipse(q.x, q.y, r, r * 0.55, 0, 0, TAU); c.stroke(); } }
        return q.r < R;
      });
    },
    city(c, W, H, d, fresh) {
      const fx = VZ.fx, n = Math.max(12, Math.min(40, Math.floor(W / (13 * d)))), bars = vzStep(n, 0.02), bw = W / n, s = Math.max(2, Math.round(2 * d));
      if (fresh || !fx.lit) fx.lit = Array.from({ length: n * 60 }, () => Math.random());
      c.fillStyle = vzLin(c, 0, H, [[0, '#070a24'], [0.7, '#2a1f56'], [1, '#6a3560']]); c.fillRect(0, 0, W, H);
      c.fillStyle = '#f4f0d0'; c.beginPath(); c.arc(W * 0.84, H * 0.2, Math.min(W, H) * 0.07, 0, TAU); c.fill();
      for (let i = 0; i < n; i++) {
        const base = 0.12 + (fx.lit[i] * 0.16), h = Math.round(H * (base + bars[i] * 0.62)), x = Math.round(i * bw), w = Math.ceil(bw) - Math.max(1, Math.round(d));
        c.fillStyle = i % 2 ? '#0b0d1c' : '#11142a'; c.fillRect(x, H - h, w, h);
        let k = 0; for (let y = H - h + 2 * s; y < H - s; y += 3 * s) for (let q = x + s; q < x + w - s; q += 2.5 * s, k++) { const l = fx.lit[(i * 37 + k) % fx.lit.length]; if (l > 0.45) { c.fillStyle = l > 0.93 ? '#8fd8ff' : '#ffd36a'; c.fillRect(Math.round(q), y, s, s); } }
      }
    },
    piano(c, W, H, d) {
      const whites = Math.max(14, Math.min(42, Math.round(W / (11 * d)))), bars = vzStep(whites, 0.05), kw = W / whites, top = Math.round(H * 0.55);
      wipe(c, W, H, '#08080e');
      for (let i = 0; i < whites; i++) {
        const v = bars[i], hue = Math.round(i / whites * 300);
        if (v > 0.03) { c.fillStyle = vzLin(c, top, top - v * top, [[0, `hsla(${hue},95%,60%,0.95)`], [1, `hsla(${hue},95%,60%,0)`]]); c.fillRect(i * kw + 1, top - v * top, kw - 2, v * top); }
        c.fillStyle = v > 0.35 ? `hsl(${hue},95%,${Math.round(92 - v * 30)}%)` : '#f2f2ea'; c.fillRect(i * kw, top, kw - Math.max(1, d * 0.7), H - top);
      }
      for (let i = 0; i < whites - 1; i++) if (![2, 6].includes(i % 7)) { const v = (bars[i] + bars[i + 1]) / 2; c.fillStyle = v > 0.45 ? `hsl(${Math.round(i / whites * 300)},80%,45%)` : '#101014'; c.fillRect((i + 0.68) * kw, top, kw * 0.6, (H - top) * 0.6); }
    },
    blocks(c, W, H, d) {
      c.fillStyle = vzLin(c, 0, H, [[0, '#10141f'], [1, '#04060a']]); c.fillRect(0, 0, W, H);
      const n = Math.max(8, Math.min(32, Math.floor(W / (14 * d)))), bars = vzStep(n, 0.03), s = W / (n + 1), w = s * 0.62, z = s * 0.3, low = H - 4 * d;
      for (let i = 0; i < n; i++) {
        const x = s * 0.5 + i * s, h = Math.max(2 * d, bars[i] * (H - z - 10 * d)), y = low - h, hue = Math.round(190 + i / n * 150);
        c.fillStyle = `hsl(${hue},75%,48%)`; c.fillRect(x, y, w, h);
        c.fillStyle = `hsl(${hue},75%,28%)`; c.beginPath(); c.moveTo(x + w, y); c.lineTo(x + w + z, y - z); c.lineTo(x + w + z, low - z); c.lineTo(x + w, low); c.fill();
        c.fillStyle = `hsl(${hue},85%,68%)`; c.beginPath(); c.moveTo(x, y); c.lineTo(x + z, y - z); c.lineTo(x + w + z, y - z); c.lineTo(x + w, y); c.fill();
      }
    },
    web(c, W, H, d, fresh) {
      const fx = VZ.fx, { lvl, bass } = vzLevel(), bars = VZ.bars;
      if (fresh || !fx.ps) fx.ps = Array.from({ length: 56 }, (_, i) => ({ x: rnd(W), y: rnd(H), vx: rnd(1, -1), vy: rnd(1, -1), b: i % 28 }));
      wipe(c, W, H, '#030612');
      const sp = vzPlaying() ? (0.15 + lvl * 2.4) * d : 0, near = Math.min(W, H) * (0.28 + bass * 0.22); c.lineWidth = Math.max(1, 0.7 * d);
      for (const p of fx.ps) { p.x += p.vx * sp; p.y += p.vy * sp; if (p.x < 0 || p.x > W) { p.vx *= -1; p.x = Math.max(0, Math.min(W, p.x)); } if (p.y < 0 || p.y > H) { p.vy *= -1; p.y = Math.max(0, Math.min(H, p.y)); } }
      fx.ps.forEach((p, i) => {
        for (let k = i + 1; k < fx.ps.length; k++) { const q = fx.ps[k], g = Math.hypot(p.x - q.x, p.y - q.y); if (g < near) { c.strokeStyle = `rgba(110,170,255,${(1 - g / near) * (0.2 + lvl)})`; line(c, [[p.x, p.y], [q.x, q.y]]); c.stroke(); } }
        c.fillStyle = `hsl(${200 + p.b * 4},100%,${Math.round(60 + bars[p.b] * 35)}%)`; c.beginPath(); c.arc(p.x, p.y, (1 + bars[p.b] * 3.5) * d, 0, TAU); c.fill();
      });
    },
    lissa(c, W, H, d, fresh) {
      if (fresh) wipe(c, W, H, '#000'); wipe(c, W, H, 'rgba(4,0,10,0.14)');
      const { lvl, bass } = vzLevel(), t = clock(0.006, 0.02, lvl), bars = VZ.bars, a = 3 + Math.round(bass * 2), b = 2 + Math.round((bars[12] || 0) * 3), k = 0.3 + lvl * 0.7, pts = [];
      for (let i = 0; i <= 260; i++) { const p = i / 260 * TAU; pts.push([W / 2 + Math.sin(a * p + t * 3) * W * 0.46 * k, H / 2 + Math.sin(b * p) * H * 0.46 * k]); }
      c.strokeStyle = `hsl(${Math.round(t * 140) % 360},100%,65%)`; c.lineWidth = Math.max(1, 1.3 * d); line(c, pts); c.stroke();
    },
    snow(c, W, H, d, fresh) {
      const fx = VZ.fx, { lvl, bass } = vzLevel(), bars = VZ.bars;
      c.fillStyle = vzLin(c, 0, H, [[0, '#0a1830'], [1, '#2c4a70']]); c.fillRect(0, 0, W, H);
      if (fresh || !fx.ps) fx.ps = Array.from({ length: 170 }, () => ({ x: rnd(W), y: rnd(H), z: rnd(1, 0.25), w: rnd(TAU) }));
      const wind = Math.sin(performance.now() / 3000) * (0.4 + bass * 3) * d;
      for (const p of fx.ps) {
        if (vzPlaying()) { p.y += (0.3 + lvl * 2.6) * p.z * d; p.x += wind * p.z + Math.sin(p.w += 0.03) * 0.3 * d; }
        if (p.y > H) { p.y = -2; p.x = rnd(W); } if (p.x > W) p.x -= W; if (p.x < 0) p.x += W;
        c.fillStyle = `rgba(255,255,255,${0.35 + p.z * 0.6})`; c.beginPath(); c.arc(p.x, p.y, (0.6 + p.z * 1.5 + bass * p.z) * d, 0, TAU); c.fill();
      }
      c.fillStyle = '#eef6ff'; c.beginPath(); c.moveTo(0, H); for (let i = 0; i <= 31; i++) c.lineTo(i / 31 * W, H - H * (0.04 + bars[i] * 0.22)); c.lineTo(W, H); c.fill();
    },
    heart(c, W, H, d) {
      wipe(c, W, H, '#12020a');
      const { lvl, bass } = vzLevel(), bars = VZ.bars, m = Math.min(W, H) * 0.026 * (0.8 + bass * 0.45);
      const shape = (k, wob) => { c.beginPath(); for (let i = 0; i <= 90; i++) { const p = i / 90 * TAU, r = k * (1 + (wob ? bars[Math.floor(Math.abs(i - 45) / 45 * 24)] * 0.22 : 0)), x = 16 * Math.sin(p) ** 3, y = 13 * Math.cos(p) - 5 * Math.cos(2 * p) - 2 * Math.cos(3 * p) - Math.cos(4 * p); c.lineTo(W / 2 + x * m * r, H / 2 - (y + 2) * m * r); } c.closePath(); };
      for (let k = 3; k > 0; k--) { shape(1 + k * 0.16 + lvl * k * 0.2, true); c.strokeStyle = `rgba(255,80,130,${0.5 - k * 0.12})`; c.lineWidth = Math.max(1, 1.4 * d); c.stroke(); }
      shape(0.95); c.fillStyle = vzLin(c, H * 0.2, H * 0.85, [[0, '#ff7aa0'], [1, '#c0103c']]); c.fill();
    },
    radar(c, W, H, d, fresh) {
      const fx = VZ.fx, bars = vzStep(32, 0.03), cx = W / 2, cy = H / 2, R = Math.min(W, H) * 0.47; if (fresh || !fx.hits) { fx.hits = []; fx.a = 0; }
      wipe(c, W, H, '#010a04'); c.strokeStyle = '#0c4a22'; c.lineWidth = Math.max(1, 0.8 * d);
      for (let k = 1; k <= 4; k++) { c.beginPath(); c.arc(cx, cy, R * k / 4, 0, TAU); c.stroke(); }
      line(c, [[cx - R, cy], [cx + R, cy]]); c.stroke(); line(c, [[cx, cy - R], [cx, cy + R]]); c.stroke();
      if (vzPlaying()) { fx.a += 0.035; for (let i = 0; i < 32; i += 2) if (bars[i] > 0.4 && Math.random() < bars[i] * 0.35) fx.hits.push({ a: fx.a, r: R * (0.1 + i / 32 * 0.88), v: bars[i], life: 1 }); }
      for (let k = 0; k < 26; k++) { c.fillStyle = `rgba(60,255,120,${0.16 * (1 - k / 26)})`; c.beginPath(); c.moveTo(cx, cy); c.arc(cx, cy, R, fx.a - (k + 1) * 0.03, fx.a - k * 0.03); c.fill(); }
      fx.hits = fx.hits.filter(h => { h.life -= 0.008; c.fillStyle = `rgba(150,255,170,${Math.max(0, h.life)})`; c.beginPath(); c.arc(cx + Math.cos(h.a) * h.r, cy + Math.sin(h.a) * h.r, (1 + h.v * 2.4) * d, 0, TAU); c.fill(); return h.life > 0; });
    },
    mosaic(c, W, H, d, fresh) {
      const fx = VZ.fx, s = Math.max(8, Math.round(Math.min(W, H) / 9)), cols = Math.ceil(W / s), rows = Math.ceil(H / s), bars = vzStep(32, 0.03);
      if (fresh || fx.m?.length !== cols * rows) fx.m = Array.from({ length: cols * rows }, () => ({ b: Math.floor(rnd(32)), h: rnd(50) }));
      wipe(c, W, H, '#000'); const hue = performance.now() / 60, g = Math.max(1, Math.round(d));
      fx.m.forEach((q, i) => { const v = bars[q.b]; if (vzPlaying() && Math.random() < 0.004) q.b = Math.floor(rnd(32)); c.fillStyle = `hsl(${Math.round(hue + q.h + q.b * 4) % 360},80%,${Math.round(8 + v * 55)}%)`; c.fillRect((i % cols) * s, Math.floor(i / cols) * s, s - g, s - g); });
    },
    ribbons(c, W, H, d) {
      wipe(c, W, H, '#07040f');
      const { lvl } = vzLevel(), t = clock(0.01, 0.03, lvl), bars = VZ.bars, n = 48; c.globalCompositeOperation = 'lighter';
      for (let k = 0; k < 5; k++) {
        const v = bars[k * 5], y = (f, o) => H / 2 + Math.sin(f * (3 + k * 0.7) + t * (1.4 + k * 0.3) + k) * H * (0.12 + v * 0.3) + o * (2 + v * 16) * d * Math.sin(f * 4 + t * 2 + k * 2);
        c.beginPath(); for (let i = 0; i <= n; i++) c.lineTo(i / n * W, y(i / n * 3, 1)); for (let i = n; i >= 0; i--) c.lineTo(i / n * W, y(i / n * 3, -1)); c.closePath();
        c.fillStyle = `hsla(${(k * 62 + Math.round(t * 40)) % 360},90%,58%,0.5)`; c.fill();
      }
      c.globalCompositeOperation = 'source-over';
    },
  });
}
