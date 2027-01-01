import { ChartMap } from "./ChartMap"
import { useEffect, useRef, useState } from 'react'
import { ChevronDown, Network, Plus, Trash2 } from 'lucide-react'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { ChartProblem, localDate, organizationChart, unix } from './chart'
import type { Chart, ChartEdit, ChartView } from './chart'

type Props = { company: CompanyDetail; t: Record<string, string>; reload: () => void }
const empty: Chart = { nodeKinds: [], nodes: [], relations: [], edges: [], agreements: [] }
const lifetime = { from: 0, until: null }
type Group = keyof Chart

export function ChartPanel({ company, t, reload }: Props) {
  const panel = useRef<HTMLDetailsElement>(null)
  useEffect(() => {
    if (location.hash === '#chart' && panel.current) {
      panel.current.open = true
      panel.current.scrollIntoView({block:'start'})
    }
  }, [])
  const [view, setView] = useState<ChartView>()
  const [chart, setChart] = useState(empty)
  const [at, setAt] = useState('')
  const [start, setStart] = useState('')
  const [busy, setBusy] = useState(false)
  const [dirty, setDirty] = useState(false)
  const [notice, setNotice] = useState('')
  const [path, setPath] = useState('')
  const [pending, setPending] = useState<ChartEdit>()
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function run(edit?: ChartEdit, reset = false) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setNotice('')
    setPath('')
    if (edit) setPending(edit)
    try {
      const result = await organizationChart(company, controller.signal, at ? unix(at) : undefined, edit)
      if (controller.signal.aborted) return
      if (!dirty || edit || reset) {
        setChart(result.draft ?? empty)
        setView(result)
        setDirty(false)
      } else if (view) {
        // A lookup must not silently rebase a local edit onto another writer's revision.
        if (result.revision !== view.revision) throw new CompanyError(409, 'chart_conflict')
        setView(result)
      }
      setPending(undefined)
    } catch (e) {
      if (controller.signal.aborted) return
      if (e instanceof CompanyError && ([401, 403, 404].includes(e.status) || e.message === 'account_changed')) {
        reload()
        return
      }
      if (e instanceof CompanyError && e.status < 500) setPending(undefined)
      if (e instanceof ChartProblem) setPath(e.path)
      setNotice(e instanceof CompanyError && t[e.message] ? t[e.message] : t.chartUnknown)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  function change(fn: (next: Chart) => void) {
    const next = structuredClone(chart)
    fn(next)
    setDirty(true)
    setChart(next)
    setPath('')
    setNotice('')
  }
  function save(publish: boolean) {
    if (!view) return
    const revision = view.revision
    void run({ requestId: crypto.randomUUID(), expectedRevision: revision,
      change: publish ? { kind: 'publish', draft: revision, effectiveAt: unix(start) } : { kind: 'draft', chart } })
  }
  const nodeNames = new Map(view?.active?.nodes.map(n => [n.id, n.label]))
  const nodes = chart.nodes.map(n => n.id)
  const render = (group: Group, i: number) => {
    const record = chart[group][i]
    const update = (key: string, value: string | number | null | boolean) => change(next => {
      if (group === 'nodeKinds') next.nodeKinds[i] = String(value)
      else Object.assign(next[group][i], { [key]: value })
    })
    const field = (key: string, title: string, options?: string[]) => {
      const value = String(typeof record === 'string' ? record : Reflect.get(record, key) ?? '')
      const count = key === 'maxOutgoing' || key === 'maxIncoming'
      const edgeName = group === 'edges' && key === 'label'
      return <label>{title}{options ? <select value={value} required onChange={e => update(key, e.target.value)}>
        <option value="">—</option>
        {value && !options.includes(value) && <option value={value}>{value} · {t.chartMissing}</option>}
        {options.map((o, index) => <option key={index} value={o}>{o}</option>)}
      </select> : <input value={value} type={count ? 'number' : 'text'} min={count ? 0 : undefined}
        required={!count && !edgeName} placeholder={count ? '∞' : undefined}
        onChange={e => {
          const input = e.target.value
          if (edgeName && !input) change(next => { delete next.edges[i].label })
          else update(key, count ? input ? Number(input) : null : input)
        }} />}</label>
    }
    return <div key={i} className="chart-entry" aria-invalid={path === '/' + group + '/' + i}>
      {typeof record === 'string' ? field('kind', t.chartKind) : <>
        {'id' in record && field('id', t.chartId)}
        {'label' in record && !('source' in record) && <>{field('label', t.chartLabel)}{field('kind', t.chartKind, chart.nodeKinds)}</>}
        {'acyclic' in record && <>
          {field('kind', t.chartKind)}{field('maxOutgoing', t.chartOut)}{field('maxIncoming', t.chartIn)}
          <label>{t.chartNoCycle}<input type="checkbox" checked={record.acyclic} onChange={e => update('acyclic', e.target.checked)} /></label>
        </>}
        {'source' in record && <>
          {field('label', t.chartEdgeLabel)}
          {field('kind', t.chartKind, chart.relations.map(r => r.kind))}
          {field('source', t.chartSource, nodes)}{field('target', t.chartTarget, nodes)}
        </>}
        {'peer' in record && field('peer', t.chartPeer)}
        {'scope' in record && field('scope', t.chartScope)}
        {'from' in record && (['from', 'until'] as const).map(k =>
          <label key={k}>{k === 'from' ? t.chartFrom : t.chartUntil}
            <input type="datetime-local" step="1" value={localDate(record[k])}
              onChange={e => update(k, e.target.value ? unix(e.target.value) : k === 'from' ? 0 : null)} />
          </label>)}
      </>}
      <button className="company-link" type="button" aria-label={t.chartRemove + ' ' + (i + 1)}
        onClick={() => change(next => next[group].splice(i, 1))}><Trash2 size={16} />{t.chartRemove}</button>
    </div>
  }
  const section = (group: Group, title: string, add: (next: Chart) => void) =>
    <section className="chart-section" data-group={group}>
      <div className="company-actions"><h4>{title} · {chart[group].length}</h4>
        <button className="company-link" type="button" onClick={() => change(add)}><Plus size={16} />{t.chartAdd}</button>
      </div>
      {chart[group].map((_, i) => render(group, i))}
    </section>

  return <details id="chart" ref={panel} className="employee-keys chart-panel" aria-busy={busy} onToggle={event => {
    if (event.target === event.currentTarget && event.currentTarget.open && !view && !pending) void run()
  }}>
    <summary><Network size={19} />{t.chartTitle}<ChevronDown size={18} /></summary>
    <p>{t.chartHint}</p>
    <form className="employee-fields" onSubmit={e => { e.preventDefault(); void run() }}>
      <label>{t.chartAt}<input type="datetime-local" step="1" value={at} onChange={e => setAt(e.target.value)} /></label>
      <button className="company-link" disabled={busy || !!pending}>{busy ? t.working : t.chartRead}</button>
    </form>
    {view && <>
      <div className="chart-slice">
        <h3>{t.chartActive} {view.version ? '#' + view.version : '—'} · {new Date(view.at * 1000).toLocaleString()}</h3>
        {view.active ? <>
          <ChartMap chart={view.active} t={t} />
          {view.active.nodes.map(n => <article key={n.id}>
            <div><strong>{n.label}</strong> <code>{n.kind} · {n.id}</code></div>
            {view.active?.edges.filter(e => e.source === n.id).map(e =>
              <p key={e.id}>{e.label && <strong>{e.label} · </strong>}{e.kind} → {nodeNames.get(e.target)} · {e.scope}</p>)}
          </article>)}
          {view.active.agreements.map(a => <p key={a.peer + a.id}>{a.scope} · {a.id} · <code>{a.peer}</code></p>)}
        </> : <p>{t.chartNone}</p>}
        {view.schedule.map(v => <p key={v.version}>#{v.version} · {new Date(v.effectiveAt * 1000).toLocaleString()}</p>)}
      </div>
      <h3>{t.chartEdit} · #{view.revision}</h3>
      <p>{t.chartDates}</p>
      <form onSubmit={e => { e.preventDefault(); save(false) }}>
        <fieldset className="employee-fields" disabled={busy || !!pending}>
          {section('nodeKinds', t.chartKinds, c => c.nodeKinds.push(''))}
          {section('nodes', t.chartNodes, c => c.nodes.push({ id: '', label: '', kind: c.nodeKinds[0] ?? '', ...lifetime }))}
          {section('relations', t.chartRelations, c => c.relations.push({ kind: '', acyclic: true, maxOutgoing: null, maxIncoming: null }))}
          {section('edges', t.chartEdges, c => c.edges.push({ id: '', source: '', target: '', kind: c.relations[0]?.kind ?? '', scope: '', ...lifetime }))}
          {section('agreements', t.chartAgreements, c => c.agreements.push({ id: '', peer: '', scope: '', ...lifetime }))}
          <div className="company-actions">
            <button className="primary-button" disabled={!dirty}>{t.chartSave}</button>
            <button type="button" className="company-link" onClick={() => void run(undefined, true)}>{t.chartReset}</button>
          </div>
        </fieldset>
      </form>
      {!dirty && view.draft && view.schedule.at(-1)?.version !== view.revision &&
        <form className="employee-fields" onSubmit={e => { e.preventDefault(); save(true) }}>
          <label>{t.chartStart}<input type="datetime-local" step="1" value={start} onChange={e => setStart(e.target.value)} /></label>
          <button className="primary-button" disabled={busy || !!pending}>{t.chartPublish} #{view.revision}</button>
        </form>}
    </>}
    {notice && <p role="alert">{notice} <code>{path}</code></p>}
    {pending && !busy && <button className="company-link" onClick={() => void run(pending)}>{t.repeat} · {pending.requestId}</button>}
  </details>
}
