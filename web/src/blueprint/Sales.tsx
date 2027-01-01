import { useState } from 'react'
import { Subscription } from './Subscription'
import { Delivery } from './Delivery'
import { salesAction } from './client'
import type { Change, Workspace } from './client'

type Props = {
  data: Workspace; t: Record<string,string>; locked: boolean
  write: (change: Change) => void; report: (error: unknown) => void
}

const date = (at: number) => new Date(at * 1000).toISOString().slice(0,19).replace('T',' ') + ' UTC'
const code = { pattern:'[a-z][a-z0-9_]{0,47}', maxLength:48 }
const kinds = ['initial','amend','pause','renew','terminate']

export function Sales({ data, locked, t, write, report }: Props) {
  const { catalogs, quotes, orders, work } = data.sales
  const card = catalogs.at(-1)
  const [rates, setRates] = useState(1)
  const [lines, setLines] = useState(1)
  const [milestones, setMilestones] = useState(false)
  const [subscription,setSubscription] = useState(false)
  const [agreement, setAgreement] = useState('')
  const [type, select] = useState('initial')
  const term = (name:string) => t['sl_'+name]
  const byAgreement = new Map(quotes.map(q => [q.terms.agreement,q]))
  const newest = (key:string) => byAgreement.get(key)
  const last = newest(agreement)
  const versions = data.workflows.versions.filter(v => v.published &&
    !data.workflows.versions.some(w => w.published && w.graph.key === v.graph.key && w.revision > v.revision))
  const entry = (v:typeof versions[number]) => v.graph.nodes.find(n=>n.key === v.graph.entry)?.action
  const policies = versions.filter(v => entry(v)?.table?.action === 'quote')
  const jobs = versions.filter(v => entry(v)?.kind === 'guild')
  function submit(e:React.FormEvent<HTMLFormElement>) {
    e.preventDefault()
    if (locked) return
    try { write({kind:'sales',action:salesAction(new FormData(e.currentTarget))}) }
    catch (error) { report(error) }
  }
  const number = (name:string, value?:number, min=0, max=4294967295) =>
    <label>{term(name)}<input name={name} type="number" defaultValue={value} required step="1" min={min} max={max}/></label>
  const field = (name:string,value?:string) =>
    <label>{term(name)}<input name={name} defaultValue={value} maxLength={200} required/></label>
  const controls = (n:number, set:(count:number)=>void) => <div className="bp-toolbar">
    <button type="button" disabled={n>=100} onClick={()=>set(n+1)}>{term('add')}</button>
    <button type="button" disabled={n<=1} onClick={()=>set(n-1)}>{term('remove')}</button>
  </div>
  return <div className="bp-grid bp-records">
    <div>
      <h2>{t.sales}</h2>
      <p>{term('units')}</p>
      <details open={!card}>
        <summary>{term('publish')}</summary>
        <form onSubmit={submit}>
          <input name="kind" value="publish" type="hidden"/>
          {field('source')}
          <label>{term('currency')}<input required name="currency" pattern="[A-Z]{3}" maxLength={3} placeholder="USD"/></label>
          {Array.from({length:rates},(_,i)=><section key={i}>
            <label>SKU {i+1}<input {...code} name="sku" required/></label>
            {field('unit')}{number('price',undefined,1)}{number('floor',0)}
            {number('taxBps',0,0,10000)}{number('discountLimitBps',0,0,10000)}
          </section>)}
          {controls(rates,setRates)}
          <button disabled={locked}>{term('publish')}</button>
        </form>
      </details>
      {card && <form onSubmit={submit}>
        <h3>{term('propose')} · {card.currency} v{card.revision}</h3>
        <input type="hidden" name="kind" value="propose"/>
        <input type="hidden" name="catalog" value={card.revision}/>
        <label>{term('agreement')}<input {...code} name="agreement" required value={agreement}
          list="sales-ids" onChange={e=>setAgreement(e.target.value)}/></label>
        <datalist id="sales-ids">{[...new Set(quotes.map(q=>q.terms.agreement))].map(key=><option key={key} value={key}/>)}</datalist>
        <input type="hidden" name="replaces" value={last?.revision ?? ''}/>
        {last && <p>{term('replaces')} #{last.revision}</p>}
        <label>{term('type')}<select name="type" value={type} onChange={e=>select(e.target.value)}>
          {kinds.map(k=><option key={k} value={k}>{term(k)}</option>)}
        </select></label>
        <div key={last?.revision ?? 'first'}>
          {field('customer',last?.terms.customer)}
          {field('sellerSigner',last?.terms.sellerSigner)}{field('buyerSigner',last?.terms.buyerSigner)}
          {field('scope',last?.terms.scope)}{field('capacity')}{field('obligation')}
        </div>
        {['expires','delivery'].map(k=><label key={k}>{term(k)} · UTC<input type="datetime-local" name={k} required/></label>)}
        <label>{term('policy')}<select name="policy" required>
          {policies.map(v=><option key={v.revision} value={v.revision}>{v.graph.key} v{v.revision}</option>)}
        </select></label>
        {!policies.length && <p role="status">{term('setup')}</p>}
        {type!=='pause' && type!=='terminate' && <>
          <label><input type="checkbox" name="subscription" disabled={milestones} checked={subscription}
            onChange={e=>setSubscription(e.target.checked)}/>{t.sub_plan}</label>
          {subscription && <>
            <p>{t.sub_hint}</p>
            <label>{t.sub_cycleStart} · UTC<input name="cycleStart" type="date" required/></label>
            {['trialDays','graceDays','retentionDays'].map(k=><label key={k}>{t['sub_'+k]}
              <input type="number" name={k} step="1" min="0" required defaultValue="0"/></label>)}
            <label>{t.sub_meterSku}<select name="meterSku"><option value="">—</option>
              {card.rates.filter(r=>!r.taxBps).map(r=><option key={r.sku} value={r.sku}>{r.sku} · {r.price}</option>)}
            </select></label>
            <label><input type="checkbox" name="autoRenew"/>{t.sub_autoRenew}</label>
          </>}
          <label><input type="checkbox" name="milestones" disabled={subscription} checked={milestones} onChange={e=>setMilestones(e.target.checked)}/>{t.dl_plan}</label>
          {milestones && <p>{t.dl_terms}</p>}
          {Array.from({length:lines},(_,i)=><section key={i}>
            <label>SKU {i+1}<select name="sku" required>{card.rates.map(rate=>
              <option key={rate.sku} value={rate.sku}>{rate.sku} · {rate.price} / {rate.unit}</option>)}</select></label>
            {subscription ? <>
              <input name="mode" type="hidden" value="recurring"/>
              <input name="quantity" type="hidden" value="1"/>
              <input name="discountBps" type="hidden" value="0"/>
              <label>{t.sub_days}<input required name="periods" type="number" min="1" step="1"/></label>
            </> : <>
            <label>{term('mode')}<select name="mode">{['once','recurring','metered'].map(k=>
              <option key={k} value={k}>{term(k)}</option>)}</select></label>
            {number('quantity',1,1)}{number('periods',1,1)}{number('discountBps',0,0,10000)}</>}
            {milestones && <>
              <label>{t.dl_milestone}<input {...code} required name="milestone"/></label>
              <label>{t.dl_item}<input {...code} required name="item"/></label>
              <label>{t.dl_standard}<input required name="standard" maxLength={200}/></label>
              <label>{t.dl_prerequisite}<input {...code} name="prerequisite"/></label>
              <label>{t.dl_due} · UTC<input required type="datetime-local" name="due"/></label>
            </>}
          </section>)}
          {controls(lines,setLines)}
        </>}
        <button disabled={locked || !policies.length}>{term('propose')}</button>
      </form>}
    </div>
    <aside>
      <h2>{term('history')} · {quotes.length}</h2>
      {catalogs.slice().reverse().map(c=><details key={c.revision} open={c===card}>
        <summary>{term('catalog')} v{c.revision} · {c.currency} · {c.source}</summary>
        {c.rates.map(rate=><p key={rate.sku}>{rate.sku} · {rate.price} / {rate.unit} · {term('floor')} {rate.floor}
          <br/>{term('discountLimitBps')} {rate.discountLimitBps} · {term('taxBps')} {rate.taxBps}</p>)}
      </details>)}
      {quotes.slice().reverse().map(q=>{
        const order = orders.find(o=>o.quote===q.revision)
        const run = data.workflows.runs.find(r=>r.id===q.run)
        const a = q.terms
        const live = newest(a.agreement)===q && a.catalog===card?.revision && a.expires>Date.now()/1000
        const assigned = Object.keys(work).find(id=>work[id]===order?.revision)
        const active = order && !orders.some(o=>quotes.some(b=>b.revision===o.quote && b.basis===order.revision))
        return <section key={q.revision}>
          <h3>{a.agreement} #{q.revision} · {term(a.kind)} · {q.currency} {q.total}</h3>
          <p>{a.customer} · {a.scope} · {term('catalog')} v{a.catalog}</p>
          <p>{term('obligation')} · {a.obligation}<br/>{term('capacity')} · {a.capacity}</p>
          <p>{term('delivery')} · {date(a.delivery)}<br/>{term('expires')} · {date(a.expires)}</p>
          {a.replaces!==null && <p>{term('replaces')} #{a.replaces} · {term('basis')} {q.basis ?? '—'}</p>}
          {q.amounts.map((p,i)=><p key={i}>{a.lines[i].sku} · {term(a.lines[i].mode)} · {a.lines[i].quantity} × {a.lines[i].periods}
            <br/>{term('gross')} {p.gross} − {p.discount} = {p.net} + {term('tax')} {p.tax} = <b>{p.total}</b></p>)}
          {a.subscription && <p>{t.sub_cycleStart} · {date(a.subscription.start)}<br/>
            {t.sub_trialDays} · {a.subscription.trialDays} · {t.sub_graceDays} · {a.subscription.graceDays}<br/>
            {t.sub_retentionDays} · {a.subscription.retentionDays} · {t.sub_meterSku} · {a.subscription.meterSku ?? '—'}<br/>
            {a.subscription.autoRenew?t.sub_consent:t.sub_manual}</p>}
          {a.deliverables?.map((x,i)=><p key={x.item}>{x.milestone} / {x.item} · {q.amounts[i].total}<br/>
            {x.standard} · {date(x.due)}{x.prerequisite && ' · '+t.dl_requires+' '+x.prerequisite}</p>)}
          <p>{term('policy')} v{a.policy} · {run?.decisions.map(d=>d.status).join(' / ')} · {q.run}</p>
          {q.elevated && <p>{term('review')}</p>}
          <details><summary>{term('evidence')}</summary>
            <p>{a.sellerSigner} · {a.buyerSigner}</p>
            <a className="bp-file" download={'quote-'+q.revision+'.json'}
              href={'data:application/json;charset=utf-8,'+encodeURIComponent(q.payload)}>{term('download')}</a>
            <textarea readOnly aria-label={term('evidence')} value={q.payload} rows={6}/>
            {order && [order.seller,order.buyer].map(s=>
              <p key={s.subject}>{s.subject} · {s.publicKey}<br/>{s.signature}</p>)}
          </details>
          {order ? <>
            <b>{term('signed')} #{order.revision} · {date(order.at)}</b>
            <p>{term('affected')} · {[...order.affectedRuns,...order.affectedTickets].join(' · ')||'—'}</p>
            {a.deliverables?.length ? <Delivery data={data} order={order.revision} t={t} active={!!active}
              locked={locked} jobs={jobs} submit={submit} date={date}/> : assigned && <p>{term('work')} · {assigned}</p>}
            {a.subscription && <Subscription data={data} order={order.revision} locked={locked} t={t} submit={submit} date={date}/>}
            {!a.subscription && !a.deliverables?.length && active && !assigned && !['pause','terminate'].includes(a.kind) && jobs.length>0 && <form onSubmit={submit}>
              <input type="hidden" name="kind" value="assign"/><input type="hidden" name="order" value={order.revision}/>
              <label>{term('work')}<select required name="workflow">{jobs.map(v=>
                <option key={v.revision} value={v.revision}>{v.graph.key} v{v.revision}</option>)}</select></label>
              <p>{term('handoff')}</p>
              <button disabled={locked || a.delivery<=Date.now()/1000}>{term('assign')}</button>
            </form>}
          </> : !live ? <p>{term('stale')}</p> : run?.result===true ? <form onSubmit={submit}>
            <input name="kind" type="hidden" value="execute"/><input name="quote" type="hidden" value={q.revision}/>
            <p>{term('warning')}</p>
            {field('seller')}{field('buyer')}
            <button disabled={locked}>{term('execute')}</button>
          </form> : <p>{term('waiting')}</p>}
        </section>
      })}
    </aside>
  </div>
}
