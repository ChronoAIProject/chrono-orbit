import type { FlowVersion, Workspace } from './client'

type Props = {
  data: Workspace; order: number; t: Record<string,string>; active: boolean; locked: boolean
  jobs: FlowVersion[]; submit: (e:React.FormEvent<HTMLFormElement>)=>void; date:(s:number)=>string
}

export function Delivery({ data, order, t, active, locked, jobs, submit, date }:Props) {
  const signed=data.sales.orders.find(o=>o.revision===order)
  const quote=data.sales.quotes.find(q=>q.revision===signed?.quote)
  const lines=quote?.terms.deliverables
  if(!lines?.length) return null
  const history=data.delivery.bookings.filter(b=>b.order===order)
  const handover=data.delivery.handovers.find(h=>h.order===order)
  const accepted=history.filter(b=>b.response?.accepted)
  const eligible=accepted.reduce((sum,b)=>sum+(b.response?.minor ?? 0),0)
  const now=Date.now()/1000
  const open=active && !handover
  const fields=(step:string,item?:string)=><>
    <input type="hidden" name="kind" value="deliver"/>
    <input type="hidden" name="order" value={order}/>
    <input type="hidden" name="step" value={step}/>
    {item && <input type="hidden" name="item" value={item}/>}
  </>
  const input=(name:string)=><label>{t['dl_'+name]}<input name={name} required maxLength={200}/></label>
  return <div>
    <h4>{t.dl_eligible} · {quote?.currency} {eligible} / {quote?.total}</h4>
    <p>{accepted.length} / {lines.length} · {t.dl_consent}</p>
    {lines.map(x=>{
      const attempts=history.filter(b=>b.item===x.item)
      const b=attempts.at(-1)
      const ready=!x.prerequisite || accepted.some(p=>p.item===x.prerequisite)
      const flow=data.workflows.runs.find(f=>f.id===b?.run)
      const report=flow?.reports.at(-1)
      const verified=flow?.result===true && report?.state==='completed'
      const retry=!b || b.response?.accepted===false || (!b.run && b.end<=now) ||
        (flow?.result===false && report && report.state!=='completed')
      return <details key={x.item} open={open && !b?.response?.accepted}>
        <summary>{x.milestone} / {x.item} · {b?.response ? (b.response.accepted?t.dl_accept:t.dl_reject)
          : b?.inspection?t.dl_wait:b?.run?t.sl_work:b?t.dl_slot:t.dl_reserve}</summary>
        {!ready && <p>{t.dl_requires} · {x.prerequisite}</p>}
        {open && now>=x.due && !b?.response?.accepted && <p role="status">{t.dl_late} · {date(x.due)}</p>}
        {attempts.map(a=><section key={a.revision}>
          <b>#{a.revision} · {a.owner} · {a.resource}</b>
          <p>{a.calendar}<br/>{date(a.start)} – {date(a.end)}</p>
          {a.run && <p>{t.sl_work} · {a.run}</p>}
          {a.inspection && <p>{t.dl_inspect} · {a.inspection.inspector} · {a.inspection.evidence}<br/>
            {a.inspection.ticket} · {a.inspection.digest}</p>}
          {a.response && <details>
            <summary>{a.response.accepted?t.dl_accept:t.dl_reject} · {a.response.minor} · {date(a.response.at)}</summary>
            <p>{a.response.proof.subject} · {a.response.proof.publicKey}<br/>{a.response.proof.signature}</p>
          </details>}
        </section>)}
        {open && retry && now<x.due && <form onSubmit={submit}>
          {fields('reserve',x.item)}
          <p>{t.dl_calendarHint}</p>
          <label>{t.dl_resource}<input name="resource" required pattern="[a-z][a-z0-9_]{0,47}"/></label>
          {input('calendar')}
          {['start','end'].map(k=><label key={k}>{t['dl_'+k]} · UTC<input name={k} type="datetime-local" step="1" required/></label>)}
          <button disabled={locked}>{t.dl_reserve}</button>
        </form>}
        {open && b && !b.run && b.end>now && <form onSubmit={submit}>
          {fields('start',x.item)}
          <label>{t.sl_work}<select required name="workflow">{jobs.map(v=>
            <option key={v.revision} value={v.revision}>{v.graph.key} v{v.revision}</option>)}</select></label>
          <p>{t.dl_startHint}</p>
          <button disabled={locked || !ready || !jobs.length || b.start>now}>{t.dl_work}</button>
        </form>}
        {open && b && verified && !b.inspection && <form onSubmit={submit}>
          {fields('inspect',x.item)}
          <p>{report.ticket} · {report.evidence}</p>
          {input('evidence')}
          <button disabled={locked}>{t.dl_inspect}</button>
        </form>}
        {open && b?.inspection && !b.response && <form onSubmit={submit}>
          {fields('respond',x.item)}
          {(['accept','reject'] as const).map(choice=><p key={choice}>
            <a className="bp-file" download={'delivery-'+b.revision+'-'+choice+'.json'}
              href={'data:application/json;charset=utf-8,'+encodeURIComponent(b.inspection![choice])}>{t.dl_download} · {t['dl_'+choice]}</a>
          </p>)}
          <label>{t.dl_decision}<select name="choice" required defaultValue="">
            <option value="" disabled>—</option><option value="accept">{t.dl_accept}</option><option value="reject">{t.dl_reject}</option>
          </select></label>
          {input('signature')}
          <button disabled={locked}>{t.dl_reply}</button>
        </form>}
      </details>
    })}
    {handover ? <p>{t.dl_handover} · {handover.serviceOwner} · {date(handover.at)}<br/>{handover.documentation}</p>
      : open && lines.length===accepted.length && <form onSubmit={submit}>
        {fields('handover')}{input('serviceOwner')}{input('documentation')}
        <button disabled={locked}>{t.dl_handover}</button>
      </form>}
  </div>
}
