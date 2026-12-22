// node scripts/secret-check.js [--staged] : looks for keys, passwords and tokens in the files Git has
// (or, with --staged, in what is about to be committed). It says where, never what.
// A value that is meant to be public: write "not a secret" on the same line.
const { execFileSync } = require('node:child_process');

const RULES = [
  ['a private key', /-----BEGIN [A-Z ]*PRIVATE KEY-----/],
  ['a GitHub token', /\b(gh[opsur]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})/],
  ['a cloud or service key', /\b(AKIA[A-Z0-9]{16}|xox[abpr]-[A-Za-z0-9-]{20,}|sk-[A-Za-z0-9_-]{30,}|AIza[A-Za-z0-9_-]{35})/],
  ['a sign-in header', /\b(Basic|Bearer|OAuth)\s+(?=[A-Za-z0-9+/=._-]*\d)[A-Za-z0-9+/=._-]{30,}/],
];
// a name such as client_secret or SC_CLIENT_SECRET, then a long value (with or without quotes)
const NAMED = /(secret|passw(?:or)?d|token|api_?key|security_?code)["'`]?\]?\s*(?:[:=]|=>|,)\s*(["'`]?)([A-Za-z0-9+/=_-]{16,})\2/gi;
// SoundCloud's ids and secrets are 32 letters and digits
const NEAR = /\b(?=[A-Za-z0-9]*\d)(?=[A-Za-z0-9]*[a-z])(?=[A-Za-z0-9]*[A-Z])[A-Za-z0-9]{32}\b/g;
const real = v => /\d/.test(v) && /[A-Za-z]/.test(v) && new Set(v).size >= 8;   // (not code or a plain word)

function scan(name, text) {
  const found = [];
  if (/(^|\/)(\.dev\.vars|\.env)(\.|$)/.test(name) && !/\.example$/.test(name)) found.push({ line: 0, what: 'a file for secrets' });
  text.split(/\r?\n/).forEach((l, i) => {
    if (/not a secret/i.test(l)) return;
    let what = RULES.find(([, re]) => re.test(l))?.[0];
    if (!what) for (const m of l.matchAll(NAMED)) if (real(m[3])) { what = 'a ' + m[1].toLowerCase(); break; }
    if (!what) for (const m of l.matchAll(NEAR)) if (/soundcloud|\bsc_|client_?id/i.test(l.slice(Math.max(0, m.index - 100), m.index + 132))) { what = 'a SoundCloud key'; break; }
    if (what) found.push({ line: i + 1, what });
  });
  return found;
}

function files(staged) {
  const git = (...a) => execFileSync('git', a, { maxBuffer: 256 * 1024 * 1024 });
  const names = git(...(staged ? ['diff', '--cached', '--name-only', '--diff-filter=ACMR', '-z'] : ['ls-files', '--full-name', '-z', ':/'])).toString('utf8').split('\0').filter(Boolean);
  if (!names.length) return [];
  // what Git holds, not the file on the disk: they can differ. All in one go: "<id> blob <size>\n<file>\n"
  const all = execFileSync('git', ['cat-file', '--batch', '-z'], { input: names.map(n => ':' + n + '\0').join(''), maxBuffer: 1024 * 1024 * 1024 });
  let at = 0;
  return names.map(name => {
    const end = all.indexOf(10, at), size = / blob (\d+)$/.exec(all.toString('latin1', at, end));
    at = end + 1;
    if (!size) return { name, text: '' };   // (a submodule)
    const b = all.subarray(at, at + Number(size[1])); at += b.length + 1;
    return { name, text: b.includes(0) ? '' : b.toString('utf8') };
  });
}

function check(staged) {
  return files(staged).flatMap(f => scan(f.name, f.text).map(x => ({ file: f.name, ...x })));
}

if (require.main === module) {
  const bad = check(process.argv.includes('--staged'));
  for (const b of bad) console.error(`${b.file}${b.line ? ':' + b.line : ''}  looks like ${b.what}`);
  if (bad.length) { console.error('\nStopped: a secret must never be in Soranix\'s code. Take it out (and make a new one if it was ever shared).'); process.exit(1); }
}
module.exports = { scan, check };
