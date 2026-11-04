import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import sharp from 'sharp';
import {createRenderer} from './engine.js';
import {validate} from './data.js';
const run=(s:string)=>spawnSync(process.execPath,['--max-old-space-size=96',fileURLToPath(new URL('./dist/runtime.js',import.meta.url))],{input:s,timeout:5000,maxBuffer:2*1024*1024+1024,env:{LANG:'C.UTF-8',TZ:'UTC'}});
const fixtures=JSON.parse(await readFile(new URL('./fixtures-providers.json',import.meta.url),'utf8'));
const render=await createRenderer();
for(const fixture of fixtures){
 const q={...fixture,provider:fixture.provider.toLowerCase(),event:fixture.used===100?'exhausted':'threshold'};
 const result=run(JSON.stringify(q));assert.equal(result.status,0,result.stderr.toString());
 assert.deepEqual(result.stdout,(await render('accord',validate(q))).png);
 const image=await sharp(result.stdout).raw().toBuffer({resolveWithObject:true});assert.equal(image.info.width,1200);assert.equal(image.info.height,640);
}
const base={id:'alert',provider:'claude',source:'Équipe <test> & "A"',window:'5 h',used:91,threshold:80,reset:'2026-11-03T19:19:00.123Z',event:'threshold'};
for(const change of [{},{source:'W'.repeat(120)},{used:80},{used:100,event:'exhausted',reset:null}])assert.equal(run(JSON.stringify({...base,...change})).status,0);
for(const change of [{used:0},{used:101},{used:99.99},{used:99.99999999999999},{used:null},{event:'exhausted'},{provider:'unknown'},{source:'源'},{source:'Łódź'},{source:'Ÿvette'},{source:'x'.repeat(241)},{reset:'2026-02-30T00:00:00.000Z'},{reset:'2026-11-03T19:19:00+01:00'}]){
 const result=run(JSON.stringify({...base,...change}));assert.notEqual(result.status,0);assert.equal(result.stdout.length,0);assert.equal(result.stderr.toString(),'Accord render failed\n');
}
for(const input of ['{','{}{}',' '.repeat(8193),JSON.stringify({...base,source:'<img src="https://invalid.example/x">'})+'\n{}']){
 const result=run(input);assert.notEqual(result.status,0);assert.equal(result.stdout.length,0);
}
console.log('OK runtime: real Accord equals engine; 8 successful renders; invalid input/events/precision/scripts/size rejected, bounded output.');
