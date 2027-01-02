import { Effects } from './Effects'
import { DecisionEditor, DecisionHistory } from './Decision'
import { useEffect, useState } from 'react'
import { ArrowRight, GitBranch, Play, Plus, Trash2 } from 'lucide-react'
import { stepRule, newWorkflow, workflowStart, traceOutcome } from './client'
import type { Change, FlowAction, FlowBook, FlowGraph, FlowInput, FlowNode, FlowRun, FlowSample, FlowSignal, FlowTrigger,
  FlowVersion, SampleEvent, StepKind, StepRule } from './client'

type Copy = Record<string, string>
type Props = {
  t: Copy; book: FlowBook; locked: boolean; committed?: number; committedRun?: string | null
  write: (change: Change) => void; simulate: (sample: FlowSample) => Promise<FlowRun | undefined>
}
const kinds: StepKind[] = ['step', 'condition', 'decision', 'join', 'wait', 'call', 'guild', 'exit']
const triggers: FlowTrigger[] = ['manual', 'event', 'callback', 'daily']
const edges = ['allow', 'deny', 'expired', 'evidence', 'escalate', 'next', 'success', 'failure', 'below', 'otherwise', 'timeout', 'completed', 'rejected', 'canceled', 'failed']
const list = (s: string) => s.split(/[,，]/).map(v => v.trim()).filter(Boolean)
const date = (seconds: number) => new Date(seconds * 1000).toLocaleString()
const json = (data: unknown) => JSON.stringify(data, null, 2)
const field = (t: Copy, name: string) => t['flow_' + name] ?? name

function RuleEditor({ t, graph, node, update, versions }: {
  t: Copy; graph: FlowGraph; node: FlowNode; update: (n: FlowNode) => void; versions: FlowVersion[]
}) {
  const a = node.action
  const patch = (values: Partial<StepRule>) => update({ ...node, action: { ...a, ...values } })
  const branches = a.branches ?? []
  const replace = (values: typeof branches, mode = a.mode) => patch({ mode, branches: values,
    required: mode === 'all' ? values.length : mode === 'any' ? 1 : Math.min(values.length, Number(a.required)) })
  const options = graph.nodes.map((n, i) => <option key={i} value={n.key}>{n.key}</option>)
  return <section>
    <div className="bp-fields">
      <label>{t.nodeKey}<input value={node.key} onChange={e => update({ ...node, key: e.target.value })} /></label>
      <label>{t.nodeKind}<select value={a.kind} onChange={e => update({ ...node, action: stepRule(e.target.value as StepKind) })}>
        {kinds.map(k => <option key={k} value={k}>{field(t, k)}</option>)}
      </select></label>
      <label>{t.cost}<input type="number" min={0} value={node.costMinor} onChange={e => update({ ...node, costMinor: Number(e.target.value) })} /></label>
    </div>
    {a.table && <DecisionEditor t={t} table={a.table} save={table=>patch({table})}/>}
    {a.kind === 'join' && <>
      <div className="bp-fields">
        <label>{t.joinMode}<select value={String(a.mode)} onChange={e => replace(branches, e.target.value)}>
          {['all', 'any', 'quorum'].map(k => <option key={k} value={k}>{field(t, k)}</option>)}
        </select></label>
        <label>{t.requiredVotes}<input min={1} max={branches.length} type="number" disabled={a.mode !== 'quorum'}
          value={Number(a.required)} onChange={e => patch({ required: Number(e.target.value) })} /></label>
      </div>
      <label className="bp-check"><input type="checkbox" checked={Boolean(a.distinct)} onChange={e => patch({ distinct: e.target.checked })} />{t.distinct}</label>
      {branches.map((branch, i) => <div className="wf-branch" key={i}>
        {(['key', 'role', 'subject'] as const).map(k => <label key={k}>{field(t, k)}<input value={branch[k] ?? ''}
          onChange={e => replace(branches.map((b, j) => i === j ? { ...b, [k]: k === 'subject' && !e.target.value ? null : e.target.value } : b))} /></label>)}
        <button aria-label={t.remove} onClick={() => replace(branches.filter((_, j) => i !== j))}><Trash2 size={15} /></button>
      </div>)}
      <button onClick={() => replace([...branches, { key: 'branch_' + (branches.length + 1), role: '' }])}><Plus size={14} />{t.addBranch}</button>
    </>}
    <div className="bp-fields">
      {a.kind==='guild' && <>
        {(['assigneeNode','reviewerNode'] as const).map(k=><label key={k}>{field(t,k)}
          <input value={String(a[k] ?? '')} onChange={e=>patch({[k]:e.target.value || undefined})} />
        </label>)}
        <small>{t.dispatchNodesHint}</small>
      </>}
      {Object.entries(a).map(([name, value]) => {
        if (['assigneeNode','reviewerNode','table', 'branches', 'mode', 'required', 'distinct', 'kind'].includes(name)) return null
        const label = field(t, name)
        if (edges.includes(name)) return <label key={name}>{label}
          <select value={String(value)} onChange={e => patch({ [name]: e.target.value })}>
            {!graph.nodes.some(n => n.key === value) && <option value={String(value)}>{String(value)} ?</option>}{options}
          </select></label>
        if (name === 'version') return <label key={name}>{label}<select value={Number(value)} onChange={e => patch({ version: Number(e.target.value) })}>
          <option value={0}>—</option>{versions.filter(v => v.published).map(v => <option key={v.revision} value={v.revision}>{v.graph.key} · v{v.revision}</option>)}
        </select></label>
        if (typeof value === 'boolean') return <label key={name} className="bp-check">
          <input type="checkbox" checked={value} onChange={e => patch({ [name]: e.target.checked })} />{label}</label>
        if (name === 'blockers') return <label key={name}>{label}<input defaultValue={String(value ?? '')} onBlur={e => patch({ blockers: list(e.target.value) })} /></label>
        return <label key={name}>{label}<input type={typeof value === 'number' ? 'number' : 'text'} value={String(value ?? '')}
          onChange={e => patch({ [name]: typeof value === 'number' ? Number(e.target.value) : name === 'parent' && !e.target.value ? null : e.target.value })} /></label>
      })}
    </div>
  </section>
}

function Timeline({ t, run, graph, book, onSignal, preview, revoke }: {
  t: Copy; run: FlowRun; graph?: FlowGraph; book: FlowBook; preview?: boolean; revoke?:(activation:number)=>void; onSignal: (signal: FlowSignal, subject: string) => void
}) {
  const frame = run.stack.at(-1)!
  const g = frame.version ? book.versions.find(v => v.revision === frame.version)?.graph : graph
  const a = g?.nodes.find(n => n.key === frame.step)?.action
  const state = run.paused.length ? t.held : run.result == null ? t.awaiting : run.result ? t.completed : t.rejected
  return <div className="wf-trace">
    <h3>{state} · {frame.step}</h3>
    <p>{t.cost} {run.spentMinor} · {t.flow_starts} {run.starts} {run.reason && field(t, run.reason)}</p>
    {run.paused.length > 0 && <p role="alert">{t.held} · {run.paused.join(' → ')}</p>}
    <ol>{run.trace.map((e, i) => <li key={i}><b>{e.version ? 'v' + e.version : t.trace} · {e.step}</b> {traceOutcome(t, e.outcome)}
      <small>{e.author} {date(e.at)}</small></li>)}</ol>
    {run.decisions.map(d=><DecisionHistory t={t} record={d} key={d.binding.activation} table={a?.table} send={onSignal} revoke={preview ? undefined : revoke}/>)}
    {run.reports.map(r => <p key={r.ticket}>{r.ticket} · {r.state} · {r.evidence}</p>)}
    {run.deadline != null && !run.paused.length && <>
      <p>{t.deadline} {date(run.deadline)}</p>
      {a?.kind === 'guild' && <p>{t.guildOnly} · {String(a.role)}{a.assigneeNode && a.reviewerNode ? ' · '+a.assigneeNode+' → '+a.reviewerNode : ''}</p>}
      {a?.kind === 'wait' && <button onClick={() => onSignal({ kind: 'event', name: String(a.event) }, 'sample')}>
        {t.signal} · {String(a.event)}</button>}
      {a?.branches?.map(b => {
        const vote = run.votes.find(v => v.branch === b.key)
        return <div className="bp-toolbar" key={b.key}>
          <b>{b.key} · {b.role}</b>
          {vote ? <span>{vote.subject} · {vote.approved ? t.yesVote : t.noVote}</span>
            : [true, false].map(approved => <button key={String(approved)} onClick={() =>
              onSignal({ kind: 'vote', branch: b.key, approved }, b.subject || b.key)}>{approved ? t.yesVote : t.noVote}</button>)}
        </div>
      })}
    </>}
  </div>
}

export function Workflow({ t, book, locked, committed, committedRun, write, simulate }: Props) {
  const latest = book.versions.at(-1)
  const [version, select] = useState(latest)
  const [graph, setGraph] = useState(() => latest?.graph ?? newWorkflow('blank'))
  const [index, focus] = useState(0)
  const [values, setValues] = useState<Record<string, string>>({})
  const [at, setAt] = useState(() => Math.floor(Date.now()/1000))
  const [facts,setFacts] = useState<Record<string,string|null>>({})
  const optional = [...new Set(graph.nodes.flatMap(n => n.action.table?.rows.flatMap(r=>r.conditions.map(c=>c.field)) ?? []))].filter(k=>!graph.fields.includes(k))
  const [amount, setAmount] = useState(0)
  const [trial, setTrial] = useState<FlowRun>()
  const [events, setEvents] = useState<SampleEvent[]>([])
  const [trigger, setTrigger] = useState<FlowTrigger>(graph.triggers[0])
  const [problem, setProblem] = useState('')
  const [view, setView] = useState<'design' | 'runs'>('design')
  const node = graph.nodes[index]
  const clean = version && json(version.graph) === json(graph)
  const present = book.versions.filter(v => v.graph.key === graph.key)
  const current = present.filter(v => v.published).at(-1)
  const input: FlowInput = { amountMinor: amount, facts:Object.fromEntries(optional.filter(k=>Object.hasOwn(facts,k)).map(k=>[k,facts[k]])), values: Object.fromEntries(graph.fields.map(k => [k, values[k] ?? ''])) }
  const command = (action: FlowAction) => write({ kind: 'flow', action })
  const change = (next: FlowGraph) => {
    setGraph(next)
    setTrial(undefined)
    setProblem('')
    if (!next.triggers.includes(trigger)) setTrigger(next.triggers[0])
  }
  function open(next: FlowGraph, saved?: FlowVersion) {
    change(next)
    select(saved)
    focus(0)
    setValues({})
    setFacts({})
  }
  useEffect(() => {
    const saved = book.versions.find(v => v.revision === committed)
    if (saved) open(saved.graph, saved)
    if (committed && book.runs.some(r => r.id === committedRun)) setView('runs')
  }, [committed, book])
  const rehearse = async (path: SampleEvent[]) => {
    const next = await simulate({ graph, input, events: path, at })
    if (next) { setEvents(path); setTrial(next) }
  }
  const move = (offset: number) => {
    const nodes = [...graph.nodes]
    nodes.splice(index, 1)
    nodes.splice(index + offset, 0, node)
    change({ ...graph, nodes })
    focus(index + offset)
  }
  function update(replacement: FlowNode) {
    const redirect = (key: string) => key === node.key ? replacement.key : key
    const nodes = graph.nodes.map((n, i) => {
      const updated = i === index ? replacement : n
      const action = { ...updated.action }
      for (const edge of edges) if (typeof action[edge] === 'string') action[edge] = redirect(String(action[edge]))
      return { ...updated, action }
    })
    change({ ...graph, entry: redirect(graph.entry), nodes })
  }
  return <fieldset className="wf-work" disabled={locked}>
    <div className="bp-toolbar">
      <button aria-pressed={view === 'design'} onClick={() => setView('design')}><GitBranch size={15} />{t.design}</button>
      <button aria-pressed={view === 'runs'} onClick={() => setView('runs')}>{t.flowRuns} · {book.runs.length}</button>
      <span>{t.versions}</span>
      <select value={version?.revision ?? 0} onChange={e => {
        const v = book.versions.find(item => item.revision === Number(e.target.value))
        if (v) { open(v.graph, v); setView('design') }
      }}>
        <option value={0} disabled>{t.example}</option>
        {[...book.versions].reverse().map(v => <option key={v.revision} value={v.revision}>
          {v.graph.key} · v{v.revision} · {v.published ? t.published : t.manual}
        </option>)}
      </select>
    </div>
    {view === 'design' ? <div className="bp-grid">
      <div>
        <div className="bp-toolbar">
          {(['blank', 'work', 'decision'] as const).map(kind =>
            <button key={kind} onClick={() => open(newWorkflow(kind))}>{field(t, kind)}</button>)}
          <label className="bp-file">{t.importFlow}<input type="file" accept=".json,application/json" onChange={async e => {
            const file = e.target.files?.[0]
            if (!file) return
            e.target.value = ''
            try {
              if (file.size > 128 * 1024) throw Error()
              const imported: FlowGraph = JSON.parse(await file.text())
              const sample = { graph: imported, input: { amountMinor: 0, values: Object.fromEntries(imported.fields.map(k => [k, t.synthetic])) }, events: [] }
              if (await simulate(sample)) open(imported)
            } catch { setProblem(t.invalid_json) }
          }} /></label>
          <a download="workflow.json" href={'data:application/json;charset=utf-8,' + encodeURIComponent(json(graph))}>{t.exportFlow}</a>
        </div>
        {problem && <p role="alert">{problem}</p>}
        <div className="bp-fields">
          <label>{t.flowKey}<input value={graph.key} onChange={e => change({ ...graph, key: e.target.value })} /></label>
          <label>{t.entry}<select value={graph.entry} onChange={e => change({ ...graph, entry: e.target.value })}>
            {graph.nodes.map((n, i) => <option key={i} value={n.key}>{n.key}</option>)}
          </select></label>
        </div>
        <label>{t.formKeys}<input key={json(graph.fields)} defaultValue={graph.fields.join(', ')}
          onBlur={e => change({ ...graph, fields: list(e.target.value) })} /></label>
        <details><summary>{t.triggerLimits}</summary>
          <div className="bp-toolbar">{triggers.map(k => <label key={k} className="bp-check">
            <input type="checkbox" checked={graph.triggers.includes(k)} onChange={e => change({ ...graph,
              triggers: e.target.checked ? [...graph.triggers, k] : graph.triggers.filter(v => v !== k) })} />{field(t, k)}</label>)}</div>
          <div className="bp-fields">{(['depth', 'starts', 'budgetMinor'] as const).map(k => <label key={k}>{field(t, k)}
            <input type="number" min={0} value={graph.limits[k]} onChange={e => change({ ...graph, limits: { ...graph.limits, [k]: Number(e.target.value) } })} />
          </label>)}</div>
        </details>
        <h2>{t.graph}</h2>
        <div className="wf-nodes">{graph.nodes.map((n, i) => <button key={i} aria-pressed={i === index} onClick={() => focus(i)}>
          <b>{n.key}</b><span>{field(t, n.action.kind)}</span>
          <small>{edges.filter(k => n.action[k]).map(k => <span key={k}>{field(t, k)} <ArrowRight size={11} /> {String(n.action[k])}</span>)}</small>
        </button>)}</div>
        <div className="bp-toolbar">
          <button onClick={() => {
            focus(graph.nodes.length)
            change({ ...graph, nodes: [...graph.nodes, { key: 'step_' + (graph.nodes.length + 1), action: stepRule('step'), costMinor: 0 }] })
          }}><Plus size={14} />{t.addNode}</button>
          <button disabled={index === 0} onClick={() => move(-1)}>↑ {t.earlier}</button>
          <button disabled={index + 1 === graph.nodes.length} onClick={() => move(1)}>↓ {t.later}</button>
          <button aria-label={t.remove} disabled={graph.nodes.length < 2} onClick={() => {
            change({ ...graph, nodes: graph.nodes.filter((_, i) => i !== index) })
            focus(0)
          }}><Trash2 size={15} /></button>
        </div>
        <p>{t.edgeHelp}</p>
        <RuleEditor key={index + ':' + node.action.kind + ':' + version?.revision} t={t} graph={graph} node={node} versions={book.versions} update={update} />
        <div className="bp-toolbar">
          <button className="primary-button" disabled={Boolean(clean)} onClick={() =>
            command({ kind: 'save', graph, base: version?.graph.key === graph.key ? version.revision : null })}>{t.save}</button>
          <button disabled={!clean || version?.published || present.at(-1)?.revision !== version?.revision} onClick={() =>
            version && command({ kind: 'publish', draft: version.revision })}>{t.publish}</button>
        </div>
        {version && <p>{t.author} {version.author} · {t.source} {version.base ? 'v' + version.base : t.blank}</p>}
      </div>
      <aside>
        <h2>{t.flowData}</h2>
        <label>{t.flow_amountMinor}<input type="number" min={0} value={amount} onChange={e => { setAmount(Number(e.target.value)); setTrial(undefined) }} /></label>
        {graph.fields.map((k, i) => <label key={i}>{k}<input value={input.values[k]} onChange={e => {
          setValues({ ...values, [k]: e.target.value }); setTrial(undefined)
        }} /></label>)}
        {optional.map(k=>{
          const mode = !Object.hasOwn(facts,k) ? 'missing' : facts[k]===null ? 'null' : 'equal'
          return <div key={k} className="bp-fields">
            <label>{k}<select value={mode} onChange={e=>{
              const copy={...facts}
              if(e.target.value==='missing') delete copy[k]
              else copy[k]=e.target.value==='null'?null:''
              setFacts(copy); setTrial(undefined)
            }}>{['equal','missing','null'].map(m=><option key={m} value={m}>{t['fact_'+m]}</option>)}</select></label>
            {mode==='equal' && <label>{t.fact_equal}<input value={facts[k] ?? ''} onChange={e=>{setFacts({...facts,[k]:e.target.value}); setTrial(undefined)}}/></label>}
          </div>
        })}
        <label>{t.trialClock}<input type="number" min={0} value={at} onChange={e=>{setAt(Number(e.target.value));setTrial(undefined)}}/></label>
        <button onClick={() => void rehearse([])}><Play size={14} />{t.run}</button>
        <p>{t.previewHelp}</p>
        {trial && <>
          <Timeline t={t} run={trial} book={book} graph={graph} preview onSignal={(signal, subject) =>
            void rehearse([...events, { kind: 'signal', subject, signal }])} />
          {trial.deadline != null && <button onClick={() => void rehearse([...events, { kind: 'timeout' }])}>{t.simulateTimeout}</button>}
        </>}
        <section><h2>{t.flowLaunch}</h2>
          {version && clean && current?.revision === version.revision ? <form key={version.revision} onSubmit={e => {
            e.preventDefault()
            command(workflowStart(version.revision, input, new FormData(e.currentTarget)))
          }}>
            <label>{t.trigger}<select name="trigger" value={trigger} onChange={e => setTrigger(e.target.value as FlowTrigger)}>
              {graph.triggers.map(k => <option key={k} value={k}>{field(t, k)}</option>)}
            </select></label>
            {trigger === 'daily' ? <>
              <label>{t.timezone}<input required name="zone" defaultValue={Intl.DateTimeFormat().resolvedOptions().timeZone} /></label>
              <label>{t.firstDay}<input required name="first" type="date" /></label>
              <label>{t.localTime}<input required name="time" type="time" /></label>
              <label>{t.days}<input required name="days" type="number" min={1} max={31} defaultValue={7} /></label>
              <p>{t.dstHelp}</p>
            </> : <>
              <label>{t.businessKey}<input required name="key" /></label>
              {trigger !== 'manual' && <label>{t.sequence}<input required name="sequence" type="number" min={1} /></label>}
            </>}
            <button className="primary-button">{t.flowLaunch} · v{version.revision}</button>
          </form> : <p>{t.needPublication}</p>}
        </section>
      </aside>
    </div> : <div className="bp-grid">
      <div>
        {!book.runs.length && <p>{t.none}</p>}
        {[...book.runs].reverse().map(run => {
          const target = book.versions.filter(v => v.published && v.graph.key === run.flow).at(-1)
          return <details key={run.id} open={run.id === committedRun}>
            <summary>{run.flow} · v{run.version} · {run.key} · {run.stack.at(-1)?.step}</summary>
            <p>{run.id} · {field(t, run.trigger)} {run.sequence}</p>
            <Timeline t={t} run={run} book={book} revoke={activation=>command({kind:'revoke',run:run.id,activation})} onSignal={signal => command({
              kind: 'signal', run: run.id, activation: run.activation, key: crypto.randomUUID(), signal,
            })} />
            <Effects t={t} run={run} item={book.effects.find(item=>item.binding.run===run.id)}
              submit={request=>command({kind:'effect',request})}/>
            {run.paused.length > 0 && <button onClick={() => command({ kind: 'resume', run: run.id })}>{t.resumeOld}</button>}
            {run.deadline && target && target.revision > run.version && <button onClick={() =>
              command({ kind: 'migrate', run: run.id, version: target.revision })}>{t.migrate} v{target.revision}</button>}
          </details>
        })}
      </div>
      <aside><h2>{t.flow_daily}</h2>{book.schedules.map((s, i) => <section key={i}>
        <b>{s.flow} · v{s.version} · {s.consumed}/{s.slots.length}</b>
        <p>{s.calendar.zone} · {s.paused ? t.held : s.slots[s.consumed] ? date(s.slots[s.consumed]) : t.completed}</p>
      </section>)}</aside>
    </div>}
  </fieldset>
}
