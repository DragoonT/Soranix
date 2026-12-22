// Coverage of Soranix for Android's tests: the total (every line the tests can reach) and the
// patch (only the lines a change added or changed), for the JavaScript (mobile/web, from Node's
// lcov output) and the Java (JaCoCo's report of the unit tests). Printed as tables (Markdown);
// in GitHub Actions also the run's summary and a note on its checks.
//   node coverage-report.js --lcov lcov.info --jacoco report.xml [--base <commit>] [--min-patch 80]
// With --base, the patch is what changed since that commit (git diff), and with --min-patch it
// fails (exit 1) when less than that share of the changed lines is run by the tests.
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

const arg = k => { const i = process.argv.indexOf('--' + k); return i > 0 ? process.argv[i + 1] : undefined; };
const LCOV = arg('lcov'), JACOCO = arg('jacoco'), BASE = arg('base'), MIN = Number(arg('min-patch') || 0);
const pct = (hit, all) => (all ? (100 * hit / all).toFixed(1) : '-');

// file (from mobile/) -> Map(line -> covered?)  (only the lines that can run: code, not comments)
const lines = new Map();
const files = [];   // [kind, file, { lines: [hit, all], branches, functions }]

// ---- JavaScript: lcov ("SF:web/android.js", "DA:line,count", "LF/LH", "BRF/BRH", "FNF/FNH")
if (LCOV && fs.existsSync(LCOV)) {
  let cur = null, sums = null;
  for (const l of fs.readFileSync(LCOV, 'utf8').split('\n')) {
    if (l.startsWith('SF:')) { cur = new Map(); sums = {}; lines.set(path.normalize(l.slice(3)), cur); files.push(['js', path.normalize(l.slice(3)), sums]); }
    else if (l.startsWith('DA:')) { const [n, c] = l.slice(3).split(','); cur.set(Number(n), Number(c) > 0); }
    else if (/^(LF|LH|BRF|BRH|FNF|FNH):/.test(l)) sums[l.slice(0, l.indexOf(':'))] = Number(l.slice(l.indexOf(':') + 1));
  }
  for (const f of files) { const s = f[2]; f[2] = { lines: [s.LH, s.LF], branches: [s.BRH, s.BRF], functions: [s.FNH, s.FNF] }; }
}

// ---- Java: JaCoCo's report: per source file, each line (mi: missed, ci: covered instructions)
if (JACOCO && fs.existsSync(JACOCO)) {
  const xml = fs.readFileSync(JACOCO, 'utf8');
  for (const pkg of xml.matchAll(/<package name="([^"]+)">([\s\S]*?)<\/package>/g)) {
    for (const sf of pkg[2].matchAll(/<sourcefile name="([^"]+)">([\s\S]*?)<\/sourcefile>/g)) {
      const file = path.join('android/app/src/main/java', pkg[1], sf[1]);
      const m = new Map();
      for (const ln of sf[2].matchAll(/<line nr="(\d+)" mi="(\d+)" ci="(\d+)"/g)) m.set(Number(ln[1]), Number(ln[3]) > 0);
      lines.set(file, m);
      const counter = type => { const c = new RegExp(`<counter type="${type}" missed="(\\d+)" covered="(\\d+)"/>`).exec(sf[2]); return c ? [Number(c[2]), Number(c[1]) + Number(c[2])] : [0, 0]; };
      files.push(['java', file, { lines: counter('LINE'), branches: counter('BRANCH'), functions: counter('METHOD') }]);
    }
  }
}

const total = kind => { let h = 0, a = 0; for (const [k, , s] of files) if (k === kind) { h += s.lines[0]; a += s.lines[1]; } return [h, a]; };
const [jsHit, jsAll] = total('js'), [javaHit, javaAll] = total('java');

// ---- the patch: the lines added or changed since BASE, in the files the tests cover
let patch = null;
if (BASE) {
  const diff = execFileSync('git', ['diff', '--unified=0', '--no-color', '--relative', BASE, 'HEAD', '--', 'web', 'android/app/src/main/java'], { encoding: 'utf8', maxBuffer: 64 << 20 });
  const changed = new Map();   // file -> [line numbers in the new version]
  let file = null;
  for (const l of diff.split('\n')) {
    if (l.startsWith('+++ ')) { file = l === '+++ /dev/null' ? null : path.normalize(l.slice(6)); continue; }
    const h = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(l);
    if (h && file) { const from = Number(h[1]), n = h[2] === undefined ? 1 : Number(h[2]); for (let i = 0; i < n; i++) (changed.get(file) || changed.set(file, []).get(file)).push(from + i); }
  }
  patch = { hit: 0, all: 0, files: [] };
  for (const [f, nums] of changed) {
    const cov = lines.get(f);
    if (!cov) continue;   // (not a file the tests measure: a test, a resource...)
    const runnable = nums.filter(n => cov.has(n)), missed = runnable.filter(n => !cov.get(n));
    if (!runnable.length) continue;
    patch.hit += runnable.length - missed.length; patch.all += runnable.length;
    patch.files.push([f, runnable.length - missed.length, runnable.length, missed]);
  }
}

// ---- the report
const ranges = ns => { const out = []; for (const n of ns) { const last = out[out.length - 1]; if (last && n === last[1] + 1) last[1] = n; else out.push([n, n]); } return out.map(([a, b]) => (a === b ? `${a}` : `${a}-${b}`)).join(', '); };
const head = [`JavaScript ${pct(jsHit, jsAll)}%`, `Java ${pct(javaHit, javaAll)}%`];
const patchLine = patch ? (patch.all ? `patch ${pct(patch.hit, patch.all)}% (${patch.hit} of ${patch.all} changed lines)` : 'patch: no changed lines the tests measure') : '';
const line = `Coverage: total ${head.join(', ')}` + (patchLine ? `; ${patchLine}` : '');
const out = [`## ${line}`, ''];
if (patch && patch.all) {
  out.push('### The patch (lines added or changed)', '', '| file | covered | of | not run by a test |', '|---|--:|--:|---|');
  for (const [f, h, a, missed] of patch.files.sort((x, y) => x[0].localeCompare(y[0]))) out.push(`| ${f} | ${h} | ${a} | ${missed.length ? ranges(missed) : ''} |`);
  out.push(`| **all** | **${patch.hit}** | **${patch.all}** | **${pct(patch.hit, patch.all)}%** |`, '');
}
for (const [kind, title] of [['js', 'JavaScript (mobile/web)'], ['java', 'Java (mobile/android, unit tests)']]) {
  const rows = files.filter(f => f[0] === kind).sort((a, b) => a[1].localeCompare(b[1]));
  if (!rows.length) continue;
  out.push(`### ${title}`, '', '| file | lines % | branches % | functions % |', '|---|--:|--:|--:|');
  for (const [, f, s] of rows) out.push(`| ${path.basename(f)} | ${pct(...s.lines)} | ${pct(...s.branches)} | ${pct(...s.functions)} |`);
  const [h, a] = total(kind);
  out.push(`| **all** | **${pct(h, a)}** | | |`, '');
}
console.log(out.join('\n'));
// (for a later job's name in the checks list: GitHub Actions' outputs)
if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, [
  `js=${pct(jsHit, jsAll)}`, `java=${pct(javaHit, javaAll)}`,
  `patch=${patch && patch.all ? pct(patch.hit, patch.all) : '-'}`, `patch_lines=${patch ? `${patch.hit} of ${patch.all}` : ''}`,
].join('\n') + '\n');
if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, out.join('\n') + '\n');
const short = patch && patch.all && MIN && 100 * patch.hit / patch.all < MIN;
if (process.env.GITHUB_ACTIONS) console.log(`::${short ? 'error' : 'notice'} title=Android test coverage::${line}${short ? ` (at least ${MIN}% wanted)` : ''}`);
if (short) { console.error(`Patch coverage ${pct(patch.hit, patch.all)}% is under ${MIN}%: the lines listed above aren't run by any test.`); process.exit(1); }
