import { useEffect, useRef, useState } from 'react'
import type { FormEvent } from 'react'
import { BriefcaseBusiness, ChevronDown } from 'lucide-react'
import { MemoryPanel } from './MemoryPanel'
import { DutyPanel } from './DutyPanel'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { staffing, staffingRoute, trialSamples, readChecks, parsePairs } from './staffing'
import type { Job, StaffingView, StaffingAction, StaffingCommand, Route } from './staffing'
import type { AppointmentRef } from './mandates'

type Props = { company: CompanyDetail; t: Record<string, string>; reload: () => void }
const date = (unix: number) => new Date(unix * 1000).toLocaleString()

function Checks({ t }: Pick<Props, 't'>) {
  const [rows, setRows] = useState([0])
  return <fieldset className="employee-fields">
    <legend>{t.staffTrial}</legend>
    {rows.map((id, i) => <div className="chart-entry" key={id}>
      <label>{t.staff_samples} {i + 1}<input name="prompt" required /></label>
      <label>{t.staff_expected}<input name="expected" required /></label>
      <button type="button" className="company-link" disabled={rows.length === 1}
        onClick={() => setRows(rows.filter(row => row !== id))}>{t.chartRemove}</button>
    </div>)}
    <div className="chart-entry">
      <button type="button" className="company-link" disabled={rows.length >= 32}
        onClick={() => setRows([...rows, rows[rows.length - 1] + 1])}>{t.chartAdd}</button>
      <label>{t.staff_pass}<input name="pass" type="number" min={1} max={rows.length} required /></label>
    </div>
  </fieldset>
}

export function StaffingPanel({ company, t, reload }: Props) {
  const [workspace, setWorkspace] = useState('')
  const [view, setView] = useState<StaffingView>()
  const [jobId, setJobId] = useState('')
  const [pending, setPending] = useState<StaffingCommand>()
  const [route, setRoute] = useState<Route>()
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function run(input?: StaffingCommand, job?: Pick<Job, 'id' | 'scope'>) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setNotice('')
    setRoute(undefined)
    if (input) setPending(input)
    try {
      if (job) {
        const result = await staffingRoute(company, workspace, controller.signal, { position: job.id, scope: job.scope })
        if (result.revision !== view?.revision) throw new CompanyError(409, 'staffing_conflict')
        if (!controller.signal.aborted) setRoute(result)
      } else {
        const result = await staffing(company, workspace, controller.signal, input)
        if (controller.signal.aborted) return
        setView(result)
        setPending(undefined)
        if (input?.change.kind === 'approve') setJobId(input.change.position.id)
        else if (!jobId) setJobId(result.positions[0]?.job.id ?? '')
      }
    } catch (error) {
      if (controller.signal.aborted) return
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed')) {
        reload()
        return
      }
      if (error instanceof CompanyError && error.status < 500) setPending(undefined)
      setNotice(error instanceof CompanyError && t[error.message] ? t[error.message] : t.staffing_unconfirmed)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }
  function save(change: StaffingAction) {
    if (!view || pending || busy) return
    void run({ requestId: crypto.randomUUID(), expectedRevision: view.revision, change })
  }
  function form(action: (v: (name: string) => string, data: FormData) => StaffingAction) {
    return (e: FormEvent<HTMLFormElement>) => {
      e.preventDefault()
      const data = new FormData(e.currentTarget)
      try { save(action(name => String(data.get(name) ?? '').trim(), data)) } catch { setNotice(t.invalid_staffing) }
    }
  }
  const field = (name: string, type = 'text', min?: number, placeholder?: string, optional = false) =>
    <label key={name}>{t['staff_' + name]}<input name={name} type={type} min={min} placeholder={placeholder} required={!optional} /></label>
  const selected = view?.positions.find(p => p.job.id === jobId)
  const job = selected?.job
  const checks = job && trialSamples(job.samples) ? job.samples : undefined
  const appointments = view?.appointments.filter(a => a.position === jobId) ?? []
  const trials = view?.trials.filter(v => v.position === jobId) ?? []
  return <details className="employee-keys chart-panel staffing-panel" aria-busy={busy}>
    <summary><BriefcaseBusiness size={19} />{t.staffTitle}<ChevronDown size={18} /></summary>
    <p>{t.staffHint}</p>
    <form className="chart-entry" onSubmit={e => { e.preventDefault(); void run() }}>
      <label>{t.keyWorkspace}<input name="workspace" placeholder="wsp_…" value={workspace} required disabled={busy || !!pending}
        onChange={e => { setView(undefined); setJobId(''); setNotice(''); setRoute(undefined); setWorkspace(e.target.value.trim()) }} /></label>
      <button className="company-link" disabled={busy}>{busy ? t.working : t.staffRead}</button>
    </form>
    {notice && <p role="alert">{notice}</p>}
    {pending && !busy && <button className="company-link" onClick={() => void run(pending)}>{t.repeat} · {pending.requestId}</button>}
    {view && <fieldset className="employee-fields" disabled={busy || !!pending}>
      <div className="company-actions" role="status">
        <strong>{t.staffRevision} #{view.revision}</strong>
        <span>{t.staffPositions} {view.positions.filter(p => !p.retired).length}</span>
        <span>{t.staffPeople} {new Set(view.appointments.filter(a => a.until === null).map(a => a.agentId)).size}</span>
        <span>{t.staffTerms} {view.appointments.length}</span>
      </div>
      <details className="staff-approve" key={view.revision} open={!view.positions.length}>
        <summary>{t.staffApprove}</summary>
        <p>{t.staffCeiling}</p>
        <form onSubmit={form((v, data) => ({ kind: 'approve', position: {
          id: v('id'), node: v('node'), version: Number(v('version')), title: v('title'), scope: v('scope'),
          need: v('need'), seats: Number(v('seats')), budgetMinor: Number(v('budget')), qualification: v('qualification'),
          excludes: v('excludes').split(',').map(id => id.trim()).filter(Boolean),
          skills: parsePairs(v('skills')).map(([name, version]) => ({ name, version })),
          services: parsePairs(v('services')).map(([serviceId, endpointId]) => ({ serviceId, endpointId })),
          samples: readChecks(data), pass: Number(v('pass')),
        } }))}>
          <div className="chart-entry">
            {field('id')}{field('title')}{field('node')}{field('version', 'number', 1)}
            {field('need')}{field('qualification')}{field('scope')}{field('seats', 'number', 0)}{field('budget', 'number', 1)}
            {field('excludes', 'text', undefined, undefined, true)}{field('skills', 'text', undefined, undefined, true)}
            {field('services', 'text', undefined, 'UUID@UUID', true)}
          </div>
          <Checks t={t} />
          <button className="primary-button">{t.staffApprove}</button>
        </form>
      </details>
      {view.positions.length > 0 && <label className="chart-entry">{t.staffPositions}
        <select name="position" value={jobId} onChange={e => { setJobId(e.target.value); setRoute(undefined) }}>
          {view.positions.map(p => <option key={p.job.id} value={p.job.id}>{p.job.title} · {p.job.id}{p.retired ? ' · ' + t.staffRetired : ''}</option>)}
        </select>
      </label>}
      {job && selected && <section key={job.id + ':' + view.revision} className="staff-summary">
        <h3>{job.title} · {appointments.filter(a => a.until === null).length}/{job.seats}</h3>
        <p>{job.need} · {job.qualification} · {job.scope}</p>
        <p>{t.staff_node} <code>{job.node}</code> #{job.version} · <code>{selected.departmentId}</code></p>
        <p>{t.staff_budget} {job.budgetMinor} · {t.staff_excludes} {job.excludes.join(', ') || '—'}</p>
        <p>{t.staff_skills} {job.skills.map(s => s.name + '@' + s.version).join(', ') || '—'}</p>
        <p>{t.staff_services} {job.services.map(s => s.serviceId + '@' + s.endpointId).join(', ') || '—'}</p>
        {!selected.retired && <>
          <form className="chart-entry" onSubmit={form(v => ({ kind: 'resize', position: job.id, seats: Number(v('seats')) }))}>
            {field('seats', 'number', 0)}<button className="company-link">{t.staffResize}</button>
          </form>
          <h3>{t.staffTrial}</h3>
          <p>{checks ? t.staffSynthetic : t.staffArchivedTrial}</p>
          {checks && <form onSubmit={form(v => ({ kind: 'trial', position: job.id, agentId: v('agent'), evidence: v('evidence'),
            validUntil: Math.floor(Date.parse(v('expiry')) / 1000), answers: checks.map((_, i) => v('sample' + i)),
          }))}>
            <div className="chart-entry">
              {field('agent', 'text', undefined, 'agt_…')}{field('evidence')}{field('expiry', 'datetime-local')}
              {checks.map((s, i) => <label key={i}>{s.prompt}<input required name={'sample' + i} /></label>)}
            </div>
            <button className="company-link">{t.staffScore}</button>
          </form>}
        </>}
        {trials.map(trial => <article key={trial.id}>
          <strong>{trial.score}/{job.samples.length} · {t.staff_pass} {job.pass}</strong> <code>{trial.agentId}</code>
          <p>{trial.evidence} · {t.staff_expiry} {date(trial.validUntil)}</p>
          {!selected.retired && trial.score >= job.pass && !appointments.some(a => a.trial === trial.id) &&
            <form className="chart-entry" onSubmit={form(v => ({ kind: 'hire', trial: trial.id, share: Number(v('share')), costMinor: Number(v('cost')) }))}>
              {field('share', 'number', 1)}{field('cost', 'number', 0)}
              <button className="company-link">{t.staffHire}</button>
            </form>}
        </article>)}
        <h3>{t.staffTerms}</h3>
        {appointments.map(a => <article key={a.id}>
          <strong>{a.share}%</strong> <code>{a.agentId}</code>
          <p>{t.mAppointment} <code>{a.id}</code> · {t.mScope} <strong>{job.scope}</strong></p>
          {a.onboardedAt && a.until === null && !selected.retired && <details>
            <summary>{t.mShare}</summary>
            <p>{t.mShareHint}</p>
            <textarea aria-label={t.mShare} rows={4} readOnly onFocus={e=>e.target.select()}
              value={JSON.stringify({organizationId:company.organizationId,workspaceId:view.workspaceId,
                agentId:a.agentId,appointmentId:a.id,scope:job.scope} satisfies AppointmentRef)} />
          </details>}
          <p>{date(a.from)} → {a.until !== null ? date(a.until) : t.staffOpen}</p>
          {a.onboardedAt ? <p>{t.staffChecked} · {date(a.onboardedAt)}</p> : a.until === null &&
            <button className="company-link" onClick={() => save({ kind: 'onboard', appointment: a.id })}>{t.staffOnboard}</button>}
        </article>)}
        {!selected.retired && <div className="company-actions">
          <button className="company-link" onClick={() => void run(undefined, job)}>{t.staffRoute}</button>
          <details><summary>{t.staffRetire}</summary><p>{t.staffEndHint}</p>
            <button className="company-link" onClick={() => save({ kind: 'retire', position: job.id })}>{t.staffEnd}</button>
          </details>
        </div>}
        {route && <p role="status">{route.state === 'ready' ? route.agents.join(', ') : t.staffWait}</p>}
      </section>}
      <details className="duty-details">
        <summary>{t.dutyTitle}</summary>
        <DutyPanel key={view.workspaceId} company={company} view={view} t={t} save={save} reload={reload} replay={input => void run(input)} />
      </details>
      {!busy && !pending && <MemoryPanel key={[view.workspaceId, view.revision, jobId].join(':')}
        company={company} t={t} view={view} appointments={appointments} reload={reload} />}
      <details><summary>{t.staffHistory}</summary>{view.history.map(({ input, receipt }) => <p key={receipt.requestId}>
        #{receipt.revision} · {date(receipt.at)} · {input.change.kind === 'duty' ? input.change.order.kind : input.change.kind} · <code>{input.subject}</code> · <code>{receipt.requestId}</code>
      </p>)}</details>
    </fieldset>}
  </details>
}
