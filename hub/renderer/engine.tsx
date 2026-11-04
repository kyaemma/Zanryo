import React from 'react';
import satori, {type SatoriNode} from 'satori';
import {Resvg} from '@resvg/resvg-js';
import {readFile} from 'node:fs/promises';
import {loadAssets} from './assets.js';
import {compositions,type Concept} from './concepts.js';
import {incisionVariants,type Variant} from './incision.js';
import {validate,type Quota} from './data.js';
import {W,H} from './common.js';
export async function createRenderer({strictGlyphs=false}:{strictGlyphs?:boolean}={}) {
 const a=await loadAssets();
 const fonts=await Promise.all(([400,600,700] as const).map(async weight=>({name:'Inter',weight,data:await readFile(new URL(`./assets/fonts/inter-latin-${weight}-normal.woff`,import.meta.url))})));
 return async (concept:Concept|Variant, input:Quota) => {
  const q=validate(input), Component={...compositions,...incisionVariants}[concept];
  const textBoxes:SatoriNode[]=[],providerBoxes:SatoriNode[]=[];
  const svg=await satori(<Component q={q} a={a}/>,{width:W,height:H,fonts,loadAdditionalAsset:strictGlyphs?async()=>{throw new Error('Unsupported font glyph')}:undefined,onNodeDetected:node=>{if(node.textContent)textBoxes.push(node);if(node.props?.['data-provider'])providerBoxes.push(node)}});
  return {svg,textBoxes,providerBoxes,png:Buffer.from(new Resvg(svg).render().asPng())};
 };
}
