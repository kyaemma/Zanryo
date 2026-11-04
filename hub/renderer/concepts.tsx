import React from 'react';
import type {Assets} from './assets.js';
import {describe,pct,shorten,type Quota} from './data.js';
import {Base,Light,Mark,Signature,Place,Text,Source,Reset,Status,C,box} from './common.js';
export const concepts=['incision','reserve','signal'] as const;
export type Concept=typeof concepts[number];
type Props={q:Quota;a:Assets};
export function Incision({q,a}:Props) {
 const d=describe(q), n=pct(d.remaining);
 return <Base><Light x={760} y={180}/><Mark a={a} x={252} y={-230} h={1100} opacity={.19}/><Signature a={a}/>
 <Place x={48} y={140}><Status q={q} size={40}/></Place>
 <Place x={40} y={246}><div style={box({alignItems:'baseline',gap:12})}><Text style={{fontSize:n.length>3?150:n.length>2?184:244,fontWeight:600,lineHeight:1,letterSpacing:-12,color:d.color}}>{n}</Text><Text style={{fontSize:78,color:d.color}}>%</Text></div><Text style={{fontSize:34,marginLeft:8,marginTop:2}}>restant</Text></Place>
 <Place x={810} y={182} w={342}><Source q={q} size={40}/><Text style={{marginTop:44,fontSize:32}}>{pct(q.used)} % utilisés</Text><Text style={{marginTop:8,color:C.muted,fontSize:26}}>Seuil · {pct(q.threshold)} % utilisés</Text></Place>
 <Reset q={q} y={556}/></Base>
}
export function Reserve({q,a}:Props) {
 const d=describe(q),r=202,c=2*Math.PI*r,n=pct(d.remaining);
 return <Base><Light x={650} y={290}/><Mark a={a} x={190} y={-190} h={1080} opacity={.21}/><Signature a={a}/>
 <Place x={48} y={224} w={292}><Source q={q} size={34}/></Place>
 <svg width={460} height={460} viewBox="0 0 460 460" style={{position:'absolute',left:370,top:94}}><circle cx="230" cy="230" r={r} fill={C.bg} stroke="#28262f" strokeWidth="18"/>{d.remaining>0?<circle cx="230" cy="230" r={r} fill="none" stroke={d.color} strokeWidth="18" strokeDasharray={`${c*d.remaining/100} ${c}`} transform="rotate(-90 230 230)"/>:null}</svg>
 <Place x={414} y={198} w={372} style={{alignItems:'center'}}><Text style={{fontSize:22,color:C.muted}}>RÉSERVE</Text><Text style={{fontSize:n.length>3?86:n.length>2?112:150,fontWeight:600,lineHeight:1,letterSpacing:-6,color:d.color,marginTop:15}}>{n} %</Text><Text style={{fontSize:30,marginTop:12}}>restant</Text></Place>
 <Place x={870} y={214} w={290}><Status q={q} size={34}/><Text style={{marginTop:32,fontSize:28}}>{pct(q.used)} % utilisés</Text><Text style={{marginTop:9,color:C.muted,fontSize:26}}>Seuil · {pct(q.threshold)} % utilisés</Text></Place>
 <Reset q={q} y={560}/></Base>
}
export function Signal({q,a}:Props) {
 const d=describe(q), parts=d.event.split(' '), first=parts.shift()!, second=parts.join(' '),n=pct(q.used);
 return <Base><Light x={740} y={320}/><Signature a={a} w={340} y={35}/>
 <Place x={920} y={39} w={232}><Text style={{fontSize:23,letterSpacing:2,color:C.muted}}>ALERTE QUOTA</Text><Text style={{color:d.color,fontSize:25,letterSpacing:2,marginTop:8}}>{d.severity}</Text></Place>
 <div style={box({position:'absolute',top:144,left:0,width:1200,height:338,background:C.surface,overflow:'hidden'})}><Mark a={a} x={150} y={-330} h={1050} opacity={.17}/></div>
 <Place x={48} y={178} w={520}><Text style={{fontSize:78,fontWeight:600,letterSpacing:-3,lineHeight:1.05}}>{first}</Text><Text style={{fontSize:78,fontWeight:600,letterSpacing:-3,lineHeight:1.05}}>{second}</Text><Text style={{fontSize:31,color:d.color,marginTop:28}}>{pct(d.remaining)} % restant</Text><Text style={{fontSize:26,color:C.muted,marginTop:6}}>Seuil · {pct(q.threshold)} % utilisés</Text></Place>
 <Place x={650} y={190} w={502} style={{alignItems:'flex-end'}}><div style={box({alignItems:'baseline'})}><Text style={{fontSize:n.length>3?142:190,fontWeight:600,lineHeight:1,letterSpacing:-12}}>{n}</Text><Text style={{fontSize:70,marginLeft:14}}>%</Text></div><Text style={{fontSize:34,marginTop:14}}>utilisés</Text></Place>
 <Place x={48} y={521} w={540}><Text style={{width:'100%',whiteSpace:'nowrap',overflow:'hidden',textOverflow:'ellipsis',fontSize:24,color:q.provider==='Claude'?C.claude:C.rose}}>{shorten(q.provider,22)} · Fenêtre {shorten(q.window,18)}</Text><Text style={{width:'100%',whiteSpace:'nowrap',overflow:'hidden',textOverflow:'ellipsis',fontSize:q.source.length>24?28:36,fontWeight:600,marginTop:7}}>{shorten(q.source,32)}</Text></Place>
 <Reset q={q} x={720} y={531} w={432}/></Base>
}
export const compositions={incision:Incision,reserve:Reserve,signal:Signal};
