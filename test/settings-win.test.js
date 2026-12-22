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
