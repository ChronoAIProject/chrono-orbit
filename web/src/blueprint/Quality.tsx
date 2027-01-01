import {useEffect,useRef,useState} from 'react'
import type {ReactNode} from 'react'
import {readCompany} from '../companies'
import {profileChange,profileHistory} from '../employeeProfile'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import {qualityInput} from './client'
import type {QualityCommand, QualityRun} from './client'

const date=(s:number)=>new Date(1000*s).toISOString()
export function Quality(props:YearProps){
 const {t,subject,org}=props
 const {view:v,toolbar,disabled,commit}=useAnnual(props,(c,y)=>c.quality(y),(c,k,b:QualityCommand)=>c.commitQuality(k,b))
 const [msg,tell]=useState('')
 const [busy,lock]=useState(false)
 const controller=useRef<AbortController|undefined>(undefined)
 useEffect(()=>()=>controller.current?.abort(),[])
 const can=(s:string)=>v?.roles.includes(s)
 const submit=(action:QualityCommand['action'])=>{
   if(v&&!disabled){tell('');commit({year:v.year,edition:v.edition,expectedRevision:v.revision,action})}
 }
 async function restore(r:QualityRun){
   if(!v||busy||disabled)return
   controller.current=new AbortController()
   const signal=controller.current.signal
   const {agent,workspace,baseline,candidate}=r.plan.target
   lock(true)
   try{
     const company=await readCompany(subject,org,signal)
     if(company.issuer!==v.issuer)throw Error()
     const employee={...company,workspaceId:workspace,agentId:agent}
     const h=await profileHistory(employee,signal)
     if(h.revision!==r.pin.revision||h.receipts.at(-1)?.version!==candidate||h.receipts[baseline-1]?.digest!==r.pin.baselineDigest||h.receipts[candidate-1]?.digest!==r.pin.candidateDigest)throw Error()
     await profileChange(employee,{issuer:v.issuer,subject,expectedRevision:h.revision,requestId:crypto.randomUUID(),change:{kind:'restore',version:baseline}},true,signal)
     if(!signal.aborted)submit({kind:'confirmRestore',id:r.id})
   }catch{tell(t.quality_pending+' '+t.qaconfirmRestore)}
   finally{lock(false)}
 }
 const field=(name:string,num=false,optional=false)=><label key={name}>{t['qa'+name]}<input type={num?'number':'text'} min={name==='actual'?0:1} required={!optional} name={name}/></label>
 const form=(kind:string,id:number,body:ReactNode)=><form autoComplete="off" onSubmit={e=>{
   e.preventDefault()
   try{submit(qualityInput(new FormData(e.currentTarget),id))}catch{tell(t.quality_pending)}
  }}><input type="hidden" name="kind" value={kind}/><div className="bp-fields">{body}</div><button>{t['qa'+kind]}</button></form>
 return <main className="shell blueprint bp-plan bp-desk">
   <div className="bp-title"><h1>{t.quality}</h1><a href="?">{t.companies}</a></div>
   <fieldset disabled={busy}>{toolbar}</fieldset><p>{t.qanotice}</p>{msg&&<p role="alert">{msg}</p>}
   {v&&<div key={v.year+'-'+v.revision} className="bp-grid">
    <fieldset className="wf-work" disabled={disabled||busy}>
     {can('handle')&&form('freeze',0,<>{['workspace','agent','risk'].map(k=>field(k))}{['baseline','candidate','minAccuracy','maxMs','budget'].map(k=>field(k,true))}</>)}
     {v.runs.map(r=><article key={r.id}>
       <h2>#{r.id} · {r.plan.risk} · {t['qa'+(r.stop??(r.evaluated?'trial':'pending'))]}</h2>
       {!r.evaluated&&can('review')&&r.owner!==subject&&form('evaluate',r.id,<label>{t.qarows}<textarea name="rows" rows={6} required placeholder={'[{"baseline":{"id":1,"output":202,"cost":2,"ms":30},"candidate":{"id":1,"output":202,"cost":1,"ms":20}}, …]'}/></label>)}
       {r.evaluated&&!r.stop&&can('approve')&&form('reserve',r.id,<>{field('task')}{field('parent',false,true)}{field('amount',true)}</>)}
       {r.charges.map(c=><p key={c.task}>{c.parent} → {c.task} · {c.actual??t.qaunknown} / {c.reserved}</p>)}
       {r.charges.some(c=>c.actual==null)&&can('review')&&form('measure',r.id,<>{field('task')}{field('actual',true,true)}</>)}
       {r.stop&&!r.rollback&&can('handle')&&<>
        <button onClick={()=>void restore(r)}>{t.qarestore} v{r.plan.target.baseline}</button>
        <button onClick={()=>submit({kind:'confirmRestore',id:r.id})}>{t.qaconfirmRestore}</button></>}
       {r.confirmed&&<p>{t.qarestored} · r{r.rollback} · {date(r.confirmed)}</p>}
     </article>)}
    </fieldset>
    <aside>{v.runs.map(r=><article key={r.id}>
      <h2>#{r.id} · {r.revision} · v{r.plan.target.baseline} → v{r.plan.target.candidate}</h2>
      <p>{r.plan.target.workspace} · {r.plan.target.agent}</p>
      <p>{r.plan.minAccuracy}% · {r.plan.maxMs} ms · {t.qabudget} {r.plan.budget}</p>
      <p>{r.owner} · {date(r.frozen)}</p>
      {r.evaluated&&<><p>{r.reviewer} · {date(r.evaluated)}</p><p>{t.qastats}</p>
        {[r.before,r.after].map((stats,n)=><section key={n}><h3>{n?t.qacandidate:t.qabaseline}</h3>
        {stats.map(s=><p key={s.class}>{t['qa'+s.class]} · {s.count} · {100*s.correct/s.count}% · {100*s.refused/s.count}% · {s.critical} · {s.totalMs/s.count} · {s.cost??t.qaunknown}</p>)}</section>)}</>}
      <details><summary>{t.qasamples}</summary>{r.samples.map((s,i)=><p key={s.id}>{s.id} · {t['qa'+s.class]} · {s.operand} → {s.expected??'∅'} {r.rows[i]&&<code>{JSON.stringify(r.rows[i])}</code>}</p>)}</details>
    </article>)}</aside>
   </div>}
 </main>
}
