import { useEffect, useRef, useState } from 'react'
import { RefreshCw } from 'lucide-react'
import { budgetEntry, budgetRequest } from './budget'
import type { Book, Command, Entry } from './budget'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { messages } from './messages'
import './budget.css'

type Props = { company: CompanyDetail; locale: string }
const dimensions = ['department', 'project', 'employee', 'root']
const actions = ['reserve', 'usage', 'settle', 'refund'] as const

export function BudgetPanel({ company, locale }: Props) {
  const t = messages(locale, 'budget')
  const [month, setMonth] = useState(() => new Date().toISOString().slice(0, 7))
  const period = Number(month.replace('-', ''))
  if (company.role !== 'admin') return null
  return <section className="budget" aria-labelledby="budget-title">
    <header><h2 id="budget-title">{t.title}</h2>
      <label>{t.month}<input type="month" required min="1000-01" max="9999-12"
        value={month} onChange={e => setMonth(e.target.value)} /></label>
    </header>
    {period > 0 && <Ledger key={JSON.stringify([company.issuer, company.organizationId, company.subject, period])}
      company={company} period={period} t={t} />}
  </section>
}

function Ledger({ company, period, t }: { company: CompanyDetail; period: number; t: Record<string, string> }) {
  const [book, setBook] = useState<Book>()
  const [mode, setMode] = useState<Command['kind']>('reserve')
  const [busy, setBusy] = useState(true)
  const [notice, setNotice] = useState('')
  const [pending, setPending] = useState('')
  const active = useRef<AbortController | null>(null)
  const ref = useRef<HTMLFormElement>(null)
  async function load(entry?: Entry) {
    active.current?.abort()
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setNotice('')
    try {
      const next = await budgetRequest(company, period, controller.signal, entry)
      if (controller.signal.aborted) return
      setBook(next)
      if (entry || (pending && next.receipts.some(r => r.entry.key === pending && r.subject === company.subject))) {
        setNotice('confirmed')
        setPending('')
        ref.current?.reset()
      } else if (pending) setNotice('missing')
    } catch (error) {
      if (controller.signal.aborted) return
      const status = error instanceof CompanyError ? error.status : 0
      if ([401, 403, 404].includes(status)) {
        setBook(undefined)
        setNotice('denied')
      } else if (error instanceof CompanyError && [400, 409, 422].includes(status)) {
        setNotice(t[error.message] ? error.message : 'invalid_budget')
      } else {
        if (entry) setPending(entry.key)
        setNotice(entry ? 'budget_unconfirmed' : 'unavailable')
      }
    } finally {
      if (!controller.signal.aborted) setBusy(false)
    }
  }
  useEffect(() => { void load(); return () => active.current?.abort() }, [company, period])
  const last = book?.receipts.at(-1)
  const plan = book?.receipts[0]?.entry.command
  const kind = plan ? mode : 'open'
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
    <p role="status" aria-live="polite">{busy ? t.working : t[notice]} {pending && <code>{pending}</code>}</p>
    {book && <form ref={ref} onSubmit={e => {
      e.preventDefault()
      if (busy) return
      try { void load(budgetEntry(new FormData(e.currentTarget), period, kind)) }
      catch { setNotice('invalid_budget') }
    }}>
      <fieldset disabled={busy || Boolean(pending && notice !== 'missing')}>
        <legend>{plan ? t.newEntry : t.open}</legend>
        {plan && <label>{t.action}<select value={mode} onChange={e => setMode(e.target.value as Command['kind'])}>
          {actions.map(a => <option value={a} key={a}>{t[a]}</option>)}
        </select></label>}
        <div className="budget-fields" key={kind}>
          {field('key')}
          {kind === 'open' && <>
            <label>{t.currency}<input name="currency" required maxLength={3} pattern="[A-Z]{3}" placeholder="SGD" /></label>
            {['company', ...dimensions].map(n => field(n, true))}
          </>}
          {kind === 'reserve' && dimensions.map(n => field(n))}
          {(kind === 'usage' || kind === 'settle') && <label>{t.reservation}
            <select required name="reservation" defaultValue=""><option value="" disabled>{t.choose}</option>
              {open?.map(r => <option key={r.revision} value={r.entry.key}>{r.entry.key} · {r.scope?.root}</option>)}
            </select></label>}
          {kind === 'usage' && <>{field('unit')}{field('quantity', true)}</>}
          {kind === 'refund' && field('invoice')}
          {kind !== 'open' && kind !== 'usage' && field('amount', true)}
        </div>
        <button className="primary-button" type="submit">{t[kind]}</button>
      </fieldset>
    </form>}
    {last && <div className="budget-history" tabIndex={0}>
      <table><caption>{t.history}</caption>
        <thead><tr>{['revision', 'key', 'action', 'root', 'held', 'spent', 'available'].map(n => <th key={n}>{t[n]}</th>)}</tr></thead>
        <tbody>{book?.receipts.slice().reverse().map(r => {
          const c = r.entry.command
          return <tr key={r.revision}><td>{r.revision}</td><td>{r.entry.key}</td>
            <td>{t[c.kind]}{c.kind === 'usage' && ' · ' + c.quantity + ' ' + c.unit}
              {'reservation' in c && ' → ' + c.reservation}{'invoice' in c && ' → ' + c.invoice}</td>
            <td>{r.scope?.root ?? '—'}</td><td>{r.holdDelta}</td><td>{r.costDelta}</td><td>{r.balance.available}</td></tr>
        })}</tbody>
      </table>
    </div>}
  </>
}
