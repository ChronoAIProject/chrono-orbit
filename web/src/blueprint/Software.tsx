import { useState } from 'react'
import { Activity, GitBranch, Plus, RotateCcw } from 'lucide-react'
import { softwareStep } from './client'
import type { Change, Rollout, Workspace } from './client'

type Props = {
  data:Workspace; locked:boolean; t:Record<string,string>
  write:(c:Change)=>void; report:(e:unknown)=>void
}
type Details = Pick<Props,'data'|'t'> & {row:Rollout}
const stamp=(at:number)=>new Date(at*1000).toISOString().slice(0,19).replace('T',' ')+' UTC'

function Experiment({data,t}:Pick<Props,'data'|'t'>) {
  const [source,setSource]=useState('')
  const options=data.support.cases.flatMap(c=> c.rounds.map(r=>({order:c.order,incident:c.incident,revision:r.revision})))
    .filter(c=>data.subscriptions?.some(s=>s.order===c.order))
  const current=options.find(c=>c.revision===Number(source))??options[0]
  const terms=data.subscriptions?.find(s=>s.order===current?.order)
  const flows=data.workflows.versions.filter(v=>v.published && v.graph.triggers.includes('manual') &&
    v.graph.fields.length===1 && v.graph.fields[0]==='brief' && v.graph.nodes.some(n=>n.action.kind==='guild') &&
    !data.workflows.versions.some(n=>n.published && n.graph.key===v.graph.key && n.revision>v.revision))
  if(!current || !terms || !flows.length) return <p className="cs-warn">{t.swNeed}</p>
  return <>
    <input type="hidden" name="kind" value="propose"/>
    <input type="hidden" name="order" value={current.order}/>
    <label>{t.swFeedback}<select name="feedback" value={current.revision} onChange={e=>setSource(e.target.value)}>
      {options.map(c=><option key={c.revision} value={c.revision}>#{c.order} · {c.incident} · {t.csRound} {c.revision}</option>)}
    </select></label>
    <div className="cs-pair">
      <label>{t.swProduct}<select name="sku" key={current.order}>{Array.from(new Set(terms.periods.map(p=>p.sku))).map(id=><option key={id}>{id}</option>)}</select></label>
      <label>{t.csWorkflow}<select name="workflow">{flows.map(v=><option value={v.revision} key={v.revision}>v{v.revision} · {v.graph.key}</option>)}</select></label>
    </div>
    <label>{t.swHypothesis}<textarea name="hypothesis" rows={2} required/></label>
    <label>{t.swRisk}<input name="risk" required/></label>
    <label>{t.swDigest}<input name="candidate" pattern="[0-9a-f]{64}" required/></label>
    <label>{t.swCohort}<input key={current.order} name="cohort" defaultValue={current.order} required/></label>
    <div className="cs-pair">
      <label>{t.swMinimum}<input name="minimum" type="number" min={1} max={10000} required/></label>
      <label>{t.swLimit}<input name="maxErrorBps" type="number" min={0} max={9999} required/></label>
    </div>
    <fieldset><legend>{t.swBaseline}</legend>
      <label>{t.swEvent}<input name="baseline" pattern="[a-z][a-z0-9_]{0,47}" required/></label>
      <div className="cs-pair">
        <label>{t.swRequests}<input name="before" type="number" min={1} required/></label>
        <label>{t.swFailures}<input name="errors" type="number" min={0} required/></label>
      </div>
    </fieldset>
    <button className="primary-button" type="submit">{t.sw_propose}</button>
  </>
}

function Evidence({row,data,t}:Details) {
  const {plan,incident,observations,check}=row
  const run=data.workflows.runs.find(r=>r.id===row.run)
  const ticket=check?.report??run?.reports[0]
  const samples=incident?[...observations,incident.fault]:observations
  const count=samples.reduce((n,o)=>n+o.requests,0)
  const failed=samples.reduce((n,o)=>n+o.failures,0)
  const feedback=data.support.cases.find(c=>c.rounds.some(r=>r.revision===plan.feedback))
  return <>
    <h3><GitBranch size={17}/>{plan.sku} · #{row.opened.revision} · {t['sw_'+row.phase]}</h3>
    <p>{plan.hypothesis}</p>
    <div className="cs-pair">
      <div><small>{t.swSamples}</small><strong>{count} / {plan.minimum}</strong></div>
      <div><small>{t.swRatio}</small><strong>{count?(failed/count*100).toFixed(2)+'%':'—'} / {plan.maxErrorBps/100}%</strong></div>
    </div>
    <dl>
      <div><dt>{t.swFeedback}</dt><dd>#{plan.order} · {feedback?.incident} · {t.csRound} {plan.feedback}</dd></div>
      <div><dt>{t.swBaseline}</dt><dd>{plan.baseline.event} · {plan.baseline.failures} / {plan.baseline.requests}</dd></div>
      <div><dt>{t.swRisk}</dt><dd>{plan.risk}</dd></div>
      <div><dt>{t.swCandidate}</dt><dd><code>{plan.candidate}</code></dd></div>
      <div><dt>{t.csWorkflow}</dt><dd>v{plan.workflow} · {row.run}</dd></div>
      <div><dt>{t.swTicket}</dt><dd>{ticket ? ticket.ticket+' · '+ticket.state : t.csNoWork}</dd></div>
      <div><dt>{t.swTest}</dt><dd>{check?.test??t.none}</dd></div>
      <div><dt>{t.swGroup}</dt><dd>{plan.cohort.join(', ')}</dd></div>
      {row.reason && <div><dt>{t.swReason}</dt><dd>{row.reason}</dd></div>}
    </dl>
    {incident && <section className="cs-warn">
      <h3><RotateCcw size={16}/>{t.swIncident} #{incident.fault.mark.revision}</h3>
      <p>{incident.fault.event} · {incident.fault.failures} / {incident.fault.requests} · {stamp(incident.fault.mark.at)}</p>
      <b>{t.swRollback}</b> <code>{incident.rollback??t.swNoBuild}</code>
      {incident.recovery && <p>{incident.recovery.event} · {stamp(incident.recovery.mark.at)} · <b>{incident.seconds} {t.swSeconds}</b></p>}
      {incident.notices.map(n=>{
        const fault=incident.fault.mark.revision
        const v=data.software.credits.find(x=>x.fault===fault&&x.order===n.order)
        return <div className="cs-note" key={n.order}>
          <b>#{n.order} · {t.swContact} {n.contact??t.none}</b>
          <small>outage-{fault}-{n.order}</small>
          {v?<span>{t.swCredit} #{v.voucher} · {v.amount} {v.currency} · {t.minor}</span>:t.swNoCredit}
        </div>
      })}
      {incident.correction && <p>{t.swCorrection} · {incident.correction}</p>}
    </section>}
    <details><summary>{t.swLog}</summary>
      <p>{row.dispatch}</p><code>{ticket?.evidence}</code>
      {[row.opened,check?.mark,row.decision,incident?.fault.mark,incident?.recovery?.mark,incident?.review].map(m=>m&&
        <small key={m.revision}>r{m.revision} · {stamp(m.at)} · {m.actor}</small>)}
      {observations.map(o=><p key={o.event}>#{o.order} · {o.event} · {o.failures} / {o.requests}<small>r{o.mark.revision} · {stamp(o.mark.at)} · {o.mark.actor}</small></p>)}
    </details>
  </>
}

function Action({row,t,data}:Details) {
  const {phase,incident}=row
  const waiting=incident?.notices.filter(n=>!n.contact)??[]
  const choices=phase==='proposed'?['inspect','decide']:phase==='canary'?['observe','decide']:phase==='adopted'?['observe']:
    incident&&!incident.review?[...(waiting.length?['followUp']:[]),...(!incident.recovery?['recover']:!waiting.length?['review']:[])]:[]
  const [action,setAction]=useState('')
  const kind=choices.includes(action)?action:choices[0]
  if(!kind) return <p>{t.swFinished}</p>
  const active=data.software.assignments.filter(x=>x.release===row.opened.revision)
  return <>
    <input type="hidden" name="release" value={row.opened.revision}/>
    <label>{t.csAction}<select name="kind" value={kind} onChange={e=>setAction(e.target.value)}>
      {choices.map(k=><option key={k} value={k}>{t['sw_'+k]}</option>)}
    </select></label>
    <p>{t['sw_hint_'+kind]}</p>
    {kind==='inspect' && <label>{t.swTest}<input name="test" required/></label>}
    {kind==='observe' && <label>{t.csOrder}<select name="order" required>
      {active.map(a=><option key={a.order} value={a.order}>#{a.order} · {a.sku}</option>)}
    </select></label>}
    {(kind==='observe'||kind==='recover') && <>
      <label>{t.swEvent}<input name="event" pattern="[a-z][a-z0-9_]{0,47}" required/></label>
      <div className="cs-pair">
        <label>{t.swRequests}<input type="number" name="requests" min={1} required/></label>
        <label>{t.swFailures}<input type="number" name="failures" min={0} required/></label>
      </div>
    </>}
    {kind==='decide' && <>
      <label>{t.swDecision}<select name="choice" defaultValue="" required>
        <option value="" disabled>{t.swChoose}</option>
        {phase==='canary' && <option value="adopt">{t.swAdopt}</option>}
        <option value="stop">{t.swStop}</option>
      </select></label>
      <label>{t.swReason}<textarea name="reason" required/></label>
    </>}
    {kind==='followUp' && <>
      <label>{t.csOrder}<select name="order">{waiting.map(n=><option key={n.order} value={n.order}>#{n.order} · outage-{incident?.fault.mark.revision}-{n.order}</option>)}</select></label>
      <label>{t.swContact}<input type="number" name="contact" min={1} required/></label>
    </>}
    {kind==='review' && <label>{t.swCorrection}<textarea name="correction" required/></label>}
    <button type="submit" className="primary-button" disabled={kind==='observe'&&!active.length}>{t['sw_'+kind]}</button>
  </>
}

export function Software({data,locked,t,write,report}:Props) {
  const {releases,assignments}=data.software
  const [selected,setSelected]=useState<number>()
  const [adding,setAdding]=useState<number>()
  const row=adding===releases.length?undefined:selected===undefined?releases.at(-1):releases.find(x=>x.opened.revision===selected)
  return <div className="cs-support sw-releases">
    <div className="bp-toolbar">
      <h2><Activity size={18}/>{t.software}</h2>
      <select aria-label={t.swBuild} value={row?.opened.revision??0} onChange={e=>{setAdding(undefined);setSelected(Number(e.target.value))}}>
        <option value="0">{t.swNew}</option>
        {releases.slice().reverse().map(r=><option value={r.opened.revision} key={r.opened.revision}>#{r.opened.revision} · {r.plan.sku} · {t['sw_'+r.phase]}</option>)}
      </select>
      {row&&<button onClick={()=>setSelected(0)}><Plus size={16}/>{t.swNew}</button>}
    </div>
    <div className="bp-grid">
      <div>
        {row ? <Evidence row={row} data={data} t={t}/> : <p>{t.swStart}</p>}
        <section>
          <h3>{t.swAccess}</h3>
          {!assignments.length&&<p>{t.swNeed}</p>}
          {assignments.map(a=>{
            const sub=data.subscriptions?.find(p=>p.order===a.order)
            return <div key={a.order} className="sw-order">
              <b>#{a.order} · {sub?t['sub_'+sub.status]:t.unknown} {a.sku}</b>
              {a.release?<button onClick={()=>{setAdding(undefined);setSelected(a.release??0)}}>{t.swBuild} #{a.release}</button>:t.swNoBuild}
              {a.renewed && <span>{t.swPrior} #{a.prior}</span>}
              {sub&&<small>{sub.obligation} · {sub.base} {t.minor} · {sub.paid?t.sub_paid:t.sub_unpaid} · {sub.canceled?t.sub_canceled:sub.renewalConsent?t.sub_consent:t.sub_manual}</small>}
            </div>
          })}
        </section>
      </div>
      <form key={String(row?.opened.revision)+'-'+data.revision} onSubmit={e=>{
        e.preventDefault()
        try {
          const step=softwareStep(new FormData(e.currentTarget))
          if(step.kind==='propose') { setAdding(releases.length); setSelected(undefined) }
          write({kind:'software',step})
        }catch(err){report(err)}
      }}>
        <fieldset disabled={locked}>{row?<Action row={row} data={data} t={t}/>:<Experiment data={data} t={t}/>}</fieldset>
        <p>{t.swScope}</p>
      </form>
    </div>
  </div>
}
