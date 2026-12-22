#!/usr/bin/env node
// docs/GUIDE.md: the Guide window's text (guide.js) as a page. Run it after changing guide.js.
const fs = require('fs');
const path = require('path');
const { GUIDE, GUIDE_TIPS } = require('../guide.js');
// (as GitHub names a heading's link)
const slug = s => s.toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replace(/ /g, '-');
function guidePage() {
  const out = ['# How to use Soranix', '', 'Every feature and how to use it. In Soranix, press `F1` for the same guide with a search box and **Show me** buttons.', '',
    '## Contents', '', ...GUIDE.map(([, t]) => `- [${t}](#${slug(t)})`), '', `## ${GUIDE_TIPS[1]}`, '', 'Handy things that are easy to miss:', '',
    ...GUIDE_TIPS[2].map(e => `- [${e.q}](#${slug(e.q)})`)];
  for (const [, t, es] of GUIDE) { out.push('', `## ${t}`); for (const e of es) out.push('', `### ${e.q}`, '', e.a.replace(/([^\n])\n(- |1\. )/g, (m, c, l) => `${c}\n\n${l}`).replace(/^(- .*)\n\n(?=- )/gm, '$1\n')); }
  return out.join('\n') + '\n';
}
if (require.main === module) fs.writeFileSync(path.join(__dirname, '..', 'docs', 'GUIDE.md'), guidePage());
module.exports = { guidePage };
