import { useEffect, useRef, useState } from 'react'
import { FileDown, FileUp, GitBranch, Play, RotateCw } from 'lucide-react'
import { messages } from '../messages'
import { pageHref } from '../locale'
import { listCompanies } from '../companies'
import type { Organization } from '../companies'
import { BlueprintError, blueprintClient, changedPaths, formatField, planScenario, portable, recordInput, sampleDefinition } from './client'
import { Strategy } from './Strategy'
import { Accounting } from './Accounting'
import { Settlement } from './Settlement'
import { Reporting } from './Reporting'
import { Integrity } from './Integrity'
import { Privacy } from './Privacy'
import { Quality } from './Quality'
import { Incident } from './Incident'
import { Lifecycle } from './Lifecycle'
import { Consulting } from './Consulting'
import { Regulated } from './Regulated'
import { Improvement } from './Improvement'
import { Controls } from './Controls'
import { Governance } from './Governance'
import { Desk, DeskEditor } from './Desk'
import { Upgrade } from './Upgrade'
import { Market } from './Market'
import { Sales } from './Sales'
import { Editorial } from './Editorial'
import { Software } from './Software'
import { Support, CustomerSupport } from './Support'
import { Workflow } from './Workflow'
import { WorkPanel } from './WorkPanel'
import { Planner } from './Planner'
import type { Change, Field, Instance, Pending, Preview, Problem, Receipt, Version, Workspace } from './client'
import './blueprint.css'

type Copy = Record<string, string>
type Props = { locale: string; subject: string | null; hosted: boolean }

export function BlueprintPage({ locale, subject, hosted }: Props) {
  const t = messages(locale, 'blueprint')
  const organization = new URLSearchParams(location.search).get('organization')
  if (!subject) return <main className="shell blueprint"><h1>{t.title}</h1>
    <a className="primary-button" href={pageHref(locale, 'account')}>{t.signIn}</a></main>
  if (organization && new URLSearchParams(location.search).get('support') === '1') {
    return <CustomerSupport key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('strategy') === '1') {
    return <Strategy key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('accounting') === '1') {
    return <Accounting key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('settlement') === '1') {
    return <Settlement key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('reporting') === '1') {
    return <Reporting key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('integrity') === '1') {
    return <Integrity key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('privacy') === '1') {
    return <Privacy key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('quality') === '1') {
    return <Quality key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('incident') === '1') {
    return <Incident key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('lifecycle') === '1') {
    return <Lifecycle key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('consulting') === '1') {
    return <Consulting key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('regulated') === '1') {
    return <Regulated key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('improvement') === '1') {
    return <Improvement key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('controls') === '1') {
    return <Controls key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('governance') === '1') {
    return <Governance key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  if (organization && new URLSearchParams(location.search).get('desk') === '1') {
    return <Desk key={JSON.stringify([subject,organization,hosted])} subject={subject} org={organization} hosted={hosted} t={t}/>
  }
  return <main className="shell blueprint">
    <div className="bp-title"><h1>{t.title}</h1>{organization &&
      <a href={pageHref(locale, 'blueprint')}>{t.companies}</a>}</div>
    {organization
      ? <Editor key={JSON.stringify([subject, organization, hosted])} subject={subject} hosted={hosted} org={organization} locale={locale} t={t} />
      : <ChooseCompany key={subject} subject={subject} locale={locale} t={t} />}
  </main>
}

function ChooseCompany({ subject, locale, t }: { subject: string; locale: string; t: Copy }) {
  const [companies, setCompanies] = useState<Organization[] | null>()
  useEffect(() => {
    const controller = new AbortController()
    listCompanies(subject, controller.signal).then(directory => {
      if (!controller.signal.aborted) setCompanies(directory.organizations.filter(org => org.company))
    }).catch(() => { if (!controller.signal.aborted) setCompanies(null) })
    return () => controller.abort()
  }, [subject])
  return <>
    <p role="status">{companies === undefined ? t.loading : companies === null ? t.network : t.choose}</p>
    <ul>{companies?.map(org => <li key={org.organizationId}>
      <strong>{org.company?.name}</strong> · <code>{org.organizationId}</code>
      <div className="company-actions">
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&support=1'}>{t.csCustomer}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&desk=1'}>{t.desk}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&governance=1'}>{t.governance}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&controls=1'}>{t.controls}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&strategy=1'}>{t.strategy}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&accounting=1'}>{t.accounting}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&settlement=1'}>{t.settlement}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&reporting=1'}>{t.reporting}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&integrity=1'}>{t.integrity}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&privacy=1'}>{t.privacy}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&quality=1'}>{t.quality}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&incident=1'}>{t.incident}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&lifecycle=1'}>{t.lifecycle}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&consulting=1'}>{t.consulting}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&regulated=1'}>{t.regulated}</a>
        <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId) + '&improvement=1'}>{t.improvement}</a>
        {org.role === 'admin' && <a href={pageHref(locale, 'blueprint') + '?organization=' + encodeURIComponent(org.organizationId)}>{t.open}</a>}
      </div>
    </li>)}</ul>
    <a className="company-link" href={pageHref(locale, 'companies')}>{messages(locale, 'companies').title}</a>
  </>
}

function Problems({ items, t }: { items: Problem[]; t: Copy }) {
  if (!items.length) return null
  return <ul className="bp-problems" role="alert">{items.map(({ path, code }, i) =>
    <li key={i}><code>{path || '/'}</code> {t[code] ?? code}</li>)}</ul>
}

function Editor({ subject, hosted, org, locale, t }: { subject: string; hosted: boolean; org: string; locale: string; t: Copy }) {
  const client = useRef<ReturnType<typeof blueprintClient> | null>(null)
  const [data, setData] = useState<Workspace>()
  const [selected, setSelected] = useState<number>()
  const [definition, setDefinition] = useState('')
  const [importing, setImporting] = useState(false)
  const initialScenario = JSON.stringify({
    sample: { object: 'brief', values: { title: t.synthetic } }, budgetMinor: 5000, estimatedMinor: 3600,
    reviewer: 'reviewer', qualification: true, allowedPermissions: ['read'], requestedPermissions: ['read'], stepLimit: 12,
  }, null, 2)
  const [scenario, setScenario] = useState(initialScenario)
  const [preview, setPreview] = useState<Preview>()
  const [busy, setBusy] = useState(false)
  const [problems, setProblems] = useState<Problem[]>([])
  const [receipt, setReceipt] = useState<Receipt>()
  const [pending, setPending] = useState<Pending>()
  const [tab, setTab] = useState<'model' | 'planner' | 'records' | 'simulate' | 'workflow' | 'work' | 'desk' | 'upgrades' | 'market' | 'sales' | 'editorial' | 'support' | 'software'>('model')
  const [waiting, setWaiting] = useState<number>()
  const [retry, setRetry] = useState(0)
  const pendingKey = 'orbit:blueprint:' + JSON.stringify([subject, org])
  const [unresolved, setUnresolved] = useState(() => {
    try { return sessionStorage.getItem(pendingKey) }
    catch { return null }
  })
  const initial = () => JSON.stringify(sampleDefinition(locale === 'zh'), null, 2)

  function showVersion(version?: Version) {
    setSelected(version?.revision)
    setDefinition(version ? portable(version) : initial())
    setScenario(version?.plan ? JSON.stringify(planScenario(version.plan), null, 2) : initialScenario)
    setPreview(undefined)
    setImporting(false)
  }

  function report(error: unknown) {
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
    setBusy(true)
    setProblems([])
    session.load().then(workspace => {
      if (controller.signal.aborted) return
      setData(workspace)
      showVersion(workspace.versions.at(-1))
    }).catch(error => { if (!controller.signal.aborted) report(error) })
      .finally(() => { if (!controller.signal.aborted) setBusy(false) })
    return () => controller.abort()
  }, [subject, hosted, org, retry])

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
      setReceipt(result)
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
      } else if (!op || ['draft', 'import', 'publish', 'edit', 'revisePlan'].includes(op.body.change.kind)) {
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
    if (!client.current || busy) return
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
  const published = data?.versions.find(v => v.revision === data.published)
  const locked = busy || Boolean(unresolved) || Boolean(waiting)
  const pristine = version && portable(version) === definition && !importing
  const unsaved = version ? !pristine : importing || definition !== initial()
  const changes = published && version && published !== version
    ? changedPaths(published.definition, version.definition) : null
  return <>
    <div className="bp-toolbar">
      <span>{t.company} <code>{org}</code></span>
      <a href={'?organization='+encodeURIComponent(org)+'&strategy=1'}>{t.strategy}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&accounting=1'}>{t.accounting}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&settlement=1'}>{t.settlement}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&reporting=1'}>{t.reporting}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&integrity=1'}>{t.integrity}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&privacy=1'}>{t.privacy}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&quality=1'}>{t.quality}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&incident=1'}>{t.incident}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&lifecycle=1'}>{t.lifecycle}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&consulting=1'}>{t.consulting}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&regulated=1'}>{t.regulated}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&improvement=1'}>{t.improvement}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&controls=1'}>{t.controls}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&governance=1'}>{t.governance}</a>
      {data && <span>{t.published} <b>{data.published ? 'v' + data.published : t.none}</b></span>}
      <button type="button" disabled={busy || !!waiting} onClick={() => setRetry(n => n + 1)}><RotateCw size={14} />{t.reload}</button>
    </div>
    <Problems t={t} items={problems} />
    {receipt && <p role="status">{t.committed} #{receipt.revision} {receipt.instance}</p>}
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
      <nav aria-label={t.title} className="bp-tabs">{(['model', 'planner', 'simulate', 'records', 'workflow', 'work', 'desk', 'upgrades', 'market', 'sales', 'editorial', 'support', 'software'] as const).map(key =>
        <button key={key} disabled={!!waiting} aria-pressed={tab === key} onClick={() => setTab(key)}>{key==='editorial' ? (locale==='zh'?'编辑部':'Newsroom') : t[key]}</button>)}</nav>
      {tab === 'work' && <WorkPanel key={data.revision} data={data} subject={subject} published={published}
        locked={locked} t={t} write={write} navigate={setTab}
        companyHref={pageHref(locale, 'companies') + '/' + encodeURIComponent(org) + '#dispatch'} />}
      {tab === 'software' && <Software data={data} locked={locked} t={t} write={write} report={report}/>}
      {tab === 'support' && <Support data={data} locked={locked} t={t} write={write} report={report}/>}
      {tab === 'sales' && <Sales key={data.revision} data={data} locked={locked} t={t} write={write} report={report}/>}
      {tab === 'editorial' && client.current && <Editorial key={data.revision} api={client.current} revision={data.revision}
        zh={locale==='zh'} locked={locked} write={write} report={report} />}
      {tab === 'market' && <Market data={data} locked={locked} t={t} write={write} report={report}/>}
      {tab === 'desk' && <DeskEditor key={data.revision} t={t} book={data.workflows} locked={locked} org={org}
        submit={request=>write({kind:'flow',action:{kind:'desk',request}})} />}
      {tab === 'upgrades' && <Upgrade key={data.revision} t={t} data={data} locked={locked} write={write} report={report}
        preview={async plan => {
          if (!client.current || locked) return
          setBusy(true)
          setProblems([])
          try { return await client.current.previewUpgrade(plan) }
          catch (error) { report(error) }
          finally { setBusy(false) }
        }} />}
      <div hidden={tab !== 'workflow'}><Workflow t={t} zh={locale === 'zh'} book={data.workflows} locked={locked}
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
        rehearse={() => { setTab('simulate'); void simulate() }} /></div>
      {tab === 'model' && <div className="bp-grid">
        <div>
          <div className="bp-toolbar">
            <label className="bp-file"><FileUp size={16} />{t.import}
              <input type="file" accept="application/json,.json" disabled={locked} onChange={async event => {
                const file = event.target.files?.[0]
                if (!file) return
                event.target.value = ''
                try {
                  if (file.size > 128 * 1024) throw new BlueprintError('blueprint_capacity', 413)
                  const graph = JSON.parse(await file.text())
                  setDefinition(JSON.stringify(graph, null, 2))
                  setImporting(true)
                  setPreview(undefined)
                } catch (error) { report(error) }
              }} />
            </label>
            {version && <a download={'definition-v' + version.revision + '.json'}
              href={'data:application/json;charset=utf-8,' + encodeURIComponent(portable(version))}><FileDown size={16} />{t.export} v{version.revision}</a>}
          </div>
          <label>{importing ? t.importDraft : t.definition}
            <textarea className="bp-code" spellCheck={false} value={definition} readOnly={busy || !!waiting} onChange={event => {
              setDefinition(event.target.value)
              setPreview(undefined)
            }} />
          </label>
          <div className="bp-toolbar">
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
          </div>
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
      {tab === 'simulate' && <div className="bp-grid">
        <div><label>{t.scenario}<textarea className="bp-code" value={scenario} spellCheck={false} readOnly={busy}
          onChange={event => { setScenario(event.target.value); setPreview(undefined) }} /></label>
          <button className="primary-button" disabled={busy} onClick={simulate}><Play size={15} />{t.run}</button></div>
        <aside><h2>{t.trace}</h2><p>{t.simulated}</p>
          {preview && <div role="status"><h3>{t[preview.status]}</h3>
            <p>{t.cost} {preview.estimatedMinor ?? t.unknown}</p>
            <ol>{preview.trace.map((state, i) => <li key={i}>{state} {pristine && version?.plan && state === 'stage_' + i &&
              version.plan.outline.steps[i - 1]}</li>)}</ol>
            <Problems t={t} items={preview.problems} />
          </div>}</aside>
      </div>}
      {tab === 'records' && (published
        ? <Records key={published.revision} version={published} data={data} locked={locked} write={write} t={t} />
        : <p>{t.publishFirst}</p>)}
    </>}
  </>
}

function control(field: Field, instances: Instance[], t: Copy) {
  const { fieldType: type, key: name, required } = field
  switch (type.kind) {
    case 'choice': return <select name={name} required={required}>
      <option value="">—</option>{type.options.map(o => <option key={o}>{o}</option>)}</select>
    case 'localized': return type.languages.map(lang =>
      <input key={lang} name={name + ':' + lang} required={required} aria-label={field.label + ' ' + lang} placeholder={lang} />)
    case 'reference': return <select name={name} required={required}>
      <option value="">—</option>{instances.filter(item => item.record.object === type.object).map(item => <option key={item.id}>{item.id}</option>)}</select>
    case 'attachment': return <textarea name={name} required={required} placeholder={'text/plain · ' + type.maxBytes + ' B'} />
    case 'dateTime': return <input name={name} required={required} placeholder="2027-01-01T09:00:00+08:00" />
    case 'money': return <input name={name} inputMode="numeric" required={required} placeholder={type.currency + ' · ' + t.minor} />
    default: return <input name={name} required={required} />
  }
}

function Records({ version, data, locked, write, t }: {
  version: Version; data: Workspace; locked: boolean; write: (change: Change) => void; t: Copy
}) {
  const { objects, edges } = version.definition
  const [key, setKey] = useState(objects[0].key)
  const object = objects.find(o => o.key === key)!
  const instances = data.instances.filter(item => item.version === version.revision)
  return <div className="bp-grid bp-records">
    <form key={key + ':' + data.revision} onSubmit={event => {
      event.preventDefault()
      write({ kind: 'create', version: version.revision, record: recordInput(version.definition, object, new FormData(event.currentTarget)) })
    }}>
      <h2>{t.newRecord} · v{version.revision}</h2>
      <label>{t.type}<select value={key} onChange={event => setKey(event.target.value)}>
        {objects.map(o => <option key={o.key} value={o.key}>{o.label}</option>)}</select></label>
      {object.fields.map(field => <label key={field.key}>{field.label}{field.required && ' *'}{control(field, instances, t)}</label>)}
      {edges.filter(edge => edge.from === key).map(edge => <label key={edge.key}>{edge.key} (≤ {edge.maxTargets})
        <select name={'edge:' + edge.key} multiple={edge.maxTargets > 1}>
          <option value="">—</option>{instances.filter(item => item.record.object === edge.to).map(item => <option key={item.id}>{item.id}</option>)}
        </select></label>)}
      <button className="primary-button" disabled={locked}>{t.create}</button>
    </form>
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
            <button key={step.key} disabled={locked || data.templates.paused.includes(item.id)} onClick={() => write({ kind: 'advance', id: item.id, transition: step.key })}>
              {step.key} → {step.to}</button>)}
        </details>
      })}
    </aside>
  </div>
}
