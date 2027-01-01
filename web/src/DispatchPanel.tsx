import { useEffect, useRef, useState } from 'react'
import { ChevronDown, ListChecks } from 'lucide-react'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { dispatches, readDelivery, testChannel } from './dispatch'
import type { Delivery, Operation, Queue, Trial } from './dispatch'

type Props = { company: CompanyDetail; t: Record<string, string>; reload: () => void }

export function DispatchPanel({ company, t, reload }: Props) {
  const [queue, setQueue] = useState<Queue>()
  const [delivery, setDelivery] = useState<Delivery>()
  const [trial, setTrial] = useState<Trial>()
  const [notice, setNotice] = useState('')
  const [busy, setBusy] = useState(false)
  const active = useRef<AbortController | null>(null)
  const panel = useRef<HTMLDetailsElement>(null)
  useEffect(() => {
    if (location.hash === '#dispatch' && panel.current) {
      panel.current.open = true
      panel.current.scrollIntoView()
    }
  }, [])
  useEffect(() => () => active.current?.abort(), [])

  async function load(op?: Operation, ticket?: Queue['tickets'][number]) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setNotice('')
    setDelivery(undefined)
    setTrial(undefined)
    try {
      if (ticket) {
        const report = await readDelivery(company, ticket, controller.signal)
        if (!controller.signal.aborted) setDelivery(report)
        return
      }
      const next = await dispatches(company, controller.signal, op)
      if (!controller.signal.aborted) setQueue(next)
    } catch (error) {
      if (controller.signal.aborted) return
      setQueue(undefined)
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed' ||
          error.status === 404 || (error.status === 403 && error.message !== 'guild_person_required'))) {
        reload()
        return
      }
      setNotice(error instanceof CompanyError && t[error.message] ? t[error.message] : t.dispatch_unconfirmed)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  async function channel(report: Delivery, cmd?: Parameters<typeof testChannel>[2]) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setNotice('')
    setBusy(true)
    setTrial(undefined)
    try {
      const receipt = await testChannel(report, controller.signal, cmd)
      if (!controller.signal.aborted) setTrial(receipt)
    } catch (error) {
      if (controller.signal.aborted) return
      if (error instanceof CompanyError && (error.status === 401 || error.status === 404 ||
          error.message === 'account_changed' || (error.status === 403 && error.message !== 'test_channel_denied'))) {
        setDelivery(undefined)
        setQueue(undefined)
        reload()
        return
      }
      setNotice(error instanceof CompanyError && t[error.message] ? t[error.message] : t.dispatch_unconfirmed)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  const jobs = new Map(queue?.pending.map(job => [job.key, job]))
  const tickets = new Map(queue?.tickets.map(row => [row.key, row]))
  const keys = new Set([...jobs.keys(), ...tickets.keys()])
  return <details ref={panel} id="dispatch" className="employee-keys chart-panel dispatch-panel" aria-busy={busy}>
    <summary><ListChecks size={19} />{t.dispatchTitle}<ChevronDown size={18} /></summary>
    <p>{t.dispatchIntro}</p>
    <button className="company-link" disabled={busy} onClick={() => void load()}>{busy ? t.working : t.dispatchRead}</button>
    {notice && <p role="alert">{notice}</p>}
    {queue && !keys.size && <p role="status">{t.dispatchEmpty}</p>}
    {[...keys].map(key => {
      const job = jobs.get(key)
      const row = tickets.get(key)
      const author = job?.subject === company.subject
      const send = (action: Operation['action']) => row && void load({ key, workspaceId: row.workspaceId, chartVersion: row.chartVersion, action })
      return <article key={key} className="chart-section">
        <h3>{job ? job.role + ' · ' + job.step : row?.ticket || key} · {row?.status ?? t.dispatchPending}</h3>
        <code>{key}</code>
        {job && <dl>
          <div><dt>{t.dispatchGoal}</dt><dd>{job.goal}</dd></div>
          <div><dt>{t.dispatchCriteria}</dt><dd>{job.acceptance}</dd></div>
          <div><dt>{t.dispatchRun}</dt><dd>{job.run} · v{job.version} · {new Date(job.deadline * 1000).toLocaleString()}</dd></div>
          <div><dt>{t.dispatchParent}</dt><dd>{job.parent || '—'}</dd></div>
          <div><dt>{t.dispatchBlockers}</dt><dd>{job.blockers.join(' · ') || '—'}</dd></div>
        </dl>}
        {author && !row && <form className="employee-fields chart-entry" onSubmit={event => {
          event.preventDefault()
          const input = new FormData(event.currentTarget)
          void load({ key, workspaceId: String(input.get('workspaceId')).trim(), chartVersion: Number(input.get('version')), action: 'create' })
        }}>
          <label>{t.keyWorkspace}<input name="workspaceId" placeholder="wsp_…" required disabled={busy} /></label>
          <label>{t.chartActive}<input name="version" type="number" min="1" required disabled={busy} /></label>
          <button className="primary-button" disabled={busy}>{t.dispatchCreate}</button>
        </form>}
        {row && <>
          <dl>
            <div><dt>{t.deptId}</dt><dd>{row.departmentId} · {row.workspaceId} · v{row.chartVersion}</dd></div>
            <div><dt>{t.dispatchTicket}</dt><dd>{row.ticket || t.dispatch_unconfirmed} · #{row.revision}</dd></div>
            <div><dt>{t.dispatchHistory}</dt><dd>{row.movements.join(' → ') || '—'}</dd></div>
            <div><dt>{t.dispatchAttempts}</dt><dd>{row.runs.join(' · ') || '—'}</dd></div>
            {row.approval && <div><dt>{t.dispatchApproval}</dt><dd>{row.approval} · <code>{row.resultDigest}</code></dd></div>}
            {row.receipt && <div><dt>{t.dispatchReceipt}</dt><dd>{row.receipt.instance} · #{row.receipt.revision}</dd></div>}
          </dl>
          {row.receipt && row.approval && <button className="company-link" disabled={busy}
            onClick={() => delivery?.key === key ? setDelivery(undefined) : void load(undefined, row)}>
            {delivery?.key === key ? t.dispatchHide : t.dispatchReadDelivery}
          </button>}
          {delivery?.key === key && <section className="dispatch-delivery">
            <p>{t.dispatchCostPending} · {t.dispatchUnpriced} {delivery.runsOfUnknownCost ?? '—'}</p>
            {delivery.submissions.map(s => <section key={s.run}>
              <h4>#{s.fence} · {s.verdict === 'approve' ? t.dispatchApproved : t.dispatchReturned}</h4>
              <p>{s.summary}</p>
              <dl>
                <div><dt>{t.dispatchAuthor}</dt><dd>{s.holder} · {s.run}</dd></div>
                <div><dt>{t.dispatchReviewer}</dt><dd>{s.reviewer} · {s.review}</dd></div>
                {s.feedback && <div><dt>{t.dispatchFeedback}</dt><dd>{s.feedback}</dd></div>}
                <div><dt>{t.dispatchTokens}</dt><dd>{s.inputTokens ?? '—'} / {s.outputTokens ?? '—'}</dd></div>
                <div><dt>{t.dispatchCostSource}</dt><dd>{s.spendSource} · {s.spendMicros ?? '—'}</dd></div>
              </dl>
            </section>)}
            <section className="trial-channel">
              <h4>{t.trialTitle}</h4>
              <p>{t.trialScope}</p>
              <button className="company-link" disabled={busy} onClick={() => void channel(delivery)}>{t.trialRead}</button>
              {trial?.key === key && <>
                <p role="status">{t.trialCount} {trial.count}</p>
                {trial.target ? <>
                  <p>{t.trialConnection} <code>{trial.target.serviceId}</code> · {trial.target.period}</p>
                  {trial.postedAt ? <p>{t.trialPosted} {new Date(trial.postedAt * 1000).toLocaleString()}</p> :
                    <button className="primary-button" disabled={busy}
                      onClick={() => void channel(delivery, { action: 'deliver', serviceId: trial.target!.serviceId, period: trial.target!.period })}>
                      {t.trialDeliver}
                    </button>}
                </> : <form className="employee-fields chart-entry" onSubmit={event => {
                  event.preventDefault()
                  const data = new FormData(event.currentTarget)
                  void channel(delivery, { action: 'prepare', serviceId: String(data.get('trialService')).trim(),
                    period: Number(String(data.get('trialPeriod')).replace('-', '')) })
                }}>
                  <label>{t.trialConnection}<input name="trialService" placeholder="UUID" required disabled={busy}/></label>
                  <label>{t.trialPeriod}<input name="trialPeriod" type="month" required disabled={busy}/></label>
                  <button className="primary-button" disabled={busy}>{t.trialPrepare}</button>
                </form>}
              </>}
            </section>
          </section>}
          {!row.receipt && <div className="company-actions">
            {author && !row.ticket && <button className="company-link" disabled={busy} onClick={() => send('create')}>{t.repeat}</button>}
            {author && row.status === 'backlog' && <button className="primary-button" disabled={busy} onClick={() => send('start')}>{t.dispatchStart}</button>}
            {row.ticket && <button className="company-link" disabled={busy} onClick={() => send('reconcile')}>{t.dispatchSync}</button>}
          </div>}
        </>}
      </article>
    })}
  </details>
}
