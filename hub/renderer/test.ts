import assert from 'node:assert/strict';
import {mkdir,writeFile,readFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import sharp from 'sharp';
import {validate,describe,type Quota} from './data.js';
import {createRenderer} from './engine.js';
import {concepts} from './concepts.js';
import {variants} from './incision.js';
import {providerIdentity} from './provider.js';
const base:Quota={id:'test',provider:'Claude',source:'Claude Code',window:'5 h',used:0,threshold:80,reset:null};
for(const used of [0,80,91,100,99.9])assert.equal(validate({...base,used}).used,used);
for(const used of [-1,101,NaN,Infinity,null,'91',99.99,99.99999999999999])assert.throws(()=>validate({...base,used}));
for(const reset of ['2026-02-30T19:19:00.000Z','demain','2026-11-03T19:19:00',undefined])assert.throws(()=>validate({...base,reset}));
for(const id of ['../../escape','a/b','', '<img>'])assert.throws(()=>validate({...base,id}));
assert.throws(()=>validate({...base,source:'x'.repeat(241)}));
assert.equal(describe(base).remaining,100);
assert.equal(describe(base).reset,'Inconnue');
assert.equal(describe({...base,used:80}).event,'Seuil atteint');
assert.equal(describe({...base,used:91}).event,'Seuil franchi');
assert.equal(describe({...base,used:91}).color,'#f0555e');
assert.equal(describe({...base,used:100}).event,'Quota épuisé');
const cases:Quota[]=[...[0,80,91,100,99.9].map(used=>({...base,id:`value-${String(used).replace('.','-')}`,used})),
 {...base,id:'long',used:91,provider:'Fournisseur de démonstration particulièrement long',source:'Claude Code — environnement de démonstration à libellé volontairement long',window:'Fenêtre longue de démonstration',reset:'2026-11-03T19:19:00.000Z'},
 {...base,id:'wide',used:80,provider:'W'.repeat(240),source:'W'.repeat(240),window:'W'.repeat(240)},
 {...base,id:'codex',provider:'Codex',used:100},
 {...base,id:'claude-long',provider:'Claude',used:91,source:'W'.repeat(240),window:'W'.repeat(240)},
 {...base,id:'literal',used:91,source:'Projet <test> & équipe « A »'}];
assert.equal(providerIdentity('CLAUDE').key,'claude');
assert.equal(providerIdentity('Codex').key,'codex');
assert.equal(providerIdentity('inconnu').key,null);
const render=await createRenderer(),out=process.argv[2]?resolve(process.argv[2]):null;
if(out)await mkdir(out,{recursive:true});
const finalFixtures=(JSON.parse(await readFile(new URL('./fixtures-providers.json',import.meta.url),'utf8')) as unknown[]).map(validate);
for(const concept of [...concepts,...variants])for(const q of (variants.includes(concept as typeof variants[number])?[...cases,...finalFixtures]:cases)) {
 const {png,textBoxes,providerBoxes}=await render(concept,q),name=`${concept}-${q.id}`;
 if(variants.includes(concept as typeof variants[number])&&providerIdentity(q.provider).key){
  assert.equal(providerBoxes.length,1,`${name}: logo provider absent/dupliqué`);
  for(const icon of providerBoxes){
   assert.equal(icon.props['data-provider'],providerIdentity(q.provider).key);
   assert(icon.left>=0&&icon.top>=0&&icon.left+icon.width<=1200&&icon.top+icon.height<=640);
   for(const t of textBoxes){const w=Math.min(icon.left+icon.width,t.left+t.width)-Math.max(icon.left,t.left);const h=Math.min(icon.top+icon.height,t.top+t.height)-Math.max(icon.top,t.top);assert(w<=1||h<=1,`${name}: logo sur texte ${t.textContent}`);}
  }
 }
 const decoded=await sharp(png).raw().toBuffer({resolveWithObject:true});
 assert.equal(decoded.info.width,1200);assert.equal(decoded.info.height,640);
 for(const t of textBoxes) {
  assert(t.left>=0&&t.top>=0&&t.left+t.width<=1201&&t.top+t.height<=641,`${name}: débordement ${t.textContent}`);
 }
 for(let i=0;i<textBoxes.length;i++)for(let j=i+1;j<textBoxes.length;j++) {
  const a=textBoxes[i],b=textBoxes[j];
  const w=Math.min(a.left+a.width,b.left+b.width)-Math.max(a.left,b.left);
  const h=Math.min(a.top+a.height,b.top+b.height)-Math.max(a.top,b.top);
  assert(w<=1||h<=1,`${name}: collision ${a.textContent} / ${b.textContent} (${w}×${h})`);
 }
 if(out){await writeFile(resolve(out,name+'.png'),png);await sharp(png).resize(600,320).png().toFile(resolve(out,name+'-50.png'));}
 console.log(`OK ${name} : décodage 1200×640, ${textBoxes.length} boîtes de texte sans collision ni débordement`);
}
const first=await render('incision',cases[2]),second=await render('incision',cases[2]);
assert.deepEqual(first.png,second.png);
console.log('OK validation, sémantique, 72 rendus, dont 12 finales R2 et déterminisme octet pour octet');
