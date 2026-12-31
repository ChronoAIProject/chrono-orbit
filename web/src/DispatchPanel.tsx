import { useEffect, useRef, useState } from 'react'
import { ChevronDown, ListChecks } from 'lucide-react'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { dispatches } from './dispatch'
import type { Operation, Queue } from './dispatch'

type Props = { company: CompanyDetail; t: Record<string, string>; reload: () => void }

export function DispatchPanel({ company, t, reload }: Props) {
  const [queue, setQueue] = useState<Queue>()
  const [notice, setNotice] = useState('')
  const [busy, setBusy] = useState(false)
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function load(op?: Operation) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setNotice('')
    try {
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

  const jobs = new Map(queue?.pending.map(job => [job.key, job]))
  const tickets = new Map(queue?.tickets.map(row => [row.key, row]))
  const keys = new Set([...jobs.keys(), ...tickets.keys()])
  return <details className="employee-keys chart-panel dispatch-panel" aria-busy={busy}>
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
