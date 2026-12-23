#!/usr/bin/env node
// Review helper: collect candidate user-facing literals from the renderer.
const fs = require('fs');
const acorn = require('acorn');
const files = ['app.js','viz-more.js','list-sort.js','skin-windows.js','skin-parts.js','wal.js','text-fonts.js','settings-win.js','skin-browser.js','guide.js','ytm.js','local.js','chat.js','api.js','downloads.js','import-dl.js','navidrome.js','plex.js','jellyfin.js','yandex.js','radio.js','pandora.js','tunein.js','skin.js','spf.js','soundcloud-main.js','main.js'];
const out = new Set();
function add(v) { if (typeof v === 'string') { const s=v.replace(/<[^>]*>/g,' ').replace(/&gt;/g,'>').replace(/&lt;/g,'<').replace(/&amp;/g,'&').replace(/\s+/g,' ').trim(); if (s.length > 1 && /[A-Za-z]/.test(s) && !/^(?:https?:|[a-z]+:|#[\w-]+|\.[\w-]+|[\w.-]+\.(?:png|jpg|json|mp3|m4a|lrc|css|js))/.test(s)) out.add(s); } }
function staticValue(n, allowComposite = false) {
 if (!n) return;
 if (n.type==='Literal' && typeof n.value==='string') { add(n.value); return; }
 if (n.type==='TemplateLiteral') {
  const parts=n.quasis.map(q=>q.value.cooked);
  if (!n.expressions.length) add(parts.join(''));
  else if (allowComposite) { for (const part of parts) add(part); let key=''; for(let i=0;i<parts.length;i++){ key+=parts[i]; if(i<n.expressions.length) key+=`__I18N_${i}__`; } add(key); }
  return;
 }
 if (n.type==='BinaryExpression' && n.operator==='+' && allowComposite) {
  const chunks=[];
  const flatten=x=>{
   if (x.type==='Literal' && typeof x.value==='string') chunks.push(x.value);
   else if (x.type==='TemplateLiteral') {
    const parts=x.quasis.map(q=>q.value.cooked);
    for(let i=0;i<parts.length;i++){ chunks.push(parts[i]); if(i<x.expressions.length) chunks.push(`__I18N_${chunks.filter(v=>/^__I18N_\d+__$/.test(v)).length}__`); }
   } else if (x.type==='BinaryExpression' && x.operator==='+') { flatten(x.left); flatten(x.right); }
   else chunks.push(`__I18N_${chunks.filter(v=>/^__I18N_\d+__$/.test(v)).length}__`);
  };
  flatten(n);
  if (chunks.some(x=>/^__I18N_\d+__$/.test(x)) && chunks.some(x=>/[A-Za-z]/.test(x))) add(chunks.join(''));
 }
}
function walk(n) {
 if (!n || typeof n!=='object') return;
 if (n.type==='CallExpression') {
  const name=n.callee?.name || n.callee?.property?.name;
  if (['showMsg','winAlert','winConfirm','winPrompt','loginError','libStatus','nativeText','showErrorBox','t'].includes(name)) n.arguments.forEach(x => staticValue(x, true));
 }
 if (n.type==='AssignmentExpression' && n.left?.type==='MemberExpression') {
  const p=n.left.property?.name || n.left.property?.value;
  if (['textContent','title','placeholder','ariaLabel'].includes(p)) staticValue(n.right, true);
  else if (p==='innerHTML') staticValue(n.right, false);
 }
 if (n.type==='Property' && ['label','title','placeholder','empty','message','ok','cancel','text'].includes(n.key?.name||n.key?.value)) staticValue(n.value, ['label','title','placeholder','message','ok','cancel','text'].includes(n.key?.name||n.key?.value));
 if (n.type==='NewExpression' && n.callee?.name==='Option') n.arguments.forEach(x => staticValue(x, true));
 for (const [k,v] of Object.entries(n)) if (k!=='start'&&k!=='end'&&k!=='loc'&&k!=='range'&&k!=='comments'&&k!=='tokens') Array.isArray(v)?v.forEach(walk):walk(v);
}
for(const f of files){try{walk(acorn.parse(fs.readFileSync(f,'utf8'),{ecmaVersion:'latest',sourceType:'script'}));}catch(e){console.error(f,e.message);process.exitCode=1;}}
console.log(JSON.stringify([...out].sort(),null,2));
