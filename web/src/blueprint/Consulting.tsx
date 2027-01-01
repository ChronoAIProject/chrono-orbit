import type {ReactNode} from 'react'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import {consultingInput} from './client'
import type {ConsultingCommand} from './client'

type Step=ConsultingCommand['action']['kind']
const stamp=(s:number)=>new Date(s*1000).toLocaleString()

export function Consulting(props:YearProps){
  const {subject,t}=props
  const {view:v,disabled,commit,toolbar}=useAnnual(props,(c,y)=>c.consulting(y),(c,k,b:ConsultingCommand)=>c.commitConsulting(k,b))
  const field=(name:string,type='text')=><label>{t['cs'+name]}
    <input type={type} name={name} required={type!=='checkbox'} min={type==='number'?1:undefined} spellCheck={false}/>
  </label>
  const pick=(name:string,options:string[])=><label>{t['cs'+name]}
    <select name={name} required defaultValue=""><option value="" disabled>—</option>
      {options.map(k=><option key={k} value={k}>{t['cs'+k]}</option>)}
    </select>
  </label>
  const form=(kind:Step,order:number,fields?:ReactNode,ref='')=><form autoComplete="off" onSubmit={e=>{
    e.preventDefault()
    if(!v||disabled)return
    const data=new FormData(e.currentTarget)
    commit({year:v.year,edition:v.edition,expectedRevision:v.revision,order:order||Number(data.get('order')),action:consultingInput(data,kind,ref)})
  }}>
    {fields&&<div className="bp-fields">{fields}</div>}
    <button disabled={disabled}>{t['cs'+kind]}</button>
  </form>
  return <main className="shell blueprint bp-plan bp-desk">
    <div className="bp-title"><h1>{t.consulting}</h1><a href="?">{t.companies}</a></div>
    {toolbar}
    <p>{t.csintro}</p>
    {v&&<div className="bp-grid" key={v.year+'-'+v.revision}>
      <aside>
        {v.roles.includes('approve')&&<details>
          <summary>{t.csopen}</summary>
          {form('open',0,<>{field('order','number')}{field('instance')}{field('advisor')}{field('nda')}
            {pick('plan',['milestone','hourly'])}{field('keepUntil','datetime-local')}
            {pick('exception',['none','legalHold','buyerConsent'])}</>)}
        </details>}
        <h2>{t.csmethod}</h2>
        {v.methods.map(k=><p key={k}>{t['cs'+k]}</p>)}
      </aside>
      <fieldset className="wf-work" disabled={disabled}>
        {!v.projects.length&&<p>{t.csempty}</p>}
        {v.projects.map(p=>{
          const partner=p.partner===subject&&v.roles.includes('approve')
          const advisor=p.advisor===subject&&v.roles.includes('handle')
          return <article className="bp-job" key={p.order}>
            <h2>{p.customer} · #{p.order} · {t['cs'+p.plan]}</h2>
            <p>{t.csinstance} {p.instance} · {t.csadvisor} {p.advisor}</p>
            <p>{t.csceiling} {p.ceiling} {p.currency} {p.rate!=null&&<>· {t.csrate} {p.rate} · {t.csapproved} {p.approved}</>}</p>
            <p>{p.nda&&<>{t.csnda} {p.nda} · </>}{t.cskeepUntil} {stamp(p.keepUntil)} · {t['cs'+p.exception]}</p>
            {p.notes.map((n,i)=><blockquote key={i}>{n.fact}<p>{t.csattachment} {n.attachment}</p>
              <p>{t.csconversation} {n.conversation}</p><small>{stamp(n.at)} · {n.author}</small></blockquote>)}
            {p.transfers.map((r,i)=><p key={i}>{r.from} → {r.to} · {stamp(r.at)} {r.handover}</p>)}
            {p.hours.map(h=><div key={h.reference}>
              <p>{h.reference} · {h.sku} · {stamp(h.start)} → {stamp(h.end)} · {h.minor} {p.currency} {h.extra&&t.csextra}</p>
              {h.approvedBy?<p>{t.csapproved} · {h.approvedBy} {h.overtimeApproval}</p>:partner&&form('approveTime',p.order,h.extra&&field('overtimeApproval'),h.reference)}
            </div>)}
            {p.proof?<><strong>{t.cscleared} {p.proof.minor} {p.currency}</strong>
              <p>{t.csinvoice} #{p.proof.invoice} · {t.csreceivable} #{p.proof.receivable} · {stamp(p.proof.at)}</p>
              {partner&&!p.disposed&&p.exception!=='legalHold'&&form('dispose',p.order)}
              {p.disposed&&<p>{t.csdisposed}</p>}</>:<>
              {advisor&&<details><summary>{t.csnote}</summary>{form('note',p.order,<>{field('fact')}{field('attachment')}{field('conversation')}</>)}</details>}
              {advisor&&p.rate!=null&&<details><summary>{t.cslog}</summary>{form('log',p.order,<>{field('reference')}{field('sku')}
                {field('start','datetime-local')}{field('end','datetime-local')}{field('extra','checkbox')}</>)}</details>}
              {partner&&<><details><summary>{t.cstransfer}</summary>{form('transfer',p.order,<>{field('advisor')}{field('handover')}</>)}</details>
                {form('close',p.order,pick('method',['interviewGuide','rootCause','peerReview']))}</>}
            </>}
          </article>
        })}
      </fieldset>
    </div>}
  </main>
}
