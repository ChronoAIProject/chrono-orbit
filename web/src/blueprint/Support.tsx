import { useEffect, useRef, useState } from 'react'
import { Clock3, ShieldCheck, MessagesSquare, Plus } from 'lucide-react'
import { blueprintClient, supportAction } from './client'
import type { AvailableBuild, Change, CustomerThread, Workspace } from './client'

type Copy = Record<string,string>
type Props = {
  data:Workspace; locked:boolean; t:Copy
  write:(c:Change)=>void; report:(e:unknown)=>void
}
const stamp = (at:number) => new Date(at*1000).toISOString().slice(0,19).replace('T',' ') + ' UTC'
const hhmm = (n:number) => [Math.floor(n/60),n%60].map(v=>String(v).padStart(2,'0')).join(':')
const code = {pattern:'[a-z][a-z0-9_]{0,47}',maxLength:48}

export function CustomerSupport({subject,org,hosted,t}:{subject:string; org:string; hosted:boolean; t:Copy}) {
  const request=useRef<AbortController | null>(null)
  const [build,setBuild]=useState<AvailableBuild>()
  const [threads,setThreads]=useState<CustomerThread[]>()
  const [status,setStatus]=useState('')
  useEffect(()=>()=>request.current?.abort(),[])
  function clear() {
    request.current?.abort()
    setBuild(undefined)
    setThreads(undefined)
    setStatus('')
  }
  async function load(order:number,version=false) {
    clear()
    const controller=new AbortController()
    request.current=controller
    setStatus(t.loading)
    try {
      const client=blueprintClient(subject,org,controller.signal,fetch,hosted)
      if(version) {
        const result=await client.software(order)
        if(!controller.signal.aborted) {setBuild(result);setStatus('')}
        return
      }
      const result=await client.customer(order)
      if(controller.signal.aborted) return
      setThreads(result)
      setStatus(result.length ? '' : t.csEmpty)
    } catch {
      if(!controller.signal.aborted) setStatus(t.csRestricted)
    }
  }
  return <main className="shell blueprint">
    <h1>{t.csCustomer}</h1><p>{t.csReaderHint}</p>
    <div className="bp-grid bp-records">
      <form onSubmit={e=>{e.preventDefault();void load(Number(new FormData(e.currentTarget).get('order')),(e.nativeEvent as SubmitEvent).submitter?.getAttribute('value')==='software')}}>
        <label>{t.csOrder}<input type="number" name="order" min="1" onChange={clear} required/></label>
        <div className="bp-toolbar"><button type="submit">{t.lookup}</button>
        <button type="submit" value="software">{t.swAccess}</button></div>
      </form>
      <div><p role="status">{status}</p>
        {build && <div className="bp-job"><b>#{build.order} · {build.entitled?build.sku:t.swClosed}</b>
          {build.release ? <><span>{t.swBuild} #{build.release}</span><code>{build.candidate}</code></> : <span>{t.swNoBuild}</span>}
        </div>}
        {threads?.map(row=><section key={row.incident}>
          <h3>{row.incident} · {row.resolved?t.csDone:t.csActive}</h3>
          {row.messages.map((m,i)=><div className="cs-note" key={i}>
            <b>{m.reply?t.csAgent:t.csBuyer} · {t['cs_'+m.channel]}</b>
            <small>{stamp(m.at)}</small><p>{m.text}</p>
          </div>)}
        </section>)}
      </div>
    </div>
  </main>
}

function Message({t}:{t:Copy}) {
  return <>
    <label>{t.csChannel}<select name="channel">{['email','phone','chat'].map(v=><option key={v} value={v}>{t['cs_'+v]}</option>)}</select></label>
    <label>{t.csReference}<input name="reference" maxLength={200} required/></label>
    <label>{t.csMessage}<textarea name="text" rows={3} required/></label>
  </>
}
function Opening({data,t}:Pick<Props,'data'|'t'>) {
  return <>
    <label>{t.csOrder}<select name="order" required>
      {data.sales.orders.map(o=><option key={o.revision} value={o.revision}>#{o.revision} · {data.sales.quotes.find(q=>q.revision===o.quote)?.terms.customer}</option>)}
    </select></label>
    <label>{t.csIncident}<input name="incident" required {...code}/></label>
    <label>{t.csPriority}<select name="priority"><option value="normal">{t.cs_normal}</option><option value="urgent">{t.cs_urgent}</option></select></label>
    <Message t={t}/>
    <fieldset><legend>{t.csCalendar}</legend>
      <p>{t.csRule}</p>
      <div className="cs-pair">
        <label>{t.csFrom}<input type="time" name="open" defaultValue="09:00" required/></label>
        <label>{t.csTo}<input type="time" name="close" defaultValue="17:00" required/></label>
        <label>{t.csFirst}<input type="number" name="first" min={1} max={43200} defaultValue={60} required/></label>
        <label>{t.csSolve}<input type="number" name="solve" min={1} max={43200} defaultValue={240} required/></label>
      </div>
      <label>{t.csHolidays}<input name="holidays" placeholder="2027-01-01, 2027-05-01"/></label>
      <label>{t.csDuty}<input name="duty" placeholder="2027-01-03"/></label>
    </fieldset>
  </>
}

type Round = Workspace['support']['cases'][number]['rounds'][number]
function History({round:r, t, data}:{round:Round; t:Copy; data:Workspace}){
  const refund=data.support.refunds.find(x=>x.round===r.revision)
  return <>
    <div className="cs-pair">
      <div><small>{t.csFirstDue}</small><b>{stamp(r.firstDue)}</b><small>{r.first ? stamp(r.first):t.csNoReply}</small></div>
      <div><small>{r.waiting?t.csPaused:t.csSolveDue}</small><b>{stamp(r.waiting??r.solveDue)}</b><small>{r.confirmation?stamp(r.confirmation.at):t.csNoProof}</small></div>
    </div>
    {r.escalations.map(e=><p className="cs-warn" key={String(e.first)}>{e.first?t.csFirstDue:t.csSolveDue} · {t.csLate} {stamp(e.at)} · {e.owner}</p>)}
    {data.software.releases.filter(x=>x.plan.feedback===r.revision).map(x=>
      <p key={x.opened.revision}>{t.software} #{x.opened.revision} · {t['sw_'+x.phase]} · {x.plan.sku} · {x.check?.report.ticket??t.csNoWork}</p>)}
    {r.runs.map(id=>{
      const run=data.workflows.runs.find(x=>x.id===id)
      return <p key={id}>{t.csInvestigation} <code>{id}</code> {run?.reports.map(p=>p.ticket+' · '+p.state).join(', ')||t.csNoWork}</p>
    })}
    {r.remedies.map((m,i)=><p key={i}>{t['cs_'+m.cause]} · {m.ticket}</p>)}
    {r.related && <p>{t.csRelated} #{r.related}</p>}
    {r.proposal && <p>{t.csProposal} <code>{r.proposal}</code></p>}
    {r.lesson && <p>{t.csLearned} · {r.lesson.trial} · #{r.lesson.assessment} · {r.lesson.owner} · {r.lesson.reviewer}</p>}
    {r.claim && !refund && <p>{t.csRestricted}</p>}
    {r.claim && refund && <p>{t.csRefund} #{r.claim} · {refund?.paid?t.csPaid:t.csUnpaid}
      {refund?.approved && ' · '+t.csApproved}{refund?.confirmed && ' · '+t.csConfirmed}
      {refund?.posted && ' · '+t.csPosted}{refund?.reversed && ' · '+t.csReversed}{refund?.synthetic && ' · '+t.csSynthetic}</p>}
    {r.contacts.slice().reverse().map(m=><div key={m.revision} className="cs-note">
      <b>{m.reply?t.csAgent:t.csBuyer} · {t['cs_'+m.contact.channel]}</b>
      <small>r{m.revision} · {stamp(m.at)} · {m.contact.reference}{m.wait?' · '+t.csWait:''}</small><p>{m.contact.text}</p>
    </div>)}
  </>
}

export function Support({data,t,locked,write,report}:Props) {
  const {cases,knowledge}=data.support
  const [selected,select]=useState<number>()
  const [adding,setAdding]=useState<number>()
  const row=adding===cases.length?undefined:cases.find(c=>c.rounds[0].revision===selected)??cases.at(-1)
  const r=row?.rounds.at(-1)
  const [action,change]=useState('receive')
  const last=r?.remedies.at(-1)
  const current=last && r?.contacts.at(-1)?.revision===last.contactRevision
  const actions=r ? [
    ...(r.confirmation ? ['reopen'] : ['receive','reply',...(!r.waiting?['investigate','repair',...(current?['confirm']:[])]:[])]),
    ...(!r.claim?['refund']:[]), ...(r.proposal && !r.lesson && r.confirmation?['learn']:[]),
  ] : ['open']
  const kind=actions.includes(action)?action:actions[0]
  return <div className="cs-support">
    <div className="bp-toolbar">
      <h2><MessagesSquare size={18}/> {t.support}</h2>
      {cases.length>0 && <select aria-label={t.csSelect} value={row?.rounds[0].revision??0}
        onChange={e=>{setAdding(e.target.value==='0'?cases.length:undefined);select(Number(e.target.value));change('receive')}}>
        <option value={0}>{t.cs_open}</option>
        {cases.map(c=><option key={c.rounds[0].revision} value={c.rounds[0].revision}>#{c.order} · {c.incident} · {c.rounds.at(-1)?.confirmation?t.csDone:t.csActive}</option>)}
      </select>}
      {row && <button onClick={()=>{setAdding(cases.length);change('open')}}><Plus size={15}/>{t.cs_open}</button>}
    </div>
    {!data.sales.orders.length?<p>{t.csNeedOrder}</p>:<div className="bp-grid">
      <article>
        {row && r ? <>
          <h3>{r.confirmation?<ShieldCheck size={18}/>:<Clock3 size={18}/>} {row.incident} · {t['cs_'+row.priority]} · {r.confirmation?t.csDone:r.waiting?t.csWaiting:t.csActive}</h3>
          <p>{t.csOrder} #{row.order} · {t.csRound} {row.rounds.length} · {stamp(r.opened)}</p>
          <History round={r} data={data} t={t}/>
          <details><summary>{t.csCalendar}</summary>
            <p>{hhmm(row.calendar.open)}–{hhmm(row.calendar.close)} UTC · {row.calendar.first} / {row.calendar.solve} min</p>
            <p>{t.csHolidays} {row.calendar.holidays.join(', ')||'—'} · {t.csDuty} {row.calendar.duty.join(', ')||'—'}</p>
            <code>{row.owner}</code></details>
          {row.rounds.slice(0,-1).reverse().map((prior,i)=><details key={prior.revision}>
            <summary>{t.csRound} {row.rounds.length-i-1} · {stamp(prior.opened)}</summary>
            <History round={prior} data={data} t={t}/>
          </details>)}
        </>:<><h3>{t.cs_open}</h3><p>{t.csOpenHint}</p></>}
        {!!knowledge.length && <section><h3>{t.csKnowledge}</h3>{knowledge.map(k=><p key={k}>{t['cs_tip_'+k]}</p>)}</section>}
      </article>
      <form key={String(r?.revision)+'-'+kind+'-'+data.revision} onSubmit={e=>{
        e.preventDefault()
        const f=new FormData(e.currentTarget)
        try {
          write({kind:'support',order:row?.order??Number(f.get('order')),incident:row?.incident??String(f.get('incident')),action:supportAction(f)})
          if(!row)select(undefined)
        } catch(error){report(error)}
      }}>
        <fieldset disabled={locked}>
          {row?<label>{t.csAction}<select name="kind" value={kind} onChange={e=>change(e.target.value)}>
            {actions.map(a=><option key={a} value={a}>{t['cs_'+a]}</option>)}
          </select></label>:<><input name="kind" type="hidden" value="open"/><Opening data={data} t={t}/></>}
          {['receive','reopen','reply'].includes(kind) && <Message t={t}/>}
          {kind==='reply' && <label className="cs-check"><input type="checkbox" name="wait"/>{t.csWait}</label>}
          {kind==='investigate' && <label>{t.csWorkflow}<select name="workflow" required>
            {data.workflows.versions.filter(v=>v.published).map(v=><option key={v.revision} value={v.revision}>{v.graph.key} · v{v.revision}</option>)}</select></label>}
          {kind==='repair' && <label>{t.csCause}<select name="cause">
            {['access','billing','delivery','reliability'].map(v=><option key={v} value={v}>{t['cs_'+v]}</option>)}</select></label>}
          {kind==='confirm' && current && <>
            <label>{t.csPayload}<textarea rows={5} value={last.payload} readOnly/></label>
            <label>{t.csSignature}<textarea rows={3} name="signature" required/></label>
          </>}
          {kind==='refund' && <><p>{t.csFinance} <code>support-{r?.revision}</code></p><label>{t.csRefund}<input name="payment" type="number" min={1} required/></label></>}
          {kind==='learn' && <label>{t.csTrial}<input name="trial" required/></label>}
          <p>{t['cs_help_'+kind]??t.csHint}</p>
          <button className="primary-button" type="submit">{t['cs_'+kind]}</button>
        </fieldset>
      </form>
    </div>}
  </div>
}
