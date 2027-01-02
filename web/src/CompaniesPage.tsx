import { BudgetPanel } from './BudgetPanel'
import { useEffect, useRef, useState } from 'react'
import { ArrowLeft, Building2, ChevronDown, ChevronRight, LayoutDashboard, Network, Plus, RefreshCw, ShieldCheck, Wallet } from 'lucide-react'
import { signInHref } from './account'
import type { BrowserAccount } from './useBrowserAccount'
import { bindingReceipt, CompanyError, companyOpening, listCompanies, pendingBinding, pendingKey, readCompany, readCompanyService, validOpeningName } from './companies'
import type { Binding, BindingReceipt, CompanyDetail, CompanyDirectory, CompanyService, OpeningInput, Organization } from './companies'
import { pageHref } from './locale'
import { messages } from './messages'
import { validClaimValue } from './permissions'
import { LaunchPanel } from './LaunchPanel'
import { StaffingPanel } from './StaffingPanel'
import { DepartmentsPanel } from './DepartmentsPanel'
import { DispatchPanel } from './DispatchPanel'
import { ChartPanel } from './ChartPanel'
import { MandatePanel } from './MandatePanel'
import { EmployeeKeys } from './EmployeeKeyPanel'
import { EmployeeProfile } from './EmployeeProfilePanel'
import './companies.css'

type Copy = Record<string, string>
type Context = { locale: string; subject: string; t: Copy; recheck: (error: unknown) => void }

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
      if (!write && org.company && error instanceof CompanyError && error.status === 404) {
        sessionStorage.removeItem(key)
        setPending(null)
        setNotice('otherBinding')
      } else if (write && (code === 'invalid' || code === 'conflict')) {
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
      {notice === 'otherBinding' && <Notice code={notice} locale={locale} t={t} />}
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

function OpeningPanel({ directory, locale, t, reload }: {
  directory: CompanyDirectory; locale: string; t: Copy; reload: () => void
}) {
  const { issuer, subject } = directory
  const [rows, setRows] = useState(directory.openings)
  const [name, setName] = useState('')
  const [unsaved, setUnsaved] = useState<OpeningInput>()
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const [expanded, setExpanded] = useState(new URLSearchParams(location.search).get('open') === '1' || (!directory.organizations.length && !rows.length))
  const pending = rows.some(row => row.state === 'pending')
  const current = useRef<AbortController | null>(null)
  useEffect(() => () => current.current?.abort(), [])

  async function send(action: 'draft' | 'confirm' | 'check', input: OpeningInput) {
    if (current.current || (action === 'confirm' && pending)) return
    if (!validOpeningName(input.name)) { setNotice('invalidOpening'); return }
    const controller = new AbortController()
    current.current = controller
    setBusy(true)
    setNotice('')
    if (action === 'draft') setUnsaved(input)
    try {
      const result = await companyOpening(input, action, controller.signal)
      if (controller.signal.aborted) return
      setRows(old => [result, ...old.filter(row => row.requestId !== result.requestId)])
      if (action === 'draft') {
        setUnsaved(undefined)
        setExpanded(false)
        setName('')
      } else if (action === 'check' && result.state === 'draft') setNotice('draftOnly')
    } catch (error) {
      if (controller.signal.aborted) return
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed')) {
        reload()
        return
      }
      if (error instanceof CompanyError && error.status === 403 && action === 'confirm') {
        setNotice('draftOnly')
      } else if (error instanceof CompanyError && (error.status === 403 || error.status === 404 || error.status === 409)) {
        reload()
      } else if (action === 'draft') {
        setNotice('saveUnknown')
      } else {
        // The server may have sent POST. Only expose read-only recovery until its journal confirms the outcome.
        setRows(old => old.map(row => row.requestId === input.requestId
          ? { ...input, state: 'pending', organizationId: null } : row))
        setNotice('unavailable')
      }
    } finally {
      if (!controller.signal.aborted) { current.current = null; setBusy(false) }
    }
  }

  return <section className="company-openings" aria-label={t.newOrg}>
    {!expanded && !pending && <button type="button" className="company-link" onClick={() => setExpanded(true)}>
      <Plus size={17} />{t.newOrg}
    </button>}
    {expanded && !pending && <form onSubmit={event => {
      event.preventDefault()
      void send('draft', unsaved ?? { issuer, subject, name: name.trim(), requestId: crypto.randomUUID() })
    }}>
      <label htmlFor="new-organization">{t.newName}</label>
      <p>{t.draftHint}</p>
      <div className="company-actions">
        <input autoFocus={new URLSearchParams(location.search).get('open') === '1'} id="new-organization" value={name} required readOnly={busy || !!unsaved} onChange={event => setName(event.target.value)} />
        <button className="primary-button" disabled={busy}>{unsaved ? t.repeat : t.saveDraft}</button>
      </div>
      {unsaved && <code>{unsaved.requestId}</code>}
    </form>}
    {rows.map(row => <article key={row.requestId} className="company-opening">
      <h2>{row.name}</h2>
      <p>{t.openingId} <code>{row.requestId}</code></p>
      {row.state === 'created' ? <>
        <p>{t.orgCreated} <code>{row.organizationId}</code></p>
        <a className="company-link" href={pageHref(locale, 'companies') + '/' + row.organizationId + '?bind=1'}>{t.bind}</a>
      </> : row.state === 'pending' ? <>
        <p role="status">{t.orgPending}</p>
        <button type="button" className="company-link" disabled={busy} onClick={() => void send('check', row)}>{t.check}</button>
      </> : <>
        <p>{t.confirmHint}</p>
        <button type="button" className="primary-button" disabled={busy || pending} onClick={() => void send('confirm', row)}>{t.confirm}</button>
      </>}
    </article>)}
    {busy && <p role="status">{t.working}</p>}
    {notice && <Notice code={notice} locale={locale} t={t} />}
  </section>
}

function needsReceipt(issuer: string, subject: string, id: string) {
  try { return !!sessionStorage.getItem(pendingKey(issuer, subject, id)) } catch { return false }
}

function Directory({ directory, locale, t, reload }: { directory: CompanyDirectory; locale: string; t: Copy; reload: () => void }) {
  const base = pageHref(locale, 'companies')
  const opening = new URLSearchParams(location.search).get('open') === '1'
  const form = <OpeningPanel directory={directory} locale={locale} t={t} reload={reload} />
  return <>
    <h1>{t.title}</h1>
    <p>{directory.organizations.length ? t.choose : t.empty}</p>
    {opening && form}
    <ul className="company-list">
      {directory.organizations.map(org => {
        const { organizationId: id, organizationName: label, company } = org
        const path = base + '/' + id
        const recover = org.role === 'admin' && needsReceipt(directory.issuer, directory.subject, id)
        const content = <>
          <Building2 size={23} aria-hidden="true" />
          <div><strong>{company?.name ?? label}</strong>
            {company && company.name !== label && <span>{label}</span>}
            <code>{id}</code>
          </div>
          <span>{t[org.role]}</span>
          <span className="company-action">{recover ? t.check : company ? t.open : org.role === 'admin' ? t.bind : t.unbound}
            {(company || org.role === 'admin') && <ChevronRight size={16} aria-hidden="true" />}
          </span>
        </>
        return <li key={id}>{company || org.role === 'admin'
          ? <a href={company && !recover ? path : path + '?bind=1'}>{content}</a>
          : <div>{content}</div>}</li>
      })}
    </ul>
    {!opening && form}
  </>
}

function CompanyWorkspace({ company, t, locale, recheck, reload }: {
  company: CompanyDetail; t: Copy; locale: string; recheck: (error: unknown) => void; reload: () => void
}) {
  const admin = company.role === 'admin'
  const blueprint = pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(company.organizationId)
  const [readBudget, setReadBudget] = useState(false)
  return <section className="company-detail">
    <div className="company-heading">
      <div><h1>{company.company.name}</h1><small>{t[company.role]}</small></div>
      {admin && <div className="company-actions">
        <a className="company-link" href={blueprint}><Network size={16}/>{messages(locale,'blueprint').open}</a>
        <a className="primary-button" href={blueprint + '&studio=1'}><LayoutDashboard size={16}/>{messages(locale, 'blueprint').studioTitle}</a>
      </div>}
    </div>
    <div className="company-modules">
    {company.role !== 'viewer' && <MandatePanel company={company} t={t} reload={reload} />}
    {admin && <>
      <ChartPanel company={company} t={t} reload={reload} />
      <EmployeeKeys company={company} t={t} reload={reload}
        renderEmployee={employee => <EmployeeProfile employee={employee} t={t} reload={reload} />} />
      <DepartmentsPanel company={company} t={t} reload={reload} />
      <DispatchPanel company={company} t={t} reload={reload} />
      <StaffingPanel company={company} t={t} reload={reload} />
      <LaunchPanel company={company} t={t} reload={reload} />
    </>}
    <details className="employee-keys" onToggle={e => {
      if (e.target === e.currentTarget && e.currentTarget.open) setReadBudget(true)
    }}>
      <summary><Wallet size={19}/>{messages(locale,'budget').title}<ChevronDown size={18}/></summary>
      {readBudget && <BudgetPanel company={company} locale={locale} recheck={recheck} />}
    </details>
    <details className="employee-keys">
      <summary><ShieldCheck size={19}/>{t.checkService}<ChevronDown size={18}/></summary>
      <dl>
      <div><dt>{t.organization}</dt><dd><code>{company.organizationId}</code></dd></div>
      <div><dt>{t.role}</dt><dd>{t[company.role]}</dd></div>
      <div><dt>{t.issuer}</dt><dd>{company.issuer}</dd></div>
      </dl>
      <ServiceCheck company={company} t={t} reload={reload} />
    </details>
    </div>
  </section>
}

function ServiceCheck({ company, t, reload }: { company: CompanyDetail; t: Copy; reload: () => void }) {
  const [id, setId] = useState('')
  const [receipt, setReceipt] = useState<CompanyService>()
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const current = useRef<AbortController | null>(null)
  useEffect(() => () => current.current?.abort(), [])

  async function check() {
    if (current.current) return
    const controller = new AbortController()
    current.current = controller
    const { signal } = controller
    setReceipt(undefined)
    setBusy(true)
    setNotice('')
    try {
      const result = await readCompanyService(company, id.trim(), signal)
      if (!signal.aborted) setReceipt(result)
    } catch (cause) {
      if (signal.aborted) return
      if (cause instanceof CompanyError && cause.status === 400) setNotice('invalidService')
      else if (cause instanceof CompanyError && cause.status === 404) {
        // An inaccessible company and an inaccessible service deliberately return the same status.
        try {
          const fresh = await readCompany(company.subject, company.organizationId, signal)
          if (signal.aborted) return
          if (fresh.issuer !== company.issuer || fresh.role !== company.role) reload()
          else setNotice('noService')
        } catch { if (!signal.aborted) reload() }
      } else if (cause instanceof CompanyError &&
        ([401, 403, 409].includes(cause.status) || cause.message === 'organization_unavailable')) reload()
      else setNotice('noService')
    } finally {
      if (!signal.aborted) { current.current = null; setBusy(false) }
    }
  }

  return <section className="company-openings">
    <form onSubmit={event => { event.preventDefault(); void check() }}>
      <label htmlFor="company-service">{t.serviceId}</label>
      <p>{t.serviceHint}</p>
      <div className="company-actions">
        <input id="company-service" required value={id} readOnly={busy} autoComplete="off"
          onChange={event => { setId(event.target.value); setNotice(''); setReceipt(undefined) }} />
        <button className="primary-button" disabled={busy}>{busy ? t.working : t.checkService}</button>
      </div>
      {notice && <p role="alert">{t[notice]}</p>}
      {receipt && <p role="status">{t.serviceVerified} <strong>{receipt.slug}</strong> <code>{receipt.serviceId}</code></p>}
    </form>
  </section>
}

function CompanyToolbar({ locale, t, id, reload }: { locale: string; t: Copy; id: string; reload: () => void }) {
  return <header className="company-toolbar">
    {id && <a className="company-link" href={pageHref(locale, 'companies')}><ArrowLeft size={16} />{t.title}</a>}
    <button type="button" className="company-link" onClick={reload}><RefreshCw size={15} />{t.refresh}</button>
  </header>
}

function CompanyView({ locale, subject, t, id, bind, recheck }: Context & { id: string; bind: boolean }) {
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
    return () => controller.abort()
  }, [subject, id, bind, generation])

  const org = directory?.organizations.find(row => row.organizationId === id)
  return <>
    <CompanyToolbar locale={locale} t={t} id={id} reload={reload} />
    {error ? <Notice code={error} locale={locale} t={t} />
      : company ? <CompanyWorkspace company={company} t={t} locale={locale} recheck={recheck} reload={reload} />
      : !directory ? <p role="status">{t.loading}</p>
      : !id ? <Directory directory={directory} locale={locale} t={t} reload={reload} />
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
  const scope = JSON.stringify([subject, id, bind])
  // A session refresh unmounts CompanyView. Keep a failed budget read from
  // triggering another automatic company load when the session returns.
  const [blocked, setBlocked] = useState<{ scope: string; code: string }>()
  const main = useRef<HTMLElement>(null)
  useEffect(() => { main.current?.focus({ preventScroll: true }) }, [id, bind])
  return <main className="shell companies" ref={main} tabIndex={-1}>
    {account.error ? <Notice code="unavailable" locale={locale} t={t} />
      : !account.session || account.checkingSession || account.leaving ? <p role="status">{t.loading}</p>
      : !subject ? <section><h1>{t.title}</h1><p>{t.intro}</p>
        {account.session.enabled ? <a className="primary-button" href={signInHref(locale)}>{t.signIn}</a> : <p>{t.disabled}</p>}</section>
      : blocked?.scope === scope ? <>
        <CompanyToolbar locale={locale} t={t} id={id} reload={() => setBlocked(undefined)} />
        <Notice code={blocked.code} locale={locale} t={t} />
      </>
      : <CompanyView key={scope} locale={locale} subject={subject} t={t} id={id} bind={bind}
          recheck={error => { setBlocked({ scope, code: failure(error) }); void account.refresh() }} />}
  </main>
}
