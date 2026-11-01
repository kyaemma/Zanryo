import {readFile} from 'node:fs/promises';
export type Assets={providerIcons:Record<string,string>;mark:string;markRatio:number;wordmark:string;wordRatio:number};
// Fixed, local assets prepared with the approved R2 crops. No image decoder or network at runtime.
export async function loadAssets():Promise<Assets> {
 return JSON.parse(await readFile(new URL('./assets/prepared/accord.json',import.meta.url),'utf8')) as Assets;
}
