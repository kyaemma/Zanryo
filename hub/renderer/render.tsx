import {readFile,mkdir,writeFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import sharp from 'sharp';
import {createRenderer} from './engine.js';
import {concepts} from './concepts.js';
import {validate} from './data.js';
const out=resolve(process.argv[2]??'./output');
const fixturePath=process.argv[3]?resolve(process.argv[3]):new URL('./fixtures.json',import.meta.url);
const raw:unknown=JSON.parse(await readFile(fixturePath,'utf8'));
if(!Array.isArray(raw)||!raw.length||raw.length>30)throw new Error('Attendu : 1–30 fixtures');
const fixtures=raw.map(validate);
if(new Set(fixtures.map(q=>q.id)).size!==fixtures.length)throw new Error('Identifiants dupliqués');
await mkdir(out,{recursive:true});
const render=await createRenderer();
const thumbs:Buffer[]=[],manifest=[];
for(const concept of concepts)for(const q of fixtures) {
 const start=performance.now(),{png}=await render(concept,q),name=`${concept}-${q.id}`;
 await writeFile(resolve(out,name+'.png'),png);
 const half=await sharp(png).resize(600,320).png().toBuffer();
 await writeFile(resolve(out,name+'-50.png'),half);thumbs.push(half);
 const record={name,width:1200,height:640,bytes:png.length,ms:Math.round(performance.now()-start)};
 manifest.push(record);console.log(JSON.stringify(record));
}
const cols=fixtures.length,rows=concepts.length;
const layers=thumbs.map((input,i)=>({input,left:24+(i%cols)*624,top:64+Math.floor(i/cols)*372}));
const labels=concepts.map((name,i)=>({input:Buffer.from(`<svg width="600" height="32"><text x="0" y="24" font-family="sans-serif" font-size="20" fill="#b9b6c0">${String(i+1).padStart(2,'0')} / ${name.toUpperCase()}</text></svg>`),left:24,top:26+i*372}));
await sharp({create:{width:24+cols*624,height:24+rows*372,channels:4,background:'#101116'}}).composite([...layers,...labels]).png().toFile(resolve(out,'planche.png'));
await writeFile(resolve(out,'manifest.json'),JSON.stringify({fixtures,images:manifest},null,2)+'\n');
