const fs = require('node:fs')
const path = require('node:path')
const requireHere = require('node:module').createRequire(path.resolve('package.json'))
const ts = requireHere('typescript')
const util = path.resolve('packages/server/src/core/internals/utils.ts')
const head = fs.readFileSync(util,'utf8')
const patch = fs.readFileSync(process.env.PATCH,'utf8').split('\n')
const lines = sign => patch.filter(l=>l.startsWith(sign)&&!l.startsWith(sign+sign)).map(l=>l.slice(1)).join('\n')
const fixed = head.replace(lines('-'),lines('+'))
const only = t=>fixed.replace(/TWith extends\s+\| string[\s\S]*?\| symbol/,'TWith extends '+t)
const probe = `import {initTRPC} from './packages/server/src'
import {z} from 'zod'
const t=initTRPC.create()
const n=z.number().brand<'Id'>()
const s=z.string().brand<'Id'>()
const takes=(v:string)=>v.toUpperCase()
const router=t.router({
 plainN:t.procedure.input(z.number()).use(o=>o.next()).query(({input})=>input+1),
 plainS:t.procedure.input(z.string()).use(o=>o.next()).query(({input})=>takes(input)),
 noMiddlewareN:t.procedure.input(n).query(({input})=>input+1),
 noMiddlewareS:t.procedure.input(s).query(({input})=>takes(input)),
 brandedN:t.procedure.input(n).use(o=>o.next()).query(({input})=>input+1),
 brandedS:t.procedure.input(s).use(o=>o.next()).query(({input})=>takes(input)),
})
`
const opts={noEmit:true,strict:true,skipLibCheck:true,target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.CommonJS,moduleResolution:ts.ModuleResolutionKind.NodeJs,esModuleInterop:true,types:['node']}
const file=path.resolve('brand-probe.ts')
console.log('TypeScript',ts.version,'Zod',requireHere('zod/package.json').version)
for(const [key,text] of Object.entries({base:process.env.BASE,head,fixed,stringOnly:only('string'),numberOnly:only('number')})){
 const host=ts.createCompilerHost(opts), read=host.readFile, exists=host.fileExists
 const sources=new Map([[file,probe],[util,text]])
 host.readFile=f=>sources.get(path.resolve(f))??read(f)
 host.fileExists=f=>sources.has(path.resolve(f))||exists(f)
 const p=ts.createProgram([file],opts,host)
 if(p.getSourceFile(util)?.text!==text)throw Error('overlay error')
 const errors=ts.getPreEmitDiagnostics(p).map(d=>{
  if(d.file?.fileName!==file) throw Error(ts.flattenDiagnosticMessageText(d.messageText,' '))
  return probe.split('\n')[d.file.getLineAndCharacterOfPosition(d.start).line].trim().split(':')[0]+' TS'+d.code
 })
 console.log(key,JSON.stringify(errors))
}
