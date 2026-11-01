// One bounded JSON value on stdin, one Accord PNG on stdout. No demo/Sharp imports.
import {createRenderer} from './engine.js';
import {validate} from './data.js';
const MAX_INPUT=8192, MAX_PNG=2*1024*1024;
async function main() {
 let size=0;const chunks:Buffer[]=[];
 for await(const chunk of process.stdin){size+=chunk.length;if(size>MAX_INPUT)throw Error();chunks.push(chunk);}
 const input=JSON.parse(Buffer.concat(chunks).toString('utf8'));
 const q=validate(input);
 if(!['threshold','exhausted'].includes(input.event) || (input.event==='exhausted')!==(q.used===100) || q.used<q.threshold || q.threshold===0)throw Error();
 // Unknown providers and scripts outside the bundled Latin font use the accessible text path.
 if(!['claude','codex'].includes(q.provider.toLowerCase()))throw Error();
 if([q.source,q.window].some(s=>/[^\u0020-\u024f\u2000-\u206f]/u.test(s)))throw Error();
 const render=await createRenderer({strictGlyphs:true});const {png}=await render('accord',q);
 if(png.length>MAX_PNG)throw Error();
 process.stdout.write(png);
}
main().catch(()=>{process.stderr.write('Accord render failed\n');process.exitCode=1;process.stdin.destroy();});
