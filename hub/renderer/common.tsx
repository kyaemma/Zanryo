import React from 'react';
import type {Assets} from './assets.js';
import {describe,shorten,type Quota} from './data.js';
export const W=1200,H=640;
export const C={bg:'#0b0c10',surface:'#191a21',text:'#f2eff3',muted:'#b9b6c0',line:'#3f404c',rose:'#c68aac',claude:'#d97757'};
export const box=(style:React.CSSProperties={}):React.CSSProperties=>({display:'flex',...style});
export function Text({children,style={}}:{children:React.ReactNode;style?:React.CSSProperties}) {return <div style={box({fontSize:26,lineHeight:1.25,...style})}>{React.Children.toArray(children).every(c=>typeof c==='string'||typeof c==='number')?React.Children.toArray(children).join(''):children}</div>}
export function Place({x,y,w,children,style={}}:{x:number;y:number;w?:number;children:React.ReactNode;style?:React.CSSProperties}) {return <div style={box({position:'absolute',left:x,top:y,...(w===undefined?{}:{width:w}),flexDirection:'column',...style})}>{children}</div>}
export function Mark({a,x,y,h,opacity=.2}:{a:Assets;x:number;y:number;h:number;opacity?:number}) {return <img src={a.mark} width={h*a.markRatio} height={h} style={{position:'absolute',left:x,top:y,opacity,flexShrink:0}}/>}
export function Signature({a,x=48,y=38,w=210}:{a:Assets;x?:number;y?:number;w?:number}) {return <Place x={x} y={y}><img src={a.wordmark} width={w} height={w/a.wordRatio}/></Place>}
export function Base({children}:{children:React.ReactNode}) {return <div style={box({position:'relative',width:W,height:H,overflow:'hidden',background:C.bg,color:C.text,fontFamily:'Inter'})}>{children}</div>}
export function Light({x=760,y=220}:{x?:number;y?:number}) {return <div style={{position:'absolute',width:1200,height:640,backgroundImage:`radial-gradient(ellipse 650px 450px at ${x}px ${y}px, #c68aac25 0%, #c68aac00 78%), radial-gradient(ellipse 600px 400px at 200px 640px, #7c5cb01c 0%, #7c5cb000 80%)`}}/>}
const singleLine:React.CSSProperties={width:'100%',whiteSpace:'nowrap',overflow:'hidden',textOverflow:'ellipsis'};
export function Source({q,size=40,center=false}:{q:Quota;size?:number;center?:boolean}) {return <div style={box({width:'100%',flexDirection:'column',alignItems:center?'center':'flex-start',gap:6})}><Text style={{...singleLine,color:q.provider==='Claude'?C.claude:C.rose,fontSize:23,letterSpacing:2}}>{shorten(q.provider.toUpperCase(),24)}</Text><Text style={{...singleLine,fontSize:q.source.length>22?28:size,fontWeight:600,letterSpacing:-1}}>{shorten(q.source,30)}</Text><Text style={{...singleLine,color:C.muted,marginTop:5}}>Fenêtre · {shorten(q.window,22)}</Text></div>}
export function Reset({q,x=48,y=554,w=1104}:{q:Quota;x?:number;y?:number;w?:number}) {const d=describe(q);return <Place x={x} y={y} w={w}><Text style={{fontSize:22,color:C.muted}}>{q.reset?'Réinitialisation prévue':'Réinitialisation'}</Text><Text style={{fontSize:26,marginTop:4}}>{d.reset}</Text></Place>}
export function Status({q,size=36}:{q:Quota;size?:number}) {const d=describe(q);return <div style={box({flexDirection:'column',gap:8})}><Text style={{fontSize:21,letterSpacing:2,color:d.color}}>{d.severity}</Text><Text style={{fontSize:size,fontWeight:600,letterSpacing:-1}}>{d.event}</Text></div>}
