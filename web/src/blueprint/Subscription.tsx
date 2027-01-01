import type { Workspace } from './client'

type Props = {
  data:Workspace; order:number; locked:boolean; t:Record<string,string>
  submit:(event:React.FormEvent<HTMLFormElement>)=>void; date:(at:number)=>string
}

export function Subscription({data,order,t,locked,submit,date}:Props) {
  const v=data.subscriptions?.find(x=>x.order===order)
  if(!v) return <p role="alert">{t.subscription_conflict}</p>
  const term=(key:string)=>t['sub_'+key]
  const events=data.services.filter(e=>e.order===order)
  const fields=(step:string)=><>
    <input type="hidden" name="kind" value="subscription"/>
    <input type="hidden" name="order" value={order}/>
    <input type="hidden" name="step" value={step}/>
  </>
  const text=(key:string)=><label>{term(key)}<input name={key} maxLength={200} required/></label>
  const record=(step:string)=><form onSubmit={submit}>
    {fields(step)}{text('evidence')}<button disabled={locked}>{term(step)}</button>
  </form>
  const ended=Date.now()/1000>=v.end
  return <section>
    <h4>{term(v.status)} · {v.currentSku ?? '—'}</h4>
    <p>{term('trialEnd')} · {date(v.trialEnd)}<br/>{term('graceEnd')} · {date(v.graceEnd)}<br/>
      {term('end')} · {date(v.end)}</p>
    {v.periods.map(p=><p key={p.from}><b>{p.sku} · {p.daily} × {(p.until-p.from)/86400} = {p.amount}</b><br/>
      {date(p.from)} – {date(p.until)}</p>)}
    <p>{term('base')} · {v.base} · {v.obligation}<br/>{term(v.paid?'paid':'unpaid')}
      {v.refunded && ' · '+term('refunded')}<br/>{term(v.canceled?'canceled':v.renewalConsent?'consent':'manual')}</p>
    {v.meterRate!==null && <p>{term('meterSku')} · {v.meterRate} · {term('unbilled')} {v.unbilled}</p>}
    <p>{term('retentionEnd')} · {date(v.retentionEnd)}</p>
    <a className="bp-file" download={'subscription-'+order+'.json'}
      href={'data:application/json;charset=utf-8,'+encodeURIComponent(JSON.stringify({subscription:v,events}))}>{term('download')}</a>
    {events.map(e=><details key={e.revision}>
      <summary>#{e.revision} · {term(e.step.kind)} · {date(e.at)}</summary>
      {e.step.kind==='usage' && <p>{e.step.event} · {date(e.step.occurred)} · {e.step.units} × {v.meterRate} = {e.amount}</p>}
      {e.step.kind==='seal' && <p>{term(v.sealed[0]===e.revision?'first':'adjustment')} · {e.amount}</p>}
      {'evidence' in e.step && <p>{e.step.evidence}</p>}
      {e.step.kind==='archive' && <p>{e.step.export} · {e.step.retention}</p>}
      <p>{e.actor}</p>
    </details>)}
    {!v.archived && <>
      {v.meterRate!==null && !v.disputed && <details>
        <summary>{term('usage')}</summary>
        <form onSubmit={submit}>
          {fields('usage')}{text('event')}
          <label>{term('occurred')} · UTC<input name="occurred" type="datetime-local" step="1" required/></label>
          <label>{term('units')}<input name="units" type="number" min="1" step="1" max="4294967295" required/></label>
          {text('evidence')}<button disabled={locked}>{term('usage')}</button>
        </form>
      </details>}
      {v.disputed ? record('resolve') : <details><summary>{term('dispute')}</summary>{record('dispute')}</details>}
      {!ended && !v.canceled && <details><summary>{term('cancel')}</summary>{record('cancel')}</details>}
      {ended && !v.disputed && (v.unbilled>0 || !v.sealed.length ?
        <form onSubmit={submit}>{fields('seal')}<button disabled={locked}>{term('seal')}</button></form> :
        <form onSubmit={submit}>{fields('archive')}{text('export')}{text('retention')}
          <button disabled={locked}>{term('archive')}</button></form>)}
    </>}
  </section>
}
