// Classic .milk presets: the brackets app.js adds to their shaders, the converter in vendor/, and the
// checker (mdClean) every preset goes through. The presets here are written for these tests.
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const app = fs.readFileSync(path.join(ROOT, 'app.js'), 'utf8').replace(/\r\n/g, '\n');
const VENDORED = path.join(ROOT, 'vendor', 'milkdrop-preset-converter.min.js');
const between = (from, to) => {
  const a = app.indexOf(from), b = app.indexOf(to, a);
  assert.ok(a >= 0 && b > a, from);
  return app.slice(a, b);
};
const checker = between('const MD_MATH = new Set', '// the presets MilkDrop goes through');
const milk = between('const MD_OPS = new Map', '// save a preset (text of a .json file)');
// the page's functions with a window and a loadScript of the test's own
const page = (window, loadScript = async () => {}) =>
  new Function('window', 'loadScript', `${checker}\n${milk}\nreturn { mdClean, mdBrackets, mdMilkShader, mdMilkFix, mdFromMilk };`)(window, loadScript);
const { mdClean, mdBrackets, mdMilkShader, mdMilkFix, mdFromMilk } = page({ milkdropPresetConverter: require(VENDORED) });

const flat = s => s.replace(/\s+/g, ' ').trim();
const words = s => s.replace(/[()\s]/g, '');
const preset = (...lines) => ['[preset00]', 'fRating=3', 'fDecay=0.98', ...lines, ''].join('\r\n');
const shader = (k, ...lines) => ['shader_body', '{', ...lines, '}'].map((l, i) => `${k}_${i + 1}=\`${l}`);
// a preset as it's saved and read back, checked
const convert = async text => mdClean(JSON.parse(JSON.stringify(await mdFromMilk(text))));
// the converter puts helper functions first; the preset's own part is main_shader_sentinel
const body = s => { const i = s.indexOf('main_shader_sentinel'); assert.ok(i >= 0, 'the preset\'s shader'); return s.slice(i); };

test('the converter in vendor/ is the one from npm, unchanged', () => {
  const text = fs.readFileSync(VENDORED, 'latin1').replace(/\r\n/g, '\n');   // (git on Windows can write it with \r\n)
  assert.equal(crypto.createHash('sha256').update(text, 'latin1').digest('hex'), 'a3a2ea3e38923fc0cfbfdf6cda138fa9d4f88b3bfba1c94b93f11308956255b5');
});

test('a .milk preset converts and passes the checker', async () => {
  const p = await convert(preset(
    'per_frame_init_1=q1 = 1;',
    'per_frame_1=wave_r = 0.5 + 0.5*sin(time);',
    'per_frame_2=q1 = if(above(bass,1),2,3);',
    'per_pixel_1=zoom = zoom + 0.01*rad;',
    'wavecode_0_enabled=1', 'wave_0_per_point1=x = sample;',
    'shapecode_0_enabled=1', 'shape_0_per_frame1=ang = time;',
    ...shader('warp', 'ret = tex2D(sampler_main, uv).xyz*0.98 - 0.004;'),
    ...shader('comp', 'ret = tex2D(sampler_main, uv).xyz*2 + 0.1;'),
  ));
  assert.match(p.frame_eqs_str, /Math \. sin|Math\.sin/);
  assert.match(p.pixel_eqs_str, /zoom/);
  assert.ok(p.waves.length && p.waves[0].point_eqs_str, 'the wave');
  assert.ok(p.shapes.length && p.shapes[0].frame_eqs_str, 'the shape');
  assert.match(p.warp, /shader_body/);
  assert.match(p.comp, /shader_body/);
});

test('shader math keeps its operators through the converter', async () => {
  for (const line of ['ret = uv.x*2 + uv.y;', 'ret = uv.x*2 - uv.y;', 'ret = uv.x + 2 - uv.y;', 'ret = uv.x/2 + uv.y;', 'ret = GetBlur1(uv);', 'ret = GetBlur2(uv)*2 - GetBlur3(uv);']) {
    const p = await convert(preset('MILKDROP_PRESET_VERSION=201', ...shader('comp', line)));
    assert.doesNotMatch(body(p.comp), /&&/, line);
  }
  // (the fault itself: with a converter that has it fixed, the brackets can go)
  const raw = await require(VENDORED).convertPreset(preset(...shader('comp', 'ret = uv.x*2 + uv.y;')));
  assert.match(body(raw.comp), /&&/, 'without the brackets');
  const p = await convert(preset(...shader('comp', 'if (uv.x*2 > uv.y && uv.x > 0) ret = 1;')));
  assert.match(body(p.comp), /&&/, 'a real && stays');
});

test('a noise texture the preset declares itself is not declared twice', async () => {
  const p = await convert(preset('comp_1=`sampler sampler_pw_noise_lq;', ...shader('comp', 'ret = tex2D(sampler_pw_noise_lq, uv).xyz;').map((l, i) => l.replace(/^comp_\d+/, 'comp_' + (i + 2)))));
  assert.match(body(p.comp), /texture\(sampler_pw_noise_lq/);
  assert.doesNotMatch(p.comp, /sampler2D sampler_pw_noise_lq;/);
});

test('brackets: the order of the operations', () => {
  const is = (a, b) => assert.equal(flat(mdBrackets(a)), b);
  is('a*b+c', '((a * b) + c)');
  is('a+b*c', '(a + (b * c))');
  is('a-b-c', '((a - b) - c)');
  is('a*b > c && d || e', '((((a * b) > c) && d) || e)');
  is('x = a+b ? c*d : e;', 'x = (a + b) ? (c * d) : e;');
  is('f(a+b, c)[i*2+1].x*2', '(f((a + b) , c)[((i * 2) + 1)].x * 2)');
  is('constructor*b+toString', '((constructor * b) + toString)');
});

test('brackets: a minus sign is not a subtraction', () => {
  const is = (a, b) => assert.equal(flat(mdBrackets(a)), b);
  is('-a*b', '(-a * b)');
  is('a*-b+c', '((a * -b) + c)');
  is('a - -.5', '(a - -.5)');
  is('- -a', '- -a');
  is('(float3)-x', '(float3)-x');
  is('return -a+1;', 'return (-a + 1);');
});

test('brackets: nothing but brackets changes', () => {
  const src = 'float3 f(float2 p) { return p.xyx*2-1e-3; }\nshader_body { float a=0x10, b=1.xxx.x; for (int i=0;i<3;i++) { a+=b*i+1; }\nif (a<=b) ret=a; else ret*=!b; }';
  assert.equal(words(mdBrackets(src)), words(src));
});

test('brackets: comments go, #define and #if stay in their places', () => {
  const out = mdMilkShader('#define k a*b+c // note\n#define two(x) (x*2+1)\nshader_body {\n/* a*b\n+c */ x = k;\n#if 0\nx = 1;\n#else\nx = 2;\n#endif\n}');
  assert.doesNotMatch(out, /note|\/\*/);
  assert.match(out, /^#define k \(\(a \* b\) \+ c\)$/m);
  assert.match(out, /^#define two\(x\) \(\(\(x \* 2\) \+ 1\)\)$/m);
  assert.deepEqual(out.match(/#(?:if 0|else|endif)|x = [12]/g), ['#if 0', 'x = 1', '#else', 'x = 2', '#endif']);
});

test('only the shader lines of a .milk file change', () => {
  const plain = preset('per_frame_1=x = a*b+c;', 'warp=0.01');
  assert.equal(mdMilkFix(plain), plain, 'no shaders: the same text');
  const out = mdMilkFix(preset('per_frame_1=x = a*b+c;', ...shader('warp', 'ret = a*b+c;'), 'per_pixel_1=y = a*b+c;'));
  assert.equal(out.replace(/^warp_\d+=.*\n/gm, ''), preset('per_frame_1=x = a*b+c;', 'per_pixel_1=y = a*b+c;'));
  assert.match(out, /^warp_1=`shader_body/m);
  const deep = preset(`comp_1=\`${'('.repeat(200000)}`);
  assert.equal(mdMilkFix(deep), deep, 'nested too deep: left as it is');
});

test('files that are not presets are refused', async () => {
  for (const t of ['', 'hello world', '<html><body>404</body></html>', '{"baseVals":{}}', 'per_frame_1=wave_r=1;'])
    await assert.rejects(convert(t), /not a MilkDrop preset/, t);
  await assert.rejects(convert('[preset00]\n' + ' '.repeat(2e6)), /too big/);
});

test('equations that reach for the page are refused', async () => {
  for (const eq of ['window.alert(1);', 'x = fetch("http://x");', '__proto__ = 2;'])
    await assert.rejects(convert(preset('per_frame_1=' + eq)), e => e instanceof Error && !e.message.includes('\n') && e.message.length < 200, eq);
});

test('a converter that did not load says so, the second time too', async () => {
  let n = 0;
  const p = page({}, async () => { if (!n++) throw new Error('could not load'); });
  await assert.rejects(p.mdFromMilk(preset()), /converter could not be loaded/);
  await assert.rejects(p.mdFromMilk(preset()), /converter could not be loaded/);
});
