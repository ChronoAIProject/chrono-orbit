import { useEffect, useRef, useState } from 'react'
import { ChevronDown, ListChecks, RefreshCw } from 'lucide-react'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { launch, prepareLaunch } from './launch'
import type { Action, Launch, LaunchInput } from './launch'

type Props = { company: CompanyDetail; t: Record<string, string>; reload: () => void }

export function LaunchPanel({ company, t, reload }: Props) {
  const [row, setRow] = useState<Launch | null>()
  const [notice, setNotice] = useState('')
  const [busy, setBusy] = useState(false)
  const active = useRef<AbortController | null>(null)
  const pending = useRef<LaunchInput | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function run(action: Action, month?: number) {
    if (active.current) return
    const controller = new AbortController()
    const { signal } = controller
    active.current = controller
    setBusy(true)
    setNotice('')
    try {
      if (action === 'draft' && !pending.current) {
        pending.current = await prepareLaunch(company, month!, crypto.randomUUID(), signal)
      }
      const op = action === 'read' ? undefined : action === 'draft' ? pending.current! : row?.input
      const result = await launch(company, signal, action, op)
      if (signal.aborted) return
      if (result) pending.current = null
      setRow(result)
    } catch (cause) {
      if (signal.aborted) return
      if (cause instanceof CompanyError && (cause.status === 401 || cause.message === 'account_changed')) {
        reload()
        return
      }
      setRow(undefined)
      const status = cause instanceof CompanyError ? cause.status : 503
      if (status < 500) pending.current = null
      if (cause instanceof CompanyError && cause.message === 'launch_resources_unverified') {
        setNotice('launchUnverified')
      } else {
        setNotice(status === 403 || status === 404 ? 'launchRole' : status === 409 || status === 400 ? 'launchConflict' : 'launchUnknown')
      }
    } finally {
      if (active.current === controller) { active.current = null; setBusy(false) }
    }
  }
  const canManage = row?.input.subject === company.subject && row.state !== 'ready' && row.state !== 'cancelled'
  const now = new Date()
  const current = now.getFullYear() + '-' + String(now.getMonth() + 1).padStart(2, '0')
  return <details className="employee-keys launch-panel" aria-busy={busy}
    onToggle={event => { if (event.target === event.currentTarget && event.currentTarget.open) void run('read') }}>
    <summary><ListChecks size={19} />{t.launchTitle}<ChevronDown size={18} /></summary>
    <p>{t.launchIntro}</p>
    <div className="company-actions">
      {row && <strong role="status">{t['launch_' + row.state]}</strong>}
      <button className="company-link" disabled={busy} onClick={() => void run('read')}>
        <RefreshCw size={15} />{busy ? t.working : t.launchRead}
      </button>
    </div>
    {notice && <p role="alert">{t[notice]}</p>}
    {row === null && <form className="employee-fields" onSubmit={event => {
      event.preventDefault()
      const month = String(new FormData(event.currentTarget).get('period'))
      void run('draft', Number(month.replace('-', '')))
    }}>
      <label>{t.launchMonth}<input type="month" name="period" required readOnly={!!pending.current} disabled={busy}
        defaultValue={pending.current ? String(pending.current.period).replace(/^(....)/, '$1-') : current} /></label>
      <button className="primary-button" disabled={busy}>{pending.current ? t.repeat : t.launchDraft}</button>
    </form>}
    {row && <>
      <dl>
        <div><dt>{t.launchOperation}</dt><dd><code>{row.input.requestId}</code></dd></div>
        <div><dt>{t.launchVersion}</dt><dd>#{row.input.blueprintVersion}</dd></div>
        <div><dt>{t.launchMonth}</dt><dd>{row.input.period} · #{row.input.budgetRevision}</dd></div>
        <div><dt>{t.launchAvailable}</dt><dd>{row.plan.currency} {row.plan.available} / {row.plan.companyLimit}</dd></div>
        <div><dt>{t.launchOwner}</dt><dd><code>{row.organizationId}</code></dd></div>
        <div><dt>{t.launchWorkspace}</dt><dd>{row.workspaceName} · {row.keyPrefix}<br /><code>{row.externalId}</code>
          {row.workspaceId && <><br /><code>{row.workspaceId}</code></>}</dd></div>
      </dl>
      <h3>{t.launchResources}</h3>
      <ul>{row.plan.resources.map(resource => <li key={resource.key}>{resource.label}
        <code> · {resource.initial} {resource.transitions.join(' · ')}</code></li>)}</ul>
      {row.state === 'ready' && row.firstTask && <p>{t.launchTodo} <code>{row.firstTask.instanceId}</code></p>}
      <details>
        <summary>{t.launchHistory}<ChevronDown size={16} /></summary>
        <ol>{row.steps.map((step, i) => <li key={i}>{t['launchStep_' + step.stage] ?? step.stage}
          <code> · {new Date(step.at * 1000).toISOString()}</code></li>)}</ol>
      </details>
      {canManage && <>
        <p>{t.launchConsent}</p>
        <div className="company-actions">
          <button className="primary-button" disabled={busy} onClick={() => void run('confirm')}>
            {row.state === 'draft' ? t.launchConfirm : t.launchResume}
          </button>
          <button className="company-link" disabled={busy} onClick={() => void run('cancel')}>{t.launchCancel}</button>
        </div>
      </>}
    </>}
  </details>
}
