import {readFile,mkdir} from 'node:fs/promises';
import {resolve} from 'node:path';
import sharp from 'sharp';
import {variants} from './incision.js';
const [outArg,firstArg,baseArg]=process.argv.slice(2);
if(!outArg)throw new Error('Usage: npm run review:r2 -- FINAL [JET-1] [EVIDENCE-R1]');
const out=resolve(outArg);
const caption=(s:string)=>Buffer.from(`<svg width="600" height="32"><text x="0" y="24" fill="#b9b6c0" font-family="sans-serif" font-size="19">${s}</text></svg>`);
type Cell={path:string;label:string};
async function board(name:string,cells:Cell[]) {
 const layers=[];
 for(const [i,c]of cells.entries()) {
  const left=24+(i%2)*624,top=60+Math.floor(i/2)*372;
  layers.push({input:await readFile(c.path),left,top},{input:caption(c.label),left,top:top-36});
 }
 await sharp({create:{width:1272,height:Math.ceil(cells.length/2)*372+16,channels:4,background:'#101116'}}).composite(layers).png().toFile(resolve(out,name+'.png'));
}
for(const provider of ['claude','codex']) {
 await board(`planche-${provider}`,variants.flatMap(v=>['seuil','epuise'].map(state=>({path:resolve(out,`${v}-${provider}-${state}-50.png`),label:`${v.toUpperCase()} / ${provider.toUpperCase()} / ${state.toUpperCase()}`}))));
}
for(const v of variants) {
 await board(`variante-${v}`,['claude','codex'].flatMap(p=>['seuil','epuise'].map(state=>({path:resolve(out,`${v}-${p}-${state}-50.png`),label:`${v.toUpperCase()} / ${p.toUpperCase()} / ${state.toUpperCase()}`}))));
 if(firstArg)await board(`avant-apres-${v}`,['claude','codex'].flatMap(p=>[
  {path:resolve(firstArg,`${v}-${p}-seuil-50.png`),label:`JET 1 / ${v.toUpperCase()} / ${p.toUpperCase()}`},
  {path:resolve(out,`${v}-${p}-seuil-50.png`),label:`FINAL / ${v.toUpperCase()} / ${p.toUpperCase()}`}
 ]));
}
if(baseArg)await board('incision-r1-vers-r2',variants.flatMap(v=>[
 {path:resolve(baseArg,'incision-seuil-50.png'),label:'INCISION R1 / CLAUDE / SEUIL'},
 {path:resolve(out,`${v}-claude-seuil-50.png`),label:`R2 / ${v.toUpperCase()} / CLAUDE / SEUIL`}
]));
console.log('Planches par provider, variante, et comparaisons créées à 50 % natifs.');
