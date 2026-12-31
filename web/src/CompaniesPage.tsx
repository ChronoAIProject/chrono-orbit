import { BudgetPanel } from './BudgetPanel'
import { useEffect, useRef, useState } from 'react'
import { ArrowLeft, Building2, ChevronRight, RefreshCw } from 'lucide-react'
import { signInHref } from './account'
import type { BrowserAccount } from './useBrowserAccount'
import { bindingReceipt, CompanyError, listCompanies, pendingBinding, pendingKey, readCompany } from './companies'
import type { Binding, BindingReceipt, CompanyDetail, CompanyDirectory, Organization } from './companies'
import { pageHref } from './locale'
import { messages } from './messages'
import { validClaimValue } from './permissions'
import './companies.css'

type Copy = Record<string, string>
type Context = { locale: string; subject: string; t: Copy; refresh: () => void }

function failure(error: unknown) {
  if (error instanceof CompanyError) {
    if (error.status === 401) return 'expired'
    if (error.status === 403 || error.status === 404) return 'denied'
    if (error.status === 409) return error.message === 'account_changed' ? 'changed' : 'conflict'
    if (error.status === 400) return 'invalid'
  }
  return 'unavailable'
}

function Notice({ code, locale, t }: { code: string; locale: string; t: Copy }) {
  return <div className="company-notice" role="alert">
    <p>{t[code]}</p>
    {code === 'expired' && <a href={signInHref(locale)}>{t.signIn}</a>}
  </div>
}

function BindForm({ org, directory, locale, t, reload }: {
  org: Organization; directory: CompanyDirectory; locale: string; t: Copy; reload: () => void
}) {
  const { issuer, subject } = directory
  const { organizationId } = org
  const key = pendingKey(issuer, subject, organizationId)
  const [saved] = useState(() => {
    try { return pendingBinding(sessionStorage.getItem(key), issuer, subject, organizationId) }
    catch { return undefined }
  })
  const [name, setName] = useState(saved?.name ?? org.organizationName)
  const [pending, setPending] = useState<Binding | null>(saved ?? null)
  const [notice, setNotice] = useState(saved === undefined ? 'storage' : saved ? 'pending' : '')
  const [busy, setBusy] = useState(false)
  const [receipt, setReceipt] = useState<BindingReceipt | null>(null)
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function submit(write: boolean) {
    if (active.current || receipt || (write && org.company)) return
    const value = name.trim()
    if (!validClaimValue(value)) { setNotice('invalid'); return }
    const op = pending ?? { issuer, subject, organizationId, name: value, requestId: crypto.randomUUID() }
    try {
      sessionStorage.setItem(key, JSON.stringify({ requestId: op.requestId, name: op.name }))
    } catch { setNotice('storage'); return }
    const request = new AbortController()
    active.current = request
    setBusy(true)
    setNotice('')
    setPending(op)
    try {
      const confirmed = await bindingReceipt(op, write, request.signal)
      if (request.signal.aborted) return
      setReceipt(confirmed)
      setPending(null)
      sessionStorage.removeItem(key)
    } catch (error) {
      if (request.signal.aborted) return
      const code = failure(error)
      if (error instanceof CompanyError && (error.status === 401 || error.status === 403 || error.message === 'account_changed')) {
        reload()
        return
      }
      if (write && (code === 'invalid' || code === 'conflict')) {
        sessionStorage.removeItem(key)
        setPending(null)
        setNotice(code)
      } else {
        setNotice('pending')
      }
    } finally {
      if (!request.signal.aborted) {
        active.current = null
        setBusy(false)
      }
    }
  }

  return <section className="company-bind">
    <h1>{receipt ? receipt.company.name : org.organizationName}</h1>
    <code>{organizationId}</code>
    {receipt || (org.company && !pending) ? <div role="status">
      <h2>{t.bound}</h2>
      {receipt && <><p>{t.receipt}</p><code>{receipt.requestId}</code></>}
      <a className="primary-button" href={pageHref(locale, 'companies') + '/' + organizationId}>{t.open}</a>
    </div> : <form onSubmit={event => { event.preventDefault(); void submit(true) }}>
      <label htmlFor="company-name">{t.name}</label>
      <input id="company-name" required value={name} readOnly={!!pending || busy}
        onChange={event => setName(event.target.value)} />
      <p>{t.once}</p>
      {pending && <div><p>{t.receipt}</p><code>{pending.requestId}</code></div>}
      {notice && <Notice code={notice} locale={locale} t={t} />}
      <div className="company-actions">
        {pending && <button className="primary-button" type="button" disabled={busy} onClick={() => void submit(false)}>{t.check}</button>}
        <button className={pending ? 'company-link' : 'primary-button'} disabled={busy || !!org.company || notice === 'storage' || notice === 'conflict'}>
          {busy ? t.working : pending ? t.repeat : t.bind}
        </button>
      </div>
    </form>}
  </section>
}

function Directory({ directory, locale, t }: { directory: CompanyDirectory; locale: string; t: Copy }) {
  const base = pageHref(locale, 'companies')
  return <>
    <h1>{t.title}</h1>
    <p>{directory.organizations.length ? t.choose : t.empty}</p>
    <ul className="company-list">
      {directory.organizations.map(org => {
        const { organizationId: id, organizationName: label, company } = org
        const path = base + '/' + id
        const content = <>
          <Building2 size={23} aria-hidden="true" />
          <div><strong>{company?.name ?? label}</strong>
            {company && <span>{label}</span>}
            <code>{id}</code>
          </div>
          <span>{t[org.role]}</span>
          <span className="company-action">{company ? t.open : org.role === 'admin' ? t.bind : t.unbound}
            {(company || org.role === 'admin') && <ChevronRight size={16} aria-hidden="true" />}
          </span>
        </>
        return <li key={id}>{company || org.role === 'admin'
          ? <a href={company ? path : path + '?bind=1'}>{content}</a>
          : <div>{content}</div>}</li>
      })}
    </ul>
  </>
}

function CompanyWorkspace({ company, t, locale, recheck }: {
  company: CompanyDetail; t: Copy; locale: string; recheck: () => void
}) {
  return <section className="company-detail">
    <h1>{company.company.name}</h1>
    <dl>
      <div><dt>{t.organization}</dt><dd><code>{company.organizationId}</code></dd></div>
      <div><dt>{t.role}</dt><dd>{t[company.role]}</dd></div>
      <div><dt>{t.issuer}</dt><dd>{company.issuer}</dd></div>
    </dl>
    <BudgetPanel company={company} locale={locale} recheck={recheck} />
  </section>
}

function CompanyView({ locale, subject, t, id, bind, refresh }: Context & { id: string; bind: boolean }) {
  const [directory, setDirectory] = useState<CompanyDirectory>()
  const [company, setCompany] = useState<CompanyDetail>()
  const [error, setError] = useState('')
  const [generation, setGeneration] = useState(0)
  function reload() {
    setDirectory(undefined)
    setCompany(undefined)
    setError('')
    setGeneration(n => n + 1)
  }
  useEffect(() => {
    const controller = new AbortController()
    const { signal } = controller
    async function load() {
      try {
        if (id && !bind) {
          const result = await readCompany(subject, id, signal)
          if (!signal.aborted) setCompany(result)
        } else {
          const result = await listCompanies(subject, signal)
          if (!signal.aborted) setDirectory(result)
        }
      } catch (cause) { if (!signal.aborted) setError(failure(cause)) }
    }
    void load()
    const visible = () => { if (document.visibilityState === 'visible') reload() }
    document.addEventListener('visibilitychange', visible)
    window.addEventListener('online', reload)
    return () => {
      controller.abort()
      document.removeEventListener('visibilitychange', visible)
      window.removeEventListener('online', reload)
    }
  }, [subject, id, bind, generation])

  const org = directory?.organizations.find(row => row.organizationId === id)
  const back = pageHref(locale, 'companies')
  return <>
    <header className="company-toolbar">
      {id && <a className="company-link" href={back}><ArrowLeft size={16} />{t.title}</a>}
      <button type="button" className="company-link" onClick={reload}><RefreshCw size={15} />{t.refresh}</button>
    </header>
    {error ? <Notice code={error} locale={locale} t={t} />
      : company ? <CompanyWorkspace company={company} t={t} locale={locale}
          recheck={() => { setCompany(undefined); setError('denied'); refresh() }} />
      : !directory ? <p role="status">{t.loading}</p>
      : !id ? <Directory directory={directory} locale={locale} t={t} />
      : !org || org.role !== 'admin' ? <Notice code="denied" locale={locale} t={t} />
      : <BindForm key={JSON.stringify([directory.issuer, id])} org={org} directory={directory}
          locale={locale} t={t} reload={reload} />}
  </>
}

export function CompaniesPage({ locale, account }: { locale: string; account: BrowserAccount }) {
  const t = messages(locale, 'companies')
  const subject = account.session?.user?.subject
  const id = location.pathname.split('/')[3] ?? ''
  const bind = new URLSearchParams(location.search).get('bind') === '1'
  const main = useRef<HTMLElement>(null)
  useEffect(() => { main.current?.focus({ preventScroll: true }) }, [id, bind])
  return <main className="shell companies" ref={main} tabIndex={-1}>
    {account.error ? <Notice code="unavailable" locale={locale} t={t} />
      : !account.session || account.leaving ? <p role="status">{t.loading}</p>
      : !subject ? <section><h1>{t.title}</h1><p>{t.intro}</p>
        {account.session.enabled ? <a className="primary-button" href={signInHref(locale)}>{t.signIn}</a> : <p>{t.disabled}</p>}</section>
      : <CompanyView key={JSON.stringify([subject, id, bind])} locale={locale} subject={subject} t={t} id={id} bind={bind}
          refresh={account.refresh} />}
  </main>
}
