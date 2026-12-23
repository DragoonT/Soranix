'use strict';
// The boxed-in reader for the scripts of Windows Media Player skins (wmz-script.js)
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const { wmsRuntime, WmsHost, WMS_MAX } = require('../wmz-script.js');
const run = (src, names) => wmsRuntime(names).start(src);
const same = (src, want) => { const r = run(src); assert.equal(r.error, undefined, src + ' -> ' + r.error); assert.equal(r.v, want, src); };

test('sums, texts, lists and the old habits of JScript', () => {
  same('1+2*3', 7); same('"a"+1+2', 'a12'); same('1+2+"a"', '3a'); same('var a=5; a++ + ++a', 12); same('010', 8); same('0x1F', 31); same('7%4', 3); same('-7>>>28', 15); same('"5"*"2"', 10); same('1<2 ? "y":"n"', 'y');
  same('var s="Hello"; s.length+s.charAt(1)+s.substr(-3,2)+s.toUpperCase()', '5ellHELLO'); same('var a=[3,1,2]; a.sort(); a.join("-")', '1-2-3'); same('var a=new Array(3); a[5]=1; a.length', 6); same('"a,b,c".split(",")[1]', 'b'); same('"a1b22".replace(/[0-9]+/g,"#")', 'a#b#'); same('(5.678).toFixed(1)', '5.7');
  same('null==undefined', true); same('"1"==1', true); same('"1"===1', false); same('typeof nothing', 'undefined'); same('parseInt("12px")+parseFloat("1.5")', 13.5); same('Math.max(1,9,3)', 9); same('new Date(2001,1,3).getMonth()', 1); same('/^a.c$/i.test("ABC")', true);
});
test('sentences: loops, labels, switch, try, with, closures, prototypes, lines without ;', () => {
  same('var n=0; for(var i=0;i<10;i++){ if(i==3) continue; if(i==6) break; n+=i } n', 12); same('var n=0; a: for(var i=0;i<3;i++) for(var j=0;j<3;j++){ if(j==1) continue a; if(i==2) break a; n++ } n', 2);
  same('function f(x){ switch(x){ case 1: return "one"; case 2: case 3: x="few"; break; default: x="many" } return x } f(1)+f(3)+f(9)', 'onefewmany'); same('var r=""; try { r+="a"; throw "b" } catch(e) { r+=e } finally { r+="c" } r', 'abc'); same('var o={x:1}; with(o){ x=5 } o.x', 5);
  same('function mk(){ var n=0; return function(){ return ++n } } var a=mk(); a(); a()', 2); same('function P(x){this.x=x} P.prototype.dbl=function(){return this.x*2}; new P(4).dbl()', 8); same('var s=""; var o={b:1,a:2}; for(var k in o) s+=k; s', 'ba'); same('var i=0; do { i++ } while(i<5); i', 5);
  same('var a = 1\nvar b = 2\na\n+b', 3); same('f(); function f(){ g=7 } g', 7); same('<!-- hidden\nvar q=4; // x\n/* y */ q', 4); same('eval("1+"+2)', 3); same('var e1="hi"; eval("e"+1)', 'hi'); same('function t(){ return arguments.length } t(1,2,3)', 3); same('var x = { "a": [1,2,{b:3}] }; x.a[2].b', 3);
});
test('the player\'s objects: any capitals, an element\'s own values first, what an event brings', () => {
  const seen = {}, el = { left: 10, width: 5 }, player = new WmsHost(k => (k === 'volume' ? 40 : undefined), (k, v) => { seen[k] = v; });
  const rt = wmsRuntime(id => (id.toLowerCase() === 'player' ? player : undefined)), on = new WmsHost(k => el[k], (k, v) => { el[k] = v; });
  assert.equal(rt.start('Player.Volume + 1').v, 41); rt.start('player.Mute = !false'); assert.equal(seen.mute, true);
  assert.equal(rt.start('jscript:width*2', on).v, 10); rt.start('left = NewState + 1; mine = 3', on, { NewState: 7 }); assert.equal(el.left, 8); assert.equal(rt.start('mine').v, 3); assert.equal(el.mine, undefined);
  rt.start('function go(a){ return a+1 }'); assert.ok(rt.has('go')); assert.equal(rt.start('go(1)').v, 2);
});
test('a script cannot get out', () => {
  for (const s of ['window', 'document', 'globalThis', 'process', 'require', 'fetch', 'desktop', 'localStorage', 'Function', 'XMLHttpRequest', 'setTimeout', 'self', 'module', 'WMS_MAX', 'R', 'new ActiveXObject("Scripting.FileSystemObject")']) assert.match(run(s).error || '', /undefined/, s);
  for (const s of ['"".constructor', '(5).constructor', '[].constructor', '({}).constructor', '(function(){}).constructor', '({}).__proto__', '"".__proto__', '[].__proto__', 'Math.constructor', 'new Date().constructor', '/a/.constructor', 'eval.constructor', '[].map', '({}).__defineGetter__', 'this']) { const r = run(s); assert.ok(r.v === undefined, s + ' -> ' + r.v); }
  assert.ok(run('[].constructor.constructor("return 1")()').error); run('var o={}; o.__proto__="x"; o["__proto__"].y=1; Array.prototype.z=1; Object.prototype.hacked=1'); assert.equal({}.hacked, undefined); assert.equal([].z, undefined); assert.equal({}.y, undefined);
});
test('a script that never ends, or fills the memory, is stopped quickly and cannot catch that', () => {
  for (const s of ['while(true);', 'for(;;){}', 'function f(){ f() } f()', 'try { while(1); } catch(e) { "caught" }', 'while(1) try { throw 1 } catch(e) {}', 'var s="x"; while(1) s+=s', 'var a=[]; while(1) a.push(1)', 'new Array(1e9)', 'var a=[]; a[1e8]=1', 'var a=[]; a[0]=a; a.join()', 'eval("while(1);")', 'var s="while(1);"; for(;;) eval(s)', 'var o={toString:function(){ return o+"" }}; o+""', '('.repeat(5000), 'var a=[1,2,3]; a.sort(function(){ while(1); })', 'var s="'+'a'.repeat(9000)+'"; while(1) s.split("")']) {
    const t = Date.now(), r = run(s); assert.ok(r.error, s.slice(0, 50)); assert.ok(Date.now() - t < 1500, s.slice(0, 50) + ' took ' + (Date.now() - t)); assert.notEqual(r.v, 'caught');
  }
  assert.match(run('/(a+)+$/.test("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa!")').error, /Pattern/); assert.match(run('/(a|a)*b/.test("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")').error, /Pattern/);
});
test('broken scripts give an error, never a crash', () => { for (const s of ['var', 'if(', 'a b c', '"open', 'function(){', '}', 'x.', '1=2', 'null.x', 'undefined()', '#', 'for(var i=0;i<', 'switch(1){ foo }', '/[/', 'nothing.at.all', 'new 5', '"a".foo()']) assert.ok(run(s).error, s); });
test('nothing in the reader gives a script to the browser', () => { const src = fs.readFileSync(path.join(__dirname, '..', 'wmz-script.js'), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*eval: R\.evil,/m, ''); assert.doesNotMatch(src, /\beval\(|new Function|innerHTML|fetch\(|XMLHttp|window\.|document\.|import\(/); assert.ok(WMS_MAX.steps < 1e6); });
