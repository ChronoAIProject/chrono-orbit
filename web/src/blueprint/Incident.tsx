import type {ReactNode} from 'react'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import {incidentInput} from './client'
import type {IncidentCommand} from './client'
const stamp=(n:number)=>new Date(1000*n).toISOString().slice(0,19).replace('T',' ')
export function Incident(props:YearProps){
 const {t,subject}=props
 const {view:v,toolbar,disabled,commit}=useAnnual(props,(c,y)=>c.incident(y),(c,k,b:IncidentCommand)=>c.commitIncident(k,b))
 const can=(r:string)=>v?.roles.includes(r)
 const field=(s:string)=><label>{t['in'+s]}<input required type={s==='due'?'datetime-local':'text'} name={s}/></label>
 const result=<><select name="result" aria-label={t.inhealth}><option value="no">{t.infail}</option><option value="yes">{t.inpass}</option></select>{field('evidence')}</>
 const form=(kind:string,key:string,body?:ReactNode,owner='')=><form autoComplete="off" onSubmit={e=>{
   e.preventDefault()
   if(v&&!disabled)commit({year:v.year,edition:v.edition,expectedRevision:v.revision,action:incidentInput(new FormData(e.currentTarget),key,owner)})
  }}><input type="hidden" name="kind" value={kind}/><div className="bp-fields">{body}</div><button>{t['in'+kind]}</button></form>
 return <main className="shell blueprint bp-plan bp-desk">
  <div className="bp-title"><h1>{t.incident}</h1><a href="?">{t.companies}</a></div>
  {toolbar}<p>{t.inabout}</p>
  {v&&<div key={v.year+'-'+v.revision} className="bp-grid">
   <fieldset disabled={disabled} className="wf-work">
    {can('handle')&&form('signal','',<>
     {field('key')}{field('customers')}{field('effects')}{field('evidence')}
     <label>{t.inimpact}<select name="impact">{['outage','misdirection','misuse'].map(s=><option value={s} key={s}>{t['in'+s]}</option>)}</select></label>
     <label>{t.inlevel}<select name="level">{[1,2,3].map(n=><option key={n} value={n}>P{n} · {n*15} min</option>)}</select></label>
    </>)}
    {v.cases.filter(r=>!r.closed).map(r=><article key={r.key}>
     <h2>{r.key} · {t['in'+r.impact]}</h2>
     {can('handle')&&r.commander===subject&&<>
      {form('offer',r.key,field('successor'))}
      {!r.escalated&&form('escalate',r.key,field('evidence'))}
      {form('health',r.key,result)}{form('reconcile',r.key)}
     </>}
     {can('handle')&&r.offer===subject&&form('take',r.key)}
     {can('approve')&&r.commander!==subject&&r.escalated&&!r.notice&&form('authorize',r.key,field('notice'))}
     {can('review')&&r.commander!==subject&&r.healthy&&r.notice&&r.lines.every(l=>l.resolved)&&(r.followUp?
      form('rehearse',r.key,result):form('reviewCase',r.key,<>{field('factors')}{field('task')}{field('due')}</>,r.commander))}
    </article>)}
   </fieldset>
   <aside>{v.cases.map(r=><article key={r.key}>
    <h2>{r.key} · P{r.level} · {r.closed?t.inclosed:t['in'+r.impact]}</h2>
    <p>{t.incommander} · {r.commander}{r.offer&&' → '+r.offer}</p>
    <p>{t.inlevel} · {stamp(r.due)} · {r.customers.join(', ')}</p>
    <p>{t.innotice} · {r.notice??t.inpending}</p>
    {r.lines.map(l=><p key={l.key}>{l.key} · {l.owner} · {l.resolved?t.inmatched:t.inpending} {l.reference}</p>)}
    {r.followUp&&<p>{r.followUp.task} · {r.followUp.factors} · {r.followUp.owner} · {stamp(r.followUp.due)}</p>}
    <ol>{r.timeline.map((e,i)=><li key={i}>{stamp(e.at)} · {e.who} · {t['in'+e.action]} · {e.note} {e.onTime===null?'':e.onTime?t.inontime:t.inlate}</li>)}</ol>
   </article>)}</aside>
  </div>}
 </main>
}
