import { useEffect, useRef, useState } from 'react'
import { ChevronDown, Server } from 'lucide-react'
import { CompanyError } from './companies'
import type { Employee } from './employeeKeys'
import { capabilities, employeeBackend } from './backends'
import type { BackendCommand, BackendView } from './backends'

type Props = { employee: Employee; t: Record<string, string>; reload: () => void }
export function BackendPanel({ employee, t, reload }: Props) {
  const [view, setView] = useState<BackendView>()
  const [protocol, setProtocol] = useState('guildNative')
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const [retry, setRetry] = useState<BackendCommand>()
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])
  async function run(input?: BackendCommand) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    if (input) setRetry(input)
    setBusy(true)
    setNotice('')
    try {
      const result = await employeeBackend(employee, controller.signal, input)
      if (controller.signal.aborted) return
      setView(result)
      setRetry(undefined)
    } catch (error) {
      if (controller.signal.aborted) return
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed')) return reload()
      if (error instanceof CompanyError && error.status < 500) setRetry(undefined)
      setView(undefined)
      setNotice(error instanceof CompanyError && t[error.message] ? t[error.message] : t.backend_unconfirmed)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }
  const save = (change: BackendCommand['change']) => {
    if (view && !view.pending && !retry) void run({ requestId: crypto.randomUUID(), expectedRevision: view.revision, change })
  }
  const plan = view?.registration
  const latest = view?.moves.at(-1)
  const gap = view?.unavailable[protocol]
  return <details className="employee-key-editor backend-panel">
    <summary><Server size={17} />{t.beTitle}<ChevronDown size={18} /></summary>
    <p>{t.beIntro}</p>
    {notice && <p role="alert">{notice}</p>}
    <div className="company-actions">
      <button className="company-link" disabled={busy} onClick={() => void run()}>{busy ? t.working : t.beLoad}</button>
      {retry && !busy && <button className="company-link" onClick={() => void run(retry)}>{t.repeat} · {retry.requestId}</button>}
    </div>
    {view && <fieldset className="employee-fields" disabled={busy}>
      <legend>{t.beRevision} #{view.revision}</legend>
      {view.pending ? <section>
        <p role="alert">{t.bePending} <code>{view.pending.requestId}</code></p>
        {view.pending.subject === employee.subject
          ? <button className="primary-button" onClick={() => void run(view.pending!)}>{t.beCheck}</button>
          : <p>{t.beOther}</p>}
      </section> :
      <form className="employee-fields" autoComplete="off" onSubmit={e => {
        e.preventDefault()
        const form = new FormData(e.currentTarget)
        const value = (name: string) => String(form.get(name) ?? '').trim()
        if (gap) return
        save({ kind: 'register', protocol: value('protocol'), runtimeId: value('runtime'), witnessId: value('witness'),
          runId: value('run'), profileVersion: Number(value('profile')), required: form.getAll('required').map(String) })
      }}>
        <div className="employee-pair">
          <label>{t.beProtocol}<select name="protocol" value={protocol} onChange={event => setProtocol(event.target.value)}>
            {['guildNative','managed','self','nyxBot','cma','heca'].map(p => <option key={p} value={p}>{t['be_' + p]}</option>)}
          </select></label>
          {!gap && <label>{t.memProfile}<input required type="number" min="1" name="profile" /></label>}
        </div>
        {gap ? <section className="staff-summary" role="status">
          <strong>{t.beBlocked} · {t['be_' + gap.blocker]}</strong>
          <ul>{gap.requirements.map(item => <li key={item}>{t['be_' + item] ?? item}</li>)}</ul>
          <p>{t.beReviewed} · <code>{gap.contractRevision ?? t.be_unknown}</code></p>
        </section> : <>
          <label>{t.beRuntime}<input required name="runtime" placeholder="rtm_…" /></label>
          <div className="employee-pair">
            <label>{t.beProbe}<input required name="witness" placeholder="agt_…" /></label>
            <label>{t.beRun}<input required name="run" placeholder="run_…" /></label>
          </div>
          <fieldset className="backend-grid">
            <legend>{t.beRequired}</legend>
            {capabilities.map(c => <label key={c}><input type="checkbox" value={c} name="required" />{t['be_' + c]}</label>)}
          </fieldset>
          <button className="primary-button">{t.beRegister}</button>
        </>}
      </form>}
      {plan && (view.pending || protocol === plan.command.change.protocol) && <section className="staff-summary">
        <h3>{t.beMatrix} · {t['be_' + plan.command.change.protocol]}</h3>
        <p>{t.beBefore} · <code>{plan.source.runtimeId}</code> #{plan.source.revision} · {plan.source.externalId}</p>
        <p>{t.beRuntime} · <code>{plan.command.change.runtimeId}</code> · {plan.scopes.join(', ')}</p>
        <p>{t.beProof} · <code>{plan.command.change.runId}</code> · <code>{plan.evidenceWorkId}</code></p>
        <p>{t.memProfile} {plan.command.change.profileVersion} · {t.beWork} {plan.work.length} / {plan.work.reduce((n,w) => n+w.history.length,0)}</p>
        <dl className="backend-grid">{capabilities.map(c => <div key={c}>
          <dt>{t['be_' + c]}</dt><dd>{t['be_' + plan.capabilities[c]]}</dd>
        </div>)}</dl>
        {plan.spendMicros != null && <p>{plan.spendSource} · {plan.spendMicros} μ</p>}
        {!view.pending && (plan.state === 'blocked'
          ? <p role="alert">{t.beBlocked} · {plan.blockers.map(b => t['be_' + b] ?? b).join(' · ')}</p>
          : plan.command.subject === employee.subject ? <>
            <p>{t.beReady}</p>
            <button className="primary-button" onClick={() => save({ kind: 'move', registration: plan.command.requestId,
              sourceRevision: plan.source.revision })}>{t.beMove}</button>
          </> : <p>{t.beOther}</p>)}
      </section>}
      {latest && !view.pending && protocol === 'guildNative' && <section className="staff-summary">
        <h3>{t.beVerifyTitle}</h3>
        <p>{t.beVerifyHint}</p>
        <p>{t.beRuntime} · <code>{latest.after.runtimeId}</code> · #{latest.after.revision}</p>
        <form className="employee-fields" autoComplete="off" onSubmit={event => {
          event.preventDefault()
          const workId = String(new FormData(event.currentTarget).get('workId')).trim()
          save({ kind: 'verifyWork', movement: latest.command.requestId, workId })
        }}>
          <label>{t.beTicket}<input required name="workId" pattern="wrk_[0-7][0-9a-hjkmnp-tv-z]{25}" placeholder="wrk_…" /></label>
          <button className="primary-button">{t.beVerify}</button>
        </form>
      </section>}
      {view.moves.slice().reverse().map(item => <article key={item.command.requestId}>
        <strong>{new Date(item.observedAt * 1000).toLocaleString()} · #{item.after.revision}</strong>
        <p><code>{item.before.source.runtimeId}</code> → <code>{item.after.runtimeId}</code></p>
        <p>{item.after.externalId} · <code>{item.after.agentId}</code></p>
        {view.checks.filter(c => c.command.change.movement === item.command.requestId).reverse().map(c =>
          <section className="staff-summary" key={c.command.requestId}>
            <strong>{t['beWork_' + c.status]} · {new Date(c.observedAt * 1000).toLocaleString()}</strong>
            <p><code>{c.command.change.workId}</code> #{c.workRevision} · <code>{c.runId}</code></p>
            <p>{t.beOrder} · <code>{c.moveSequence}</code> → <code>{c.claimSequence}</code>
              {c.submissionSequence && <> → <code>{c.submissionSequence}</code></>}
              {c.interruptionSequence && <> → <code>{c.interruptionSequence}</code></>}</p>
            {c.interruptionSequence && <p>{t.beNewClaim}</p>}
            <dl className="backend-grid">
              <div><dt>{t.beFence}</dt><dd>{c.fence}</dd></div>
              <div><dt>{t.bePercent}</dt><dd>{c.progress == null ? '—' : c.progress + '%'}</dd></div>
              <div><dt>{t.beFields}</dt><dd>{c.checkedFields ?? '—'}</dd></div>
              <div><dt>{t.beTokens}</dt><dd>{c.inputTokens ?? '—'} / {c.outputTokens ?? '—'}</dd></div>
              <div><dt>{t.be_cost}</dt><dd>{c.spendMicros == null ? t.be_unknown : c.spendMicros + ' μ · ' + c.spendSource}</dd></div>
            </dl>
            <p>{t.beLimits}</p>
          </section>)}
        {item.work.map(w => <div key={w.id}>
          <p><code>{w.id}</code> · {w.status} · #{w.revision} · {w.fence ?? '—'} · {w.history.length}</p>
          {w.arrival && <p>{t.beArrival} · <code>{w.arrival.runId}</code> · {t.beOrder}
            {' '}<code>{w.arrival.moveSequence}</code> → <code>{w.arrival.claimSequence}</code>
            {w.arrival.submissionSequence && <> → <code>{w.arrival.submissionSequence}</code></>}</p>}
        </div>)}
      </article>)}
    </fieldset>}
  </details>
}
