import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { LogIn, ShieldCheck, Plus, Settings2, Building2, ChevronRight, FileDown, FileUp, GitBranch, Play, RotateCw, Database, Unplug, ListFilter } from 'lucide-react'
import { messages } from '../messages'
import { signInHref } from '../account'
import { deskBrowseRead, deskPendingKey, pageHref, prepareDeskRenewal, rememberDesk } from '../locale'
import { CompanyError, listCompanies, readCompany } from '../companies'
import type { CompanyDetail, Organization } from '../companies'
import { dispatches } from '../dispatch'
import type { Queue } from '../dispatch'
import { organizationChart } from '../chart'
import type { ChartView } from '../chart'
import { BlueprintError, blueprintClient, changedPaths, formatField, inspectWork, planScenario, portable, portableWork, previewWork, recordInput, emptyDefinition, transitionBlockers, transitionTargets } from './client'
import { Lifecycle } from './Lifecycle'
import { Controls } from './Controls'
import { Governance } from './Governance'
import { Upgrade } from './Upgrade'
import { Workflow } from './Workflow'
import { Planner } from './Planner'
import type { Change, Field, Instance, Pending, Preview, Problem, Receipt, Version, WorkPackage, Workspace } from './client'
import { addMembers, memberOptions, isListCreation, readRequirements, type Definition, type StudioView, type studioRecords } from './client'
import './blueprint.css'

const StudioPanel = lazy(() => import('./WorkPanel').then(m => ({default:m.StudioPanel})))
const WorkPanel = lazy(() => import('./WorkPanel').then(m => ({default:m.WorkPanel})))

type Copy = Record<string, string>
type Props = { locale: string; subject: string | null; hosted: boolean; checking?: boolean }

function DeskLogin({ locale, subject, retry }: Pick<Props, 'locale'|'subject'> & { retry?: () => void }) {
  const t = messages(locale, 'blueprint')
  const [leaving, setLeaving] = useState(false)
  useEffect(() => {
    const restore = () => setLeaving(false)
    window.addEventListener('pageshow', restore)
    return () => window.removeEventListener('pageshow', restore)
  }, [])
  return <section className="desk-login">
    <ShieldCheck size={32} />
    <h2>{subject ? t.deskVerify : t.studioTitle}</h2>
    <p>{subject ? t.organization_sign_in_required : t.deskWelcome}</p>
    <div>
      <button className="primary-button" disabled={leaving} onClick={() => {
        setLeaving(true)
        rememberDesk(new URL(location.href), subject)
        location.assign(signInHref(locale))
      }}><LogIn size={16}/>{subject ? t.deskContinue : messages(locale,'account').signIn}</button>
      {retry && <button disabled={leaving} onClick={retry}><RotateCw size={15}/>{t.deskRefresh}</button>}
    </div>
  </section>
}

function loginRequired(error: unknown) {
  return (error instanceof BlueprintError || error instanceof CompanyError) && error.status === 401 &&
    (error.message === 'organization_sign_in_required' || error.message === 'sign_in_required')
}

function renewLocalDesk(error: unknown, subject: string, locale: string) {
  if (!import.meta.env.DEV || document.hidden || !loginRequired(error) ||
      !(error instanceof Error) || error.message!=='organization_sign_in_required' ||
      !prepareDeskRenewal(new URL(location.href),subject)) return
  location.replace(signInHref(locale))
}

export function BlueprintPage({ locale, subject, hosted, checking }: Props) {
  const t = messages(locale, 'blueprint')
  const organization = new URLSearchParams(location.search).get('organization')
  const studio = new URLSearchParams(location.search).get('studio') === '1'
  const owner = useRef<string | null>(null)
  const switched = studio && organization && subject && owner.current && owner.current !== subject
  useEffect(() => {
    if (switched) location.replace(pageHref(locale, 'blueprint') + '?studio=1')
    else if (!studio || !organization || subject) owner.current = subject
  }, [studio, organization, subject, locale, switched])
  if (checking || switched) return <main className="shell blueprint" role="status">{t.loading}</main>
  if (!subject) return <main className="shell blueprint">
    {studio ? <DeskLogin locale={locale} subject={null}/> : <><h1>{t.title}</h1>
      <a className="primary-button" href={pageHref(locale, 'account')}>{t.signIn}</a></>}</main>
  if (organization && new URLSearchParams(location.search).get('lifecycle') === '1') {
    return <Lifecycle key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('controls') === '1') {
    return <Controls key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('governance') === '1') {
    return <Governance key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  return <main className="shell blueprint" onChangeCapture={event=>{
    const form = (event.target as HTMLElement).closest('form')
    if (form) form.dataset.edited = 'true'
  }}>
    <div className="bp-title"><h1>{studio ? t.studioTitle : t.title}</h1>{organization &&
      <a href={pageHref(locale, 'blueprint') + (studio ? '?studio=1' : '')}>{t.companies}</a>}</div>
    {organization
      ? <Editor key={JSON.stringify([subject, organization, hosted])} subject={subject} hosted={hosted} org={organization} locale={locale} t={t} />
      : <ChooseCompany key={subject} subject={subject} locale={locale} t={t} />}
  </main>
}

function ChooseCompany({ subject, locale, t }: { subject: string; locale: string; t: Copy }) {
  const studio = new URLSearchParams(location.search).get('studio') === '1'
  const [expired, setExpired] = useState(false)
  const [companies, setCompanies] = useState<Organization[] | null>()
  useEffect(() => {
    const controller = new AbortController()
    listCompanies(subject, controller.signal).then(directory => {
      if (!controller.signal.aborted) setCompanies(directory.organizations.filter(org => org.company))
    }).catch(error => {
      if (controller.signal.aborted) return
      renewLocalDesk(error,subject,locale)
      setExpired(loginRequired(error))
      setCompanies(null)
    })
    return () => controller.abort()
  }, [subject])
  if (expired) return <DeskLogin locale={locale} subject={subject}/>
  return <>
    <p role="status">{companies === undefined ? t.loading : companies === null ? t.network :
      studio ? companies.length ? t.deskChoose : t.deskStart : t.choose}</p>
    {studio ? <div className="desk-directory">{companies?.map(org =>
      <a key={org.organizationId} href={org.role === 'admin'
        ? pageHref(locale, 'blueprint') + '?studio=1&organization=' + encodeURIComponent(org.organizationId)
        : pageHref(locale, 'companies') + '/' + encodeURIComponent(org.organizationId)}>
        <Building2 size={21}/><div><strong>{org.company?.name}</strong>
          <small>{messages(locale,'companies')[org.role]} · {org.organizationId.slice(-6)}</small></div><ChevronRight size={16}/>
      </a>)}
      {companies && <a className="desk-add" href={pageHref(locale, 'companies') + '?open=1'}><Plus size={21}/>{t.deskNewCompany}</a>}
    </div> :
    <ul>{companies?.map(org => <li key={org.organizationId}>
      <strong>{org.company?.name}</strong> · <code>{org.organizationId}</code>
      <div className="company-actions">
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&governance=1'}>{t.governance}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&controls=1'}>{t.controls}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&lifecycle=1'}>{t.lifecycle}</a>
        {org.role === 'admin' && <>
          <a className="primary-button" href={pageHref(locale, 'blueprint') + '?studio=1&organization=' + encodeURIComponent(org.organizationId)}>{t.studioTitle}</a>
          <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId)}>{t.open}</a>
        </>}
      </div>
    </li>)}</ul>}
    <div className="bp-toolbar"><a className="company-link" href={pageHref(locale, 'companies')}><Settings2 size={16}/>{messages(locale, 'companies').title}</a>
      {studio && <a href={pageHref(locale,'discussions')}>{messages(locale,'shell').discussions}</a>}</div>
  </>
}

function Problems({ items, t }: { items: Problem[]; t: Copy }) {
  if (!items.length) return null
  return <ul className="bp-problems" role="alert">{items.map(({ path, code }, i) =>
    <li key={i}>{path && <code>{path} </code>}{t[code] ?? code}</li>)}</ul>
}

function ReadSummary({definition,t}: {definition:Definition; t:Copy}) {
  let rows
  try { rows = readRequirements(definition) } catch { return <p role="alert">{t.invalid_read_requirement}</p> }
  if (!rows) return null
  return <div className="bp-reads">
    <h3><Database size={16}/>{t.packageReads} · {rows.length}</h3>
    {!rows.length ? <p><Unplug size={15}/>{t.packageNoReads}</p> : <>
      <p>{t.packageReadScope}</p>
      <ul>{rows.map(({rule,object,columns,choices,links})=><li key={rule.key}>
        <div><strong>{rule.label}</strong><span>{t.packageLimit} {rule.limit}</span></div>
        <div><span>{t.packageRole} {rule.role}</span><ChevronRight size={14}/><b>{object.label}</b></div>
        {links.map(link=><div key={link.key}>
          <GitBranch size={15}/><span>{t.packageReadLink} · {link.edge}</span>
          <ChevronRight size={14}/><b>{link.object}</b><span> · {link.state}</span>
          {link.member && <small>{t.packageMemberOf} {link.member.group} · {link.member.checks.join(' / ')}</small>}
        </div>)}
        <details>
          <summary><ListFilter size={14}/> {t.packageColumns} · {columns.length}</summary>
          <small><code>{rule.service} / {rule.operation} · {rule.key}</code></small>
          {choices.map(({field,options})=><small key={field.key}><b>{field.label}</b> · {options.join(' / ')}</small>)}
          <p>{columns.map(f=>f.label).join(' · ')}</p>
        </details>
      </li>)}</ul>
    </>}
  </div>
}

function PackageSummary({pack,t}: {pack:WorkPackage; t:Copy}) {
  const {objects,views,handoffs} = pack.definition
  const steps = handoffs!
  return <section className="bp-package">
    <h3><GitBranch size={17}/>{t.packagePreview} · {steps.length}</h3>
    <ul>{steps.map(step => {
      const from = steps.find(s=>s.workflow===step.fromWorkflow)
      const input = objects.find(o=>o.key===views.find(v=>v.key===step.view)!.object)!
      const fields = step.fields.map(key=>input.fields.find(f=>f.key===key)!.label)
      return <li key={step.workflow}>
        <div><span>{input.label}</span>
          <ChevronRight size={14}/><b>{step.label}</b><ChevronRight size={14}/>
          <span>{objects.find(o=>o.key===step.output)!.label}</span></div>
        <small>{t.packageRole} <b>{step.role}</b> · {t.workSkill} {step.skill} / {step.skillVersion}</small>
        {from && <small>{t.packageAfter} · {from.label}</small>}
        <small>{t.packageFields} · {fields.join(' · ')}</small>
      </li>
    })}</ul>
    <ReadSummary definition={pack.definition} t={t}/>
    <p>{t.packageScope}</p>
  </section>
}

function Editor({ subject, hosted, org, locale, t }: { subject: string; hosted: boolean; org: string; locale: string; t: Copy }) {
  const client = useRef<ReturnType<typeof blueprintClient> | null>(null)
  const [company, setCompany] = useState<CompanyDetail | null>()
  const [queue, setQueue] = useState<Queue | null>()
  const [chart, setChart] = useState<ChartView | null>()
  const [data, setData] = useState<Workspace>()
  const [selected, setSelected] = useState<number>()
  const [definition, setDefinition] = useState('')
  const [importing, setImporting] = useState(false)
  const [packageFile, setPackageFile] = useState(false)
  const initialScenario = JSON.stringify(planScenario({ sample: { object: '', values: {}, links: [] } }), null, 2)
  const [scenario, setScenario] = useState(initialScenario)
  const [preview, setPreview] = useState<Preview>()
  const [busy, setBusy] = useState(false)
  const [problems, setProblems] = useState<Problem[]>([])
  const [receipt, setReceipt] = useState<Receipt & {listKey?:string}>()
  const [pending, setPending] = useState<Pending>()
  const [tab, setTab] = useState<'studioTitle' | 'model' | 'planner' | 'records' | 'simulate' | 'workflow' | 'work' | 'upgrades'>(new URLSearchParams(location.search).get('studio') === '1' ? 'studioTitle' : 'model')
  const [waiting, setWaiting] = useState<number>()
  const [expired, setExpired] = useState(false)
  const [retry, setRetry] = useState(0)
  const browse = useRef({org, editing:false, pending:false, busy:false})
  const visitedEditor = useRef(false)
  const loading = useRef(false)
  const pendingKey = deskPendingKey(subject, org)
  const [unresolved, setUnresolved] = useState(() => {
    try { return sessionStorage.getItem(pendingKey) }
    catch { return null }
  })
  const initial = () => JSON.stringify(emptyDefinition(), null, 2)

  function showVersion(version?: Version) {
    setSelected(version?.revision)
    setDefinition(version ? portable(version) : initial())
    setScenario(version?.plan ? JSON.stringify(planScenario(version.plan), null, 2) : initialScenario)
    setPreview(undefined)
    setImporting(false)
    setPackageFile(false)
  }

  const accessFailed = useCallback((error: unknown) => {
    if (loginRequired(error)) {
      browse.current.pending = true
      setExpired(true)
    }
  }, [])

  // Keep the callback stable for roster and delivery effects. Check current
  // edits and writes at response time, even if a request started while idle.
  const readFailed = useCallback((error: unknown) => {
    if (!loginRequired(error)) return
    const state = browse.current
    if (deskBrowseRead(new URL(location.href), {...state,busy:state.busy && !loading.current}) &&
        !document.querySelector('.blueprint form[data-edited]')) renewLocalDesk(error,subject,locale)
    accessFailed(error)
  }, [subject,locale,accessFailed])

  function report(error: unknown) {
    accessFailed(error)
    if (error instanceof BlueprintError) {
      if ([401, 403, 404].includes(error.status) ||
        error.message === 'account_changed' || error.message === 'organization_unavailable') {
        // Only an authorized reload can re-enable a pending request.
        setData(undefined)
        setDefinition('')
        setPreview(undefined)
        setReceipt(undefined)
      }
      setProblems(error.problems.length ? error.problems : [{ path: '', code: error.message }])
    } else {
      setProblems([{ path: '', code: error instanceof SyntaxError ? 'invalid_json' : 'network' }])
    }
  }

  useEffect(() => {
    const controller = new AbortController()
    const session = blueprintClient(subject, org, controller.signal, fetch, hosted)
    client.current = session
    loading.current = true
    setCompany(undefined)
    setExpired(false)
    readCompany(subject, org, controller.signal).then(detail => {
      if (!controller.signal.aborted) setCompany(detail)
    }).catch(error => { if (!controller.signal.aborted) { readFailed(error); setCompany(null) } })
    setBusy(true)
    setProblems([])
    session.load().then(workspace => {
      if (controller.signal.aborted) return
      setData(workspace)
      showVersion(workspace.versions.at(-1))
    }).catch(error => {
      if (controller.signal.aborted) return
      if (retry===0) renewLocalDesk(error,subject,locale)
      else readFailed(error)
      report(error)
    })
      .finally(() => {
        if (!controller.signal.aborted) {
          loading.current = false
          setBusy(false)
        }
      })
    return () => controller.abort()
  }, [subject, hosted, org, retry])

  const published = data?.versions.find(v => v.revision === data.published)
  const studioActive = tab === 'studioTitle' || (tab === 'work' && published?.definition.handoffs != null)
  useEffect(() => {
    setChart(undefined)
    if (!studioActive || !company) return
    const controller = new AbortController()
    organizationChart(company, controller.signal)
      .then(view => { if (!controller.signal.aborted) setChart(view) })
      .catch(error => { if (!controller.signal.aborted) { readFailed(error); setChart(null) } })
    return () => controller.abort()
  }, [company, studioActive])

  const readTickets = studioActive && company?.role === 'admin' && data?.workflows.runs.some(r => r.author === subject && r.work)
  useEffect(() => {
    setQueue(undefined)
    if (!readTickets || !company) return
    const controller = new AbortController()
    dispatches(company, controller.signal)
      .then(q => { if (!controller.signal.aborted) setQueue(q) })
      .catch(error => { if (!controller.signal.aborted) { readFailed(error); setQueue(null) } })
    return () => controller.abort()
  }, [company, readTickets, data?.revision])

  async function receive(id: number, wait: boolean) {
    const session = client.current
    if (!session) return
    setWaiting(id)
    setProblems([])
    try {
      const { job } = await session.job(id, wait)
      if (job.result == null) return
      const workspace = await session.load()
      if (client.current !== session) return
      const draft = workspace.versions.find(v => v.revision === job.result && v.plan?.requestId === id)
      if (!draft) throw new BlueprintError('plan_changed', 409)
      setData(workspace)
      showVersion(draft)
      setTab('planner')
    } catch (error) {
      if (client.current === session) report(error)
    } finally {
      setWaiting(undefined)
    }
  }

  async function submit(op: Pending | undefined, key: string) {
    const session = client.current
    if (!session || busy) return
    setBusy(true)
    setProblems([])
    setReceipt(undefined)
    let committed = false
    try {
      try { sessionStorage.setItem(pendingKey, key) }
      catch { throw new BlueprintError('storage_disabled', 400) }
      setUnresolved(key)
      setPending(op ?? pending)
      const result = op ? await session.commit(op) : await session.reconcile(key)
      committed = true
      setReceipt({...result,listKey:key})
      try { sessionStorage.removeItem(pendingKey) } catch { /* The receipt is already confirmed. */ }
      setUnresolved(null)
      setPending(undefined)
      const workspace = await session.load()
      setData(workspace)
      if (op?.body.change.kind === 'requestPlan' || workspace.pendingPlans.includes(result.revision)) {
        setTab('planner')
        await receive(result.revision, true)
      } else if (op?.body.change.kind === 'template') {
        const selected = workspace.versions.find(v => v.revision === result.version)
        if (selected && !unsaved) showVersion(selected)
      } else if (!op || ['draft', 'import', 'installWork', 'publish', 'edit', 'revisePlan'].includes(op.body.change.kind)) {
        showVersion(workspace.versions.find(v => v.revision === result.version))
      }
    } catch (error) {
      // A retry can fail after the original write committed. Keep that key for lookup.
      if (!committed && op && !unresolved && error instanceof BlueprintError &&
        [400, 401, 403, 404, 409, 413, 415, 422].includes(error.status)) {
        try { sessionStorage.removeItem(pendingKey) } catch { /* Nothing new was submitted if storage was disabled. */ }
        setUnresolved(null)
        setPending(undefined)
      }
      // A missing receipt and lost membership both return 404. Hide the previous
      // workspace and keep the original key until a scoped lookup succeeds.
      if (!op && !committed && error instanceof BlueprintError && error.status === 404) {
        report(new BlueprintError('receipt_pending', 404))
      } else report(error)
    } finally {
      setBusy(false)
    }
  }

  function write(change: Change) {
    if (!data || busy || unresolved || waiting) return
    const key = crypto.randomUUID()
    void submit({ key, body: { expectedRevision: data.revision, change } }, key)
  }

  async function simulate() {
    if (!client.current || busy || editingWork) return
    setBusy(true)
    setPreview(undefined)
    setProblems([])
    try {
      setPreview(await client.current.preview({ ...JSON.parse(scenario), definition: JSON.parse(definition) }))
    } catch (error) {
      report(error)
    } finally {
      setBusy(false)
    }
  }

  const version = data?.versions.find(v => v.revision === selected)
  const latest = data?.versions.at(-1)
  const file = useMemo(() => {
    const pack = data && tab === 'model' && portableWork(data)
    return pack ? JSON.stringify(pack) : null
  }, [data,tab])
  const {pack, problem} = useMemo(() => inspectWork(definition), [definition])
  const editingWork = packageFile || pack !== undefined
  const hasContent = data && Boolean(data.versions.length || data.instances.length || data.workflows.versions.length ||
    data.workflows.runs.length || data.workflows.schedules.length)
  const tooLarge = pack && new TextEncoder().encode(JSON.stringify({
    expectedRevision:data?.revision,change:{kind:'installWork',package:pack}
  })).length > 128 * 1024
  const locked = busy || Boolean(unresolved) || Boolean(waiting)
  const pristine = version && portable(version) === definition && !importing
  const unsaved = version ? !pristine : importing || definition !== initial()
  useLayoutEffect(() => {
    // The workflow and planner keep their own edits while hidden.
    if (tab !== 'studioTitle') visitedEditor.current = true
    browse.current = {org, busy, editing:visitedEditor.current || !!data && unsaved,
      pending:expired || unresolved!==null || !!pending || waiting!==undefined}
  })
  const changes = published && version && published !== version
    ? changedPaths(published.definition, version.definition) : null
  if (expired) return <DeskLogin locale={locale} subject={subject} retry={() => {
    setData(undefined)
    setRetry(n => n + 1)
  }}/>
  const toolbar = <div className="bp-toolbar">
      <span><strong>{data && company?.company.name || t.company}</strong> <code>{org}</code></span>
      <a href={'?organization='+encodeURIComponent(org)+'&lifecycle=1'}>{t.lifecycle}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&controls=1'}>{t.controls}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&governance=1'}>{t.governance}</a>
      {data && <span>{t.published} <b>{data.published ? 'v' + data.published : t.none}</b></span>}
      <button type="button" disabled={busy || !!waiting} onClick={() => setRetry(n => n + 1)}><RotateCw size={14} />{t.reload}</button>
    </div>
  const tabs = <nav aria-label={t.title} className="bp-tabs">{(['studioTitle', 'model', 'planner', 'simulate', 'records', 'workflow', 'work', 'upgrades'] as const).filter(k => k !== 'work' || published?.definition.handoffs == null).map(key =>
        <button key={key} disabled={!!waiting} aria-pressed={tab === key} onClick={() => setTab(key)}>{t[key]}</button>)}</nav>
  return <>
    {(!studioActive || !data && !problems.length) && toolbar}
    <Problems t={t} items={problems} />
    {studioActive && !!problems.length && <div className="bp-toolbar">
      <button disabled={busy || !!waiting} onClick={()=>setRetry(n=>n+1)}><RotateCw size={15}/>{t.deskRefresh}</button>
    </div>}
    {receipt && <p role="status">{t.committed} #{receipt.revision} {receipt.instance}</p>}
    {receipt?.listKey && data && company?.role==='admin' && company.subject===subject &&
      isListCreation(data,receipt) && <details className="desk-save-key">
      <summary>{t.listKey}</summary><p>{t.listKeep}</p><code>{receipt.listKey}</code>
    </details>}
    {unresolved && <div className="bp-toolbar" role="status">
      <span>{t.unresolved} <code>{unresolved}</code></span>
      <button disabled={busy} onClick={() => void submit(undefined, unresolved)}>{t.lookup}</button>
      {pending && data && <button disabled={busy} onClick={() => void submit(pending, pending.key)}>{t.retry}</button>}
    </div>}
    {busy && <progress aria-label={t.loading} />}
    {data && <>
      {data.pendingPlans.map(id => <section className="bp-job" key={id} role="status">
        <b>{waiting === id ? t.waiting : t.pendingPlan} #{id}</b>
        <p>{t.handOff}</p>
        {/^[a-f0-9-]{36}$/.test(org) && <code>sh infra/local/blueprint-plan.sh --job {org} {id}</code>}
        <button disabled={locked || unsaved} onClick={() => void receive(id, false)}>{t.readPlan}</button>
      </section>)}
      {!studioActive && tabs}
      <Suspense fallback={<p role="status">{t.loading}</p>}>
      {studioActive &&
        <StudioPanel key={published?.revision ?? 'none'} data={data} subject={subject} published={published}
          listReceipt={async key=>{
            const session=client.current
            if (!session || locked) return null
            try {
              const receipt=await session.reconcile(key)
              const fresh=await session.load()
              return client.current===session && fresh.revision===data.revision &&
                fresh.published===data.published ? receipt : null
            } catch (error) {
              if (client.current===session) readFailed(error)
              return null
            }
          }}
          locked={locked} t={t} write={write} navigate={setTab}
          settings={<>{toolbar}{tabs}</>} changeCompany={pageHref(locale, 'blueprint') + '?studio=1'}
          refresh={automatic => {
            const state = browse.current
            if (automatic && (state.editing || state.pending || state.busy || state.org !== org)) return
            setRetry(n => n + 1)
          }} refreshing={busy || !!waiting}
          company={company} queue={queue} accessFailed={readFailed} recordsUnavailable={!!problems.length}
          initialSection={new URLSearchParams(location.search).get('section')} initialView={new URLSearchParams(location.search).get('view') ?? ''} initialHash={location.hash}
          chart={company === null ? null : chart} chartCopy={messages(locale, 'companies')}
          recordForm={(view,contexts) => published && <RecordForm key={view.key + ':' + data.revision} version={published} view={view} contexts={contexts}
            data={data} t={t} locked={locked} write={write} />}
          companyHref={pageHref(locale, 'companies') + '/' + encodeURIComponent(org) + '#dispatch'} />}
      {tab === 'work' && published?.definition.handoffs == null && <WorkPanel key={data.revision} data={data} subject={subject} published={published}
        locked={locked} t={t} write={write} navigate={setTab}
        companyHref={pageHref(locale, 'companies') + '/' + encodeURIComponent(org) + '#dispatch'} />}
      </Suspense>
      {tab === 'upgrades' && <Upgrade key={data.revision} t={t} data={data} locked={locked} write={write} report={report}
        preview={async plan => {
          if (!client.current || locked) return
          setBusy(true)
          setProblems([])
          try { return await client.current.previewUpgrade(plan) }
          catch (error) { report(error) }
          finally { setBusy(false) }
        }} />}
      <div hidden={tab !== 'workflow'}><Workflow t={t} book={data.workflows} locked={locked}
        committed={receipt?.revision} committedRun={receipt?.instance} write={write} simulate={async sample => {
          if (!client.current || locked) return
          setBusy(true)
          setProblems([])
          try { return await client.current.previewFlow(sample) }
          catch (error) { report(error) }
          finally { setBusy(false) }
        }} /></div>
      {tab === 'planner' && unsaved && <p>{t.unsaved}</p>}
      <div hidden={tab !== 'planner'}><Planner key={version?.revision ?? 'blank'} t={t} version={version}
        versions={data.versions} locked={locked || unsaved} write={write}
        rehearse={() => setTab('simulate')} /></div>
      {tab === 'model' && <div className="bp-grid">
        <div>
          <div className="bp-toolbar">
            <label className="bp-file"><FileUp size={16} />{t.importFile}
              <input type="file" accept="application/json,.json" disabled={locked} onChange={async event => {
                const file = event.target.files?.[0]
                if (!file) return
                event.target.value = ''
                try {
                  if (file.size > 128 * 1024) throw new BlueprintError('blueprint_capacity', 413)
                  const text = await file.text()
                  const graph = JSON.parse(text)
                  setDefinition(JSON.stringify(graph, null, 2))
                  setPackageFile(previewWork(text) !== undefined)
                  setImporting(true)
                  setProblems([])
                  setPreview(undefined)
                } catch (error) { report(error) }
              }} />
            </label>
            {version && <a download={'definition-v' + version.revision + '.json'}
              href={'data:application/json;charset=utf-8,' + encodeURIComponent(portable(version))}><FileDown size={16} />{t.export} v{version.revision}</a>}
            {published && file && <a download={'work-v' + published.revision + '.json'}
              href={'data:application/json;charset=utf-8,' + encodeURIComponent(file)}><FileDown size={16}/>{t.exportPackage} v{published.revision}</a>}
            {published?.definition.handoffs?.length && !file ? <small>{t.packageUnavailable}</small> : null}
          </div>
          {pack && <PackageSummary pack={pack} t={t}/>}
          {editingWork && !pack && <Problems t={t} items={[problem ?? {code:'invalid_work_package',path:''}]} />}
          {pack && hasContent && <p role="alert">{t.work_package_conflict}</p>}
          {tooLarge && <p role="alert">{t.blueprint_capacity}</p>}
          {editingWork && <div className="bp-toolbar">
            <button className="primary-button" disabled={locked || !pack || hasContent || !!tooLarge}
              onClick={() => pack && write({kind:'installWork',package:pack})}>{t.installPackage}</button>
            <button disabled={locked} onClick={() => showVersion(version)}>{t.cancelPackage}</button>
          </div>}
          <details key={packageFile ? 'package' : 'definition'} open={!packageFile}>
            <summary>{editingWork ? t.packageSource : importing ? t.importDraft : t.definition}</summary>
            <textarea className="bp-code" aria-label={editingWork ? t.packageSource : t.definition} spellCheck={false} value={definition} readOnly={locked} onChange={event => {
              setDefinition(event.target.value)
              setPreview(undefined)
            }} />
          </details>
          {!editingWork && <div className="bp-toolbar">
            <button disabled={locked} onClick={() => {
              try {
                const graph = JSON.parse(definition)
                write(version && !importing ? { kind: 'edit', base: version.revision, definition: graph }
                  : { kind: importing ? 'import' : 'draft', definition: graph })
              }
              catch (error) { report(error) }
            }}>{t.save}</button>
            <button className="primary-button" disabled={locked || !pristine || version !== latest || version.draft !== null || version.source === 'upgradeDraft'
                || (version.source === 'template' && !!data.published) || data.templates.retired.some(r => r.version === version.revision)}
              onClick={() => version && write({ kind: 'publish', draft: version.revision })}>{t.publish}</button>
          </div>}
        </div>
        <aside>
          <h2>{t.versions}</h2>
          <select disabled={busy} aria-label={t.versions} value={selected ?? ''} onChange={event => showVersion(data.versions.find(v => v.revision === Number(event.target.value)))}>
            <option value="">{t.example}</option>
            {[...data.versions].reverse().map(v => <option key={v.revision} value={v.revision}>v{v.revision} · {t[v.source] ?? v.source}</option>)}
          </select>
          {version && <>
            <p>{t.author} <code>{version.author}</code></p>
            {version.plan && <button onClick={() => setTab('planner')}>{t.proposal} · {version.plan.model}</button>}
            {version.draft && <p>{t.fromDraft} v{version.draft}</p>}
            {!editingWork && <ReadSummary definition={version.definition} t={t}/>}
            {changes && <details><summary>{t.changes} · v{version.revision} / v{published?.revision} ({changes.length})</summary>
              {changes.map(path => <div key={path}><code>{path}</code></div>)}</details>}
            {version.definition.objects.map(object => <section key={object.key}>
              <h3><GitBranch size={16} /> {object.label}</h3>
              <p>{object.fields.map(f => f.label + (f.required ? ' *' : '')).join(' · ')}</p>
              {object.transitions.map(step => <div className="bp-transition" key={step.key}>
                <span>{step.from}</span><small>{step.key} →</small><b>{step.to}</b>
              </div>)}
            </section>)}
          </>}
          {!version && <p>{t.start}</p>}
        </aside>
      </div>}
      {tab === 'simulate' && editingWork && <div className="bp-toolbar">
        <p>{t.packageInEditor}</p>
        <button onClick={() => setTab('model')}>{t.model}</button>
      </div>}
      {tab === 'simulate' && !editingWork && <div className="bp-grid">
        <div><label>{t.scenario}<textarea className="bp-code" value={scenario} spellCheck={false} readOnly={busy}
          onChange={event => { setScenario(event.target.value); setPreview(undefined) }} /></label>
          <button className="primary-button" disabled={busy} onClick={simulate}><Play size={15} />{t.run}</button></div>
        <aside><h2>{t.trace}</h2><p>{t.simulated}</p>
          {preview && <div role="status"><h3>{t[preview.status]}</h3>
            <p>{t.cost} {preview.estimatedMinor ?? t.unknown}</p>
            <ol>{preview.trace.map((state, i) => <li key={i}>{state}</li>)}</ol>
            <Problems t={t} items={preview.problems} />
          </div>}</aside>
      </div>}
      {tab === 'records' && (published
        ? <Records key={published.revision} version={published} data={data} locked={locked} write={write} t={t} />
        : <p>{t.publishFirst}</p>)}
    </>}
  </>
}

function control(field: Field, instances: Instance[], t: Copy, label: (item: Instance)=>string, choices?: Map<string,string>) {
  const { fieldType: type, key: name, required } = field
  switch (type.kind) {
    case 'choice': return <select name={name} required={required}>
      <option value="">—</option>{type.options.map(o => <option key={o} value={o}>{choices?.get(o) ?? o}</option>)}</select>
    case 'localized': return type.languages.map(lang =>
      <input key={lang} name={name + ':' + lang} required={required} aria-label={field.label + ' ' + lang} placeholder={lang} />)
    case 'reference': return <select name={name} required={required}>
      <option value="">—</option>{instances.filter(item => item.record.object === type.object).map(item => <option key={item.id} value={item.id}>{label(item)}</option>)}</select>
    case 'attachment': return <textarea name={name} required={required} placeholder={'text/plain · ' + type.maxBytes + ' B'} />
    case 'dateTime': return <input name={name} required={required} placeholder="2027-01-01T09:00:00+08:00" />
    case 'money': return <input name={name} inputMode="numeric" required={required} placeholder={type.currency + ' · ' + t.minor} />
    default: return <input name={name} required={required} />
  }
}

function MemberPicker({options,name,label,limit,t,locked}:{
  options:NonNullable<ReturnType<typeof memberOptions>>; name:string; label:string; limit:number; t:Copy; locked:boolean
}) {
  const {groups,rows,clock,object}=options
  const [at,filter]=useState(groups[0]?.at ?? '')
  const [selected,choose]=useState(new Set<string>())
  const [review,showSelected]=useState(false)
  const group=groups.find(g=>g.at===at)
  const next=group && addMembers(selected,group.ids,limit)
  const visible=rows.filter(row=>review ? selected.has(row.id) : !group || group.at===row.at)
  return <fieldset className="desk-members" disabled={locked}>
    <legend>{label} · {object}</legend>
    <div className="desk-members-head">
      <strong role="status">{t.membersSelected} {selected.size} / {limit}</strong>
      <button type="button" aria-pressed={review} disabled={!review && !selected.size}
        onClick={()=>showSelected(!review)}>{review ? t.membersBrowse : t.membersReview}</button>
      <button type="button" disabled={!selected.size} onClick={()=>{choose(new Set());showSelected(false)}}>{t.deskNoRows}</button>
    </div>
    {!review && (groups.length ? <>
      <div className="desk-members-group">
        <label>{clock}
          <select value={at} onChange={e=>filter(e.target.value)}>
            {groups.map(g=><option key={g.at} value={g.at}>{g.at} · {g.ids.length}</option>)}
            <option value="">{t.membersAll} · {rows.length}</option>
          </select>
        </label>
        {group && <button type="button" className="primary-button" disabled={!next || next.size===selected.size}
          onClick={event=>{
            if (!next) return
            if (event.currentTarget.form) event.currentTarget.form.dataset.edited='true'
            choose(next)
          }}><Plus size={16}/>{t.membersAdd} · {group.ids.length}</button>}
      </div>
      <p>{group && !next ? t.membersLimit : t.membersScope}</p>
    </> : <p>{t.membersUnavailable}</p>)}
    <div className="desk-members-rows">
      {visible.map(row=><label key={row.id}>
        <input type="checkbox" checked={selected.has(row.id)} value={row.id}
          disabled={!selected.has(row.id) && selected.size>=limit}
          onChange={e=>{
            const ids=new Set(selected)
            if (e.target.checked) ids.add(row.id)
            else ids.delete(row.id)
            choose(ids)
            if (!ids.size) showSelected(false)
          }}/>
        <span>
          <b>{row.tag && <em>{row.tag}</em>}{row.title}</b>
          {row.excerpt && <span className="desk-members-preview">{row.excerpt}</span>}
          <small>{row.state} · {review || !group ? row.at ?? t.unknown : '#'+row.id.slice(-6)}</small>
          {(review || !row.excerpt) && <code>{row.id}</code>}
        </span>
      </label>)}
    </div>
    {[...selected].map(id=><input type="hidden" name={name} value={id} key={id}/>)}
  </fieldset>
}

function RecordForm({ version, data, locked, write, t, view, contexts }: {
  version: Version; data: Workspace; locked: boolean; write: (change: Change) => void; t: Copy
  view?: StudioView; contexts?: ReturnType<typeof studioRecords>
}) {
  const { objects, edges } = version.definition
  const only=view?.object.key
  const [key, setKey] = useState(only ?? objects[0].key)
  const object = objects.find(o => o.key === key)!
  const linksUnavailable=!!view && !contexts?.has(view) && edges.some(e=>e.from===key && e.maxTargets>1)
  const instances = data.instances.filter(item => item.version === version.revision)
  const captions = view?.captions
  const labels = new Map<string,string>()
  for (const target of version.definition.views) {
    const type = objects.find(o=>o.key===target.object)
    const heading = target.columns.find(k=>type?.fields.some(f=>f.key===k && f.fieldType.kind==='text'))
    if (!heading) continue
    for (const row of data.views.find(v=>v.key===target.key)?.rows ?? []) {
      const title = row.values[heading]
      if (typeof title==='string' && title.trim() && !labels.has(row.id)) labels.set(row.id,title.slice(0,64))
    }
  }
  const label = (item: Instance) => labels.has(item.id) ? labels.get(item.id)+' · '+item.id.slice(-6) : item.id
  return <form key={key + ':' + data.revision} onSubmit={event => {
      event.preventDefault()
      if (linksUnavailable) return
      write({ kind: 'create', version: version.revision, record: recordInput(version.definition, object, new FormData(event.currentTarget)) })
    }}>
      <h2>{t.newRecord} · v{version.revision}</h2>
      {!only && <label>{t.type}<select value={key} onChange={event => setKey(event.target.value)}>
        {objects.map(o => <option key={o.key} value={o.key}>{o.label}</option>)}</select></label>}
      {object.fields.map(field => <label key={field.key}>{field.label}{field.required && ' *'}{control(field, instances, t,label,captions?.options.get(field.key))}</label>)}
      {edges.filter(edge => edge.from === key).map(edge => {
        const name='edge:'+edge.key, title=captions?.edges.get(edge.key) ?? edge.key
        if (linksUnavailable && edge.maxTargets>1) return <p key={edge.key} role="status">{title} · {t.deskLinksLost}</p>
        const options=view && contexts && memberOptions(data,contexts,view,edge)
        if (options) return <MemberPicker key={edge.key} options={options} name={name} label={title}
          limit={edge.maxTargets} t={t} locked={locked}/>
        return <label key={edge.key}>{title} (≤ {edge.maxTargets})
          <select name={name} multiple={edge.maxTargets > 1}>
            <option value="">—</option>{instances.filter(item => item.record.object === edge.to).map(item => <option key={item.id} value={item.id}>{label(item)}</option>)}
          </select></label>
      })}
      <button className="primary-button" disabled={locked || linksUnavailable}>{t.create}</button>
    </form>
}

function Records({ version, data, locked, write, t }: {
  version: Version; data: Workspace; locked: boolean; write: (change: Change) => void; t: Copy
}) {
  const targets = useMemo(()=>transitionTargets(data),[data])
  return <div className="bp-grid bp-records">
    <RecordForm version={version} data={data} locked={locked} write={write} t={t} />

    <aside>
      {data.views.map(view => <section key={view.key}>
        <h2>{view.key}</h2>
        <div className="bp-toolbar">{Object.entries(view.counts).map(([state, count]) =>
          <span key={state}>{state} <b>{count}</b></span>)}</div>
        {view.rows.map(row => <p key={row.id}>{row.state} · {Object.values(row.values).map(formatField).join(' · ')}</p>)}
      </section>)}
      <h2>{t.details}</h2>
      {data.instances.map(item => {
        const model = data.versions.find(v => v.revision === item.version)?.definition.objects.find(o => o.key === item.record.object)
        return <details key={item.id}>
          <summary>{model?.label} · v{item.version} · {item.state} · {item.id.slice(-6)}</summary>
          <code>{item.id}</code>
          <dl>{model?.fields.map(field => <div key={field.key}><dt>{field.label}</dt><dd>{formatField(item.record.values[field.key])}</dd></div>)}</dl>
          {item.record.links.map(link => <p key={link.edge + link.target}>{link.edge} · {link.target}</p>)}
          {item.history.map(step => <p key={step.revision}>#{step.revision} {step.author} · {step.transition} → {step.state}</p>)}
          {data.templates.paused.includes(item.id) && <p>{t.held}</p>}
          {model?.transitions.filter(step => step.from === item.state).map(step =>
            <button key={step.key} disabled={locked || data.templates.paused.includes(item.id) ||
              transitionBlockers(step.when,model.fields,item.record.values,targets,item.version)?.length!==0}
              onClick={() => write({ kind: 'advance', id: item.id, transition: step.key })}>
              {step.key} → {step.to}</button>)}
        </details>
      })}
    </aside>
  </div>
}
