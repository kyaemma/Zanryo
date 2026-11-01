import React from 'react';
import type {Assets} from './assets.js';
import {Text,C,box} from './common.js';
import {shorten} from './data.js';

export function providerIdentity(id:string) {
  const key=id.trim().toLowerCase();
  if(['claude','claude code','anthropic'].includes(key)) return {key:'claude',name:'Claude Code',maker:'Anthropic',color:'#d97757'};
  if(['codex','openai'].includes(key)) return {key:'codex',name:'Codex',maker:'OpenAI',color:'#f2eff3'};
  return {key:null,name:shorten(id,24),maker:'Fournisseur',color:C.muted};
}
export function ProviderIcon({a,id,size=80}:{a:Assets;id:string;size?:number}) {
 const p=providerIdentity(id);
 return p.key?<img data-provider={p.key} src={a.providerIcons[p.key]} width={size} height={size} style={{flexShrink:0}}/>:
 <div style={box({width:size,height:size,alignItems:'center',justifyContent:'center',color:C.muted,background:C.surface,borderRadius:8,fontSize:size*.55})}>{Array.from(p.name)[0]?.toUpperCase()??'?'}</div>;
}
export function ProviderName({id,size=32,center=false}:{id:string;size?:number;center?:boolean}) {
 const p=providerIdentity(id);
 return <div style={box({width:260,flexDirection:'column',gap:6,alignItems:center?'center':'flex-start'})}><Text style={{maxWidth:260,whiteSpace:'nowrap',overflow:'hidden',textOverflow:'ellipsis',fontSize:size,fontWeight:600,color:p.color}}>{p.name}</Text><Text style={{fontSize:22,color:C.muted}}>{p.maker}</Text></div>;
}
