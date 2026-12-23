/* The scripts of Windows Media Player skins (.wmz), read and run here step by step.
   They are JScript (old JavaScript) written by strangers, so they are never given to the browser: no eval, no new Function.
   A script only sees plain values, its own objects, and the few player objects wmz.js hands it; no window, no files, no network.
   Steps, call depth, text and list sizes are limited, so a script that never ends is stopped. */
'use strict';
const WMS_MAX = { steps: 400000, depth: 90, text: 200000, list: 20000, src: 1500000, nest: 160 };
class WmsStop extends Error {}                                    // a limit was reached: a script cannot catch this
class WmsThrow { constructor(v) { this.v = v; } }                 // what a script itself throws
class WmsObj { constructor(proto = null) { this.p = new Map(); this.proto = proto; } }
class WmsFn extends WmsObj { constructor(nat, name = '') { super(); this.nat = nat; this.name = name; } }
class WmsHost { constructor(get, set, name = '') { this.get = get; this.set = set || (() => {}); this.name = name; } }   // get(lower-case key) and set(lower-case key, value)
const wmsErr = (m, name = 'TypeError') => { const o = new WmsObj(); o.p.set('message', m); o.p.set('description', m); o.p.set('name', name); o.p.set('number', -1); return new WmsThrow(o); };

/* ---- words ---- */
const WMS_KEYS = new Set('break case catch continue default delete do else finally for function if in instanceof new return switch this throw try typeof var void while with null true false'.split(' '));
const WMS_OPS = ['>>>=', '===', '!==', '>>>', '<<=', '>>=', '==', '!=', '<=', '>=', '&&', '||', '++', '--', '+=', '-=', '*=', '/=', '%=', '&=', '|=', '^=', '<<', '>>'];
const WMS_ESC = { n: '\n', t: '\t', r: '\r', b: '\b', f: '\f', v: '\v', 0: '\0' };
function wmsLex(src) {
  if (src.length > WMS_MAX.src) throw new WmsStop('script too long');
  const out = []; let i = 0, nl = false; const n = src.length;
  const push = (t, v, at) => { out.push({ t, v, nl, at }); nl = false; };
  const value = () => { const p = out[out.length - 1]; return p && (p.t === 'num' || p.t === 'str' || p.t === 're' || p.t === 'id' || (p.t === 'key' && /^(this|null|true|false)$/.test(p.v)) || (p.t === 'op' && /^(\)|\]|\}|\+\+|--)$/.test(p.v))); };
  while (i < n) {
    const c = src[i], at = i;
    if (c === '\n' || c === '\r' || c === '\u2028' || c === '\u2029') { nl = true; i++; continue; }
    if (c <= ' ' || c === '\u00a0' || c === '\ufeff') { i++; continue; }
    if ((c === '/' && src[i + 1] === '/') || src.startsWith('<!--', i) || (nl && src.startsWith('-->', i))) { while (i < n && src[i] !== '\n' && src[i] !== '\r') i++; continue; }
    if (c === '/' && src[i + 1] === '*') { let e = src.indexOf('*/', i + 2); if (e < 0) e = n; if (/[\r\n]/.test(src.slice(i, e))) nl = true; i = e + 2; continue; }
    if (/[A-Za-z_$\u00aa-\uffff]/.test(c)) { while (i < n && /[\w$\u00aa-\uffff]/.test(src[i])) i++; const w = src.slice(at, i); push(WMS_KEYS.has(w) ? 'key' : 'id', w, at); continue; }
    if (/[0-9]/.test(c) || (c === '.' && /[0-9]/.test(src[i + 1] || ''))) {
      const m = /^(?:0[xX][0-9a-fA-F]+|(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?)/.exec(src.slice(i, i + 400))[0]; i += m.length;
      push('num', /^0[0-7]+$/.test(m) ? parseInt(m, 8) : Number(m), at); continue;
    }
    if (c === '"' || c === "'") {
      let s = ''; i++;
      for (;;) {
        if (i >= n || src[i] === '\n' || src[i] === '\r') throw wmsErr('Unterminated string', 'SyntaxError');
        if (src[i] === c) { i++; break; }
        if (src[i] !== '\\') { s += src[i++]; continue; }
        const e = src[i + 1]; i += 2;
        if (e === 'x' || e === 'u') { const k = e === 'x' ? 2 : 4, h = src.slice(i, i + k); if (h.length === k && /^[0-9a-f]+$/i.test(h)) { s += String.fromCharCode(parseInt(h, 16)); i += k; } else s += e; }
        else if (e === '\r') { if (src[i] === '\n') i++; } else if (e !== '\n') s += WMS_ESC[e] ?? e ?? '';
      }
      push('str', s, at); continue;
    }
    if (c === '/' && !value()) {
      let j = i + 1, set = false; for (; j < n && src[j] !== '\n'; j++) { if (src[j] === '\\') { j++; continue; } if (src[j] === '[') set = true; else if (src[j] === ']') set = false; else if (src[j] === '/' && !set) break; }
      const body = src.slice(i + 1, j); i = j + 1; while (i < n && /[a-z]/i.test(src[i])) i++; push('re', [body, src.slice(j + 1, i)], at); continue;
    }
    const op = WMS_OPS.find(o => src.startsWith(o, i)) || c; if (op.length === 1 && !'{}()[];,<>+-*/%&|^!~?:=.'.includes(op)) throw wmsErr('Invalid character', 'SyntaxError');
    i += op.length; push('op', op, at);
  }
  nl = true; push('end', '', n); return out;
}

/* ---- values ---- */
const wmsText = (R, v) => {
  if (typeof v === 'string') return v; if (v === undefined || v === null || typeof v !== 'object') return String(v);
  if (v instanceof WmsHost) return v.name; if (v.a) return v.a.map(x => (x == null ? '' : R.dig(() => wmsText(R, x)))).join(',').slice(0, WMS_MAX.text); if (v.d) return String(v.d); if (v.re) return String(v.re);
  if (v instanceof WmsFn) return 'function ' + v.name + '() {}';
  const f = wmsFind(v, 'toString'); if (f instanceof WmsFn) { const r = R.call(f, v, []); if (r === null || typeof r !== 'object') return String(r); }
  return v.p.has('message') ? (v.p.get('name') || 'Error') + ': ' + v.p.get('message') : '[object Object]';
};
const wmsPrim = (R, v, text) => { if (v === null || typeof v !== 'object') return v; if (v.d && !text) return v.d.getTime(); const f = !(v instanceof WmsHost) && !v.a && wmsFind(v, 'valueOf'); if (f instanceof WmsFn) { const r = R.call(f, v, []); if (r === null || typeof r !== 'object') return r; } return wmsText(R, v); };
const wmsNum = (R, v) => Number(wmsPrim(R, v));
const wmsFind = (o, k) => { for (let n = 0; o && n < 50; o = o.proto, n++) if (o.p.has(k)) return o.p.get(k); return undefined; };
const wmsSame = (R, a, b) => { if (a == null || b == null) return a == b; const x = typeof a === 'object', y = typeof b === 'object'; if (x && y) return a === b; if (x) a = wmsPrim(R, a); if (y) b = wmsPrim(R, b); return a == b; }; // eslint-disable-line eqeqeq
/* a pattern that can take forever ((a+)+ and the like) is refused, and texts are short */
function wmsRegex(src, flags) {
  if (src.length > 300 || /\([^()]*(?:[*+]|\{\d*,|\|)[^()]*\)(?:[*+]|\{\d*,)/.test(src) || /\\[1-9]/.test(src) || (src.match(/[*+]|\{\d*,/g) || []).length > 8) throw wmsErr('Pattern not supported', 'RegExpError');
  try { return new RegExp(src, flags.replace(/[^gim]/g, '')); } catch { throw wmsErr('Bad pattern', 'RegExpError'); }
}
const wmsIndex = k => (typeof k === 'number' ? (Number.isInteger(k) && k >= 0 ? k : -1) : /^(0|[1-9]\d{0,8})$/.test(k) ? +k : -1);
const wmsInt = (R, v, d) => { if (v === undefined) return d; const n = Math.trunc(wmsNum(R, v)); return Number.isNaN(n) ? 0 : n; };
const WMS_STR = {
  charAt: (R, s, a) => s.charAt(wmsInt(R, a[0], 0)), charCodeAt: (R, s, a) => s.charCodeAt(wmsInt(R, a[0], 0)), indexOf: (R, s, a) => s.indexOf(wmsText(R, a[0]), wmsInt(R, a[1], 0)), lastIndexOf: (R, s, a) => s.lastIndexOf(wmsText(R, a[0]), wmsInt(R, a[1], s.length)),
  substring: (R, s, a) => s.substring(wmsInt(R, a[0], 0), wmsInt(R, a[1], s.length)), substr: (R, s, a) => { const f = wmsInt(R, a[0], 0), b = f < 0 ? Math.max(0, s.length + f) : f; return s.slice(b, b + Math.max(0, wmsInt(R, a[1], s.length))); }, slice: (R, s, a) => s.slice(wmsInt(R, a[0], 0), wmsInt(R, a[1], s.length)),
  toUpperCase: (R, s) => s.toUpperCase(), toLowerCase: (R, s) => s.toLowerCase(), toString: (R, s) => s, valueOf: (R, s) => s, concat: (R, s, a) => R.str(s + a.map(x => wmsText(R, x)).join('')),
  split: (R, s, a) => { if (a[0] === undefined) return R.list([s]); const by = a[0]?.re || wmsText(R, a[0]); return R.list((a[0]?.re ? s.slice(0, 4000) : s).split(by, WMS_MAX.list).map(x => x ?? '')); },
  search: (R, s, a) => s.slice(0, 4000).search(a[0]?.re || wmsRegex(wmsText(R, a[0]), '')),
  match: (R, s, a) => { const m = s.slice(0, 4000).match(a[0]?.re || wmsRegex(wmsText(R, a[0]), '')); return m && R.list([...m]); },
  replace: (R, s, a) => { const by = a[0]?.re || wmsText(R, a[0]), t = by instanceof RegExp ? s.slice(0, 4000) : s; return R.str(t.replace(by, a[1] instanceof WmsFn ? (...m) => wmsText(R, R.call(a[1], undefined, m.filter(x => typeof x !== 'object'))) : wmsText(R, a[1]))); },
};
const WMS_ARR = {
  push: (R, o, a) => { R.room(o.a.length + a.length); return o.a.push(...a); }, pop: (R, o) => o.a.pop(), shift: (R, o) => o.a.shift(), unshift: (R, o, a) => { R.room(o.a.length + a.length); return o.a.unshift(...a); },
  join: (R, o, a) => R.str(o.a.map(x => (x == null ? '' : R.dig(() => wmsText(R, x)))).join(a[0] === undefined ? ',' : wmsText(R, a[0]))), reverse: (R, o) => { o.a.reverse(); return o; }, toString: (R, o) => wmsText(R, o),
  slice: (R, o, a) => R.list(o.a.slice(wmsInt(R, a[0], 0), wmsInt(R, a[1], o.a.length))), concat: (R, o, a) => { const l = [...o.a]; for (const x of a) { if (x?.a) l.push(...x.a); else l.push(x); R.room(l.length); } return R.list(l); },
  splice: (R, o, a) => R.list(o.a.splice(wmsInt(R, a[0], 0), wmsInt(R, a[1], o.a.length), ...a.slice(2))),
  sort: (R, o, a) => { o.a.sort((x, y) => (a[0] instanceof WmsFn ? wmsNum(R, R.call(a[0], undefined, [x, y])) || 0 : wmsText(R, x) < wmsText(R, y) ? -1 : 1)); return o; },
};
const WMS_NUM = { toString: (R, n, a) => n.toString(a[0] === undefined ? undefined : Math.max(2, Math.min(36, wmsInt(R, a[0], 10)))), toFixed: (R, n, a) => n.toFixed(Math.max(0, Math.min(20, wmsInt(R, a[0], 0)))), valueOf: (R, n) => n };
const WMS_DATE = /^(?:get(?:Date|Day|FullYear|Hours|Milliseconds|Minutes|Month|Seconds|Time|TimezoneOffset|Year|UTC\w+)|set(?:Date|FullYear|Hours|Milliseconds|Minutes|Month|Seconds|Time)|to(?:LocaleString|LocaleDateString|LocaleTimeString|String|UTCString|GMTString|DateString|TimeString)|valueOf)$/;
const wmsOwn = (t, k) => (typeof k === 'string' && Object.prototype.hasOwnProperty.call(t, k) ? t[k] : null);
function wmsGet(R, o, k) {
  if (o === undefined || o === null) throw wmsErr("'" + (typeof k === 'object' ? '' : k) + "' of nothing");
  if (k !== null && typeof k === 'object') k = wmsText(R, k);
  if (o instanceof WmsHost) return o.get(String(k).toLowerCase());
  const nat = (t, self) => { const f = wmsOwn(t, k); return f ? new WmsFn((_, a) => f(R, self, a), k) : undefined; };
  if (typeof o === 'string') { if (k === 'length') return o.length; const i = wmsIndex(k); return i >= 0 ? o[i] : nat(WMS_STR, o); }
  if (typeof o !== 'object') return nat(typeof o === 'number' ? WMS_NUM : { toString: () => String(o), valueOf: () => o }, o);
  if (o.a) { if (k === 'length') return o.a.length; const i = wmsIndex(k); if (i >= 0) return o.a[i]; }
  k = String(k); const own = wmsFind(o, k); if (own !== undefined || o.p.has(k)) return own;
  if (o.a) return nat(WMS_ARR, o);
  if (o.d) return WMS_DATE.test(k) && typeof o.d[k] === 'function' ? new WmsFn((_, a) => o.d[k](...a.slice(0, 7).map(x => wmsNum(R, x))), k) : undefined;
  if (o.re) return k === 'source' ? o.re.source : k === 'global' ? o.re.global : k === 'lastIndex' ? o.re.lastIndex : k === 'test' ? new WmsFn((_, a) => o.re.test(wmsText(R, a[0]).slice(0, 4000))) : k === 'exec' ? new WmsFn((_, a) => { const m = o.re.exec(wmsText(R, a[0]).slice(0, 4000)); if (!m) return null; const l = R.list([...m]); l.p.set('index', m.index); return l; }) : undefined;
  if (o instanceof WmsFn) { if (k === 'length') return o.args?.length || 0; if (k === 'prototype') { const p = new WmsObj(); p.p.set('constructor', o); o.p.set(k, p); return p; } if (k === 'call') return new WmsFn((_, a) => R.call(o, a[0], a.slice(1))); if (k === 'apply') return new WmsFn((_, a) => R.call(o, a[0], a[1]?.a ? [...a[1].a] : [])); }
  if (k === 'toString') return new WmsFn(() => wmsText(R, o)); if (k === 'hasOwnProperty') return new WmsFn((_, a) => o.p.has(wmsText(R, a[0])));
  return undefined;
}
function wmsSet(R, o, k, v) {
  if (o === undefined || o === null) throw wmsErr("'" + (typeof k === 'object' ? '' : k) + "' of nothing");
  if (k !== null && typeof k === 'object') k = wmsText(R, k);
  if (o instanceof WmsHost) { o.set(String(k).toLowerCase(), v instanceof WmsHost || v instanceof WmsObj ? (v.d || v.a ? wmsText(R, v) : v) : v); return; }
  if (typeof o !== 'object') return;
  if (o.a) { const i = wmsIndex(k); if (i >= 0) { R.room(i + 1); while (o.a.length < i) o.a.push(undefined); o.a[i] = v; return; } if (k === 'length') { const n = wmsInt(R, v, 0); R.room(n); if (n < o.a.length) o.a.length = Math.max(0, n); else while (o.a.length < n) o.a.push(undefined); return; } }
  if (o.re) { if (k === 'lastIndex') o.re.lastIndex = wmsInt(R, v, 0); return; }
  k = String(k); if (!o.p.has(k)) R.room(o.p.size + 1); o.p.set(k, v);
}

/* ---- sentences: each part becomes a small function that takes the scope it runs in ---- */
const WMS_BIN = { '||': 1, '&&': 2, '|': 3, '^': 4, '&': 5, '==': 6, '!=': 6, '===': 6, '!==': 6, '<': 7, '>': 7, '<=': 7, '>=': 7, instanceof: 7, in: 7, '<<': 8, '>>': 8, '>>>': 8, '+': 9, '-': 9, '*': 10, '/': 10, '%': 10 };
const WMS_DO = {
  '+': (R, a, b) => { a = wmsPrim(R, a); b = wmsPrim(R, b); return typeof a === 'string' || typeof b === 'string' ? R.str(String(a) + String(b)) : Number(a) + Number(b); },
  '-': (R, a, b) => wmsNum(R, a) - wmsNum(R, b), '*': (R, a, b) => wmsNum(R, a) * wmsNum(R, b), '/': (R, a, b) => wmsNum(R, a) / wmsNum(R, b), '%': (R, a, b) => wmsNum(R, a) % wmsNum(R, b),
  '|': (R, a, b) => wmsNum(R, a) | wmsNum(R, b), '&': (R, a, b) => wmsNum(R, a) & wmsNum(R, b), '^': (R, a, b) => wmsNum(R, a) ^ wmsNum(R, b), '<<': (R, a, b) => wmsNum(R, a) << wmsNum(R, b), '>>': (R, a, b) => wmsNum(R, a) >> wmsNum(R, b), '>>>': (R, a, b) => wmsNum(R, a) >>> wmsNum(R, b),
  '==': wmsSame, '!=': (R, a, b) => !wmsSame(R, a, b), '===': (R, a, b) => a === b, '!==': (R, a, b) => a !== b,
  '<': (R, a, b) => wmsPrim(R, a) < wmsPrim(R, b), '>': (R, a, b) => wmsPrim(R, a) > wmsPrim(R, b), '<=': (R, a, b) => wmsPrim(R, a) <= wmsPrim(R, b), '>=': (R, a, b) => wmsPrim(R, a) >= wmsPrim(R, b),
  in: (R, a, b) => (b?.a && wmsIndex(wmsText(R, a)) >= 0 ? wmsIndex(wmsText(R, a)) < b.a.length : b instanceof WmsObj ? wmsFind(b, wmsText(R, a)) !== undefined : false),
  instanceof: (R, a, b) => { if (!(a instanceof WmsObj) || !(b instanceof WmsFn)) return false; if (b.name === 'Array') return !!a.a; if (b.name === 'Date') return !!a.d; const p = b.p.get('prototype'); for (let o = a.proto, n = 0; o && n < 50; o = o.proto, n++) if (o === p) return true; return false; },
};
const WMS_BREAK = { k: 'b', l: '' }, WMS_GO = { k: 'c', l: '' };
function wmsParse(src) {
  const T = wmsLex(src); let i = 0, deep = 0, vars = [], funs = [];
  const bad = t => wmsErr('Syntax error near "' + String(t.v).slice(0, 20) + '"', 'SyntaxError');
  const is = v => (T[i].t === 'op' || T[i].t === 'key') && T[i].v === v, eat = v => is(v) && (i++, true), need = v => { if (!eat(v)) throw bad(T[i]); };
  const name = () => { if (T[i].t !== 'id') throw bad(T[i]); return T[i++].v; };
  const semi = () => { if (!eat(';') && !is('}') && T[i].t !== 'end' && !T[i].nl) throw bad(T[i]); };
  const nest = f => { if (++deep > WMS_MAX.nest) throw new WmsStop('script nested too deep'); try { return f(); } finally { deep--; } };
  const constant = v => ({ get: () => v });
  function fun(own) {
    const id = T[i].t === 'id' ? name() : ''; need('('); const args = []; while (!is(')')) { args.push(name()); if (!eat(',')) break; } need(')');
    const up = [vars, funs]; vars = []; funs = []; need('{'); const body = []; while (!is('}')) { if (T[i].t === 'end') throw bad(T[i]); body.push(statement()); } i++;
    const F = { id, args, body, vars, funs, own }; [vars, funs] = up; return F;
  }
  const born = (S, F) => { const f = new WmsFn(null, F.id); f.args = F.args; f.F = F; f.S = S; return f; };
  const member = (o, k) => ({
    get: S => { S.R.step(); return wmsGet(S.R, o.get(S), k(S)); }, put: (S, v) => { const b = o.get(S), q = k(S), x = v(S); S.R.step(); wmsSet(S.R, b, q, x); return x; },
    mod: (S, f) => { const b = o.get(S), q = k(S), was = wmsGet(S.R, b, q), x = f(was); S.R.step(); wmsSet(S.R, b, q, x); return [was, x]; },
    fn: S => { const b = o.get(S), q = k(S); return [wmsGet(S.R, b, q), b, q]; }, del: S => { const b = o.get(S), q = k(S); if (b instanceof WmsObj) { if (b.a && wmsIndex(q) >= 0) b.a[wmsIndex(q)] = undefined; return b.p.delete(wmsText(S.R, q)); } return false; },
  });
  const variable = id => ({
    get: S => { S.R.step(); return S.R.look(S, id); }, put: (S, v) => { const x = v(S); S.R.step(); S.R.store(S, id, x); return x; }, mod: (S, f) => { const was = S.R.look(S, id), x = f(was); S.R.store(S, id, x); return [was, x]; },
    fn: S => [S.R.look(S, id), undefined, id], kind: S => S.R.look(S, id, true), del: () => false,
  });
  function primary() {
    const t = T[i++];
    if (t.t === 'num' || t.t === 'str') return constant(t.v);
    if (t.t === 're') return { get: S => S.R.regex(t.v[0], t.v[1]) };
    if (t.t === 'id') return variable(t.v);
    if (t.t === 'key') { if (t.v === 'this') return { get: S => S.self }; if (t.v === 'null') return constant(null); if (t.v === 'true') return constant(true); if (t.v === 'false') return constant(false); if (t.v === 'function') { const F = fun(true); return { get: S => { if (!F.id) return born(S, F); const s = S.R.scope(S, S.self), f = born(s, F); s.v.set(F.id, f); return f; } }; } if (t.v === 'new') return creation(); }
    if (t.t === 'op') {
      if (t.v === '(') { const e = nest(expression); need(')'); return e; }
      if (t.v === '[') { const l = []; while (!is(']')) { if (is(',')) { i++; l.push(constant(undefined)); continue; } l.push(assign()); if (!eat(',')) break; } need(']'); return { get: S => S.R.list(l.map(x => x.get(S))) }; }
      if (t.v === '{') { const l = []; while (!is('}')) { const k = T[i++]; if (!/^(id|key|str|num)$/.test(k.t)) throw bad(k); need(':'); l.push([String(k.v), assign()]); if (!eat(',')) break; } need('}'); return { get: S => { const o = new WmsObj(); for (const [k, v] of l) o.p.set(k, v.get(S)); return o; } }; }
    }
    throw bad(t);
  }
  const args = () => { const l = []; need('('); while (!is(')')) { l.push(assign()); if (!eat(',')) break; } need(')'); return l; };
  function creation() { let e = eat('new') ? creation() : primary(); for (;;) { if (eat('.')) { const k = String(T[i++].v); e = member(e, () => k); } else if (eat('[')) { const k = expression(); need(']'); e = member(e, k.get); } else break; } const a = is('(') ? args() : []; return { get: S => S.R.make(e.get(S), a.map(x => x.get(S))) }; }
  function call() {
    let e = primary();
    for (;;) {
      if (eat('.')) { const t = T[i++]; if (t.t !== 'id' && t.t !== 'key') throw bad(t); const k = t.v; e = member(e, () => k); }
      else if (eat('[')) { const k = nest(expression); need(']'); e = member(e, k.get); }
      else if (is('(')) {
        const f = e, a = nest(args), whole = {
          get: S => { const [fn, self, id] = f.fn ? f.fn(S) : [f.get(S), undefined, '']; const l = a.map(x => x.get(S)); if (fn === S.R.evil && self === undefined) return S.R.run(wmsText(S.R, l[0]), S); if (!(fn instanceof WmsFn) && !l.length && self instanceof WmsHost && fn !== undefined) return fn; if (!(fn instanceof WmsFn)) throw wmsErr("'" + (typeof id === 'object' ? '' : id) + "' is not a function"); return S.R.call(fn, self, l); },
          put: (S, v) => { const [fn, self] = f.fn ? f.fn(S) : [f.get(S)], l = a.map(x => x.get(S)), x = v(S); if (fn instanceof WmsFn && fn.at) fn.at(l, x); else throw wmsErr('Cannot assign to a function result', 'ReferenceError'); return x; },
        }; e = whole;
      } else return e;
    }
  }
  function postfix() { const e = call(); if (!T[i].nl && e.mod) for (const [op, d] of [['++', 1], ['--', -1]]) if (eat(op)) return { get: S => { let n; e.mod(S, v => (n = wmsNum(S.R, v)) + d); return n; } }; return e; }
  function unary() {
    return nest(() => {
      const t = T[i]; if (t.t === 'op' && /^(!|-|\+|~|\+\+|--)$/.test(t.v)) {
        i++; const e = unary(); if (t.v === '++' || t.v === '--') { if (!e.mod) throw bad(t); const d = t.v === '++' ? 1 : -1; return { get: S => e.mod(S, v => wmsNum(S.R, v) + d)[1] }; }
        return { get: { '!': S => !wmsTrue(e.get(S)), '-': S => -wmsNum(S.R, e.get(S)), '+': S => wmsNum(S.R, e.get(S)), '~': S => ~wmsNum(S.R, e.get(S)) }[t.v] };
      }
      if (t.t === 'key') {
        if (t.v === 'typeof') { i++; const e = unary(); return { get: S => { const v = (e.kind || e.get)(S); return v === null ? 'object' : v instanceof WmsFn ? 'function' : typeof v; } }; }
        if (t.v === 'void') { i++; const e = unary(); return { get: S => { e.get(S); } }; }
        if (t.v === 'delete') { i++; const e = unary(); return { get: S => (e.del ? e.del(S) : true) }; }
      }
      return postfix();
    });
  }
  let noIn = false;
  function binary(min) {
    let l = unary();
    for (;;) {
      const t = T[i], p = (t.t === 'op' || t.t === 'key') && Object.hasOwn(WMS_BIN, t.v) ? WMS_BIN[t.v] : 0; if (!p || p < min || (noIn && t.v === 'in')) return l;
      i++; const a = l, b = binary(p + 1), f = WMS_DO[t.v];
      l = { get: t.v === '&&' ? S => { const x = a.get(S); return wmsTrue(x) ? b.get(S) : x; } : t.v === '||' ? S => { const x = a.get(S); return wmsTrue(x) ? x : b.get(S); } : S => { S.R.step(); return f(S.R, a.get(S), b.get(S)); } };
    }
  }
  function assign() {
    return nest(() => {
      const e = binary(1);
      if (eat('?')) { const was = noIn; noIn = false; const a = assign(); noIn = was; need(':'); const b = assign(); return { get: S => (wmsTrue(e.get(S)) ? a : b).get(S) }; }
      const t = T[i]; if (t.t !== 'op' || !/^(=|[-+*/%&|^]=|<<=|>>=|>>>=)$/.test(t.v)) return e;
      if (!e.put) throw bad(t); i++; const v = assign(); if (t.v === '=') return { get: S => e.put(S, v.get) };
      const f = WMS_DO[t.v.slice(0, -1)]; if (!e.mod) throw bad(t); return { get: S => e.mod(S, was => f(S.R, was, v.get(S)))[1] };
    });
  }
  function expression() { let e = assign(); while (eat(',')) { const a = e, b = assign(); e = { get: S => { a.get(S); return b.get(S); } }; } return e; }
  const run = (S, l) => { for (const f of l) { const r = f(S); if (r) return r; } };
  const loop = (r, ls) => (!r ? 0 : r.k === 'b' && (!r.l || ls.includes(r.l)) ? 1 : r.k === 'c' && (!r.l || ls.includes(r.l)) ? 0 : 2);   // go on, stop, or hand it further up
  function variables() { const l = []; do { const id = name(); vars.push(id); if (eat('=')) { const v = assign(); l.push(S => { S.R.store(S, id, v.get(S)); }); } } while (eat(',')); return S => run(S, l); }
  const statement = (ls = []) => nest(() => {
    const t = T[i];
    if (eat('{')) { const l = []; while (!is('}')) { if (T[i].t === 'end') throw bad(T[i]); l.push(statement()); } i++; return S => run(S, l); }
    if (eat(';')) return () => {};
    if (t.t === 'id' && T[i + 1].t === 'op' && T[i + 1].v === ':') { i += 2; const s = statement([...ls, t.v]); return S => { const r = s(S); return r?.k === 'b' && r.l === t.v ? undefined : r; }; }
    if (t.t === 'key') switch (t.v) {
      case 'var': { i++; const s = variables(); semi(); return s; }
      case 'function': { i++; const F = fun(); if (!F.id) throw bad(t); funs.push(F); return () => {}; }
      case 'if': { i++; need('('); const c = expression(); need(')'); const a = statement(), b = eat('else') ? statement() : null; return S => (wmsTrue(c.get(S)) ? a(S) : b?.(S)); }
      case 'while': { i++; need('('); const c = expression(); need(')'); const b = statement(); return S => { while (S.R.step(), wmsTrue(c.get(S))) { const r = b(S), g = loop(r, ls); if (g === 1) return; if (g) return r; } }; }
      case 'do': { i++; const b = statement(); need('while'); need('('); const c = expression(); need(')'); eat(';'); return S => { do { S.R.step(); const r = b(S), g = loop(r, ls); if (g === 1) return; if (g) return r; } while (wmsTrue(c.get(S))); }; }
      case 'for': {
        i++; need('('); noIn = true; let a = null, id = null;
        try { if (is('var')) { i++; if (T[i].t === 'id' && T[i + 1].v === 'in') { id = variable(name()); vars.push(T[i - 1].v); } else a = variables(); } else if (!is(';')) { const e = expression(); if (is('in')) id = e; else a = S => { e.get(S); }; } } finally { noIn = false; }
        if (id) { need('in'); const o = expression(); need(')'); const b = statement(); return S => { const v = o.get(S), ks = v?.a ? v.a.map((_, n) => String(n)) : v instanceof WmsObj ? [...v.p.keys()] : []; for (const k of ks) { S.R.step(); id.put(S, () => k); const r = b(S), g = loop(r, ls); if (g === 1) return; if (g) return r; } }; }
        need(';'); const c = is(';') ? null : expression(); need(';'); const n = is(')') ? null : expression(); need(')'); const b = statement();
        return S => { a?.(S); for (;;) { S.R.step(); if (c && !wmsTrue(c.get(S))) return; const r = b(S), g = loop(r, ls); if (g === 1) return; if (g) return r; n?.get(S); } };
      }
      case 'break': case 'continue': { i++; const l = T[i].t === 'id' && !T[i].nl ? name() : ''; semi(); const r = l ? { k: t.v[0], l } : t.v[0] === 'b' ? WMS_BREAK : WMS_GO; return () => r; }
      case 'return': { i++; const e = is(';') || is('}') || T[i].t === 'end' || T[i].nl ? null : expression(); semi(); return S => ({ k: 'r', v: e?.get(S) }); }
      case 'throw': { i++; const e = expression(); semi(); return S => { throw new WmsThrow(e.get(S)); }; }
      case 'with': { i++; need('('); const o = expression(); need(')'); const b = statement(); return S => { const s = S.R.scope(S, S.self); s.o = o.get(S); return b(s); }; }
      case 'try': {
        i++; const b = statement(); let id = '', c = null, f = null; if (eat('catch')) { need('('); id = name(); need(')'); c = statement(); } if (eat('finally')) f = statement(); if (!c && !f) throw bad(T[i]);
        return S => { let r; try { r = b(S); } catch (e) { if (e instanceof WmsStop || !c) throw e; const s = S.R.scope(S, S.self); s.v.set(id, e instanceof WmsThrow ? e.v : wmsErr('Out of stack').v); r = c(s); } finally { if (f) { const q = f(S); if (q) r = q; } } return r; };
      }
      case 'switch': {
        i++; need('('); const e = expression(); need(')'); need('{'); const cs = []; while (!eat('}')) { const c = eat('default') ? null : (need('case'), expression()); need(':'); const l = []; while (!is('case') && !is('default') && !is('}')) l.push(statement()); cs.push([c, l]); }
        return S => { const v = e.get(S); let at = cs.findIndex(([c]) => c && c.get(S) === v); if (at < 0) at = cs.findIndex(([c]) => !c); for (; at >= 0 && at < cs.length; at++) { const r = run(S, cs[at][1]); if (r) return r.k === 'b' && !r.l ? undefined : r; } };
      }
    }
    const e = expression(); semi(); return S => { S.R.last = e.get(S); };
  });
  const body = []; while (T[i].t !== 'end') body.push(statement()); return { body, vars, funs, born };
}
const wmsTrue = v => (v instanceof WmsHost ? true : !!v);

/* ---- a running script: `names` are the objects it may see by name (id -> value), asked again each time ---- */
function wmsRuntime(names = () => undefined, more = {}) {
  let left = 0, deep = 0, busy = 0; const kept = new Map();
  const R = {
    last: undefined, evil: new WmsFn(() => undefined, 'eval'),
    step() { if (--left < 0) throw new WmsStop('script took too long'); }, room(n) { if (n > WMS_MAX.list) throw new WmsStop('list too long'); }, str(s) { if (s.length > WMS_MAX.text) throw new WmsStop('text too long'); left -= s.length >> 8; return s; },
    dig(f) { if (++deep > WMS_MAX.depth) { deep--; throw new WmsStop('script calls itself too often'); } try { return f(); } finally { deep--; } },
    list(a) { R.room(a.length); left -= a.length >> 3; const o = new WmsObj(); o.a = a; return o; }, regex(s, f) { const o = new WmsObj(); o.re = wmsRegex(s, f || ''); return o; },
    scope: (up, self) => ({ R, up, self, v: new Map() }),
    look(S, id, soft) {
      for (let s = S; s; s = s.up) { if (s.v.has(id)) return s.v.get(id); if (s.o) { const v = s.o instanceof WmsHost ? s.o.get(id.toLowerCase()) : wmsGet(R, s.o, id); if (v !== undefined) return v; } }
      const v = names(id); if (v !== undefined) return v; if (R.base.has(id)) return R.base.get(id); if (soft) return undefined; throw wmsErr("'" + id + "' is undefined", 'ReferenceError');
    },
    store(S, id, v) { let top = S; for (let s = S; s; s = s.up) { if (s.v.has(id)) { s.v.set(id, v); return; } if (s.o && (s.o instanceof WmsHost ? s.o.get(id.toLowerCase()) : wmsGet(R, s.o, id)) !== undefined) { wmsSet(R, s.o, id, v); return; } top = s; } R.room(top.v.size + 1); top.v.set(id, v); },
    enter(S, P) { for (const n of P.vars) if (!S.v.has(n)) S.v.set(n, undefined); for (const F of P.funs) { const f = new WmsFn(null, F.id); f.args = F.args; f.F = F; f.S = S; S.v.set(F.id, f); } },
    call(f, self, a) {
      if (!(f instanceof WmsFn)) throw wmsErr('Not a function'); R.step(); if (f.nat) return f.nat(self, a);
      return R.dig(() => { const S = R.scope(f.S, self); S.v.set('arguments', R.list([...a])); f.args.forEach((n, i) => S.v.set(n, a[i])); const was = f.F.vars.filter(n => f.args.includes(n)); R.enter(S, was.length ? { vars: f.F.vars.filter(n => !was.includes(n)), funs: f.F.funs } : f.F); for (const s of f.F.body) { const r = s(S); if (r) return r.k === 'r' ? r.v : undefined; } });
    },
    make(f, a) { if (!(f instanceof WmsFn)) throw wmsErr('Object does not support this'); if (f.born) return f.born(a); const o = new WmsObj(wmsGet(R, f, 'prototype')), r = R.call(f, o, a); return r instanceof WmsObj ? r : o; },
    parse(src) { let P = kept.get(src); if (!P) { P = wmsParse(src); if (kept.size > 600) kept.clear(); kept.set(src, P); } return P; },
    run(src, S) { const P = R.parse(src); R.enter(S, P); R.last = undefined; for (const s of P.body) { const r = s(S); if (r) return r.k === 'r' ? r.v : undefined; } return R.last; },
  };
  const nat = (n, f) => new WmsFn((_, a) => f(...a), n), num = v => wmsNum(R, v), txt = v => wmsText(R, v), kit = l => { const o = new WmsObj(); for (const [k, v] of l) o.p.set(k, v); return o; };
  const type = (n, f, born) => { const t = nat(n, f); t.born = born; return t; };
  R.base = new Map(Object.entries({
    eval: R.evil, NaN, Infinity, undefined, parseInt: nat('parseInt', (v, r) => parseInt(txt(v), r === undefined ? undefined : num(r))), parseFloat: nat('parseFloat', v => parseFloat(txt(v))), isNaN: nat('isNaN', v => Number.isNaN(num(v))), isFinite: nat('isFinite', v => Number.isFinite(num(v))),
    escape: nat('escape', v => R.str(escape(txt(v)))), unescape: nat('unescape', v => unescape(txt(v))), encodeURIComponent: nat('encodeURIComponent', v => { try { return R.str(encodeURIComponent(txt(v))); } catch { return ''; } }), decodeURIComponent: nat('decodeURIComponent', v => { try { return decodeURIComponent(txt(v)); } catch { return ''; } }),
    Math: kit([...['E', 'LN10', 'LN2', 'LOG10E', 'LOG2E', 'PI', 'SQRT1_2', 'SQRT2'].map(k => [k, Math[k]]), ...['abs', 'acos', 'asin', 'atan', 'atan2', 'ceil', 'cos', 'exp', 'floor', 'log', 'max', 'min', 'pow', 'random', 'round', 'sin', 'sqrt', 'tan'].map(k => [k, nat(k, (...a) => Math[k](...a.map(num)))])]),
    String: Object.assign(type('String', v => (v === undefined ? '' : txt(v)), a => (a.length ? txt(a[0]) : ''))), Number: type('Number', v => (v === undefined ? 0 : num(v)), a => (a.length ? num(a[0]) : 0)), Boolean: type('Boolean', v => wmsTrue(v), a => wmsTrue(a[0])),
    Array: type('Array', (...a) => R.list(a), a => { if (a.length !== 1 || typeof a[0] !== 'number') return R.list(a); R.room(a[0]); return R.list(new Array(Math.max(0, Math.trunc(a[0]) || 0)).fill(undefined)); }), Object: type('Object', v => (v instanceof WmsObj ? v : new WmsObj()), a => (a[0] instanceof WmsObj ? a[0] : new WmsObj())),
    Date: type('Date', () => String(new Date()), a => { const o = new WmsObj(); o.d = !a.length ? new Date() : a.length === 1 ? new Date(typeof a[0] === 'string' ? a[0] : num(a[0])) : new Date(...a.slice(0, 7).map(num)); return o; }), RegExp: type('RegExp', (s, f) => R.regex(txt(s), f === undefined ? '' : txt(f)), a => R.regex(a[0]?.re ? a[0].re.source : txt(a[0]), a[1] === undefined ? '' : txt(a[1]))),
    Error: type('Error', m => wmsErr(m === undefined ? '' : txt(m), 'Error').v, a => wmsErr(txt(a[a.length > 1 ? 1 : 0] ?? ''), 'Error').v),
  }));
  R.base.get('String').p.set('fromCharCode', nat('fromCharCode', (...a) => String.fromCharCode(...a.slice(0, 1000).map(num)))); for (const [k, v] of Object.entries(more)) R.base.set(k, v);
  const G = R.scope(null, undefined);
  /* run one piece of script; `on` is the element it stands on (its own values are found by name), `given` the names an event brings. Never throws: gives { v } or { error, stopped } */
  const start = (src, on = null, given = null) => {
    const outer = busy++ > 0; if (!outer) { left = WMS_MAX.steps; deep = 0; } const d = deep;
    try { let S = G; if (on) { S = R.scope(S, on); S.o = on; } if (given) { S = R.scope(S, on || undefined); for (const k of Object.keys(given)) S.v.set(k, given[k]); } return { v: R.run(String(src).replace(/^\s*jscript:/i, ''), S) }; }
    catch (e) { if (e instanceof WmsThrow) return { error: wmsLast(e.v) }; if (e instanceof WmsStop) { if (outer) throw e; return { error: e.message, stopped: true }; } if (e instanceof RangeError) return { error: 'Out of stack', stopped: true }; throw e; }
    finally { busy--; deep = d; }
  };
  const wmsLast = v => { try { return wmsText(R, v).slice(0, 300); } catch { return 'error'; } };
  return { start, R, G, has: id => G.v.get(id) instanceof WmsFn };
}
if (typeof module !== 'undefined') module.exports = { wmsRuntime, wmsLex, wmsParse, WmsHost, WmsObj, WmsFn, WMS_MAX, wmsText };
