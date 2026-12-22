// What's new: headings in capitals, but never the links in them (a Discord invite works only with
// its letters exactly as they are)
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const src = fs.readFileSync(path.join(__dirname, '..', 'app.js'), 'utf8').replace(/\r/g, '');
const a = src.indexOf('const notesText = '), b = src.indexOf('async function notesFor');
const notesText = new Function(src.slice(a, b) + '\nreturn notesText;')();

test('a link in a heading keeps its letters', () => {
  const t = notesText('**Join the Soranix Discord:** https://discord.gg/NGJ5wzVEd5\n\n**New things**\n- One https://a.b/Cd');
  assert.equal(t, 'JOIN THE SORANIX DISCORD: https://discord.gg/NGJ5wzVEd5\n\nNEW THINGS\n• One https://a.b/Cd');
});
