import {readFile,mkdir,writeFile} from 'node:fs/promises';
import sharp from 'sharp';
const uri = (b:Buffer) => `data:image/png;base64,${b.toString('base64')}`;
async function prepareAssets() {
  const symbol = await readFile(new URL('./assets/symbol-original.png',import.meta.url));
  const banner = await readFile(new URL('./assets/banner-original.png',import.meta.url));
  // Crop whitespace only; original pixels, orientation and proportions retained.
  const mark = await sharp(symbol).trim().png().toBuffer();
  const wordmark = await sharp(await sharp(banner).extract({left:824,top:271,width:934,height:191}).png().toBuffer()).trim().png().toBuffer();
  const providerIcons = Object.fromEntries(await Promise.all(['claude','codex'].map(async name=>[name,uri(await sharp(await readFile(new URL(`./assets/providers/${name}.svg`,import.meta.url))).resize(240,240).png().toBuffer())])));
  const meta = await sharp(mark).metadata(), wm = await sharp(wordmark).metadata();
  return {providerIcons,mark:uri(mark), markRatio:meta.width!/meta.height!, wordmark:uri(wordmark), wordRatio:wm.width!/wm.height!};
}
const a=await prepareAssets();
await mkdir(new URL('./assets/prepared/',import.meta.url),{recursive:true});
await writeFile(new URL('./assets/prepared/accord.json',import.meta.url),JSON.stringify(a));
