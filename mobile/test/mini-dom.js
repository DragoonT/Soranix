// A small stand-in for the page's DOM, enough for android.js's touch handling: elements with an
// id, classes, data- and other attributes, a parent and children; CSS selectors (tag, #id,
// .class, [attr], [attr="value"], the descendant space, commas); events that go through the
// window's listeners first (android.js's are capturing), then up from the target.
class Ev {
  constructor(type, o = {}) {
    Object.assign(this, { bubbles: true, cancelable: true, isTrusted: false, ...o, type });
    this.defaultPrevented = false; this._stop = false; this._stopNow = false;
  }
  preventDefault() { this.defaultPrevented = true; }
  stopPropagation() { this._stop = true; }
  stopImmediatePropagation() { this._stop = true; this._stopNow = true; }
}

// "a b.c, d" -> [[{tag,id,cls,attrs} ...] ...]
function parse(sel) {
  return sel.split(',').map(part => part.trim().split(/\s+/).map(c => {
    const o = { tag: '', id: '', cls: [], attrs: [] };
    const re = /([a-zA-Z][\w-]*)|#([\w-]+)|\.([\w-]+)|\[([\w-]+)(?:="([^"]*)")?\]/g;
    let m;
    while ((m = re.exec(c))) {
      if (m[1]) o.tag = m[1].toLowerCase(); else if (m[2]) o.id = m[2]; else if (m[3]) o.cls.push(m[3]);
      else o.attrs.push([m[4], m[5]]);
    }
    return o;
  }));
}
const one = (el, c) => (!c.tag || el.tag === c.tag) && (!c.id || el.id === c.id)
  && c.cls.every(k => el.classList.contains(k))
  && c.attrs.every(([k, v]) => (v === undefined ? el.getAttribute(k) !== null : el.getAttribute(k) === v));
function matchChain(el, chain) {
  if (!one(el, chain[chain.length - 1])) return false;
  let i = chain.length - 2, at = el.parent;
  while (i >= 0 && at) { if (at.tag && one(at, chain[i])) i--; at = at.parent; }
  return i < 0;
}

function createDom() {
  const dom = { windowListeners: () => [], observers: [] };
  class El {
    constructor(tag, { id = '', cls = '', attrs = {}, text = '' } = {}) {
      this.tag = tag; this.id = id; this.children = []; this.parent = null; this.listeners = {};
      this.textContent = text; this.attrs = { ...attrs }; const props = {};
      this.style = { zIndex: '', display: '', transform: '', setProperty: (k, v) => { props[k] = v; }, removeProperty: k => { delete props[k]; }, getPropertyValue: k => props[k] || '' };
      const set = new Set(cls.split(/\s+/).filter(Boolean));
      this.classList = { contains: c => set.has(c), add: (...c) => c.forEach(x => set.add(x)), remove: (...c) => c.forEach(x => set.delete(x)),
        toggle: (c, on = !set.has(c)) => { if (on) set.add(c); else set.delete(c); return on; } };
      this.dataset = new Proxy({}, {
        get: (_, k) => this.attrs['data-' + String(k).replace(/[A-Z]/g, x => '-' + x.toLowerCase())],
        set: (_, k, v) => { this.attrs['data-' + String(k).replace(/[A-Z]/g, x => '-' + x.toLowerCase())] = String(v); return true; },
      });
      this._disabled = false;
    }
    get disabled() { return this._disabled; }
    set disabled(v) { v = !!v; if (v === this._disabled) return; this._disabled = v; for (const o of dom.observers) if (o.target === this) queueMicrotask(() => o.cb([{ attributeName: 'disabled' }])); }
    getAttribute(k) { return k === 'id' ? (this.id || null) : k === 'class' ? null : k in this.attrs ? this.attrs[k] : null; }
    setAttribute(k, v) { this.attrs[k] = String(v); }
    append(...kids) { for (const k of kids) { k.parent = this; this.children.push(k); } return this; }
    appendChild(k) { this.append(k); return k; }
    *all() { for (const c of this.children) { yield c; yield* c.all(); } }
    matches(sel) { return parse(sel).some(chain => matchChain(this, chain)); }
    closest(sel) { for (let e = this; e && e.tag; e = e.parent) if (e.matches(sel)) return e; return null; }
    querySelectorAll(sel) { return [...this.all()].filter(e => e.matches(sel)); }
    querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
    addEventListener(t, fn) { (this.listeners[t] ||= []).push(fn); }
    removeEventListener(t, fn) { this.listeners[t] = (this.listeners[t] || []).filter(f => f !== fn); }
    setPointerCapture() {}
    getBoundingClientRect() { return { top: 0, height: 0, left: 0, width: 0 }; }
    click() { return this.dispatchEvent(new Ev('click', { isTrusted: false })); }
    // the window's listeners (capturing), then the target and its parents
    dispatchEvent(ev) {
      ev.target = this;
      for (const fn of dom.windowListeners(ev.type)) { fn(ev); if (ev._stopNow) return !ev.defaultPrevented; }
      if (ev._stop) return !ev.defaultPrevented;
      for (let e = this; e; e = ev.bubbles ? e.parent : null) {
        for (const fn of [...(e.listeners[ev.type] || [])]) { fn(ev); if (ev._stopNow) return !ev.defaultPrevented; }
        if (ev._stop) break;
      }
      return !ev.defaultPrevented;
    }
  }
  const root = new El('html');
  const body = new El('body');
  root.append(body);
  root.clientWidth = 400; root.clientHeight = 800;
  root.style.setProperty = () => {};
  const document = {
    documentElement: root, body,
    getElementById: id => [...root.all()].find(e => e.id === id) || null,
    querySelector: s => root.querySelector(s),
    querySelectorAll: s => root.querySelectorAll(s),
    createElement: tag => new El(tag),
  };
  const el = (tag, o, ...kids) => new El(tag, o).append(...kids);
  class MutationObserver {
    constructor(cb) { this.cb = cb; }
    observe(target) { dom.observers.push({ target, cb: this.cb }); }
    disconnect() { dom.observers = dom.observers.filter(o => o.cb !== this.cb); }
  }
  class MouseEvent extends Ev {}
  return Object.assign(dom, { document, el, body, Event: Ev, MouseEvent, MutationObserver,
    getComputedStyle: e => ({ display: e.style.display || 'block', getPropertyValue: () => '' }) });
}

module.exports = { createDom, Ev };
