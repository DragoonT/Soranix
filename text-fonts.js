/* ------------------------------------------------------------------ Text font
   Lets you choose the font of the player's text (lists, menus, lyrics, dialogs, scrolling title),
   while buttons, window titles and the fixed main / EQ labels keep their own look.
   Loaded beside settings-win.js; applied at start and from main menu / Settings > Text font. */
const TEXT_FONTS = [
  { key: 'classic', label: 'Classic', family: '' },
  { key: 'normal', label: 'Normal', family: '"Segoe UI",Arial,Tahoma,sans-serif' },
  { key: '8bit', label: '8-bit', face: 'Sx 8bit', family: '"Sx 8bit",Arial,Tahoma,sans-serif' },
  { key: 'audiowide', label: 'Audiowide', face: 'Sx Audiowide', family: '"Sx Audiowide",Arial,Tahoma,sans-serif', file: 'vendor/audiowide.ttf' },
  { key: 'orbitron', label: 'Orbitron', face: 'Sx Orbitron', family: '"Sx Orbitron",Arial,Tahoma,sans-serif', file: 'vendor/orbitron.ttf' },
  { key: 'fredoka', label: 'Fredoka', face: 'Sx Fredoka', family: '"Sx Fredoka",Arial,Tahoma,sans-serif', file: 'vendor/fredoka.ttf' },
  { key: 'comicneue', label: 'Comic Neue', face: 'Sx Comic Neue', family: '"Sx Comic Neue",Arial,Tahoma,sans-serif', file: 'vendor/comicneue.ttf' },
  { key: 'vt323', label: 'VT323', face: 'Sx VT323', family: '"Sx VT323",Arial,Tahoma,sans-serif', file: 'vendor/vt323.ttf' },
  { key: 'exo2', label: 'Exo 2', face: 'Sx Exo 2', family: '"Sx Exo 2",Arial,Tahoma,sans-serif', file: 'vendor/exo2.ttf' },
  { key: 'righteous', label: 'Righteous', face: 'Sx Righteous', family: '"Sx Righteous",Arial,Tahoma,sans-serif', file: 'vendor/righteous.ttf' },
  { key: 'varelaround', label: 'Varela Round', face: 'Sx Varela Round', family: '"Sx Varela Round",Arial,Tahoma,sans-serif', file: 'vendor/varelaround.ttf' },
];

function textFont() {
  const k = LS.get('textFont', 'classic');
  return TEXT_FONTS.some(f => f.key === k) ? k : 'classic';
}

/* redraw and re-measure the scrolling title in the main window and mini mode */
function textFontRedrawMarquee() {
  const span = typeof $ === 'function' ? $('#marqtext') : null;
  if (span) { span.dataset.mode = ''; span.dataset.base = ''; }
  if (typeof S !== 'undefined') S.marqFit = {};
  if (typeof MINI !== 'undefined') { MINI.textKey = ''; MINI.wide = 0; }
  const now = typeof performance !== 'undefined' ? performance.now() : 0;
  if (typeof drawMarquee === 'function' && span) drawMarquee(now);
  if (typeof MINI !== 'undefined' && MINI.on && typeof drawMini === 'function') drawMini(now);
}

function applyTextFont() {
  const key = textFont(), f = TEXT_FONTS.find(x => x.key === key) || TEXT_FONTS[0];
  const root = document.documentElement, cls = document.body?.classList;
  if (f.key === 'classic') {
    cls?.remove('txtfont', 'txtfont-8bit');
    root.style.removeProperty('--tfont');
  } else {
    root.style.setProperty('--tfont', f.family);
    cls?.add('txtfont');
    cls?.toggle('txtfont-8bit', f.key === '8bit');
  }
  textFontRedrawMarquee();
  if (f.face && document.fonts?.load) {
    document.fonts.load('12px "' + f.face + '"').then(() => { if (textFont() === f.key) textFontRedrawMarquee(); }).catch(() => {});
  }
}

function setTextFont(key) {
  const f = TEXT_FONTS.find(x => x.key === key) || TEXT_FONTS[0];
  LS.set('textFont', f.key);
  applyTextFont();
  showMsg('TEXT FONT: ' + f.label.toUpperCase(), 1800);
}

function textFontItems() {
  const cur = textFont();
  return TEXT_FONTS.map(f => ({
    label: f.label,
    check: cur === f.key,
    font: f.family || 'var(--font0)',
    fn: () => setTextFont(f.key),
  }));
}

if (typeof document !== 'undefined' && document.body) applyTextFont();
