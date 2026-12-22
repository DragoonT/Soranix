// The Settings window (settings-win.js), run on its own with a small stand-in for the page
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const src = fs.readFileSync(path.join(__dirname, '..', 'settings-win.js'), 'utf8').replace(/\r\n/g, '\n');
const cut = (a, b) => src.slice(src.indexOf(a), src.indexOf(b, src.indexOf(a)));

test('a label: its name, what it is set to, and the last bracket as the note', () => {
  const setLabel = new Function('tr', cut('function setLabel(', 'function setRow(') + 'return setLabel;')(s => s);
  const is = (label, name, value, note) => assert.deepEqual(setLabel({ label, sub: [] }), { name, value, note });
  is('Sound output: Headphones (Sony) (Bluetooth)', 'Sound output', 'Headphones (Sony)', 'Bluetooth');
  is('Sound output: Speakers (Realtek(R) Audio)', 'Sound output', 'Speakers', 'Realtek(R) Audio');
  is('Sound output: Mic (2- USB (x) Audio) (046d:09a6)', 'Sound output', 'Mic (2- USB (x) Audio)', '046d:09a6');
  is('Mini mode   (Ctrl+M)', 'Mini mode', '', 'Ctrl+M');
  is('Size: Big (2x)', 'Size', 'Big (2x)', '');
  is('Crossfade', 'Crossfade', '', '');
});

// just enough of a page: elements with children, and one of them has the focus
function page() {
  const doc = { activeElement: null };
  const el = () => {
    const e = { kids: [], dataset: {}, className: '', scrollTop: 0, setAttribute() {}, matches: () => false,
      append: (...k) => { e.kids.push(...k); }, get children() { return e.kids; }, all: () => e.kids.flatMap(k => [k, ...k.all()]),
      contains: x => x === e || e.all().includes(x), focus: () => { doc.activeElement = e; },
      replaceChildren: (...k) => { if (e.all().includes(doc.activeElement)) doc.activeElement = null; e.kids = k; },
      querySelectorAll: s => e.all().filter(k => k.className.split(' ').includes(s.slice(1))),
      querySelector: s => e.all().find(k => s === `[data-k="${k.dataset.k}"]`),
      set innerHTML(h) { e.replaceChildren(...[...h.matchAll(/data-k="(\w+)"/g)].map(m => Object.assign(el(), { dataset: { k: m[1] } }))); } };
    return e;
  };
  return { doc: Object.assign(doc, { createElement: el }), nav: el(), box: el() };
}
test('drawn again, the focus is back on the same row or group', async () => {
  const { doc, nav, box } = page(), items = [{ label: 'One', sub: [{ label: 'Red', fn() {} }, '-', { label: 'Blue', fn() {} }] }, { label: 'Two', fn() {} }];
  const code = cut('const SET_GROUPS', '/* the settings of every group') + cut('function setLabel(', 'function setupSettingsWin(');
  const { SETW, renderSettings } = new Function('document', '$', 'LS', 'tr', 'esc', 'normItem', 'isTicked', 'isShown', 'settingsGroups', code + 'return { SETW, renderSettings };')(
    doc, s => (s === '#set-nav' ? nav : box), { get: (_k, d) => d }, s => s, String, i => i, () => false, () => true, () => [['general', items]]);
  SETW.open.add('general/One'); await renderSettings();
  const rows = () => box.querySelectorAll('.set-row'); assert.equal(rows().length, 4);
  for (const i of [2, 3]) { rows()[i].focus(); await renderSettings(); assert.equal(rows().indexOf(doc.activeElement), i); }
  nav.kids[2].focus(); await renderSettings(); assert.equal(nav.kids.indexOf(doc.activeElement), 2);
  doc.activeElement = null; await renderSettings(); assert.equal(doc.activeElement, null, 'the focus is never taken from elsewhere');
});
