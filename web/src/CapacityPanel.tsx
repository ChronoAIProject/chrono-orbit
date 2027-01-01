import { useEffect, useRef, useState } from 'react'
import { CalendarRange, ChevronDown } from 'lucide-react'
import { CompanyError, equalFields } from './companies'
import type { CompanyDetail } from './companies'
import { capacityRecovery, readCapacity, scheduleCapacity } from './capacity'
import type { CapacityCommand, CapacityReceipt, CapacityView, Schedule, SupplyPeriod, FirmOrder } from './capacity'

type Labels = Record<string, string>
type Props = { company: CompanyDetail; t: Labels; reload: () => void }
const period = (through = ''): SupplyPeriod => ({ through, forecast: 0, wip: 0, material: 0, late: 0, equipment: 0, outage: 0 })
const order = (due: string): FirmOrder => ({ id: '', due, quantity: 1, converted: 0, priority: 1, lateMinor: 0, outsideMinor: null })
const fresh = (year: number): Schedule => ({
  start: year + '-01-01', freezeUntil: year + '-01-01', resource: '', unit: '', source: '', reason: '', stock: 0,
  service: null, periods: [period(year + '-01-31')], orders: [],
})

function Outcome({ row, previous, t }: { row: CapacityReceipt; previous?: CapacityReceipt; t: Labels }) {
  const { schedule } = row.input
  return <section className="staff-summary capacity-result">
    <strong>{row.input.publish ? t.cpPublished : t.cpEstimate} · v{row.revision} · {schedule.resource} ({schedule.unit})</strong>
    <p>{t.cpBasis} v{row.basis.planVersion} · {schedule.source} · {schedule.reason}</p>
    {row.frozen && <p role="alert">{t.cpFrozen}</p>}
    <div className="capacity-balances">
      {row.balances.map(b => <article key={b.through}>
        <strong>{b.through}</strong>
        <p>{t.cpDemand} {b.demand} · {t.cpForecast} {b.forecast} + {t.cpFirm} {b.firm} − {t.cpConverted} {b.converted} + {t.cpBacklog} {b.backlog}</p>
        <p>{t.cpAvailable} {b.opening} + {b.wip} + {b.capacity} · {t.cpClosing} {b.closing}</p>
        <strong>{t.cpPromised} {b.promised} · {t.cpForecastCover} {b.forecastCover}</strong>
        {!!b.gap && <p className="capacity-gap">{schedule.service ? t.cpStaff : t.cpReplenish} {b.gap} {schedule.unit}</p>}
      </article>)}
    </div>
    <p>{row.basis.currency} · {t.cpCosts}</p>
    {row.affected.length > 0 && <strong>{t.cpAffected} {row.affected.join(', ')}</strong>}
    {row.commitments.map(c => {
      const old = previous?.commitments.find(v => v.id === c.id)
      return <article key={c.id}>
        <strong>{c.id} · {c.due} · {t.cpOnTime} {c.onTime}/{c.quantity}</strong>
        <p>{c.allocations.map(a => a.through + ' × ' + a.quantity).join(' · ')} {c.remaining > 0 && t.cpRemaining + ' ' + c.remaining}</p>
        <p>{t.cpComplete} {old && (old.completeBy ?? '…') + ' → '}{c.completeBy ?? '…'} · {t.cpDelay} {old && old.lateMinor + ' → '}{c.lateMinor} · {t.cpOutside} {c.outsideMinor ?? '—'}</p>
      </article>
    })}
    {row.input.publish && <small>{row.input.requestId}</small>}
  </section>
}

export function CapacityPanel({ company, t, reload }: Props) {
  const [year, setYear] = useState(new Date().getUTCFullYear())
  const [view, setView] = useState<CapacityView>()
  const [draft, setDraft] = useState(() => fresh(year))
  const [preview, setPreview] = useState<CapacityReceipt>()
  const [pending, setPending] = useState<CapacityCommand>()
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])
  const last = view?.history.at(-1)
  async function run(input?: CapacityCommand) {
    if (active.current) return
    const task = new AbortController()
    active.current = task
    setBusy(true)
    setMessage('')
    setPreview(undefined)
    let acknowledged = false
    try {
      const saved = capacityRecovery(company, year)
      if (input?.publish) { saved.save(input); setPending(input) }
      const row = input && await scheduleCapacity(company, year, task.signal, input)
      if (row && !input.publish) { setPreview(row); return }
      acknowledged = !!row
      const result = await readCapacity(company, year, task.signal)
      if (task.signal.aborted) return
      if (row && !result.history.some(r => equalFields(r, row))) throw new CompanyError(503, 'unconfirmed')
      const original = saved.read()
      if (original) {
        const recovered = result.history.find(r => equalFields(r.input, original))
        if (!recovered) {
          setView(undefined)
          setPending(original)
          setMessage(t.cpUnknown)
          return
        }
        saved.clear(original)
        setMessage(t.cpPublished + ' v' + recovered.revision)
      }
      setPending(undefined)
      setView(result)
      setDraft({ ...(result.history.at(-1)?.input.schedule ?? fresh(year)), reason: '' })
    } catch (error) {
      if (task.signal.aborted) return
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed')) { reload(); return }
      if (error instanceof CompanyError && [403, 404].includes(error.status)) setView(undefined)
      if (error instanceof CompanyError && error.status < 500 && !acknowledged) {
        if (input?.publish) capacityRecovery(company, year).clear(input)
        setPending(undefined)
        setMessage(error.message === 'capacity_frozen' ? t.cpFrozen : error.status === 422 ? t.cpBad : error.status === 409 && error.message === 'capacity_changed' ? t.cpStale : t.cpDenied)
      } else setMessage(t.cpUnknown)
    } finally {
      if (!task.signal.aborted) { active.current = null; setBusy(false) }
    }
  }
  function submit(publish: boolean) {
    if (!view || (publish && (!preview || preview.frozen || !equalFields(preview.input.schedule, draft)))) return
    const { subject, issuer, organizationId } = company
    void run({ issuer, subject, organizationId, requestId: crypto.randomUUID(), expectedRevision: view.revision,
      planVersion: view.basis.planVersion, edition: view.basis.edition, staffingRevision: publish ? preview!.staffingRevision : null, schedule: draft, publish })
  }
  function edit(patch: Partial<Schedule>) {
    setDraft({ ...draft, ...patch })
    setPreview(undefined)
    setMessage('')
  }
  const number = (label: string, value: number, change: (v: number) => void, min = 0, max = 1000000) =>
    <label key={label}>{label}<input type="number" min={min} max={max} required value={value} onChange={e => change(Number(e.target.value))} /></label>
  const field = (label: string, value: string, change: (v: string) => void, type = 'text', locked = false) =>
    <label key={label}>{label}<input type={type} required value={value} readOnly={locked} maxLength={128} onChange={e => change(e.target.value)} /></label>
  const pool = draft.service
  return <details className="employee-keys chart-panel staffing-panel capacity-panel" aria-busy={busy}>
    <summary><CalendarRange size={19} />{t.cpTitle}<ChevronDown size={18} /></summary>
    <p>{t.cpIntro}</p>
    <form className="chart-entry" onSubmit={e => { e.preventDefault(); void run() }}>
      <label>{t.cpYear}<input type="number" min={1000} max={9999} value={year} required disabled={busy || !!pending}
        onChange={e => { setView(undefined); setPreview(undefined); setMessage(''); setYear(Number(e.target.value)) }} /></label>
      <button className="company-link" disabled={busy || !!pending}>{busy ? t.working : t.cpRead}</button>
    </form>
    {message && <p role="status">{message}</p>}
    {pending && !busy && <button className="company-link" onClick={() => void run(pending)}>{t.repeat} · {pending.requestId}</button>}
    {view && <>
      <p>{t.cpBasis} v{view.basis.planVersion} · {t.cpIndex} {view.basis.demand} · {view.basis.currency} · {t.cpSchedule} v{view.revision}</p>
      {view.history.map((row, i) => <details key={row.revision}><summary>v{row.revision} · {row.input.schedule.reason}</summary>
        <Outcome row={row} previous={view.history[i - 1]} t={t} /></details>)}
      <form onSubmit={e => { e.preventDefault(); submit(false) }}>
        <fieldset className="employee-fields" disabled={busy || !!pending}>
          <legend>{t.cpEdit}</legend>
          <div className="chart-entry">
            <label>{t.cpMode}<select disabled={!!last} value={pool ? 'time' : 'goods'} onChange={e => edit({
              service: e.target.value === 'time' ? { workspaceId: '', skill: '', version: '' } : null,
              unit: e.target.value === 'time' ? 'min' : '', stock: 0, periods: draft.periods.map(p => ({ ...period(p.through), forecast: p.forecast })),
            })}><option value="goods">{t.cpGoods}</option><option value="time">{t.cpTime}</option></select></label>
            {field(t.cpResource, draft.resource, resource => edit({ resource }), 'text', !!last)}
            {field(t.cpUnit, draft.unit, unit => edit({ unit }), 'text', !!last || !!pool)}
            {pool ? (['workspaceId', 'skill', 'version'] as const).map(k => field(t['cp_' + k], pool[k], value => edit({ service: { ...pool, [k]: value } }), 'text', !!last))
              : number(t.cpStock, draft.stock, stock => edit({ stock }))}
            {field(t.cpStart, draft.start, start => edit({ start }), 'date', !!last)}
            {field(t.cpFreeze, draft.freezeUntil, freezeUntil => edit({ freezeUntil }), 'date')}
            {field(t.cpSource, draft.source, source => edit({ source }))}
            {field(t.cpReason, draft.reason, reason => edit({ reason }))}
          </div>
          <p>{pool ? t.cpHours : t.cpLimit}</p>
          {draft.periods.map((p, i) => {
            const update = (patch: Partial<SupplyPeriod>) => edit({ periods: draft.periods.map((r, j) => i === j ? { ...r, ...patch } : r) })
            return <div className="chart-entry" key={i}>
              {field(t.cpThrough, p.through, through => update({ through }), 'date')}
              {number(t.cpForecast, p.forecast, forecast => update({ forecast }))}
              {!pool && (['wip', 'material', 'late', 'equipment', 'outage'] as const).map(k => number(t['cp_' + k], p[k], n => update({ [k]: n })))}
              {draft.periods.length > 1 && <button type="button" className="company-link" onClick={() => edit({ periods: draft.periods.filter((_, j) => i !== j) })}>{t.cpRemove}</button>}
            </div>
          })}
          <button type="button" className="company-link" disabled={draft.periods.length >= 52} onClick={() => edit({ periods: [...draft.periods, period()] })}>{t.cpAddPeriod}</button>
          <p>{t.cpPriority}</p>
          {draft.orders.map((o, i) => {
            const update = (patch: Partial<FirmOrder>) => edit({ orders: draft.orders.map((r, j) => i === j ? { ...r, ...patch } : r) })
            return <div className="chart-entry" key={i}>
              {field(t.cpId, o.id, id => update({ id }))}
              <label>{t.cpDue}<select required value={o.due} onChange={e => update({ due: e.target.value })}><option value="">—</option>
                {draft.periods.map((p, j) => <option key={j} value={p.through}>{p.through}</option>)}</select></label>
              {(['quantity', 'converted', 'priority', 'lateMinor'] as const).map(k => number(t['cp_' + k], o[k], n => update({ [k]: n }), k === 'quantity' ? 1 : 0))}
              <label>{t.cpQuote}<input type="number" min={0} max={1000000} value={o.outsideMinor ?? ''}
                onChange={e => update({ outsideMinor: e.target.value === '' ? null : Number(e.target.value) })} /></label>
              <button type="button" className="company-link" onClick={() => edit({ orders: draft.orders.filter((_, j) => i !== j) })}>{t.cpRemove}</button>
            </div>
          })}
          <div className="company-actions">
            <button type="button" className="company-link" disabled={draft.orders.length >= 128} onClick={() => edit({ orders: [...draft.orders, order(draft.periods[0].through)] })}>{t.cpAddOrder}</button>
            <button className="primary-button">{t.cpPreview}</button>
          </div>
        </fieldset>
      </form>
      {preview && <><Outcome row={preview} previous={last} t={t} />
        <button className="primary-button" disabled={busy || !!pending || preview.frozen} onClick={() => submit(true)}>{t.cpPublish}</button></>}
    </>}
  </details>
}
