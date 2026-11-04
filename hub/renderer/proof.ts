// Optional review boards; no source asset or image is modified.
import {readFile,mkdir} from 'node:fs/promises';
import {resolve} from 'node:path';
import sharp from 'sharp';
const [finalArg,firstArg,oldArg]=process.argv.slice(2);
if(!finalArg||!firstArg||!oldArg)throw new Error('Usage: npm run proof -- FINAL ITERATION-1 PASS-HUB-003-EVIDENCE');
const final=resolve(finalArg),first=resolve(firstArg),old=resolve(oldArg),out=resolve(final,'comparisons');
await mkdir(out,{recursive:true});
const caption=(s:string)=>Buffer.from(`<svg width="600" height="32"><text x="0" y="24" fill="#b9b6c0" font-family="sans-serif" font-size="20">${s}</text></svg>`);
for(const [i,concept]of ['incision','reserve','signal'].entries()) {
 for(const mode of ['iteration','pass003']) {
  const layers=[];
  for(const [row,state]of ['seuil','epuise'].entries()) {
   const previous=mode==='iteration'?resolve(first,`${concept}-${state}-50.png`):resolve(old,`${['A','B','C'][i]}-${state}-50.png`);
   layers.push({input:await readFile(previous),left:mode==='iteration'?24:74,top:64+row*372+(mode==='iteration'?0:30)},
    {input:await readFile(resolve(final,`${concept}-${state}-50.png`)),left:648,top:64+row*372},
    {input:caption(`${mode==='iteration'?'JET 1':'PASS-HUB-003 / '+['A','B','C'][i]} — ${state.toUpperCase()} — 50 %`),left:24,top:22+row*372},
    {input:caption(`${concept.toUpperCase()} — FINAL — 50 %`),left:648,top:22+row*372});
  }
  await sharp({create:{width:1272,height:768,channels:4,background:'#101116'}}).composite(layers).png().toFile(resolve(out,`${mode}-vs-${concept}.png`));
 }
}
console.log('6 comparaisons créées ; aperçus à 50 % natifs, anciennes cartes non agrandies.');
