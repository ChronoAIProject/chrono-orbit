import { useState } from 'react'
import { marketAction } from './client'
import type { Change, Workspace } from './client'

type Props = {
  data: Workspace; t: Record<string, string>; locked: boolean
  write: (change: Change) => void; report: (error: unknown) => void
}
const utc = (s: number) => new Date(s * 1000).toISOString().slice(0, 19)
const percent = (bps: number) => (bps / 100).toFixed(2) + '%'
const next = { nurture: ['qualified','lost'], qualified: ['handoff','lost'], handoff: ['lost'], lost: ['nurture'] }
const identifier = { pattern: '[a-z][a-z0-9_]{0,47}', maxLength: 48 }
const choices = ['capture','consent','withdraw','queue','advance','separate','measure']

export function Market({ data, t, locked, write, report }: Props) {
  const { customers, corrections, reports } = data.market
  const [selected, select] = useState('')
  const [kind, setKind] = useState('capture')
  const active = customers.find(c => c.key === selected) ?? customers[0]
  const last = active?.steps.at(-1)
  const seen = new Set(customers.flatMap(c => c.sources.map(s => s.instance)))
  const unused = data.instances.filter(i => !seen.has(i.id) && !data.templates.paused.includes(i.id))
  const title = (key: string) => t['mk_' + key]
  const now = Math.floor(Date.now()/1000)
  const assignment = ['capture','separate','advance'].includes(kind)
  const channel = ['queue','consent','withdraw'].includes(kind)
  const reportsOnly = kind === 'measure'
  const blocked = kind === 'capture' ? !unused.length : !reportsOnly && (!active || (kind === 'separate' && active.sources.length < 2))
  return <div className="bp-grid bp-records">
    <div>
      <h2>{t.market} · {customers.length}</h2>
      <p>{t.mk_note}</p>
      <label>{t.mk_customer}<select value={active?.key ?? ''} onChange={e=>select(e.target.value)} disabled={!customers.length}>
        {customers.map(c => <option key={c.key} value={c.key}>{c.key} · {title(c.steps.at(-1)!.stage)}</option>)}
      </select></label>
      <label>{t.mk_action}<select value={kind} onChange={e=>setKind(e.target.value)}>
        {choices.map(k=><option key={k} value={k}>{title(k)}</option>)}
      </select></label>
      <form key={JSON.stringify([kind,active?.key,data.revision])} onSubmit={e=>{
        e.preventDefault()
        if (locked || blocked) return
        try {
          const action = marketAction(new FormData(e.currentTarget))
          if (action.kind === 'capture') select(action.customer)
          write({kind:'market',action})
        } catch (error) { report(error) }
      }}>
        <input type="hidden" name="kind" value={kind}/>
        {kind === 'capture' ? <>
          {!unused.length && <p role="status">{t.mk_start}</p>}
          <label>{t.mk_source}<select name="instance" required defaultValue="">
            <option value="" disabled>—</option>
            {unused.map(i=><option key={i.id} value={i.id}>{i.record.object} · v{i.version} · {i.id}</option>)}
          </select></label>
          <label>{t.mk_code}<input required name="customer" {...identifier}/></label>
          <label>{t.mk_segment}<input required name="segment" maxLength={100}/></label>
          <label>{t.mk_campaign}<input name="campaign" {...identifier}/></label>
        </> : <input type="hidden" name="customer" value={active?.key ?? ''}/>}
        {kind === 'separate' && <>
          <p>{t.mk_split}</p>
          <label>{t.mk_source}<select name="instance" required defaultValue="">
            <option value="" disabled>—</option>
            {active?.sources.map(s=><option key={s.instance} value={s.instance}>{s.evidence} · {s.instance}</option>)}
          </select></label>
          <label>{t.mk_target}<input required name="target" {...identifier}/></label>
        </>}
        {channel && <div className="bp-fields">
          <label>{t.mk_purpose}<select name="purpose"><option value="marketing">{t.mk_marketing}</option><option value="service">{t.mk_service}</option></select></label>
          <label>{t.mk_channel}<input required name="channel" {...identifier}/></label>
        </div>}
        {kind === 'advance' && last && <label>{t.mk_stage}<select name="stage" required>
          {next[last.stage].map(k=><option key={k} value={k}>{title(k)}</option>)}
        </select></label>}
        {assignment && <>
          <label>{t.mk_owner}<input required name="owner" {...identifier}/></label>
          <label>{t.mk_due}<input required type="datetime-local" name="due" step="1" defaultValue={utc(now+86400)}/></label>
        </>}
        {!reportsOnly && kind !== 'queue' && <label>{t.mk_evidence}<input required name="evidence" maxLength={160}/></label>}
        {reportsOnly && <>
          <p>{t.mk_window}</p>
          <label>{t.mk_from}<input required type="datetime-local" step="1" name="from" defaultValue={utc(now-86400)}/></label>
        </>}
        {(reportsOnly || kind === 'consent') && <label>{t.mk_until}<input required type="datetime-local" step="1" name="until" defaultValue={utc(now+(reportsOnly ? 1 : 86400))}/></label>}
        <button disabled={locked || blocked}>{title(kind)}</button>
      </form>
    </div>
    <aside>
      {active && last && <>
        <section className="bp-job">
          <h2>{active.key} · {title(last.stage)}</h2>
          <p>{last.owner} · {t.mk_due} {utc(last.due).replace('T',' ')}</p>
          <b>{t.mk_source} · {active.sources.length}</b>
          {active.sources.map(s=><div key={s.instance}>
            {s.segment} · {s.campaign ?? t.mk_unknown} · {s.evidence}
            <p>#{s.stamp.revision} · {s.customer} · v{s.version} · <code>{s.instance}</code></p>
          </div>)}
        </section>
        <section><h3>{t.mk_history}</h3>
          {active.steps.map(s=><p key={s.stamp.revision}>#{s.stamp.revision} · {title(s.stage)} · {s.owner} · {s.evidence} · {utc(s.stamp.at)}Z</p>)}
          {corrections.filter(c=>c.customer === active.key || c.target === active.key).map(c=>
            <p key={c.stamp.revision}>#{c.stamp.revision} · {c.customer} → {c.target} · {c.evidence} · {c.instance}</p>)}
        </section>
        <section><h3>{t.mk_permissions}</h3>
          {!active.permissions.length && <p>{t.mk_none}</p>}
          {active.permissions.slice().reverse().map(p=><p key={[p.stamp.revision,p.purpose,p.channel].join('/')}>
            #{p.stamp.revision} · {title(p.purpose)} · {p.channel} · {p.until ? utc(p.until)+'Z' : t.mk_withdrawn} · {p.evidence}
          </p>)}
          {active.messages.map(m=><div className="bp-toolbar" key={m.stamp.revision}>
            <span>#{m.stamp.revision} · {title(m.purpose)} · {m.channel} · {t.mk_permit} #{m.permission}</span>
            <b>{title(m.status)} {m.decision && '#'+m.decision.revision}</b>
            {m.status === 'queued' && <button disabled={locked} onClick={()=>write({kind:'market',action:{kind:'simulate',customer:active.key,queued:m.stamp.revision}})}>{t.mk_simulate}</button>}
          </div>)}
        </section>
      </>}
      <section><h3>{t.mk_conversion}</h3>
        {!reports.length && <p>{t.mk_window}</p>}
        {reports.slice().reverse().map(r=><details key={r.stamp.revision}>
          <summary>#{r.stamp.revision} · {r.converted} / {r.cohort.length} · {r.conversionBps === null ? t.mk_unknown : percent(r.conversionBps)}</summary>
          <p>{utc(r.from)}Z → {utc(r.until)}Z</p>
          <p>{r.cohort.join(', ')}</p>
          {r.credits.map((c,i)=><p key={i}>{c.customer} #{c.qualification} · {c.campaign ?? t.mk_unknown} · {percent(c.basisPoints)}</p>)}
        </details>)}
      </section>
    </aside>
  </div>
}
