import { useEffect, useRef, useState } from 'react'
import type { FormEvent } from 'react'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import type { StaffingAction, StaffingView, StaffingCommand } from './staffing'
import { categories, handover, inventory, scheduleSummary } from './duty'
import type { Handover, DutyOrder } from './duty'

type Props = {
  company: CompanyDetail; view: StaffingView; t: Record<string, string>
  save: (change: StaffingAction) => void; reload: () => void; replay: (command: StaffingCommand) => void
}

export function DutyPanel({ company, view, t, save, reload, replay }: Props) {
  const { duty, appointments } = view
  const open = appointments.filter(a => a.until === null)
  const existing = new Set(open.map(a => a.agentId))
  const past = new Map(appointments.filter(a => !existing.has(a.agentId) && !duty.departed.includes(a.agentId)).map(a => [a.agentId, a]))
  const choices = [...open, ...past.values()]
  const [id, setId] = useState(choices[0]?.id)
  const [leave, setLeave] = useState(false)
  const [result, setResult] = useState<Handover>()
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const active = useRef<AbortController | null>(null)
  useEffect(() => {
    setResult(undefined)
    setLeave(false)
    setError('')
    setBusy(false)
    return () => { active.current?.abort(); active.current = null }
  }, [view.revision])
  const current = choices.find(a => a.id === id) ?? (id ? undefined : choices[0])
  const suspended = (agent: string) => duty.suspended.includes(agent)
  const name = (appointment: string) => appointments.find(a => a.id === appointment)?.agentId ?? appointment
  const local = (time: number) => new Date(time * 1000).toLocaleString(undefined, {
    timeZone: duty.zone ?? 'UTC', timeZoneName: 'short',
  })
  const send = (order: DutyOrder) => save({ kind: 'duty', order })
  function form(make: (value: (key: string) => string) => DutyOrder) {
    return (e: FormEvent<HTMLFormElement>) => {
      e.preventDefault()
      const data = new FormData(e.currentTarget)
      setError('')
      try { send(make(key => String(data.get(key) ?? '').trim())) } catch { setError(t.dutyInvalid) }
    }
  }
  async function audit(row: typeof duty.cases[number]) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setResult(undefined)
    setError('')
    setBusy(true)
    try {
      const fresh = await handover(company, view.workspaceId, row, view.revision, controller.signal)
      if (fresh.waiting !== row.items.filter(item => !item.owner).length ||
        fresh.scheduleSlots.some(id => !duty.slots.some(slot => slot.id === id &&
          (!row.appointment || slot.appointment === row.appointment || slot.delegate === row.appointment)))) {
        throw new CompanyError(503, 'staffing_unconfirmed')
      }
      if (!controller.signal.aborted) setResult(fresh)
    } catch (e) {
      if (controller.signal.aborted) return
      if (e instanceof CompanyError && (e.status === 401 || e.message === 'account_changed')) reload()
      else setError(e instanceof CompanyError && t[e.message] ? t[e.message] : t.staffing_unconfirmed)
    } finally {
      if (!controller.signal.aborted) { active.current = null; setBusy(false) }
    }
  }
  const previous = view.history.find(({ input }) => input.change.kind === 'duty' &&
    input.change.order.kind === 'stopOffers' && input.change.order.case === result?.case &&
    input.change.order.guildRevision === result.guildRevision)?.input
  return <fieldset className="staff-summary duty-panel" disabled={busy} aria-busy={busy}>
    {!appointments.length && <p>{t.dutyEmpty}</p>}
    {choices.length > 0 && <label className="chart-entry">{t.dutyWho}
      <select value={current?.id ?? ''} name="appointment" onChange={e => { setId(e.target.value); setLeave(false); setError('') }}>
        {!current && <option disabled value="">—</option>}
        {choices.map(a => <option key={a.id} value={a.id}>
          {a.position} · {a.agentId}{a.until !== null ? ' · ' + t.staffRetired : suspended(a.agentId) ? ' · ' + t.dutyFrozen : ''}
        </option>)}
      </select>
    </label>}
    {current && <section key={current.id + view.revision}>
      {current.until === null && <>
        {current.onboardedAt && !suspended(current.agentId) && <>
          <p>{t.dutyZoneHint}</p><p>{t.dutyCalendar}</p>
          <form className="chart-entry duty-schedule" onSubmit={form(v => leave
            ? { kind: 'leave', appointment: current.id, delegate: v('delegate') || null, start: v('start'), end: v('end') }
            : { kind: 'shift', appointment: current.id, zone: v('zone'), start: v('start'), end: v('end') })}>
            <label>{t.dutyZone}<input required name="zone" defaultValue={duty.zone ?? ''} readOnly={!!duty.zone} placeholder="Asia/Shanghai" /></label>
            <label>{t.dutyKind}<select name="event" value={leave ? 'leave' : 'shift'} onChange={e => setLeave(e.target.value === 'leave')}>
              <option value="shift">{t.dutyShift}</option>
              <option value="leave" disabled={!duty.zone}>{t.dutyLeave}</option>
            </select></label>
            <label>{t.dutyStart}<input name="start" type="datetime-local" required /></label>
            <label>{t.dutyEnd}<input name="end" type="datetime-local" required /></label>
            {leave && <label>{t.dutyDelegate}<select name="delegate">
              <option value="">{t.dutyNobody}</option>
              {choices.filter(a => a.position === current.position && a.agentId !== current.agentId &&
                a.until === null && a.onboardedAt && !suspended(a.agentId)).map(a =>
                <option key={a.id} value={a.id}>{a.agentId}</option>)}
            </select></label>}
            <button className="company-link">{t.dutyPublish}</button>
          </form>
        </>}
        <button type="button" className="company-link" onClick={() => send({
          kind: suspended(current.agentId) ? 'resume' : 'suspend', agentId: current.agentId,
        })}>{suspended(current.agentId) ? t.dutyResume : t.dutyFreeze}</button>
      </>}
      <details className="duty-close">
        <summary>{current.until === null && t.dutyEndRole + ' / '}{t.dutyExit}</summary>
        <p>{t.dutyExitHint}</p>
        <form onSubmit={form(v => v('endType') === 'transfer'
          ? { kind: 'transfer', appointment: current.id, items: inventory(v('inventory')) }
          : { kind: 'exit', agentId: current.agentId, items: inventory(v('inventory')) })}>
          <label className="chart-entry">{t.dutyWho}
            <select name="endType" defaultValue="" required>
              <option disabled value="">—</option>
              {current.until === null && <option value="transfer">{t.dutyEndRole} · {current.position}</option>}
              <option value="exit">{t.dutyExit} · {current.agentId}</option>
            </select>
          </label>
          <p>{categories.map(k => k + ' ' + t['duty_' + k]).join(' · ')}</p>
          <label>{t.dutyInventory}<textarea name="inventory" rows={3} placeholder="asset laptop-2" /></label>
          <button className="company-link employee-revoke">{t.dutyConfirm}</button>
        </form>
      </details>
    </section>}
    {error && <p role="alert">{error}</p>}
    {duty.slots.length > 0 && <h3>{t.dutyKind} · {duty.zone}</h3>}
    {duty.slots.map(s => <article key={s.id} className="duty-slot">
      <strong>{s.leave ? t.dutyLeave : t.dutyShift} · {s.position}</strong> <code>{name(s.appointment)}</code> · <code>{s.id}</code>
      <p>{local(s.from)} → {local(s.until)}</p>
      {s.leave && <p>{t.dutyDelegate} · {s.delegate ? name(s.delegate) : t.dutyNobody}</p>}
      {s.cancelled ? t.dutyCancelled :
        <button type="button" className="company-link" onClick={() => send({ kind: 'cancel', slot: s.id })}>{t.dutyCancel}</button>}
    </article>)}
    {duty.cases.map(c => <section key={c.id} className="duty-case">
      <h3>{c.appointment ? t.dutyEndRole : t.dutyExit} · {local(c.at)}</h3>
      <code>{c.agentId} · {c.id}</code>
      <p className="company-notice">{t.dutyWarning}</p>
      <button type="button" className="company-link" onClick={() => void audit(c)}>{t.dutyAudit}</button>
      {result?.case === c.id && result.revision === view.revision && <div role="status">
        <p>{t.dutySlotHistory} · {result.scheduleSlots.join(', ') || '—'}</p>
        {c.appointment && <p>{t.dutyWorkspaceScope}</p>}
        <strong>{t.dutyPending} {result.waiting} · {t.dutyGuildKeys} {result.guildKeys}</strong>
        <p>{result.guildDisabled ? t.dutyGuildOff : t.dutyGuildOn} · {result.localKeyClosed ? t.dutyLocalOff : t.dutyLocalOn}</p>
        {!c.appointment && <>
          <p>{scheduleSummary(result, t)}</p>
          {result.guildSchedules?.map(s => <p key={s.id}><code>{s.id}</code> #{s.revision} · {s.role === 'assignee' ? t.dutyAssignee : t.dutyReviewer}</p>)}
        </>}
        <p>{t.duty_work} · {result.openWork.join(', ') || '—'}</p>
        <p>{t.duty_openAsks} · {result.openAsks.join(', ') || '—'}</p>
        <p>{t.dutyActiveRuns} · {result.activeRuns ?? '—'} · {t.beRevision} #{result.guildRevision}</p>
        <p>{t.duty_run} · {result.runs.join(', ') || '—'}</p>
        <p>{t.dutyUnresolved} · {result.unresolved.map(k => t['duty_' + k] ?? k).join(', ')}</p>
        {!c.appointment && !result.guildDisabled && duty.departed.includes(c.agentId) &&
          <details className="duty-stop">
            <summary>{t.dutyStop}</summary>
            <p>{t.dutyStopHint}</p>
            {previous ? previous.subject === company.subject
              ? <button type="button" className="company-link" onClick={() => replay(previous)}>{t.dutyStopReplay}</button>
              : <p>{t.dutyStopOther}</p>
              : <button type="button" className="company-link employee-revoke" onClick={() =>
                send({ kind: 'stopOffers', case: c.id, guildRevision: result.guildRevision })}>{t.dutyStopConfirm}</button>}
          </details>}
      </div>}
      {c.items.map((row, item) => <article key={item + ':' + row.recipient}>
        <strong>{t['duty_' + row.category]} · {row.reference ?? t.dutyNeeds}</strong>
        {row.owner ? <p>{t.dutyOwner} <code>{row.owner}</code> · {t.dutyEvidence} {row.evidence}</p> : <>
          <p>{t.dutyHandler} <code>{row.handler}</code></p>
          {row.recipient && <p>{t.dutyRecipient} <code>{row.recipient}</code></p>}
          <form className="chart-entry" onSubmit={form(v => ({ kind: 'assign', case: c.id, item, recipient: v('recipient') }))}>
            <label>{t.dutyActor}<input required name="recipient" /></label><button className="company-link">{t.dutyAssign}</button>
          </form>
          {row.recipient === company.subject && <form className="chart-entry" onSubmit={form(v => ({ kind: 'accept', case: c.id, item, evidence: v('receipt') }))}>
            <label>{t.dutyEvidence}<input required name="receipt" /></label><button className="company-link">{t.dutyAccept}</button>
          </form>}
        </>}
      </article>)}
    </section>)}
  </fieldset>
}
