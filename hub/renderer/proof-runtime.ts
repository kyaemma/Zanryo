// Local synthetic visual evidence; never contacts a webhook.
import {readFile,writeFile,mkdir} from 'node:fs/promises';
import {resolve} from 'node:path';
import {spawnSync} from 'node:child_process';
import sharp from 'sharp';
const out=resolve(process.argv[2]??'./output/runtime');await mkdir(out,{recursive:true});
const fixtures=[
 {id:'claude-seuil',provider:'claude',source:'Équipe Atelier',window:'5 h',used:91,threshold:80,reset:'2026-11-03T19:19:00.123Z',event:'threshold'},
 {id:'claude-epuise',provider:'claude',source:'Équipe Atelier',window:'5 h',used:100,threshold:80,reset:null,event:'exhausted'},
 {id:'codex-seuil',provider:'codex',source:'Équipe Atelier',window:'7 j',used:91,threshold:80,reset:'2026-11-08T10:30:00.000Z',event:'threshold'},
 {id:'codex-epuise',provider:'codex',source:'Équipe Atelier — environnement à libellé long',window:'7 j',used:100,threshold:80,reset:null,event:'exhausted'},
];
const thumbs=[];
for(const q of fixtures){
 const r=spawnSync(process.execPath,[new URL('./dist/runtime.js',import.meta.url).pathname],{input:JSON.stringify(q),timeout:5000,maxBuffer:2*1024*1024});if(r.status!==0)throw Error('runtime failed');
 const name=`accord-${q.id}`;await writeFile(resolve(out,name+'.png'),r.stdout);
 const half=await sharp(r.stdout).resize(600,320).png().toBuffer();await writeFile(resolve(out,name+'-50.png'),half);thumbs.push(half);
}
await sharp({create:{width:1224,height:664,channels:4,background:'#101116'}}).composite(thumbs.map((input,i)=>({input,left:8+(i%2)*608,top:8+Math.floor(i/2)*328}))).png().toFile(resolve(out,'planche-runtime.png'));
await writeFile(resolve(out,'fixtures-runtime.json'),JSON.stringify(fixtures,null,2)+'\n');
const previous=process.argv[3];const current=process.argv[4];
if(previous&&current){
 const comparisons=[];
 for(const name of ['claude-seuil','claude-epuise','codex-seuil','codex-epuise']){
  const before=await sharp(await readFile(resolve(previous,`accord-${name}.png`))).ensureAlpha().raw().toBuffer();
  const after=await sharp(await readFile(resolve(current,`accord-${name}.png`))).ensureAlpha().raw().toBuffer();
  let n=0,total=0,max=0;for(let i=0;i<before.length;i++){const d=Math.abs(before[i]-after[i]);if(d)n++;total+=d;max=Math.max(max,d)}
  comparisons.push({name,changedChannels:n,totalChannels:before.length,meanAbsoluteError:total/before.length,maxError:max});
 }
 await writeFile(resolve(out,'comparison-approved-r2.json'),JSON.stringify(comparisons,null,2)+'\n');
}
console.log('OK 4 runtime PNG, 4 previews, planche, synthetic fixtures and optional approved R2 comparison');
