import { useEffect, useRef, useState } from 'react'
import type { FormEvent } from 'react'
import { ChevronDown, Factory } from 'lucide-react'
import { CompanyError, equalFields } from './companies'
import type { CompanyDetail } from './companies'
import { actions, fulfillment, fieldType, plantAction, pendingPlant, operations, PlantRejected } from './operations'
import type { Action, Fulfillment, PlantCommand, PlantView } from './operations'

type Props = { t: Record<string, string>; company: CompanyDetail; reload: () => void }

export function OperationsPanel({ company, t, reload }: Props) {
  const [book, setBook] = useState<PlantView>()
  const [report, setReport] = useState<Fulfillment>()
  const [pending, setPending] = useState<PlantCommand>()
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const [kind, setKind] = useState<Action>('route')
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function run(cmd?: PlantCommand, instance?: string) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setReport(undefined)
    setMessage('')
    try {
      if (instance && book) {
        const result = await fulfillment(company, instance, book.revision, controller.signal)
        if (!controller.signal.aborted) setReport(result)
        return
      }
      const saved = pendingPlant(company)
      if (cmd) { saved.save(cmd); setPending(cmd) }
      const view = await operations(company, controller.signal, cmd)
      if (controller.signal.aborted) return
      const old = saved.read()
      if (old) {
        const found = view.history.find(row => equalFields(row.input, old))
        if (!found) {
          setPending(old)
          setMessage(t.opUnknown)
          setBook(view)
          return
        }
        saved.clear(old)
        setMessage(t.opSaved + ' v' + found.revision)
      }
      setPending(undefined)
      setBook(view)
    } catch (error) {
      if (controller.signal.aborted) return
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed')) { reload(); return }
      if (instance && error instanceof CompanyError && error.status < 500) {
        if (error.status === 403) setBook(undefined)
        setMessage(t.opReportError)
        return
      }
      if (error instanceof CompanyError && [403, 404].includes(error.status)) setBook(undefined)
      if (error instanceof PlantRejected && cmd) {
        pendingPlant(company).clear(cmd)
        setPending(undefined)
        setMessage(error.status === 403 ? t.opDenied : error.message === 'production_stopped' ? t.opStopped : t.opRejected)
      } else setMessage(t.opUnknown)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    if (!book || pending || busy) return
    try {
      const { issuer, subject, organizationId } = company
      void run({ issuer, subject, organizationId, expectedRevision: book.revision,
        requestId: crypto.randomUUID(), change: plantAction(kind, new FormData(e.currentTarget)) })
    } catch { setMessage(t.opRejected) }
  }
  const [filter, setFilter] = useState('')
  const production = book?.production
  const orders = Array.from(new Set(book?.history.flatMap(({ input: { change } }) =>
    change.kind === 'startLot' && typeof change.instance === 'string' ? [change.instance] : [])))
  function options(name: string): string[] | undefined {
    if (!production) return
    if (name === 'asset' && kind !== 'acceptAsset') return book?.facilities.cards.filter(v => !v.disposal).map(v => v.asset)
    if (kind === 'exchange' && name === 'waybill') return book?.stock.waybills.filter(w => w.returned).map(w => w.waybill)
    if (kind === 'exchange' && name === 'serial') return book?.stock.units.filter(u => u.state.kind === 'available').map(u => u.serial)
    if (name === 'serial') return book?.stock.units.map(v => v.serial)
    if (name === 'waybill' && kind !== 'ship') return book?.stock.waybills.map(v => v.waybill)
    if (name === 'route') return production.routes.map(v => String(v.revision))
    if (name === 'batch' && !['begin', 'book', 'startLot'].includes(kind)) return production.batches.map(b => b.batch)
    if (name === 'case') return production.stops.filter(v => !v.first).map(v => v.case)
  }
  return <details className="employee-keys chart-panel staffing-panel operations-panel" aria-busy={busy}>
    <summary><Factory size={19} />{t.opTitle}<ChevronDown size={18} /></summary>
    <p>{t.opIntro}</p>
    <button type="button" className="company-link" disabled={busy} onClick={() => void run()}>{busy ? t.working : t.opRead}</button>
    {message && <p role="status">{message}</p>}
    {pending && !busy && <button className="company-link" onClick={() => void run(pending)}>{t.repeat} · {pending.requestId}</button>}
    {book && production && <fieldset className="employee-fields staff-summary" disabled={busy || !!pending}>
      <legend>{t.opJournal} v{book.revision}</legend>
      {orders.length > 0 && <form className="chart-entry order-check" onSubmit={e => {
        e.preventDefault()
        void run(undefined, String(new FormData(e.currentTarget).get('orderInstance')))
      }}>
        <label>{t.opField_instance}<select name="orderInstance" onChange={() => setReport(undefined)}>
          {orders.map(id => <option key={id}>{id}</option>)}
        </select></label>
        <button className="company-link">{t.opReconcile}</button>
      </form>}
      {report && <OrderReport report={report} t={t} />}
      {production.stops.map(s => <section className="capacity-result" key={s.case}>
        {s.first ? <strong>{t.opResumed} · {s.first}</strong> : <strong role="alert">{t.opStopped}</strong>}
        <p>{s.line} · {s.reason} · {s.owner}</p><code>{s.case}</code>
        <p>{t.op_repair} {s.repair ?? '—'} · {t.op_retest} {s.retest ?? '—'}</p>
      </section>)}
      <div className="chart-entry">
        <label>{t.opChoose}<select value={kind} onChange={e => setKind(e.target.value as Action)}>
          {Object.keys(actions).map(k => <option key={k} value={k}>{t['op_' + k]}</option>)}
        </select></label>
      </div>
      {t['opHelp_' + kind] && <p>{t['opHelp_' + kind]}</p>}
      <form key={kind + book.revision} className="chart-entry" onSubmit={submit}>
        {actions[kind].split(' ').map(name => {
          const type = fieldType(name)
          const rows = options(name)
          return <label key={name}>{kind === 'retire' && name === 'destination' ? t.opDisposal : t['opField_' + name]}{rows
            ? <select name={name} required defaultValue=""><option value="">—</option>{rows.map(v => <option key={v}>{v}</option>)}</select>
            : <input name={name} type={type} min={type === 'number' ? 0 : undefined}
              maxLength={['steps', 'critical', 'serials'].includes(name) ? 1500 : 96} required={type !== 'checkbox' && !['critical', 'work'].includes(name)} />}</label>
        })}
        <button className="primary-button">{t['op_' + kind]}</button>
      </form>
      {book.facilities.cards.map(card => {
        const notice = book.notices.find(n => n.asset === card.asset)
        return <section key={card.asset} className="capacity-result">
          <strong>{card.rule.product} · {card.rule.line} · {card.location} · v{card.rule.version}</strong>
          <p>{t.opField_asset} <code>{card.asset}</code> · {t.opField_owner} {card.owner}</p>
          {notice?.blocked && <p role="alert">{t.opBlocked} {notice.batches.join(', ')}</p>}
          <p>{t.opLicence} {card.rule.licence} · {new Date(card.rule.until * 1000).toISOString()} · {card.rule.qualification}</p>
          <p>{t.opDue} {new Date(card.due * 1000).toISOString()} · {t.opCost} {card.rule.currency} {card.rule.initialMinor} → {card.costMinor}</p>
          {card.isolation && <p>{t.opBlocked} {card.isolation.case} · {t.op_maintain} {card.isolation.repair ?? '—'} · {t.op_checkAsset} {card.isolation.check ?? '—'}</p>}
          {card.offer && <p>{t.op_offer} {card.offer.owner} · {card.offer.location} · {card.offer.record}</p>}
          {card.disposal && <p>{t.op_retire} {card.disposal.record} · {t.opField_residualMinor} {card.disposal.residualMinor} · {card.disposal.destination} · {card.disposal.erasure} · {card.disposal.recovery}</p>}
          <details><summary>{t.op_book} · {card.bookings.length}</summary>{card.bookings.map(s =>
            <p key={s.batch + s.start + s.end + s.operator}>{s.cancelled && t.opCancelled} {s.batch} · {s.operator} · {new Date(s.start * 1000).toISOString()} – {new Date(s.end * 1000).toISOString()}</p>
          )}</details>
        </section>
      })}
      {book.facilities.incidents.map(e => <article key={e.case}>
        <strong>{e.region} · {e.case}</strong>
        <p>{e.asset} · {e.owner} · {e.affected.join(', ')}</p>
        <p>{e.response} · {e.resolution ?? t.opBlocked}</p>
        <p role="alert">{t.opReport} {e.report}</p>
      </article>)}
      {(book.balances.length > 0 || book.stock.recalls.length > 0) && <section className="capacity-result">
        <strong>{t.opStock}</strong>
        {book.balances.map(r => <p key={r.warehouse}>{r.warehouse} · {t.opBook} {r.book} · {t.op_available} {r.available} · {t.op_reserved} {r.reserved} · {t.op_transit} {r.inTransit} · {t.op_quarantined} {r.quarantined} · {t.op_delivered} {r.delivered} · {t.op_scrapped} {r.scrapped}</p>)}
        {book.stock.counts.map(r => <p key={r.record}>{r.warehouse} · {r.record} · {t.opDelta} {r.observed - r.book}</p>)}
        {book.stock.recalls.map(r => <p key={r.record} role="alert">{t.op_recall} {r.batch} · {r.reason} · {t.opCustomers} {r.customers.length} · {r.customers.join(', ')} · {t.opOrders} {r.affectedOrders.join(', ')}</p>)}
        <label>{t.opFind}<input type="search" value={filter} onChange={e => setFilter(e.target.value)} /></label>
        {book.stock.waybills.filter(w => [w.waybill, w.order, w.serial, w.batch, w.signed, w.customer, w.carrier].some(v => v?.includes(filter.trim()))).map(w =>
          <article key={w.waybill}><strong>{w.waybill} · {w.order} · {w.customer}</strong>
            <p>{t.opField_batch} {w.batch} · {w.serial} · {w.carrier ?? t.opUnconfirmed} · {w.owner}</p>
            {w.signed && <p>{t.op_sign} {w.signed}</p>}{w.refused && <p>{t.op_refuse} {w.refused}</p>}
            {w.returned && <p>{t.op_return} {w.returned}</p>}
          </article>)}
        <details><summary>{t.opUnits} · {book.stock.units.length}</summary>
          {book.stock.units.map(u => <p key={u.serial}>{u.warehouse} · {u.batch} · {u.serial} · {t['op_' + u.state.kind]} {u.state.order} {u.state.destination} · {new Date(u.until * 1000).toISOString()}</p>)}
        </details>
      </section>}
      <details><summary>{t.opRoutes} · {production.routes.length}</summary>
        {production.routes.map(r => <p key={r.revision}>v{r.revision} · {r.product} ← {r.material} · {r.steps.map(s => r.critical.includes(s) ? '★ ' + s : s).join(' → ')}</p>)}
        {production.substitutions.map(s => <p key={s.record}>{t.op_substitute} v{s.route} · {s.material} · {s.record} · {new Date(s.until * 1000).toISOString()}</p>)}
      </details>
      {production.batches.map(b => <article key={b.batch}>
        <strong>{b.batch} · v{b.route} · {b.line}</strong>
        <p>{b.material} · {b.lot} × {b.quantity} {b.substitute}</p>
        {b.steps.map(s => <p key={s.step}>{s.step} · {s.record} {s.work && <>{s.work.ticket} · {s.work.approval} · {s.independentRecord ?? t.opPending}</>}</p>)}
        {b.inspection ? <p>{t.opField_accepted} {b.inspection.accepted} · {t.opField_rework} {b.inspection.rework} · {t.opField_scrap} {b.inspection.scrap} · {b.inspection.record}</p>
          : <p>{t.opPending}</p>}
      </article>)}
      <details><summary>{t.opHistory}</summary>{book.history.slice().reverse().map(r => <p key={r.revision}>
        v{r.revision} · {t['op_' + r.input.change.kind]} · {new Date(r.at * 1000).toISOString()} · {r.input.subject} · {r.input.requestId}
        {Object.entries(r.input.change).filter(([k]) => k !== 'kind').map(([k,v]) => <span key={k}> · {t['opField_' + k]} {String(v ?? '—')}</span>)}
      </p>)}</details>
    </fieldset>}
  </details>
}

function OrderReport({ report: f, t }: { report: Fulfillment; t: Props['t'] }) {
  const { terms, plan, posting } = f
  return <section className="capacity-result order-report" aria-live="polite">
    <strong>{terms.order} · {terms.customer} · {terms.product} · {terms.outsourced ? t.opOutside : t.opMake}</strong>
    <p>{t.opExercise}</p>
    <p>{t.opTemplate} v{terms.version} · {t.opField_schedule} v{plan.revision} · {t.opField_purchase} {f.purchase} v{f.purchaseRevision}</p>
    <p>{t.opPromise} {plan.allocated} / {plan.requested} · {t.op_delivered} {f.delivered} · {t.opOpen} {f.open}</p>
    <p>{t.opLimit} {plan.productionLimit}</p>
    {plan.productionLimit < f.issued && <p role="alert">{t.opPlanGap}</p>}
    <p>{t.opScheduleDate} {plan.due} → {plan.completeBy ?? '—'} · {t.opDelay} {plan.delayMinor}</p>
    <p>{terms.material} · {terms.supplier} · {t.opRaw} {f.rawReceived} / {f.issued} / {f.rawRemaining}</p>
    {f.supplierReturned > 0 && <p role="alert">{t.opSupplierReturn} {f.supplierReturned} · {t.opLotUnknown}</p>}
    <details>
      <summary>{t.opRawLots} · {f.rawLots.length}</summary>
      {f.rawLots.map(l => <p key={l.lot}>{l.lot} · {l.accepted} / {l.issued} / {l.remaining ?? '—'}</p>)}
    </details>
    <strong>{t.opMoney} · {terms.currency}</strong>
    <p>{t.poMatched} {f.matched} · {t.poPayable} {f.payableMinor} · {t.poHeld} {f.heldMinor}</p>
    <p>{t.opSignedValue} {f.deliveryValueMinor} · {t.opIssuedCost} {f.costMinor} · {t.opMargin} {f.marginMinor}</p>
    <p>{t.opCostRule}</p>
    {posting ? <>
      <p>{t.opRecognized} {posting.recognized} · {t.opReceivable} {posting.receivable} · {t.opCash} {posting.cash} · {t.opRefund} {posting.returned}</p>
      <p role={f.recognizedDeltaMinor ? 'alert' : undefined}>{t.opRevenueDelta} {f.recognizedDeltaMinor} · #{posting.sale} · v{f.blueprintRevision}</p>
    </> : <p>{t.opJournalPending}</p>}
    {f.lots.map(l => <article key={l.batch}>
      <strong>{l.lot} → {l.batch} × {l.quantity} · {t.opIssuedCost} {l.costMinor}</strong>
      {l.awaitingOutsideProof && <p role="alert">{t.opOutsidePending}</p>}
      <p>{t.opField_schedule} v{l.schedule} · {t.opField_purchase} v{l.purchaseRevision}</p>
      <p>{t.opField_accepted} {l.accepted} · {t.opField_rework} {l.rework} · {t.opField_scrap} {l.scrap} · {t.opPending} {l.uninspected}</p>
      <p>{t.opInspected} {l.stocked} · {t.op_delivered} {l.delivered} · {t.poReturned} {l.returned}</p>
      {l.recalled && <p role="alert">{t.op_quarantined} {l.isolated} · {t.opRecallPending} {l.outstandingRecall}</p>}
      {l.waybills.length > 0 && <p>{t.opField_waybill} {l.waybills.join(', ')}</p>}
      {Object.entries(l.replacements).map(([serial, old]) => <p key={serial}>{t.op_exchange} {old} → {serial}</p>)}
    </article>)}
  </section>
}
