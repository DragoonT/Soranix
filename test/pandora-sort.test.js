// Pandora's stations in the library (pandora.js): recently played first, A to Z, or Pandora's own
// order; when each one last played is kept by Soranix (Pandora's list doesn't say).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

const SRC = fs.readFileSync(path.join(__dirname, '..', 'pandora.js'), 'utf8');
const take = (re, name, deps = {}) => { const m = re.exec(SRC); assert.ok(m, name); return new Function(...Object.keys(deps), `${m[0]}\nreturn ${name};`)(...Object.values(deps)); };
const pdSorted = take(/^function pdSorted\(list, how, playedAt\) \{[\s\S]*?\n\}/m, 'pdSorted');
const names = l => l.map(p => p.name);
const STATIONS = [{ id: '1', name: 'Tom Petty Radio' }, { id: '2', name: 'classic Country' }, { id: '3', name: 'Adele Radio' }, { id: '4', name: 'Station 10' }, { id: '5', name: 'Station 9' }];

test('recently played first, newest first; the rest in Pandora\'s order', () => {
  assert.deepEqual(names(pdSorted(STATIONS, 'recent', { 3: 200, 5: 100 })), ['Adele Radio', 'Station 9', 'Tom Petty Radio', 'classic Country', 'Station 10']);
  assert.deepEqual(names(pdSorted(STATIONS, 'recent', {})), names(STATIONS), 'nothing played yet: Pandora\'s order');
});

test('A to Z: no matter the capitals, numbers in number order', () => {
  assert.deepEqual(names(pdSorted(STATIONS, 'az', {})), ['Adele Radio', 'classic Country', 'Station 9', 'Station 10', 'Tom Petty Radio']);
});

test('Pandora\'s own order, and the list itself never changed', () => {
  const copy = STATIONS.slice();
  assert.deepEqual(names(pdSorted(STATIONS, 'pandora', { 3: 1 })), names(STATIONS));
  pdSorted(STATIONS, 'az', {}); pdSorted(STATIONS, 'recent', { 3: 1 });
  assert.deepEqual(STATIONS, copy);
});

test('a station playing is noted once a minute at most, and the list follows it', () => {
  const store = {}, LS = { get: (k, d) => (k in store ? store[k] : d), set: (k, v) => { store[k] = v; } };
  let drawn = 0, now = 1000000;
  const D = { now: () => now };
  const deps = { LS, YT: { svc: 'pd' }, ytRenderTree: () => drawn++, Date: D };
  const pdSortNow = take(/^const pdSortNow = .*;$/m, 'pdSortNow', { LS });
  const pdPlayed = take(/^function pdPlayed\(station\) \{[\s\S]*?\n\}/m, 'pdPlayed', { ...deps, pdSortNow });
  pdPlayed('st1'); now += 30000; pdPlayed('st1'); now += 31000; pdPlayed('st1'); pdPlayed(null);
  assert.equal(store.pdPlayedAt.st1, 1061000);
  assert.equal(drawn, 2);
  store.pdSort = 'az'; now += 61000; pdPlayed('st1');
  assert.equal(drawn, 2, 'A to Z: nothing to move');
});

test('the menu offers the three orders, the one in use ticked; a choice re-sorts the sidebar and Discover\'s tiles', () => {
  const store = { pdSort: 'az' }, LS = { get: (k, d) => (k in store ? store[k] : d), set: (k, v) => { store[k] = v; } };
  let drawn = 0, home = 0;
  const L = { view: { node: 'ythome' } };
  const pdSortNow = take(/^const pdSortNow = .*;$/m, 'pdSortNow', { LS });
  const pdSortSet = take(/^function pdSortSet\(k\) \{.*\}$/m, 'pdSortSet', { LS, L, ytRenderTree: () => drawn++, ytHome: () => home++ });
  const items = take(/^const pdSortItems = [\s\S]*?\n\];$/m, 'pdSortItems', { pdSortNow, pdSortSet })();
  assert.deepEqual(items.map(i => i.check), [false, true, false]);
  items[0].fn();
  assert.equal(store.pdSort, 'recent'); assert.equal(drawn, 1); assert.equal(home, 1, 'Discover showing: its tiles too');
  L.view = { node: 'ytliked' }; items[2].fn();
  assert.equal(store.pdSort, 'pandora'); assert.equal(home, 1, 'not showing: left alone');
});

test('Discover\'s station tiles: Shuffle first, then in the order chosen', () => {
  const store = { pdSort: 'recent', pdPlayedAt: { b: 5 } }, LS = { get: (k, d) => (k in store ? store[k] : d) };
  const pdSortNow = take(/^const pdSortNow = .*;$/m, 'pdSortNow', { LS });
  const order = take(/^const pdStationOrder = [\s\S]*?\n\};$/m, 'pdStationOrder', { LS, pdSortNow, pdSorted });
  const items = [{ id: 'a', name: 'Zed', sub: 'Station' }, { id: 'q', name: 'QuickMix', sub: 'Shuffle • all your stations' }, { id: 'b', name: 'Abba', sub: 'Station' }];
  assert.deepEqual(order(items).map(x => x.id), ['q', 'b', 'a']);
  store.pdSort = 'az';
  assert.deepEqual(order(items).map(x => x.id), ['q', 'b', 'a']);
  store.pdSort = 'pandora'; store.pdPlayedAt = {};
  assert.deepEqual(order(items).map(x => x.id), ['q', 'a', 'b']);
});

test('the button: the order now; each click the next one, round and round', () => {
  const store = {}, LS = { get: (k, d) => (k in store ? store[k] : d) };
  const pdSortNow = take(/^const pdSortNow = .*;$/m, 'pdSortNow', { LS });
  const PD_ORDERS = take(/^const PD_ORDERS = .*;$/m, 'PD_ORDERS');
  const label = take(/^const pdSortLabel = .*;$/m, 'pdSortLabel', { pdSortNow });
  const next = take(/^const pdSortNext = .*;$/m, 'pdSortNext', { pdSortNow, PD_ORDERS });
  assert.equal(label(), 'Sort: recently played'); assert.equal(next(), 'az');
  store.pdSort = 'az'; assert.equal(label(), 'Sort: A to Z'); assert.equal(next(), 'pandora');
  store.pdSort = 'pandora'; assert.equal(label(), "Sort: Pandora's order"); assert.equal(next(), 'recent');
  const ytm = fs.readFileSync(path.join(__dirname, '..', 'ytm.js'), 'utf8');
  assert.match(ytm, /if \(YT\.svc === 'pd'\) view\.sort = \{ label: pdSortLabel, next: \(\) => pdSortSet\(pdSortNext\(\)\) \};/, 'on Pandora\'s Discover');
  const html = fs.readFileSync(path.join(__dirname, '..', 'index.html'), 'utf8'), app = fs.readFileSync(path.join(__dirname, '..', 'app.js'), 'utf8');
  assert.match(html, /id="lib-more">More<\/button>[\s\S]*?id="lib-sort"/, 'at the bottom, with More');
  const sorts = fs.readFileSync(path.join(__dirname, '..', 'list-sort.js'), 'utf8');
  assert.match(sorts, /if \(v\.sort\) \{ b\.textContent = v\.sort\.label\(\); b\.onclick = v\.sort\.next;/, 'the stations have their own order button');
});
