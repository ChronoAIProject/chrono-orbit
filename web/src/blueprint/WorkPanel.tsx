import { createParser, isElementNode } from '@openuidev/lang-core'
import { ChartMap } from '../ChartMap'
import type { ChartView } from '../chart'
import { useRef, useState } from 'react'
import { ArrowRight, ArrowUpRight, Layers3, Route, Inbox } from 'lucide-react'
import { workFlows, workInputs, workRequest, studioViews, studioRequest, formatField } from './client'
import type { Change, Version, Workspace, StudioView, Field } from './client'

type Props = {
  data: Workspace; subject: string; published?: Version; companyHref: string
  t: Record<string, string>; locked: boolean; write: (cmd: Change) => void
  navigate: (page: 'workflow' | 'records' | 'model') => void
}

export function WorkPanel({ data, subject, published, companyHref, t, locked, write, navigate }: Props) {
  const [selection, select] = useState('')
  const [workflow, setWorkflow] = useState('')
  const [output, setOutput] = useState('')
  const [invalid, setInvalid] = useState(false)
  const source = useRef<HTMLSelectElement>(null)
  const { runs, versions } = data.workflows
  const inputs = published ? workInputs(published, data.instances, runs, subject) : []
  const flows = workFlows(versions)
  const outputs = published?.definition.objects.filter(o => o.fields.length && o.fields.every(
    f => f.fieldType.kind !== 'reference' && f.fieldType.kind !== 'attachment')) ?? []
  const choice = (id: string, view: string) => id + '/' + view
  const input = inputs.find(s => choice(s.id, s.view) === selection)
  const flow = flows.find(v => v.revision === Number(workflow))
  const task = flow?.graph.nodes.find(n => n.key === flow.graph.entry)?.action
  const target = outputs.find(o => o.key === output)
  const history = runs.filter(r => r.author === subject && r.work).reverse()
  const missing = !published?.definition.views.length || !outputs.length ? 'model' : !inputs.length ? 'records' : !flows.length ? 'workflow' : null

  return <div className="bp-grid bp-work">
    <section>
      <h2>{t.workCreate}</h2>
      {missing ? <>
        <p>{t['workNeed_' + missing]}</p>
        <button disabled={locked} onClick={() => navigate(missing)}>{t[missing]} <ArrowRight size={16} /></button>
      </> : <form onChange={() => setInvalid(false)} onSubmit={event => {
        event.preventDefault()
        if (locked || !input || !flow || !target) return
        const cmd = workRequest(input, flow.revision, target.key, new FormData(event.currentTarget))
        if (cmd) write(cmd)
        else setInvalid(true)
      }}>
        <fieldset className="wf-work" disabled={locked}>
          <label>{t.workInput} · v{published?.revision}
            <select ref={source} id="work-input" required value={selection} onChange={e => select(e.target.value)}>
              <option value="">—</option>
              {inputs.map(s => <option key={choice(s.id, s.view)} value={choice(s.id, s.view)}>
                {s.artifact ? t.workArtifact : t.workRecord} · {s.object} / {s.view} · {s.id}
              </option>)}
            </select>
          </label>
          {input && <fieldset key={selection} className="wf-work bp-work-fields">
            <legend>{t.workFields}</legend>
            {input.fields.map(f => <label className="bp-check" key={f.key}>
              <input type="checkbox" name="field" value={f.key} />
              <span>{f.label} <code>{f.key}</code></span>
            </label>)}
            {input.artifact && <p>{t.workOptional}</p>}
          </fieldset>}
          <div className="bp-fields">
            <label>{t.workflow}
              <select required value={workflow} onChange={e => setWorkflow(e.target.value)}>
                <option value="">—</option>
                {flows.map(v => <option key={v.revision} value={v.revision}>{v.graph.key} · v{v.revision}</option>)}
              </select>
            </label>
            <label>{t.workOutput}
              <select required value={output} onChange={e => setOutput(e.target.value)}>
                <option value="">—</option>
                {outputs.map(o => <option key={o.key} value={o.key}>{o.label} · {o.key}</option>)}
              </select>
            </label>
          </div>
          {task && flow && <dl>
            <div><dt>{t.flow_role}</dt><dd>{String(task.role)}</dd></div>
            <div><dt>{t.flow_goal}</dt><dd>{String(task.goal)}</dd></div>
            <div><dt>{t.flow_acceptance}</dt><dd>{String(task.acceptance)}</dd></div>
            <div><dt>{t.workLimit}</dt><dd>{flow.graph.limits.budgetMinor}</dd></div>
          </dl>}
          {target && <p>{target.fields.map(f => f.label + (f.required ? ' *' : '')).join(' · ')}</p>}
          <div className="bp-fields">
            <label>{t.workSkill}<input required name="skill" /></label>
            <label>{t.workSkillVersion}<input required name="skillVersion" /></label>
          </div>
          <label>{t.workKey}<input required name="key" autoComplete="off" /></label>
          <p>{t.workScope}</p>
          {invalid && <p role="alert">{t.workInvalid}</p>}
          <button disabled={!flow || !input || !target} className="primary-button">{t.workCreate}</button>
        </fieldset>
      </form>}
    </section>
    <aside>
      <h2>{t.workHistory}</h2>
      <p>{t.workNext}</p>
      <a href={companyHref}>{t.workQueue} <ArrowRight size={16} /></a>
      {!history.length && <p>{t.workEmpty}</p>}
      {history.map(r => {
        const {request, artifact} = r.work!
        const next = artifact && inputs.filter(s => s.artifact && s.id === artifact.id)
        return <details key={r.id}>
          <summary><strong>{request.key}</strong> · {artifact ? t.workArtifact : r.result === null ? t.workPending : t.workStopped}</summary>
          <p>{r.flow} · v{r.version} · {request.skill} / {request.skillVersion}</p>
          <code>{r.id}</code>
          <dl>
            <div><dt>{t.workInput}</dt><dd>{request.source} · {request.view} · v{request.version}</dd></div>
            <div><dt>{t.workFields}</dt><dd>{request.fields.join(', ')}</dd></div>
            <div><dt>{t.workOutput}</dt><dd>{request.output}</dd></div>
            {artifact && <>
              <div><dt>{t.workArtifact}</dt><dd>{artifact.id}</dd></div>
              <div><dt>{t.workCited}</dt><dd>{artifact.source.fields.join(', ')}</dd></div>
              <div><dt>{t.workReviewed}</dt><dd>{artifact.holder} → {artifact.reviewer}</dd></div>
              <div><dt>{t.workProof}</dt><dd>{artifact.run} · {artifact.fence} · {artifact.approval}</dd></div>
            </>}
          </dl>
          {next?.map(s => <button type="button" disabled={locked} key={s.view} onClick={() => {
            select(choice(s.id,s.view))
            setInvalid(false)
            source.current?.focus()
          }}>{t.workContinue} · {s.view}</button>)}
        </details>
      })}
    </aside>
  </div>
}

const cardParts = ['Heading', 'Paragraph', 'Badge', 'Metric']
const tableParts = ['Column']
const containerSchema = (parts: string[]) => ({
  properties: { children: { type: 'array', items: { anyOf: parts.map(k => ({ $ref: '#/$defs/' + k })) } } },
  required: ['children'],
})
const openUi = createParser({ $defs: {
  Card: containerSchema(cardParts), Table: containerSchema(tableParts),
  ...Object.fromEntries([...cardParts, ...tableParts].map(k => [k, {
    properties: { field: { type: 'string' } }, required: ['field'],
  }])),
} })

// Layouts contain identifiers only. Do not evaluate expressions, mount runtime
// actions or interpolate record values into the language. Parse once per view.
export function studioLayout(view: Pick<StudioView, 'columns' | 'openUi'>) {
  const source = view.openUi
  if (source == null) return undefined
  if (!source || source.length > 4096 || !/^[a-zA-Z0-9_\s=()[\]",]+$/.test(source) ||
      source.split('[').length !== 2 || source.split(']').length !== 2 ||
      (source.match(/\(/g)?.length ?? 0) !== view.columns.length + 1) return null
  try {
    const parsed = openUi.parse(source)
    const {root, meta} = parsed
    if (!root || root.partial || root.hasDynamicProps || meta.incomplete || meta.errors.length ||
        meta.statementCount !== 1 || meta.unresolved.length || meta.orphaned.length ||
        parsed.queryStatements.length || parsed.mutationStatements.length || Object.keys(parsed.stateDeclarations).length ||
        (root.typeName !== 'Card' && root.typeName !== 'Table')) return null
    const children = root.props.children
    const allowed = root.typeName === 'Card' ? cardParts : tableParts
    const remaining = new Map(view.columns.map(f => [f.key, f]))
    if (!Array.isArray(children) || !children.length || children.length !== remaining.size) return null
    const slots: {kind: string; field: Field}[] = []
    for (const child of children) {
      if (!isElementNode(child) || child.partial || child.hasDynamicProps || !allowed.includes(child.typeName) ||
          typeof child.props.field !== 'string') return null
      const field = remaining.get(child.props.field)
      if (!field) return null
      remaining.delete(field.key)
      slots.push({kind: child.typeName, field})
    }
    // OpenUI can recover partial model output. Before display, allow no ignored
    // trailing text, hidden statements, syntax repairs or computed field names.
    const args = slots.map(({kind, field}) => kind + '(' + JSON.stringify(field.key) + ')')
    if (source.replace(/\s/g, '') !== 'root=' + root.typeName + '([' + args.join(',') + '])') return null
    return { kind: root.typeName, slots }
  } catch { return null }
}

export function StudioPanel({data, subject, published, companyHref, locked, t, write, navigate, recordForm, chart, chartCopy}:
  Props & {chart: ChartView | null | undefined; chartCopy: Record<string, string>; recordForm: (object: string) => React.ReactNode}) {
  const [selected, select] = useState('')
  const [node, highlight] = useState('')
  const map = useRef<HTMLDetailsElement>(null)
  const views = studioViews(data, subject)
  const view = views.find(v => v.key === selected) ?? views[0]
  const mine = data.workflows.runs.filter(r => r.author === subject && r.work).reverse()
  const layout = view && studioLayout(view)
  const configured = published?.definition.handoffs != null
  const current = chart?.active
  function roleLink(id: string) {
    const target = current?.nodes.find(n => n.id === id)
    if (!target) return <span>{id}{chart && ' · ' + t.studioNoRole}</span>
    return <button type="button" className="bp-locate" onClick={() => {
      highlight(id)
      if (map.current) {
        map.current.open = true
        map.current.scrollIntoView({block: 'nearest'})
        map.current.querySelector('summary')?.focus({preventScroll:true})
      }
    }}>{target.label} · {id}<ArrowUpRight size={14}/></button>
  }
  const byKey = (key: string) => published?.definition.objects.find(o => o.key === key)?.label ?? key
  return <div className="bp-studio">
    <nav aria-label={t.studioViews}>
      <h2><Layers3 size={17} />{t.studioViews}</h2>
      {views.map(v => <button key={v.key} aria-pressed={v === view} onClick={() => select(v.key)}>
        <span>{v.object.label}<small>{v.key}</small></span><b>{v.rows.length}</b>
      </button>)}
      <button disabled={locked} onClick={() => navigate('model')}>{t.studioConfigure} <ArrowUpRight size={16}/></button>
    </nav>
    <div className="bp-studio-content">
      <details className="bp-studio-chart" ref={map} onToggle={event => {
        if (event.target === event.currentTarget && !event.currentTarget.open) highlight('')
      }}>
        <summary>{chartCopy.chartMap}{chart?.version && ' · v' + chart.version}</summary>
        {chart && current ? <>
          <small>{chartCopy.chartActive} · {new Date(chart.at * 1000).toLocaleString()} · {t.studioMapHint}</small>
          <ChartMap chart={current} t={chartCopy} selected={node} select={highlight} />
        </> : <p>{chart === undefined ? t.loading : chart === null ? chartCopy.chartUnknown : chartCopy.chartNone}</p>}
      </details>
      {!view ? <section><h2>{t.studioEmpty}</h2><p>{t.workNeed_model}</p>
        <button className="primary-button" disabled={locked} onClick={() => navigate('model')}>{t.model} <ArrowRight size={16}/></button></section>
      : <section key={view.key}>
        <header><div><small>{view.key} · v{view.version}</small><h2>{view.object.label}</h2></div>
          <span>{layout && 'OpenUI · '}{t.workRecord} · {view.rows.length}</span></header>
        {layout === null && <p role="status" className="bp-problems">{t.studioFallback}</p>}
        {(!view.actions.length || view.actions.some(a => !a.spec.fromWorkflow)) &&
          <details className="bp-grid bp-entry" open={!view.rows.length}>
            <summary>{t.newRecord} · {view.object.label}</summary>
            {recordForm(view.object.key)}
          </details>}
        {!configured && <p>{t.studioFree}</p>}
        {view.actions.map(({spec:a,workflow,output,task}) =>
          <div className="bp-studio-route" key={a.label}>
            <h3><Route size={16}/>{a.label}</h3>
            <p>{roleLink(a.role)} → {output?.label ?? a.output} · {a.skill} / {a.skillVersion}</p>
            {a.fromWorkflow && <small>{t.studioFrom} · {a.fromWorkflow}</small>}
            {workflow && task ? <details>
              <summary>{a.workflow} · v{workflow}</summary>
              <dl><dt>{t.flow_goal}</dt><dd>{String(task.goal)}</dd>
                <dt>{t.flow_acceptance}</dt><dd>{String(task.acceptance)}</dd>
                <dt>{t.workFields}</dt><dd>{a.fields.map(k => view.columns.find(f => f.key === k)?.label ?? k).join(' · ')}</dd>
              </dl>
            </details> : <button disabled={locked} onClick={() => navigate('workflow')}>{t.studioUnbound} · {a.workflow}</button>}
          </div>)}
        {!view.rows.length && <p>{t.studioNoRows}</p>}
        {layout?.kind === 'Table' && view.rows.some(row => row.values) &&
          <div className="bp-scroller" role="region" tabIndex={0} aria-label={view.object.label}>
            <table><thead><tr><th>{t.workRecord}</th>
              {layout.slots.map(({field}) => <th key={field.key} scope="col">{field.label}</th>)}
            </tr></thead><tbody>
              {view.rows.slice().reverse().map(row => row.values && <tr key={row.id}>
                <th scope="row"><a href={'#record-' + row.id}>{row.id.slice(-6)} ↘</a></th>
                {layout.slots.map(({field}) => <td key={field.key}>{formatField(row.values?.[field.key])}</td>)}
              </tr>)}
            </tbody></table>
          </div>}
        {view.rows.slice().reverse().map(row => <article key={row.id} id={'record-' + row.id}>
          <header><code>{row.id}</code><strong>{row.origin ? t.workArtifact : row.state}</strong></header>
          {row.origin && <p>{row.origin.flow} · {row.origin.work?.artifact?.holder} → {row.origin.work?.artifact?.reviewer}</p>}
          {row.values && layout?.kind !== 'Table' &&
            <dl className="bp-slots">{(layout?.slots ?? view.columns.map(field => ({kind:'Paragraph', field}))).map(({kind, field}) =>
              <div className={'bp-slot-' + kind} key={field.key}>
                <dt>{field.label}</dt><dd>{formatField(row.values?.[field.key])}</dd>
              </div>)}</dl>}
          {view.actions.filter(({spec:a}) => (a.fromWorkflow ?? undefined) === row.origin?.flow).map(({spec:a,workflow}) =>
            <details key={a.label}>
              <summary>{a.label} → {a.role}</summary>
              {!workflow ? <p>{t.studioUnbound}</p> :
                <form onSubmit={e => {
                  e.preventDefault()
                  const change = studioRequest(view, row.id, a.label, crypto.randomUUID())
                  if (!locked && change) write(change)
                }}>
                  <p>{t.workFields} · {a.fields.map(k => view.columns.find(f => f.key === k)?.label ?? k).join(' · ')}</p>
                  {row.origin && <p>{t.workOptional}</p>}
                  <p>{t.workScope}</p>
                  {studioRequest(view, row.id, a.label, 'preview') ?
                    <button disabled={locked} className="primary-button">{t.workCreate}<ArrowRight size={15}/></button> :
                    <p>{t.unavailable_work_field}</p>}
                </form>}
            </details>)}
        </article>)}
      </section>}
    </div>
    <aside>
      <h2><Inbox size={17}/>{t.studioTrail}</h2>
      <a href={companyHref}>{t.workQueue} <ArrowUpRight size={15}/></a>
      {!mine.length && <p>{t.workEmpty}</p>}
      {mine.map(run => {
        const { request, artifact } = run.work!
        const flow = data.workflows.versions.find(v => v.revision === request.workflow)
        const step = flow?.graph.nodes.find(n => n.key === flow.graph.entry)
        const source = mine.find(r => r.work?.artifact?.id === request.source)
        const title = data.versions.find(v => v.revision === request.version)?.definition.objects.find(o => o.key === request.output)?.label
        const targets = views.filter(v => v.rows.some(r => r.origin === run))
        return <article key={run.id}>
          <small>{source?.flow ?? request.view} → {run.flow} · v{request.workflow}</small>
          <h3>{title ?? request.output}</h3>
          <p>{t.studioRole} · {roleLink(String(step?.action.role ?? '—'))}</p>
          {flow && <p>{t.workLimit} · {flow.graph.limits.budgetMinor}</p>}
          {run.result == null && run.deadline != null &&
            <p>{t.deadline} · <time dateTime={new Date(run.deadline * 1000).toISOString()}>{new Date(run.deadline * 1000).toLocaleString()}</time></p>}
          <strong>{artifact ? t.workArtifact : run.result == null ? t.workPending : t.workStopped}</strong>
          <details><summary>{t.studioTrace}</summary>
            <p>{t.workInput} · v{request.version} <code>{request.source}</code></p>
            <p>{t.workFields} · {request.fields.join(' · ')}</p>
            <p>{t.workSkill} · {request.skill} / {request.skillVersion}</p>
            <code>{run.id}</code>
            {run.trace.map((x,i) => <p key={i}>{x.step} · {x.outcome} · {new Date(x.at * 1000).toLocaleString()}</p>)}
            {artifact && <>
              <p>{t.workReviewed} · {artifact.holder} → {artifact.reviewer}</p>
              <p>{t.workProof} · {artifact.run} / {artifact.fence} / {artifact.approval}</p>
              <code>{artifact.id}</code>
            </>}
          </details>
          {targets.map(v => <button key={v.key} onClick={() => select(v.key)}>{byKey(request.output)} · {v.key}<ArrowRight size={14}/></button>)}
        </article>
      })}
    </aside>
  </div>
}
