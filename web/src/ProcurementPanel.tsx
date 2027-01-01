import { useEffect, useRef, useState } from 'react'
import type { FormEvent } from 'react'
import { ChevronDown, ShoppingCart } from 'lucide-react'
import { CompanyError, equalFields } from './companies'
import type { CompanyDetail } from './companies'
import { bidRequest, pendingPurchase, procurement, PurchaseRejected } from './procurement'
import type { Mandate, PurchaseAction, PurchaseCommand, PurchaseView } from './procurement'

type Props = { t: Record<string, string>; company: CompanyDetail; reload: () => void; blueprint: string }
const value = (form: FormData, key: string) => String(form.get(key) ?? '').trim()
const stamp = (form: FormData) => Date.parse(value(form, 'until') + 'Z') / 1000

export function ProcurementPanel({ company, t, reload, blueprint }: Props) {
  const [book, setBook] = useState<PurchaseView>()
  const [pending, setPending] = useState<PurchaseCommand>()
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const [count, setCount] = useState(2)
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function run(cmd?: PurchaseCommand) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setMessage('')
    try {
      const saved = pendingPurchase(company)
      if (cmd) { saved.save(cmd); setPending(cmd) }
      const view = await procurement(company, controller.signal, cmd)
      if (controller.signal.aborted) return
      const old = saved.read()
      if (old) {
        const found = view.history.find(row => equalFields(row.input, old))
        if (!found) {
          setPending(old)
          setMessage(t.poUnknown)
          setBook(view)
          return
        }
        saved.clear(old)
        setMessage(t.poSaved + ' v' + found.revision)
      }
      setPending(undefined)
      setBook(view)
    } catch (error) {
      if (controller.signal.aborted) return
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed')) { reload(); return }
      if (error instanceof CompanyError && [403, 404].includes(error.status)) setBook(undefined)
      if (error instanceof PurchaseRejected && cmd) {
        pendingPurchase(company).clear(cmd)
        setPending(undefined)
        setMessage(error.status === 403 ? t.poDenied : error.message === 'budget_limit' ? t.poBudget : t.poRejected)
      } else setMessage(t.poUnknown)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  function save(change: PurchaseAction) {
    if (!book || pending || busy) return
    const { issuer, subject, organizationId } = company
    void run({ issuer, subject, organizationId, expectedRevision: book.revision, requestId: crypto.randomUUID(), change })
  }
  const submit = (make: (form: FormData) => PurchaseAction) => (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    try { save(make(new FormData(e.currentTarget))) } catch { setMessage(t.poRejected) }
  }
  const field = (label: string, name: string, type = 'text', min = 1) =>
    <label>{label}<input name={name} type={type} maxLength={96} required min={type === 'number' ? min : undefined} /></label>
  function approval(order: string, q: Mandate, match: boolean) {
    return <section className="capacity-result">
      <strong>{t.poReview} · {q.action} · {q.amountMinor}</strong>
      <p>{t.poDecision}</p>
      <p>{t.poObject} <code>{q.key}</code></p>
      <p>brief <code>{q.brief}</code></p>
      <a href={blueprint} className="company-link">{t.poFlow}</a>
      {q.subject !== company.subject && <form className="chart-entry" onSubmit={submit(f => ({
        kind: match ? 'approveMatch' : 'approve', order, run: value(f, 'run'),
      }))}>{field(t.poRun, 'run')}<button className="primary-button">{match ? t.poApproveMatch : t.poApprove}</button></form>}
    </section>
  }
  const current = Array.from(new Map(book?.suppliers.map(v => [v.profile.id, v])).values())
  return <details className="employee-keys chart-panel staffing-panel procurement-panel" aria-busy={busy}>
    <summary><ShoppingCart size={19} />{t.poTitle}<ChevronDown size={18} /></summary>
    <p>{t.poIntro}</p>
    <button type="button" className="company-link" disabled={busy} onClick={() => void run()}>{busy ? t.working : t.poRead}</button>
    {message && <p role="status">{message}</p>}
    {pending && !busy && <button className="company-link" onClick={() => void run(pending)}>{t.repeat} · {pending.requestId}</button>}
    {book && <fieldset className="employee-fields staff-summary" disabled={busy || !!pending}>
      <legend>{t.poJournal} v{book.revision}</legend>
      <details key={'suppliers' + book.revision} open={!current.length}>
        <summary>{t.poSupplier} · {current.length}</summary>
        {current.map(({ profile, revision }) => <p key={revision}>{profile.id} · v{revision} · {profile.qualification} · {new Date(profile.until * 1000).toISOString()} · {profile.payee} {profile.related && t.poRelated}</p>)}
        <p>{t.poChange}</p>
        <form className="chart-entry" onSubmit={submit(f => ({ kind: 'supplier', profile: {
          id: value(f, 'supplier'), qualification: value(f, 'qualification'), until: stamp(f), payee: value(f, 'payee'), related: f.has('related'),
        } }))}>
          {field(t.poVendor, 'supplier')}{field(t.poLicence, 'qualification')}{field(t.poExpiry, 'until', 'datetime-local')}
          {field(t.poPayee, 'payee')}<label><input type="checkbox" name="related" />{t.poRelated}</label>
          <button className="company-link">{t.poRecord}</button>
        </form>
      </details>
      {current.length > 0 && <details key={'bid' + book.revision}>
        <summary>{t.poRequest}</summary>
        <p>{t.poRule}</p>
        <form onSubmit={submit(f => bidRequest(f, book))}>
          <div className="chart-entry">{field(t.poOrder, 'id')}{field(t.poItem, 'item')}{field(t.poQty, 'quantity', 'number')}
            {field(t.poMonth, 'period', 'number', 100001)}{field(t.poCurrency, 'currency')}
            {field(t.poDept, 'department')}{field(t.poProject, 'project')}</div>
          {Array.from({ length: count }, (_, i) => <div key={i} className="chart-entry">
            <label>{t.poVendor} {i + 1}<select required defaultValue="" name="version"><option value="">—</option>
              {current.map(v => <option key={v.revision} value={v.revision}>{v.profile.id} · v{v.revision}</option>)}</select></label>
            {field(t.poQuote, 'quote' + i)}{field(t.poPrice, 'unit' + i, 'number')}{field(t.poFreight, 'freight' + i, 'number', 0)}
            {field(t.poExpiry, 'until' + i, 'datetime-local')}
          </div>)}
          <div className="company-actions">
            <button type="button" className="company-link" disabled={count >= 16} onClick={() => setCount(count + 1)}>{t.poAdd}</button>
            <button type="button" className="company-link" disabled={count === 1} onClick={() => setCount(count - 1)}>{t.poRemove}</button>
          </div>
          <div className="chart-entry"><label>{t.poException}<input name="exception" maxLength={96} required={count === 1} /></label>
            <button className="primary-button">{t.poCompare}</button></div>
        </form>
      </details>}
      {book.orders.map(o => {
        const { id: order, currency, quotes } = o.need
        const buyer = o.buyer === company.subject
        const open = !o.cancelled && o.delivered < o.need.quantity
        return <article key={order + ':' + book.revision}>
          <strong>{order} · {o.need.item} × {o.need.quantity} · {currency}</strong>
          <p>{t.poBuyer} {o.buyer} · {o.need.period} · {o.need.department} / {o.need.project}</p>
          {quotes.map((q, i) => <p key={q.version}>{!i && t.poBest} {q.supplier} v{q.version} · {q.reference} · {q.unitMinor} + {q.freightMinor} = {q.unitMinor + q.freightMinor}</p>)}
          {o.need.exception && <p>{t.poException} · {o.need.exception}</p>}
          {!o.run ? approval(order, o.approval, false) : <>
            <p>{t.poRun} {o.run} · {t.poHeld} {o.heldMinor} · {o.cancelled && t.poCancelled}</p>
            <p>{t.poArrived} {o.delivered} · {t.poQualified} {o.qualified} · {t.poReturned} {o.returned}</p>
            <p>{t.poBilled} {o.invoiced + o.disputed} · {t.poMatched} {o.matched} · {t.poDifference} {o.invoiced + o.disputed - o.matched}</p>
            <strong>{t.poPayable} {o.payableMinor} {currency} · {o.matchRun || t.poNotApproved}</strong>
            {!buyer && open && <form className="chart-entry" onSubmit={submit(f => ({ kind: 'receive', order, reference: value(f, 'ref'), quantity: Number(f.get('qty')), accepted: Number(f.get('accepted')) }))}>
              {field(t.poReceipt, 'ref')}{field(t.poQty, 'qty', 'number')}{field(t.poQualified, 'accepted', 'number', 0)}
              <button className="company-link">{t.poReceive}</button>
            </form>}
            {!buyer && o.qualified > o.returned && <form className="chart-entry" onSubmit={submit(f => ({ kind: 'return', order, reference: value(f, 'ref'), quantity: Number(f.get('qty')) }))}>
              {field(t.poReturnRef, 'ref')}{field(t.poQty, 'qty', 'number')}<button className="company-link">{t.poReturn}</button>
            </form>}
            <form className="chart-entry" onSubmit={submit(f => ({ kind: 'invoice', order, reference: value(f, 'ref'), quantity: Number(f.get('qty')), unitMinor: Number(f.get('price')) }))}>
              {field(t.poInvoice, 'ref')}{field(t.poQty, 'qty', 'number')}{field(t.poLanded, 'price', 'number')}
              <button className="company-link">{t.poBill}</button>
            </form>
            {open && <form className="chart-entry" onSubmit={submit(f => ({ kind: 'cancel', order, reason: value(f, 'reason') }))}>
              {field(t.poReason, 'reason')}<button className="company-link">{t.poCancel}</button>
            </form>}
            {o.payableMinor > 0 && !o.matchRun && (o.matchRequest ? approval(order, o.matchRequest, true)
              : <button type="button" className="company-link" onClick={() => save({ kind: 'submitMatch', order })}>{t.poSubmitMatch}</button>)}
          </>}
        </article>
      })}
      <details><summary>{t.poHistory}</summary>{book.history.slice().reverse().map(r => <p key={r.revision}>
        v{r.revision} · {t['po_' + r.input.change.kind]} · {r.input.subject} · {r.input.requestId}
        {'reference' in r.input.change && ' · ' + r.input.change.reference} · {t.poHeld} {r.heldMinor} · {t.poPayable} {r.payableMinor}
      </p>)}</details>
    </fieldset>}
  </details>
}
