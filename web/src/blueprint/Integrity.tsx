import {useState} from 'react'
import type {FormEvent} from 'react'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import {integrityAction} from './client'
import type {IntegrityCommand, IntegrityView,ControlRisk} from './client'

type Copy=Record<string,string>
const time=(seconds:number)=>new Date(seconds*1000).toISOString().slice(0,19).replace('T',' ')
function History({risk:r,t}:{risk:ControlRisk;t:Copy}){
 const o=r.obligation
 const note=(x:ControlRisk['executions'][number])=><p key={x.stamp.revision}>
   #{x.stamp.revision} · {x.evidence} · {time(x.stamp.at)} · {x.stamp.subject}
 </p>
 return <details>
  <summary>{t.irHistory}</summary>
  <p>{o.region} · {o.business} · {o.source} · {o.evidence}</p>
  <p>{time(o.from)} — {time(o.until)} · {t.ircycle} {o.cycle}</p>
  <p>{t.irposition} {o.position} · {r.registered.subject}</p>
  <p>{o.impact} × {o.likelihood} = {o.impact*o.likelihood}</p>
  {r.assessments.map(x=><div key={x.record.stamp.revision}>
    {t.irapplicable} · {x.applicable==null?t.irunknown:x.applicable?t.iryes:t.irno} · {t.irappetite} {x.appetite}
    {note(x.record)}
  </div>)}
  {r.decisions.map(x=><div key={x.record.stamp.revision}>
    {t['ir'+x.treatment]} · {t.irresidual} {x.residual} · {t.iruntil} {time(x.until)} {note(x.record)}
  </div>)}
  {r.executions.map(note)}
  {r.audits.map(a=><blockquote key={a.result.record.stamp.revision}>
    {t.irPopulation} {a.population.join(', ')} · {t.irselected} #{a.selected} · {a.result.passed?t.iryes:t.irno}
    {note(a.result.record)}
    {a.repairs.map(note)}
    {a.retests.map(x=><div key={x.record.stamp.revision}>{t.irretest} · {x.passed?t.iryes:t.irno} {note(x.record)}</div>)}
  </blockquote>)}
  {r.closures.map(note)}
 </details>
}

function Entry({v,t,submit}:{v:IntegrityView;t:Copy;submit:(event:FormEvent<HTMLFormElement>)=>void}){
 const maker=v.roles.includes('handle'), officer=v.roles.includes('approve'), reviewer=v.roles.includes('review')
 const actions=[...(maker?['register','execute','repair']:[]),...(officer?['assess','close']:[]),
    ...(maker||officer?['respond']:[]),...(reviewer?['sample','retest']:[]),...(v.intake.length?['submit']:[])]
 const [kind,set]=useState(actions[0])
 const [key,choose]=useState(v.risks[0]?.risk.obligation.key)
 const risk=v.risks.find(r=>r.risk.obligation.key===key)?.risk
 const field=(name:string,type='text',min=0,max=Number.MAX_SAFE_INTEGER)=><label key={name}>{t['ir'+name]}
    <input name={name} type={type} min={type==='number'?min:undefined} max={type==='number'?max:undefined} maxLength={name==='key'?48:200} required/>
 </label>
 const options=(name:string,values:string[])=><label>{t['ir'+name]}<select name={name} required defaultValue="">
    <option value="" disabled>—</option>
    {values.map(x=><option key={x} value={x}>{t['ir'+x]}</option>)}
 </select></label>
 if(!kind)return null
 return <form onSubmit={submit} autoComplete="off">
   <label>{t.irActions}<select name="kind" value={kind} onChange={e=>set(e.target.value)}>
    {actions.map(k=><option key={k} value={k}>{t['ir'+k]}</option>)}
   </select></label>
   <div className="bp-fields" key={kind}>
     {kind==='register'?<>
       {['key','region','business','source','position','control'].map(n=>field(n))}
       {field('from','datetime-local')}{field('until','datetime-local')}{field('cycle','number',1)}
       {field('impact','number',1,5)}{field('likelihood','number',1,5)}
     </>:kind==='submit'?<>
       {options('category',v.intake)}{field('handler')}
     </>:<label>{t.irkey}<select name="key" value={key} required onChange={e=>choose(e.target.value)}>
       {v.risks.map(({risk:r})=><option key={r.obligation.key}>{r.obligation.key}</option>)}
     </select></label>}
     {kind==='assess'&&<>{options('applicable',['unknown','yes','no'])}{field('appetite','number',0,25)}</>}
     {kind==='respond'&&<>
       {options('treatment',[...(maker?['avoid','reduce','transfer']:[]),...(officer?['accept']:[])])}
       {field('residual','number',0,25)}{field('until','datetime-local')}
     </>}
     {kind==='sample'&&<label>{t.irselected}<select name="selected" required>
       {risk?.executions.map(x=><option key={x.stamp.revision} value={x.stamp.revision}>#{x.stamp.revision} {x.evidence}</option>)}
     </select></label>}
     {(kind==='sample'||kind==='retest')&&options('passed',['no','yes'])}
     <label>{t.irEvidence}<textarea name="evidence" maxLength={200} required/></label>
   </div>
   <button className="primary-button">{t.irSave}</button>
 </form>
}

export function Integrity(props:YearProps){
 const {t}=props
 const {view:v,toolbar,disabled,commit}=useAnnual(props,(c,y)=>c.integrity(y),(c,k,b:IntegrityCommand)=>c.commitIntegrity(k,b))
 const submit=(e:FormEvent<HTMLFormElement>)=>{
   e.preventDefault()
   if(v&&!disabled)commit({year:v.year,expectedRevision:v.revision,edition:v.edition,action:integrityAction(new FormData(e.currentTarget))})
 }
 return <main className="shell blueprint bp-plan bp-desk">
   <div className="bp-title"><h1>{t.integrity}</h1><a href="?">{t.companies}</a></div>
   {toolbar}<p>{t.irNotice}</p>
   {v&&<div key={v.year+'-'+v.revision} className="bp-grid">
      <fieldset disabled={disabled} className="wf-work">
        <Entry t={t} v={v} submit={submit}/>
        {!!v.inbox.length&&<h2>{t.irInbox}</h2>}
        {v.inbox.map(c=><details key={c.submission.stamp.revision}>
          <summary>#{c.submission.stamp.revision} · {t['ir'+c.category]}</summary>
          <p>{c.submission.stamp.subject} · {c.submission.evidence}</p>
          {c.finding?<p>{c.finding.risk} · {c.finding.record.evidence}</p>:v.roles.includes('review')&&
            <form onSubmit={submit} autoComplete="off">
              <input type="hidden" name="kind" value="resolve"/><input type="hidden" name="submission" value={c.submission.stamp.revision}/>
              <input type="hidden" name="category" value={c.category}/>
              <label>{t.irkey}<select name="key" required>{v.risks.filter(r=>r.state==='closed').map(r=>
                <option key={r.risk.obligation.key}>{r.risk.obligation.key}</option>)}</select></label>
              <label>{t.irEvidence}<input name="evidence" maxLength={200} required/></label>
              <button>{t.irresolve}</button>
            </form>}
        </details>)}
      </fieldset>
      <aside>
        <h2>{t.irRisk} · {v.risks.length}</h2>
        {v.risks.map(({risk,state})=><article className="bp-job" key={risk.obligation.key}>
          <strong>{risk.obligation.key} · {t['ir'+state]}</strong>
          <p>{risk.obligation.control} · {risk.obligation.position}</p>
          <History risk={risk} t={t}/>
        </article>)}
      </aside>
   </div>}
 </main>
}
