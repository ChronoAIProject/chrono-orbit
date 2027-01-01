import type { EffectIntent, EffectRequest, FlowRun } from './client'

const date = (seconds:number) => new Date(seconds*1000).toLocaleString()

export function Effects({ t,run,item,submit }:{
  t:Record<string,string>; run:FlowRun; item?:EffectIntent; submit:(request:EffectRequest)=>void
}) {
  const decision=run.decisions.at(-1)
  if (!decision || !run.result) return null
  if (!item) {
    if (!run.decisions.every(d=>d.status==='allowed')) return null
    return <details>
      <summary>{t.effectCreate} · {decision.binding.action}</summary>
      <p>{t.effectHelp}</p>
      <form onSubmit={e=>{
        e.preventDefault()
        const data=new FormData(e.currentTarget)
        submit({kind:'prepare',key:String(data.get('key')),owner:String(data.get('owner')).trim(),run:run.id})
      }}>
        <label>{t.effectKey}<input required name="key" pattern="[a-zA-Z0-9_\-]{1,100}" /></label>
        <label>{t.effectOwner}<input required name="owner"/></label>
        <button>{t.effectCreate}</button>
      </form>
    </details>
  }
  const { key,provider,phase,binding:b }=item
  return <section>
    <h3>{t.effectKey} · {key}</h3>
    <p>{t['effect_'+provider]} · <strong>{t['effect_'+phase]}</strong></p>
    <p>{t.effectOwner} · {item.owner}</p>
    <p>{b.subject} · {b.action} · {b.object} · {t.effectExposure} {b.amountMinor}</p>
    <p>{t.effectHelp}</p>
    {item.attempts.map(a=><p key={a.generation}>
      {t.effectLease} {a.generation} · {a.holder} · {date(a.started)} → {date(a.until)} · {item.proofs.some(p=>p.step===a.step) ? t.effect_confirmed : a.armed?t.effectArmed:t.effectLookup}
    </p>)}
    {item.proofs.map(p=><p key={p.reference}>
      {t['effect_'+p.step]} · {p.previous && p.previous+' → '}{p.reference} · {date(p.observedAt)}
    </p>)}
    {item.compensation && <p>{t.effectReason} · {item.compensation}</p>}
    {['prepared','checking','compensating'].includes(phase) && <button onClick={()=>submit({kind:'recover',key})}>
      {t.effectRecover}
    </button>}
    {phase==='confirmed' && <form onSubmit={e=>{
      e.preventDefault()
      submit({kind:'compensate',key,reason:String(new FormData(e.currentTarget).get('reason')).trim()})
    }}>
      <label>{t.effectReason}<input name="reason" required/></label>
      <button>{provider==='syntheticPublication'?t.effectCorrect:t.effectUndo}</button>
    </form>}
  </section>
}
