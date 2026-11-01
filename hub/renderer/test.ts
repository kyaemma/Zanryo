import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import sharp from 'sharp';
import {validate,describe,type Quota} from './data.js';
import {createRenderer} from './engine.js';
import {concepts} from './concepts.js';
const base:Quota={id:'test',provider:'Claude',source:'Claude Code',window:'5 h',used:0,threshold:80,reset:null};
for(const used of [0,80,91,100,99.9])assert.equal(validate({...base,used}).used,used);
for(const used of [-1,101,NaN,Infinity,null,'91',99.99])assert.throws(()=>validate({...base,used}));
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
 {...base,id:'literal',used:91,source:'Projet <test> & équipe « A »'}];
const render=await createRenderer(),out=process.argv[2]?resolve(process.argv[2]):null;
if(out)await mkdir(out,{recursive:true});
for(const concept of concepts)for(const q of cases) {
 const {png,textBoxes}=await render(concept,q),name=`${concept}-${q.id}`;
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
console.log('OK validation, sémantique, 24 rendus de résistance et déterminisme octet pour octet');
