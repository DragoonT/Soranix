// The Android app's own settings (AndroidManifest.xml, build.gradle): what it may do, and what
// Android keeps of it.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

const MANIFEST = fs.readFileSync(path.join(__dirname, '..', 'android', 'app', 'src', 'main', 'AndroidManifest.xml'), 'utf8');

// (Android's cloud backups once copied the page's storage, sign-ins included)
test('the app\'s data (sign-ins) isn\'t copied into Android\'s cloud backups', () => {
  assert.match(MANIFEST, /android:allowBackup="false"/);
});

test('only the player itself can be started by other apps (no other part is open to them)', () => {
  const exported = [...MANIFEST.matchAll(/<(activity|service|receiver|provider)\b[^>]*android:name="([^"]+)"[^>]*android:exported="true"/g)].map(m => m[2]);
  assert.deepEqual(exported.sort(), ['.MainActivity', 'androidx.media.session.MediaButtonReceiver'].sort());
});

// (it was once always version 1, "1.0", whatever Soranix's version)
test('the app\'s version is Soranix\'s (package.json), not a fixed 1.0', () => {
  const gradle = fs.readFileSync(path.join(__dirname, '..', 'android', 'app', 'build.gradle'), 'utf8');
  assert.doesNotMatch(gradle, /versionCode\s+1\s*$/m, 'not a fixed version code');
  assert.doesNotMatch(gradle, /versionName\s+"1\.0"/, 'not a fixed version name');
  assert.match(gradle, /package\.json/, 'read from Soranix\'s package.json');
});
