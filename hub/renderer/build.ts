import {cp,mkdir} from 'node:fs/promises';
await mkdir(new URL('./dist/assets/',import.meta.url),{recursive:true});
for(const name of ['prepared','fonts'])await cp(new URL(`./assets/${name}`,import.meta.url),new URL(`./dist/assets/${name}`,import.meta.url),{recursive:true});
