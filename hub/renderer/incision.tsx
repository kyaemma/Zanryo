import React from 'react';
import type {Assets} from './assets.js';
import {describe,pct,shorten,type Quota} from './data.js';
import {Base,Light,Mark,Signature,Place,Text,Reset,Status,C,box} from './common.js';
import {ProviderIcon,ProviderName,providerIdentity} from './provider.js';
export const variants=['accord','relais','empreinte'] as const;
export type Variant=typeof variants[number];
type Props={q:Quota;a:Assets};
const line:React.CSSProperties={width:'100%',whiteSpace:'nowrap',overflow:'hidden',textOverflow:'ellipsis'};
function Remaining({q,size=244}:{q:Quota;size?:number}) {
 // Satori 0.33 changes trailing negative letter spacing in layout.
 // Zero gap preserves the approved R2 percentage position (formerly gap:12).
 const d=describe(q),n=pct(d.remaining);
 return <div style={box({flexDirection:'column'})}><div style={box({alignItems:'baseline',gap:0})}><Text style={{fontSize:n.length>3?140:n.length>2?180:size,fontWeight:600,lineHeight:1,letterSpacing:-12,color:d.color}}>{n}</Text><Text style={{fontSize:78,color:d.color}}>%</Text></div><Text style={{fontSize:34,marginLeft:8,marginTop:2}}>restant</Text></div>;
}
function SourceDetails({q}:{q:Quota}) {
 return <div style={box({width:'100%',flexDirection:'column'})}><Text style={{...line,fontSize:q.source.length>22?30:40,fontWeight:600,letterSpacing:-1}}>{shorten(q.source,36)}</Text><Text style={{...line,fontSize:28,color:C.muted,marginTop:9}}>Fenêtre · {shorten(q.window,24)}</Text></div>;
}
function Metrics({q}:{q:Quota}) {
 return <div style={box({width:'100%',flexDirection:'column'})}><Text style={{fontSize:30}}>{pct(q.used)} % utilisés</Text><Text style={{fontSize:26,color:C.muted,marginTop:8}}>Seuil · {pct(q.threshold)} % utilisés</Text></div>;
}
export function Accord({q,a}:Props) {
 return <Base><Light x={790} y={170}/><Mark a={a} x={220} y={-268} h={1160} opacity={.27}/><div style={{position:'absolute',left:680,top:0,width:520,height:640,backgroundImage:'linear-gradient(90deg, #0b0c1000 0%, #0b0c1066 100%)'}}/><Signature a={a}/>
  <Place x={48} y={140}><Status q={q} size={42}/></Place>
  <Place x={40} y={246}><Remaining q={q}/></Place>
  <div style={{position:'absolute',left:0,top:0,width:1200,height:640,backgroundImage:'radial-gradient(ellipse 230px 95px at 851px 174px, #0b0c10cc 0%, #0b0c1000 100%)'}}/>
  <Place x={796} y={143} w={372} style={{flexDirection:'row',alignItems:'center',gap:22}}><ProviderIcon a={a} id={q.provider} size={72}/><ProviderName id={q.provider} size={31}/></Place>
  <Place x={796} y={281} w={356}><SourceDetails q={q}/></Place>
  <Place x={796} y={405} w={356}><Metrics q={q}/></Place>
  <Reset q={q} y={556}/>
 </Base>;
}
export function Relais({q,a}:Props) {
 const p=providerIdentity(q.provider);
 return <Base><Light x={720} y={210}/><Mark a={a} x={290} y={-315} h={1240} opacity={.25}/><div style={{position:'absolute',left:680,top:0,width:520,height:640,backgroundImage:'linear-gradient(90deg, #0b0c1000 0%, #0b0c1066 100%)'}}/><Signature a={a}/>
  <Place x={48} y={131}><Status q={q} size={42}/></Place>
  <Place x={40} y={233}><Remaining q={q} size={206}/></Place>
  <Place x={48} y={499} w={540} style={{flexDirection:'row',alignItems:'center',gap:22}}><ProviderIcon a={a} id={q.provider} size={68}/><Text style={{...line,width:420,fontSize:35,fontWeight:600,color:p.color}}>{p.name}</Text></Place>
  <Place x={810} y={165} w={342}><Text style={{fontSize:22,letterSpacing:2,color:C.muted}}>SOURCE</Text><div style={box({flexDirection:'column',marginTop:14})}><SourceDetails q={q}/></div></Place>
  <Place x={810} y={361} w={342}><Metrics q={q}/></Place>
  <Reset q={q} x={760} y={520} w={392}/>
 </Base>;
}
export function Empreinte({q,a}:Props) {
 return <Base><Light x={820} y={250}/><Mark a={a} x={174} y={-218} h={1140} opacity={.32}/><div style={{position:'absolute',left:680,top:0,width:520,height:640,backgroundImage:'linear-gradient(90deg, #0b0c1000 0%, #0b0c1066 100%)'}}/><Signature a={a}/>
  <Place x={48} y={140}><Status q={q} size={42}/></Place>
  <Place x={40} y={246}><Remaining q={q}/></Place>
  <Place x={874} y={127}><ProviderIcon a={a} id={q.provider} size={104}/></Place>
  <Place x={770} y={252} w={360} style={{alignItems:'center'}}><ProviderName id={q.provider} size={34} center/></Place>
  <Place x={794} y={366} w={358}><SourceDetails q={q}/></Place>
  <Place x={794} y={483} w={358}><Metrics q={q}/></Place>
  <Reset q={q} y={556} w={620}/>
 </Base>;
}
export const incisionVariants={accord:Accord,relais:Relais,empreinte:Empreinte};
