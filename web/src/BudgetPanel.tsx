import { useEffect, useRef, useState } from 'react'
import { RefreshCw } from 'lucide-react'
import { budgetAccessLost, budgetDifferences, budgetEvidence, budgetEntry, budgetOutcome, budgetRequest, EntryRejected, pendingBudget } from './budget'
import type { Book, Command, Entry } from './budget'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { messages } from './messages'
import './budget.css'

type Props = { company: CompanyDetail; locale: string; recheck: (error: unknown) => void }
const dimensions = ['department', 'project', 'employee', 'root']
const actions = ['reserve', 'quote', 'usage', 'settle', 'revalue', 'refund'] as const

export function BudgetPanel({ company, locale, recheck }: Props) {
  const t = messages(locale, 'budget')
  const selected = JSON.stringify(['orbit-budget-month', company.issuer, company.organizationId, company.subject])
  const [month, setMonth] = useState(() => {
    try {
      const saved = sessionStorage.getItem(selected)
      if (saved && /^[1-9]\d{3}-(0[1-9]|1[0-2])$/.test(saved)) return saved
    } catch { /* A blocked store also prevents submission. */ }
    return new Date().toISOString().slice(0, 7)
  })
  const period = Number(month.replace('-', ''))
  if (company.role !== 'admin') return null
  return <section className="budget" aria-labelledby="budget-title">
    <header><h2 id="budget-title">{t.title}</h2>
      <label>{t.month}<input type="month" required min="1000-01" max="9999-12"
        value={month} onChange={e => {
          setMonth(e.target.value)
          try { sessionStorage.setItem(selected, e.target.value) } catch { /* Reading still works. */ }
        }} /></label>
    </header>
    {period > 0 && <Ledger key={JSON.stringify([company.issuer, company.organizationId, company.subject, period])}
      company={company} period={period} t={t} recheck={recheck} />}
  </section>
}

function Ledger({ company, period, t, recheck }: {
  company: CompanyDetail; period: number; t: Record<string, string>; recheck: (error: unknown) => void
}) {
  const [book, setBook] = useState<Book>()
  const [mode, setMode] = useState<Command['kind']>('reserve')
  const [attachRate, setAttachRate] = useState(false)
  const [busy, setBusy] = useState(true)
  const [notice, setNotice] = useState('')
  const [pending, setPending] = useState<Entry | null>(null)
  const active = useRef<AbortController | null>(null)
  async function load(entry?: Entry) {
    if (active.current && !active.current.signal.aborted) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setNotice('')
    let original: Entry | null = null
    function finish() {
      if (!original) return
      try {
        pendingBudget(company, period).finish(original)
        setPending(null)
      } catch { setNotice('storage') }
    }
    try {
      try {
        const saved = pendingBudget(company, period)
        if (entry) saved.begin(entry)
        original = saved.read()
        setPending(original)
      } catch { setNotice('storage'); return }
      const next = await budgetRequest(company, period, controller.signal, entry)
      if (controller.signal.aborted) return
      setBook(next)
      if (original) {
        const outcome = budgetOutcome(next, company.subject, original)
        setNotice(outcome)
        if (outcome !== 'missing') finish()
      }
    } catch (error) {
      if (controller.signal.aborted) return
      const status = error instanceof CompanyError ? error.status : 0
      if (budgetAccessLost(error)) {
        setBook(undefined)
        setPending(null)
        setNotice('denied')
        recheck(error)
      } else if (error instanceof CompanyError && [400, 409, 422].includes(status)) {
        setNotice(t[error.message] ? error.message : 'invalid_budget')
        if (error instanceof EntryRejected) finish()
      } else {
        setNotice(original ? 'budget_unconfirmed' : 'unavailable')
      }
    } finally {
      if (!controller.signal.aborted) {
        active.current = null
        setBusy(false)
      }
    }
  }
  useEffect(() => { void load(); return () => active.current?.abort() }, [company, period])
  const last = book?.receipts.at(-1)
  const plan = book?.receipts[0]?.entry.command
  const kind = plan ? mode : 'open'
  const differences = book && budgetDifferences(book)
  const open = book?.receipts.filter(r => r.entry.command.kind === 'reserve')
  function field(name: string, numeric = false) {
    return <label key={name}>{t[name]}<input required name={name} maxLength={numeric ? 16 : 96}
      inputMode={numeric ? 'numeric' : undefined} pattern={numeric ? '[0-9]+' : undefined} /></label>
  }
  return <>
    <div className="budget-tools">
      <p>{t.units}</p>
      <button className="company-link" onClick={() => void load()} disabled={busy}><RefreshCw size={14} />{t.reload}</button>
    </div>
    {last && plan?.kind === 'open' && <div className="budget-totals">
      {(['available', 'held', 'spent'] as const).map(k => <div key={k}><span>{t[k]}</span>
        <strong>{last.balance[k]} <small>{plan.currency}</small></strong></div>)}
    </div>}
    <p role="status" aria-live="polite">{busy ? t.working : t[notice]} {!busy && pending && (book || notice === 'budget_unconfirmed') && <code><bdi>{pending.key}</bdi></code>}</p>
    {book?.protectedEffects?.length ? <p>{t.budget_effect_pending} <code>{book.protectedEffects.join(' · ')}</code></p> : null}
    {book && pending && notice === 'missing' && <div>
      <p>{t[pending.command.kind]} · {pending.period}</p>
      <dl>{Object.entries(pending.command).filter(([k]) => k !== 'kind').flatMap(([key, value]) =>
        typeof value === 'object' && value ? Object.entries(value) : [[key, value]]
      ).map(([key, value]) => <div key={key}><dt>{t[key]}</dt><dd>{String(value)}</dd></div>)}</dl>
      <button type="button" className="primary-button" disabled={busy} onClick={() => void load(pending)}>{t.retry}</button>
    </div>}
    {book && !pending && <form onSubmit={e => {
      e.preventDefault()
      if (busy) return
      try { void load(budgetEntry(new FormData(e.currentTarget), period, kind)) }
      catch { setNotice('invalid_budget') }
    }}>
      <fieldset disabled={busy || notice === 'storage'}>
        <legend>{plan ? t.newEntry : t.open}</legend>
        {plan && <label>{t.action}<select value={mode} onChange={e => { setAttachRate(false); setMode(e.target.value as Command['kind']) }}>
          {actions.map(a => <option value={a} key={a}>{t[a]}</option>)}
        </select></label>}
        <div className="budget-fields" key={kind}>
          {field('key')}
          {kind === 'open' && <>
            <label>{t.currency}<input name="currency" required maxLength={3} pattern="[A-Z]{3}" placeholder="SGD" /></label>
            {['company', ...dimensions].map(n => field(n, true))}
          </>}
          {kind === 'reserve' && dimensions.map(n => field(n))}
          {(kind === 'quote' || kind === 'usage' || kind === 'settle') && <label>{t.reservation}
            <select required name="reservation" defaultValue=""><option value="" disabled>{t.choose}</option>
              {open?.map(r => <option key={r.revision} disabled={kind === 'settle' && book.protectedEffects?.includes(r.entry.key)} value={r.entry.key}>{r.entry.key} · {r.scope?.root}</option>)}
            </select></label>}
          {kind === 'quote' && field('backend')}
          {kind === 'usage' && <><label>{t.backendOptional}<input name="backend" maxLength={96} /></label>{field('unit')}{field('quantity', true)}</>}
          {(kind === 'refund' || kind === 'revalue') && field('invoice')}
          {kind === 'revalue' && field('previous')}
          {kind !== 'open' && kind !== 'usage' && kind !== 'revalue' && field('amount', true)}
          {kind === 'settle' && <label>{t.attachRate}<select value={attachRate ? '1' : '0'}
            onChange={e => setAttachRate(e.target.value === '1')}>
            <option value="0">{t.domestic}</option><option value="1">{t.withRate}</option>
          </select></label>}
          {(kind === 'revalue' || (kind === 'settle' && attachRate)) && <>
            <label>{t.originalCurrency}<input name="currency" required maxLength={3} pattern="[A-Z]{3}" /></label>
            {field('original', true)}{field('period', true)}{field('source')}
            {field('numerator', true)}{field('denominator', true)}
          </>}
        </div>
        {(kind === 'revalue' || (kind === 'settle' && attachRate)) && <p>{t.rateHint}</p>}
        <button className="primary-button" type="submit">{t[kind]}</button>
      </fieldset>
    </form>}
    {last && <div className="budget-history" tabIndex={0}>
      <table><caption>{t.history}</caption>
        <thead><tr>{['key', 'action', 'root', 'gap', 'held', 'spent', 'available'].map(n => <th key={n} scope="col">{t[n]}</th>)}</tr></thead>
        <tbody>{book?.receipts.slice().reverse().map(r => {
          const c = r.entry.command
          const facts = budgetEvidence(c)
          return <tr key={r.revision}>
            <th scope="row"><small>{t.revision} {r.revision}</small><bdi>{r.entry.key}</bdi></th>
            <td data-label={t.action}><div>{t[c.kind]}
              {facts.length > 0 && <dl>{facts.map(([label, value]) =>
                <div key={label}><dt>{t[label]}</dt><dd><bdi>{value ?? t.unknown}</bdi></dd></div>
              )}</dl>}
            </div></td>
            <td data-label={t.root}><div><bdi>{r.scope?.root ?? '—'}</bdi>
              {r.scope && <dl><div><dt>{t.employee}</dt><dd><bdi>{r.scope.employee}</bdi></dd></div></dl>}
            </div></td>
            <td data-label={t.gap}>{c.kind === 'reserve' ? differences?.get(r.entry.key) ?? t.unknown : '—'}</td>
            <td data-label={t.held}>{r.holdDelta}</td>
            <td data-label={t.spent}>{r.costDelta}</td>
            <td data-label={t.available}>{r.balance.available}</td>
          </tr>
        })}</tbody>
      </table>
    </div>}
  </>
}
