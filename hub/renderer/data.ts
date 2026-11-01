export type Quota = {id:string; provider:string; source:string; window:string; used:number; threshold:number; reset:string|null};
export function validate(input:unknown): Quota {
  if (!input || typeof input !== 'object' || Array.isArray(input)) throw new Error('Fixture invalide');
  const q=input as Quota;
  for (const x of [q.used,q.threshold]) if (typeof x !== 'number' || !Number.isFinite(x) || x<0 || x>100 || Math.abs(x*10-Math.round(x*10))>1e-8) throw new Error('Pourcentage invalide (0–100, une décimale maximum)');
  if (typeof q.id!=='string' || !/^[a-z0-9][a-z0-9-]{0,47}$/.test(q.id)) throw new Error('Identifiant invalide');
  for (const s of [q.provider,q.source,q.window]) if (typeof s!=='string' || !s.trim() || s.length>240 || /[\x00-\x1f\x7f]/.test(s)) throw new Error('Texte invalide');
  if (q.reset!==null && (typeof q.reset!=='string' || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.000Z$/.test(q.reset) || !Number.isFinite(Date.parse(q.reset)) || new Date(q.reset).toISOString()!==q.reset)) throw new Error('Reset invalide : ISO UTC attendu, ou null');
  return {...q,provider:q.provider.trim(),source:q.source.trim(),window:q.window.trim()};
}
export const pct=(n:number)=>String(Math.round(n*10)/10).replace('.',',');
export function describe(q:Quota) {
  const remaining=Math.round((100-q.used)*10)/10;
  const critical=remaining<=10;
  return {remaining, color:critical?'#f0555e':remaining<=30?'#e2a53b':'#c68aac',
    severity:critical?'CRITIQUE':remaining<=30?'VIGILANCE':'SUIVI',
    event:q.used===100?'Quota épuisé':q.used>q.threshold?'Seuil franchi':q.used===q.threshold?'Seuil atteint':'Quota disponible',
    reset:q.reset?new Intl.DateTimeFormat('fr-FR',{day:'2-digit',month:'short',year:'numeric',hour:'2-digit',minute:'2-digit',timeZone:'UTC'}).format(new Date(q.reset)).replace(' à ',' · ')+' UTC':'Inconnue'};
}
export function shorten(s:string,max:number) {const a=Array.from(new Intl.Segmenter('fr',{granularity:'grapheme'}).segment(s),x=>x.segment); return a.length>max?a.slice(0,max-1).join('')+'…':s;}
