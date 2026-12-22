// scripts/secret-check.js: no key, password or token in the repository. (The samples are put together
// here from pieces, so this file has none either.)
const test = require('node:test');
const assert = require('node:assert/strict');
const { execFileSync, spawnSync } = require('node:child_process');
const fs = require('node:fs'), os = require('node:os'), path = require('node:path');
const { scan, check } = require('../scripts/secret-check.js');
const key = 'aB3dE5fG7hJ9' + 'kL1mN2pQ4rS6tU8vW0xY', hits = (l, name = 'a.js') => scan(name, l).length;

test('Soranix\'s own files hold no secrets', () => assert.deepEqual(check(false), []));

test('it finds secrets, however they are written', () => {
  for (const l of [`const CLIENT_SECRET = '${key}';`, `client_secret=${key}`, `"clientSecret": "${key}"`, `SC_CLIENT_SECRET: ${key}`, `body.set('client_secret', '${key}')`, `soundcloud('${key}')`, `client_id: "${key}"`,
    `authorization: 'Basic ${Buffer.from('id:' + key).toString('base64')}'`, 'gh' + 'p_' + key + key, '-----BEGIN ' + 'PRIVATE KEY-----', `password: "${key}"`]) assert.equal(hits(l), 1, l.slice(0, 24));
  assert.equal(hits('A=1', 'soundcloud-worker/.dev.vars'), 1); assert.equal(hits('A=1', '.env'), 1);
});

test('it leaves ordinary code alone', () => {
  for (const l of ['client_secret: env.SC_CLIENT_SECRET', 'const token = await askForTheTokenAgain(1)', 'token: "a-long-word-without-numbers"', 'npx wrangler secret put SC_CLIENT_SECRET', `sha = '${key.toLowerCase()}'`, `password: '${key}' // not a secret`]) assert.equal(hits(l), 0, l);
});

test('a commit with a secret is stopped, and the secret is not shown', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sx-secret-')), git = (...a) => execFileSync('git', a, { cwd: dir, stdio: 'pipe' });
  const run = () => spawnSync(process.execPath, [path.join(__dirname, '..', 'scripts', 'secret-check.js'), '--staged'], { cwd: dir, encoding: 'utf8' });
  try {
    git('init', '-q'); fs.writeFileSync(path.join(dir, 'ok é.js'), 'hello'); git('add', '-A'); assert.equal(run().status, 0);
    fs.writeFileSync(path.join(dir, 'b.js'), `\nconst client_secret = '${key}';`); git('add', '-A');
    fs.writeFileSync(path.join(dir, 'b.js'), 'clean on the disk, not in Git');
    const r = run(); assert.equal(r.status, 1); assert.match(r.stderr, /b\.js:2 {2}looks like a client_?secret|b\.js:2 {2}looks like a secret/); assert.ok(!(r.stdout + r.stderr).includes(key));
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});
