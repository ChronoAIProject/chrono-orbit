import { createParser, isElementNode } from '@openuidev/lang-core'
import { ChartMap, ChartMode } from '../ChartMap'
import { chartHistory, compareStructure, organizationChart } from '../chart'
import type { Chart, ChartView, StructureItem } from '../chart'
import type { CompanyDetail } from '../companies'
import { CompanyError, companyCall, companyPath } from '../companies'
import { employeeKey, type KeyView } from '../employeeKeys'
import { profileHistory } from '../employeeProfile'
import { directoryFor, serviceSummary, staffAt, staffGroups, staffIdentity, type Assignment, type Directory, type Group, type Staff } from '../team'
import { department, departmentRoster, mappedRoster, rosterTarget } from '../departments'
import { launch } from '../launch'
import { readDelivery, submissionCost, submissionTokens } from '../dispatch'
import type { Delivery, Queue } from '../dispatch'
import { useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Bot, Cpu, Blocks, KeyRound, History as HistoryIcon, GitCompareArrows, ArrowRight, ArrowUpRight, Layers3, Route, Inbox, Users, Clock3, Settings2, Send, Building2, SlidersHorizontal, Undo2, ClipboardCheck, CircleX, Play, Timer, Hourglass,
  ChevronsUpDown, Menu, X, Network, ChevronDown, ChevronRight, CircleCheck, CircleDashed, RotateCw, LayoutDashboard, ListChecks, FileText } from 'lucide-react'
import { workNode, workFlows, workInputs, workRequest, studioViews, studioRecords, deliveryViews, studioRequest, changedPaths, formatField, traceOutcome, recordList, compareLists, linkedLists, approvedWork, citesInput, transitionBlockers, transitionTargets, unchangedRecord, timelinePoints, displayRate, comparedSource, latestRates } from './client'
import type { Change, Version, Workspace, StudioView, FlowRun, Field, ListRow } from './client'
import { sameHandoff, matrixRows, referenceGroups, recentRecords, listAtReceipt, changedColumns, recordAddress, migratedRecord, type Receipt } from './client'
import { pairedResults } from './pairing'
import { eventWindows } from './windows'
import { filterRecords, outputCitations, type RecordFilter } from './client'
import { Search, ChartBar, Link2 } from 'lucide-react'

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
  const task = workNode(flow?.graph)?.action
  const permission = flow?.graph.nodes.find(n => n.key === flow.graph.entry && n.action.kind==='decision')?.action.table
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
            {permission && <div><dt>{t.workPermission}</dt><dd>{permission.action}</dd></div>}
            <div><dt>{t.workLimit}</dt><dd>{flow.graph.limits.budgetMinor}</dd></div>
          </dl>}
          {target && <p>{target.fields.map(f => f.label + (f.required ? ' *' : '')).join(' · ')}</p>}
          <div className="bp-fields">
            <label>{t.workSkill}<input required name="skill" /></label>
            <label>{t.workSkillVersion}<input required name="skillVersion" /></label>
          </div>
          <label>{permission ? t.workAuthorizedKey : t.workKey}<input required name="key" autoComplete="off" /></label>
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
            {r.decisions?.map(({binding:b})=><div key={b.activation}>
              <dt>{t.workPermission}</dt><dd>{b.action} · {t.workLimit} {b.amountMinor}</dd>
            </div>)}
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

type Ticket = Queue['tickets'][number]
type Labels = Record<string, string>

// Match against the actual journal for this company. Never infer the recipient
// or a completion from the current org tree, a workflow name or a row number.
export function studioTicket(run: FlowRun, queue?: Queue | null, company?: CompanyDetail | null) {
  if (!queue || !company || run.author !== company.subject || company.issuer !== queue.issuer ||
      company.organizationId !== queue.organizationId || company.subject !== queue.subject) return
  const matches = queue.tickets.filter(row => row.run === run.id)
  if (matches.length !== 1) return
  const ticket = matches[0]
  const report = run.reports.at(-1)
  if (!ticket.ticket || (report && (report.ticket !== ticket.ticket ||
      (report.key!==undefined && report.key!==ticket.key)))) return
  if (ticket.receipt && (ticket.receipt.instance !== run.id || ticket.receipt.version !== run.version)) return
  const artifact = run.work?.artifact
  if (artifact && (!approvedWork(run) || !ticket.receipt || !ticket.resultDigest || ticket.status !== 'completed' ||
      report?.state!=='completed' || ticket.approval !== artifact.approval || ticket.runs.length!==artifact.fence ||
      new Set(ticket.runs).size!==ticket.runs.length || ticket.runs.at(-1) !== artifact.run)) return
  return ticket
}

// A delivery is separately authorized. Keep only the current view's columns
// and do not put raw submissions into the workspace, storage or a layout.
export function projectDelivery(run: FlowRun, view: StudioView, delivery: Delivery) {
  const work = run.work
  const a = approvedWork(run)
  const last = delivery.submissions.at(-1)
  if (!work || !a || run.author !== delivery.subject || run.result !== true ||
      work.request.output !== view.object.key || work.request.version !== view.version ||
      !view.rows.some(row => row.id === a.id && row.origin === run) ||
      delivery.ticket !== run.reports.at(-1)?.ticket || delivery.approval !== a.approval ||
      !last || last.run !== a.run || last.fence !== a.fence || last.review !== a.approval ||
      last.holder !== a.holder || last.reviewer !== a.reviewer || last.verdict !== 'approve') {
    throw new Error('dispatch_unconfirmed')
  }
  return delivery.submissions.map(({summary, fence, verdict, feedback, review, inputTokens, outputTokens, spendSource, spendMicros}) => {
    const {values, source} = JSON.parse(summary)
    if (!values || typeof values !== 'object' || Array.isArray(values) ||
        !citesInput(work.request, source) ||
        (verdict === 'approve' && JSON.stringify(source.fields) !== JSON.stringify(a.source.fields))) throw new Error('dispatch_unconfirmed')
    const selected = Object.fromEntries(view.columns.filter(f => Object.hasOwn(values,f.key)).map(f => [f.key,values[f.key]]))
    return {fence, verdict, feedback, review, selected, inputTokens, outputTokens, spendSource, spendMicros}
  })
}

type HistoryProps = {
  rows: ReturnType<typeof projectDelivery>; view: StudioView; t: Labels; chartCopy: Labels
}

// Only compare the publication's projected record values. Delivery bodies
// have their own access checks and never enter a record selector.
export function compareRecords(view: StudioView, left: string, right: string) {
  const projected = (id: string) => {
    const matches = view.rows.filter(row => row.id === id)
    return matches.length === 1 && !matches[0].origin ? matches[0].values : undefined
  }
  const a = projected(left), b = projected(right)
  if (!a || !b || left === right) return null
  return compareValues(view, a, b)
}

function compareValues(view: StudioView, a: Record<string, unknown>, b: Record<string, unknown>) {
  return view.columns.map(field => {
    const first = Object.hasOwn(a, field.key) ? a[field.key] : undefined
    const second = Object.hasOwn(b, field.key) ? b[field.key] : undefined
    return {field, first, second, changed: changedPaths(first, second).length > 0}
  })
}

function FieldComparison({differences, t, labels}: {
  differences: {field:{key:string;label:string}; first:unknown; second:unknown; changed:boolean}[]; t: Labels; labels: [string, string]
}) {
  const [onlyChanges, setOnlyChanges] = useState(false)
  const count = differences.filter(d => d.changed).length
  return <>
    <div className="desk-row-count">
      <b role="status">{t.deskDifferences} · {count} / {differences.length}</b>
      <button type="button" aria-pressed={onlyChanges} onClick={()=>setOnlyChanges(!onlyChanges)}>
        <SlidersHorizontal size={14}/>{t.deskOnlyChanges}
      </button>
    </div>
    {differences.map(({field, first, second, changed}) => (changed || !onlyChanges) &&
      <div key={field.key} className={'desk-field-pair'+(changed ? ' is-different' : '')}>
        <h3>{changed ? <GitCompareArrows size={14}/> : <CircleCheck size={14}/>}
          {field.label}<small>{changed ? t.deskDifferent : t.deskEqual}</small></h3>
        <div>{[first,second].map((value,i)=><div key={i}>
          <small>{labels[i]}</small>
          {value == null ? <em>{t.deskMissingValue}</em> : formatField(value)}
        </div>)}</div>
      </div>)}
  </>
}

const listKinds = ['added','removed','changed','same'] as const

type ListRequest = {key:string; peer?:ReturnType<typeof referenceGroups>[number]['peer']}
type ListSources = {
  contexts?: ReturnType<typeof studioRecords>
  openSource: (key:string,id:string)=>void
  requested?:ListRequest
  data:Workspace
  listReceipt:(key:string)=>Promise<Receipt|null>
}

function RestoreList({t,restore}: {t:Labels;restore:(key:string)=>Promise<(()=>void)|null>}) {
  const [busy,wait]=useState(false)
  const [failed,warn]=useState(false)
  const form=useRef<HTMLFormElement>(null)
  return <details className="desk-restore">
    <summary><HistoryIcon size={15}/>{t.listRestore}<ChevronDown size={14}/></summary>
    <form ref={form} autoComplete="off" onSubmit={async event=>{
      event.preventDefault()
      if (busy) return
      const input=event.currentTarget.querySelector('input')!
      const key=input.value.trim()
      input.value=''
      if (!/^[A-Za-z0-9_-]{1,100}$/.test(key)) {warn(true);return}
      wait(true)
      warn(false)
      const apply=await restore(key)
      if (!form.current?.isConnected) return
      wait(false)
      if (apply) apply()
      else warn(true)
    }}>
      <small>{t.listRestoreHint}</small>
      <label>{t.listKey}<input type="text" required disabled={busy} autoCapitalize="none" spellCheck={false}/></label>
      <button type="submit" disabled={busy}>{busy?t.loading:t.lookup}</button>
      {failed && <p role="alert">{t.listRestoreFailed}</p>}
    </form>
  </details>
}

function ColumnChanges({view,changes,t}:{view:StudioView;changes:NonNullable<ReturnType<typeof compareLists>>;t:Labels}) {
  const {pairs,replaced,states,columns}=changedColumns(view,changes)
  if (!pairs) return null
  const changed=columns.filter(c=>c.changed)
  const rows=(items:typeof columns)=>items.map(({key,label,changed,missing})=>
    <div className="desk-column-row" key={key}>
      <span>{label}</span>
      <span className="desk-list-track"><i style={{width:100*changed/pairs+'%'}}/></span>
      <b>{changed} / {pairs}</b>
      {missing>0 && <small>{t.deskPairGaps} · {missing}</small>}
    </div>)
  return <section className="desk-column-summary">
    <div><strong>{t.deskMatched} · {pairs}</strong><span>{t.deskReplaced} · {replaced}</span>
      <span>{t.deskStateChanges} · {states}</span></div>
    <h3>{t.deskChangedColumns} · {changed.length} / {columns.length}</h3>
    {rows(changed)}
    {columns.length>changed.length && <details>
      <summary>{t.deskOtherColumns} · {columns.length-changed.length}<ChevronDown size={14}/></summary>
      {rows(columns.filter(c=>!c.changed))}
    </details>}
  </section>
}

function ListComparison({view, owner, revision, t, locate, label, contexts, openSource,requested,listReceipt,data}: ListSources & {
  view: StudioView; owner: string; revision: number; t: Labels
  locate: (id: string) => void; label: (row: StudioView['rows'][number]) => string
}) {
  const [match, setMatch] = useState(requested?.peer?.match ?? '')
  const [selection, choose] = useState<Set<string> | string | undefined>(requested?.key)
  const [peer, pair] = useState(requested?.peer)
  const [pinned, pin] = useState<{list: NonNullable<ReturnType<typeof recordList>>; at?: string; revision: number; source?:string}>()
  const [filter, show] = useState('')
  const groups = useMemo(()=>contexts ? linkedLists(contexts,view) : [],[contexts,view])
  const linked = typeof selection==='string' ? selection : undefined
  const source = groups.find(g=>g.key===linked && g.ids)
  const original = groups.find(g=>g.key===(peer?.key ?? pinned?.source) && g.ids)
  const paired=useMemo(()=>{
    if (!peer || !source || !original?.ids || !contexts) return null
    const parent=[...contexts.keys()].find(v=>v.key===source.view)
    const link=parent && referenceGroups(data,contexts,parent,source.id).find(g=>g.key===source.key && g.view===view)?.peer
    if (!link || link.key!==peer.key || link.match!==match) return null
    const list=recordList(view,owner,match,new Set(original.ids))
    return list && {list,revision,source:original.key,at:undefined}
  },[peer,source,original,contexts,data,view,owner,match,revision])
  const base=peer ? paired : pinned
  const missing = (linked && !source) || (pinned?.source && !original) || (peer && !paired)
  const selected = typeof selection==='string' ? new Set(source?.ids ?? []) : selection
  const records = view.rows.filter(r => !r.origin)
  const active = selected ?? new Set(records.map(r => r.id))
  const projected=contexts?.get(view)
  const unavailable=[...active].some(id=>projected?.get(id)?.paused!==false)
  const current = missing || unavailable ? null : recordList(view,owner,match,selected)
  const changes = base && current && compareLists(base.list,current)
  const inventory = useMemo(()=>base ? recordList(view,owner,'') : null,[view,owner,base])
  function sourceButton(side:string, row:ListRow) {
    return projected?.get(row.id)?.paused===false && comparedSource(row,inventory)
      ? <button type="button" onClick={()=>locate(row.id)}>{side} · {row.id}<ArrowUpRight size={14}/></button>
      : <span>{side} · {row.id}</span>
  }
  const stateName = (state:string) => view.captions?.states.get(state) ?? state
  const labels = {added:t.deskAdded,removed:t.deskRemoved,changed:t.deskEdited,same:t.deskEqual}
  const visible = changes?.filter(item => filter ? item.kind === filter : item.kind !== 'same')
  const baseline=peer ? peer.label : base?.at ? t.deskPinned : t.listRecorded
  const reset=()=>{pair(undefined);pin(undefined);show('')}
  return <section className="desk-compare-rows desk-lists">
    {peer ? <div className="desk-linked-pair">
      <div><GitCompareArrows size={16}/><strong>{peer.label}</strong>
        <button type="button" onClick={reset}><Undo2 size={15}/>{t.deskResetList}</button></div>
      {paired && source && original && <>
        <div className="desk-set-path">
          {[original,source].map((g,i)=><div key={g.key}>
            <small>{i===0 ? t.deskBaselineSource : t.deskCurrentList} · {g.state}</small>
            <button type="button" onClick={()=>openSource(g.view,g.id)}>{g.title} · {g.id.slice(-6)}<ArrowUpRight size={14}/></button>
            {g.markers.map((marker,index)=><span key={index}>{marker}</span>)}
          </div>)}
          <ArrowRight size={17}/>
        </div>
        <b>{t.deskMatchBy} · {view.latest?.by.label}</b>
        <small>{t.deskLinksScope}</small>
      </>}
    </div> : <div className="desk-row-picks">
      {(groups.length>0 || linked || base?.source) && <div className="desk-list-sources">
        <label>{t.deskFromLinks}
          <select value={linked ?? (selection instanceof Set ? 'manual' : '')} onChange={e=>choose(e.target.value || undefined)}>
            <option value="">{t.deskAllRows}</option>
            {selection instanceof Set && <option value="manual" disabled>{t.deskManual}</option>}
            {linked && !source && <option disabled value={linked}>{t.deskLinksLost}</option>}
            {groups.map(g=><option key={g.key} value={g.key} disabled={!g.ids}>
              {g.title} · {g.via} · {g.state} · {g.ids?.length ?? t.deskLinksLost} · {g.id}
            </option>)}
          </select>
        </label>
        <small>{t.deskLinksScope}</small>
        {[original,source].map((g,i)=>g && (i===0 || g!==original) &&
          <div className="desk-list-origin" key={g.key}>
            <button type="button" onClick={()=>openSource(g.view,g.id)}>
              {i===0 ? t.deskBaselineSource : t.deskSource} · {g.title}<ArrowUpRight size={14}/>
            </button>
            {g.markers.map((marker,index)=><strong key={index}>{marker}</strong>)}
          </div>)}
      </div>}
      <label>{t.deskMatchBy}
        <select disabled={!!base} value={match} onChange={e => setMatch(e.target.value)}>
          <option value="">{t.deskRecordId}</option>
          {view.columns.filter(f => f.fieldType.kind==='text').map(f=><option value={f.key} key={f.key}>{f.label}</option>)}
        </select>
      </label>
      <div>
        {base ? <button type="button" onClick={reset}><Undo2 size={15}/>{t.deskResetList}</button>
          : <button type="button" className="primary-button" disabled={!current?.rows.size} onClick={()=>{
            if (current) pin({list:structuredClone(current),at:new Date().toISOString(),revision,source:linked})
          }}><Layers3 size={15}/>{t.deskPinList} · {active.size}</button>}
      </div>
    </div>}
    {!base && current && contexts && source && <RestoreList key={JSON.stringify([owner,revision,source.key,match])}
      t={t} restore={async key=>{
        const receipt=await listReceipt(key)
        if (!receipt) return null
        const list=listAtReceipt(data,contexts,view,owner,match,source.key,receipt)
        if (!list) return null
        return ()=>pin({list:structuredClone(list),revision:receipt.revision,source:source.key})
      }}/>}
    {!peer && <details className="desk-list-select">
      <summary><ListChecks size={15}/>{t.deskSelection} · {active.size} / {records.length}<ChevronDown size={14}/></summary>
      <div className="desk-row-count">
        <button type="button" onClick={()=>choose(undefined)}>{t.deskAllRows}</button>
        <button type="button" onClick={()=>choose(new Set())}>{t.deskNoRows}</button>
      </div>
      <div>{records.slice().reverse().map((r,i)=><label key={i} title={r.id}>
        <input type="checkbox" checked={active.has(r.id)} onChange={()=>{
          const next = new Set(active)
          if (next.has(r.id)) next.delete(r.id)
          else next.add(r.id)
          choose(next)
        }}/>{label(r)}{projected?.get(r.id)?.paused && ' · '+t.held}
      </label>)}</div>
    </details>}
    <small>v{view.version} · {t.deskListScope}</small>
    {!current && <p role="alert" className="bp-problems">{missing || unavailable ? t.deskLinksLost : t.deskAmbiguousList}</p>}
    {base && current && !changes && <p role="alert" className="bp-problems">{t.deskListMismatch}</p>}
    {base && changes && <>
      <div className="desk-list-total" role="status">
        <div>{baseline} <strong>{base.list.rows.size}</strong><small>#{base.revision}
          {base.at && <> · <time dateTime={base.at}>{new Date(base.at).toLocaleString()}</time></>}</small></div>
        <ArrowRight size={18}/>
        <div>{t.deskCurrentList} <strong>{active.size}</strong><small>#{revision}</small></div>
      </div>
      <div className="desk-list-stats">
        {listKinds.map(kind=>{
          const count = changes.filter(item => item.kind===kind).length
          return <button type="button" className={'is-'+kind} key={kind} aria-pressed={filter===kind}
            onClick={()=>show(filter===kind?'':kind)}>
            <span>{labels[kind]}</span><b>{count}</b>
            <span className="desk-list-track"><i style={{width:100*count/changes.length+'%'}}/></span>
          </button>
        })}
      </div>
      <ColumnChanges view={view} changes={changes} t={t}/>
      {changes.some(item => item.kind!=='same') && <p className="desk-list-warning"><ClipboardCheck size={16}/>{t.deskCheckAgain}</p>}
      {!visible?.length && <small role="status">{filter ? t.deskNoMatches : t.deskNoDifferences}</small>}
      {visible?.map(({key,before,after,kind})=><details key={JSON.stringify([before?.id,after?.id])} className={'desk-list-item is-'+kind}>
        <summary><b>{labels[kind]}</b><span>{key}
          {before && after && before.state !== after.state && <strong> · {stateName(before.state)} → {stateName(after.state)}</strong>}
        </span><ChevronDown size={15}/></summary>
        <div className="desk-row-count">
          {before && before.id!==after?.id && sourceButton(t.deskBaselineSource,before)}
          {before && after && before.id!==after.id && <strong>{t.deskReplaced}</strong>}
          {after && sourceButton(t.deskSource,after)}
        </div>
        {before && after
          ? <FieldComparison differences={[
              {field:{key:'$state',label:t.deskListState},first:stateName(before.state),second:stateName(after.state),changed:before.state!==after.state},
              ...compareValues(view,before.values,after.values)
            ]} t={t} labels={[baseline,t.deskCurrentList]}/>
          : <><small>{t.deskListState} · {stateName((before ?? after)!.state)}</small>
            <Values view={view} layout={null} values={(before ?? after)!.values}/></>}
      </details>)}
    </>}
  </section>
}

function RecordComparison({view, t, initial, locate, company, subject, revision, refreshing, contexts, openSource,requested,listReceipt,data}: ListSources & {
  view: StudioView; t: Labels; initial: string; locate: (id: string) => void
  company?: CompanyDetail | null; subject: string; revision: number; refreshing?: boolean
}) {
  const [pair, setPair] = useState<string[]>([])
  const tools = useRef<HTMLDivElement>(null)
  const owner = company?.role === 'admin' && company.subject === subject
    ? JSON.stringify([company.issuer,company.organizationId,subject]) : ''
  const [list, open] = useState(requested ? owner : '')
  const [initialGroup,setInitialGroup] = useState(requested)
  useEffect(()=>{
    if (!requested) return
    const picker=tools.current?.querySelector<HTMLElement>('.desk-list-sources select, .desk-set-path button')
    picker?.focus({preventScroll:true})
    tools.current?.scrollIntoView({block:'start'})
  },[requested])
  useEffect(() => {
    if (!list) return
    const close = () => {open('');setInitialGroup(undefined)}
    if (company !== undefined && owner !== list) {close();return}
    const hide = () => { if (document.hidden) close() }
    const panel = tools.current?.closest('details')
    const collapse = () => { if (!panel?.hasAttribute('open')) close() }
    panel?.addEventListener('toggle',collapse)
    document.addEventListener('visibilitychange',hide)
    window.addEventListener('offline',close)
    window.addEventListener('pagehide',close)
    return () => {
      panel?.removeEventListener('toggle',collapse)
      document.removeEventListener('visibilitychange',hide)
      window.removeEventListener('offline',close)
      window.removeEventListener('pagehide',close)
    }
  },[owner,company,list])
  const rows = view.rows.filter(row => row.values && !row.origin).reverse()
  if ((!rows.length && !list) || !view.columns.length) return null
  const differences = pair.length ? compareRecords(view, pair[0], pair[1]) : null
  const label = (row: typeof rows[number]) => {
    const lead = view.columns.find(f => row.values && Object.hasOwn(row.values, f.key))
    const summary = lead ? formatField(row.values?.[lead.key]) : ''
    return row.id.slice(-6) + ' · ' + Array.from(summary).slice(0,42).join('')
  }
  return <div className="desk-records" ref={tools}>
    <div className="desk-record-tools">
    <button type="button" aria-expanded={!!pair.length} disabled={rows.length<2 && !pair.length}
      onClick={() => {
        if (pair.length) setPair([])
        else {
          open('')
          setInitialGroup(undefined)
          const focus = rows.find(r=>r.id===initial) ?? rows[0]
          setPair([rows.find(r=>r.id!==focus.id)?.id ?? '', focus.id])
        }
      }}>
      <GitCompareArrows size={16}/>{t.deskCompareRows}
      {pair.length ? <X size={15}/> : <ChevronDown size={15}/>}
    </button>
    {owner && <button type="button" disabled={refreshing} aria-expanded={!!list} onClick={()=>{setPair([]);setInitialGroup(undefined);open(list?'':owner)}}>
      <ListChecks size={16}/>{t.deskCompareLists}{list ? <X size={15}/> : <ChevronDown size={15}/>}
    </button>}
    </div>
    {list && (company===undefined || owner===list) && <div hidden={refreshing || owner!==list}>
      <ListComparison view={view} t={t} owner={list} revision={revision} locate={locate} label={label}
        contexts={contexts} openSource={openSource} requested={initialGroup} listReceipt={listReceipt} data={data}/>
    </div>}
    {pair.length > 0 && <section className="desk-compare-rows">
      <div className="desk-row-picks">
        {pair.map((id,i)=><div key={i}>
          <span>{i ? t.deskSecondRow : t.deskFirstRow}
            {differences && <button type="button" onClick={()=>locate(id)}>{t.deskSource}<ArrowUpRight size={14}/></button>}
          </span>
          <select aria-label={i ? t.deskSecondRow : t.deskFirstRow} value={id}
            onChange={e=>setPair(pair.map((s,j)=>i===j?e.target.value:s))}>
            {!rows.some(r=>r.id===id) && <option value={id}>—</option>}
            {rows.map(r=><option key={r.id} value={r.id} disabled={r.id===pair[1-i]}>{label(r)}</option>)}
          </select>
        </div>)}
      </div>
      {!differences ? <p role="status">{t.studioMissingRecord}</p> :
        <FieldComparison differences={differences} t={t} labels={[t.deskFirstRow,t.deskSecondRow]}/>}
    </section>}
  </div>
}

function displayValue(view: StudioView,field: Field,value: unknown) {
  return (typeof value==='string' && view.captions?.options.get(field.key)?.get(value)) || formatField(value)
}

function RecordFilters({view,t,filter,result,set,active}:{
  view:StudioView; t:Labels; filter:RecordFilter; result:ReturnType<typeof filterRecords>
  set:(filter:RecordFilter)=>void; active:boolean
}) {
  const clocks=view.columns.filter(f=>f.fieldType.kind==='dateTime')
  const texts=view.columns.filter(f=>f.fieldType.kind==='text')
  const choices=view.columns.filter(f=>f.fieldType.kind==='choice')
  const dimension=choices.find(f=>f.key===filter.by)
  const options=(fields:Field[])=>fields.map(f=><option key={f.key} value={f.key}>{f.label}</option>)
  const total=result ? [...result.counts.values()].reduce((a,b)=>a+b,0) : 0
  const bars=dimension?.fieldType.kind==='choice' && result
    ? [...dimension.fieldType.options,null].filter(k=>result.counts.has(k) || filter.value===k) : []
  return <section className="desk-find" aria-label={t.findTitle}>
    <div className="desk-find-top">
      <span><Search size={16}/>{t.findTitle}</span>
      <strong role="status">{result ? result.rows.length+' / '+view.rows.length : '—'}</strong>
      <button type="button" disabled={!active} onClick={()=>set({})}><Undo2 size={14}/>{t.findReset}</button>
    </div>
    <div className="desk-find-tools">
      <input type="search" value={filter.text ?? ''} aria-label={t.findText} placeholder={t.findText}
        onChange={e=>set({...filter,text:e.target.value})}/>
      <select aria-label={t.findColumn} value={filter.field ?? ''} onChange={e=>set({...filter,field:e.target.value})}>
        <option value="">{t.findAll}</option>{options(view.columns)}
      </select>
      {!!choices.length && <label><ChartBar size={16}/>
        <select aria-label={t.findBy} value={filter.by ?? ''} onChange={e=>set({...filter,by:e.target.value,value:undefined})}>
          <option value="">{t.findBy}</option>{options(choices)}
        </select>
      </label>}
    </div>
    {!!texts.length && <div className="desk-find-unique">
      <select aria-label={t.findDistinct} value={filter.distinct ?? ''} onChange={e=>set({...filter,distinct:e.target.value})}>
        <option value="">{t.findDistinct}</option>{options(texts)}
      </select>
      {result && filter.distinct && <span role="status">
        <b>{t.findUnique} {result.distinct}</b> · {t.findRepeat} {result.rows.length-result.distinct-result.missing} · {t.deskMissingValue} {result.missing}
      </span>}
    </div>}
    {!!clocks.length && <details className="desk-find-period">
      <summary>{t.findPeriod}{filter.from || filter.until ? ' · '+(filter.from || '…')+' → '+(filter.until || '…') : ''}</summary>
      <div>
        <label>{t.findClock}<select value={filter.at || clocks[0].key}
          onChange={e=>set({...filter,at:e.target.value})}>{options(clocks)}</select></label>
        <label>{t.findStart}<input type="date" value={filter.from ?? ''}
          onChange={e=>set({...filter,at:filter.at||clocks[0].key,from:e.target.value})}/></label>
        <label>{t.findEnd}<input type="date" value={filter.until ?? ''}
          onChange={e=>set({...filter,at:filter.at||clocks[0].key,until:e.target.value})}/></label>
      </div>
    </details>}
    {result && dimension && !!bars.length && <div className="desk-find-bars" role="group" aria-label={dimension.label}>
      {bars.map(k=>{
        const n=result.counts.get(k) ?? 0
        return <button type="button" key={JSON.stringify(k)} aria-pressed={filter.value===k}
          onClick={()=>set({...filter,value:filter.value===k?undefined:k})}>
          <span>{k===null?t.deskMissingValue:displayValue(view,dimension,k)}</span><b>{n}</b>
          <i><i style={{width:(total?100*n/total:0)+'%'}}/></i>
        </button>
      })}
    </div>}
    {!result ? <p role="alert">{t.findInvalid}</p> : <>
      {result.undated>0 && <small>{t.findUndated} · {result.undated}</small>}
      {!result.rows.length && <p role="status">{t.deskNoMatches}</p>}
      {active && <small>{t.findScope}</small>}
    </>}
  </section>
}

function RecordRates({view,values,t}:{view:StudioView;values:Record<string,unknown>;t:Labels}) {
  const errors={missing:t.deskMissingValue,zero:t.recordZeroBase,invalid:t.recordInvalidCount}
  return <dl className="desk-rates">{view.rates?.map(rate=>{
    const {label,numerator,denominator,scale}=rate
    const result=displayRate(rate,values)
    return <div key={label}>
      <dt>{label}</dt>
      <dd>{'error' in result ? <span>{errors[result.error]}</span> : <strong>{result.value}</strong>}
        <small>{numerator.label} {formatField(values[numerator.key])} ÷ {denominator.label} {formatField(values[denominator.key])} × {scale}</small>
      </dd>
    </div>
  })}</dl>
}

type RecordSummaryProps={view:StudioView; t:Labels; locate:(id:string)=>void}

type PairReport=NonNullable<ReturnType<typeof pairedResults>>
function PairSummary({result,view,t,at}:{result:PairReport; view:StudioView; t:Labels; at:number}) {
  const {spec:s,lines,groups}=result
  const used=lines.filter(l=>!l.reason).length
  const levels=view.matrix!.levels
  const scope=[...s.where].map(([key,allowed])=>{
    const f=s.source.columns.find(f=>f.key===key)!
    return f.label+' · '+allowed.map(v=>displayValue(s.source,f,v)).join(' / ')
  })
  const veto=[...s.exclude].map(([key,options])=>{
    const f=s.source.columns.find(f=>f.key===key)!
    return options.map(v=>displayValue(s.source,f,v)).join(' / ')
  })
  return <div className="desk-pairs">
    <div className="desk-pair-heading">
      <strong><GitCompareArrows size={18}/>{s.value.label}{s.denominator && ' ÷ '+s.denominator.label}</strong>
      <label><meter min={0} max={Math.max(1,lines.length)} value={used}/>{t.pairIncluded} {used} / {lines.length}</label>
    </div>
    <small><Timer size={14}/> {s.age%60===0?s.age/60+' h':s.age+' min'} ± {s.tolerance} min
      <i/> {t.pairInterval} {s.days} {t.pairDays} <i/> {t.pairMinimum} {s.min}</small>
    {!used && <p><CircleDashed size={16}/>{t.pairEmpty}</p>}
    {groups.map(g=><div className="desk-pair-batch" key={JSON.stringify([g.group,g.stratum])}>
      <div><strong>{g.group} · {displayValue(view,s.stratum,g.stratum)}</strong>
        {g.needed ? <b>{t.pairNeed} {g.needed}</b> : <b>{g.candidate===null ? t.pairUnsure : t.pairRepeat+' '+levels[g.candidate]}</b>}
      </div>
      <div className="desk-pair-bar" aria-hidden="true">
        {[g.wins[0],g.ties,g.wins[1]].map((n,i)=><i key={i} style={{flex:n}}/>)}
      </div>
      <div>{levels[0]} · {t.pairWins} {g.wins[0]}<span>{t.pairTies} {g.ties}</span>{levels[1]} · {t.pairWins} {g.wins[1]}</div>
      <div>{t.pairMedians} {g.median.join(' / ')}<span>{t.pairGap} {g.gap}%</span>
        <span>{t.pairSign} {g.p===null?'—':g.p==='0.00000'?'p < 0.00001':'p = '+g.p}</span></div>
    </div>)}
    <details>
      <summary>{t.pairRules} · v{view.version}</summary>
      <p>{displayValue(s.source,s.unit,s.unitValue)} · {scope.join(' · ')} · {s.states.map(k=>s.source.captions?.states.get(k)??k).join(' / ')}</p>
      {veto.length>0 && <p>{t.pairVeto} · {veto.join(' / ')}</p>}
      <p>{t.pairHeld} · {[s.stratum.label,...s.match.map(k=>view.columns.find(f=>f.key===k)!.label)].join(' · ')}</p>
      <p>{t.pairClock} ± {s.startTolerance} min · UTC {s.offset>=0?'+':''}{s.offset/60} h · |{t.pairGap}| ≥ {s.lift/100}% · p ≤ {s.alpha/10000}</p>
      <p>{t.pairExplanation}</p>
      <small>{t.pairAsOf} <time>{new Date(at).toISOString()}</time></small>
    </details>
  </div>
}

function RecordMatrix({view,t,locate,records,open}:RecordSummaryProps & {
  records:ReturnType<typeof studioRecords>; open:(view:StudioView,id:string)=>void
}) {
  const spec=view.matrix
  const analysis=useMemo(()=>{
    if (view.matrix?.pairs===undefined) return
    const at=Date.now()
    const result=pairedResults(view,records,at)
    return result && studioLayout(result.spec.source)!==null ? {result,at} : null
  },[records,view])
  if (!spec || !view.rows.length) return null
  const readings=view.rows.flatMap(r=>r.values && !r.origin ? [{id:r.id,state:r.state,values:r.values}] : [])
  const grid=readings.length===view.rows.length && matrixRows(spec,readings)
  if (!grid) return null
  const matches=grid.lines.flatMap(line=>line.cells.filter(cell=>cell!=null))
  return <section className="desk-matrix" aria-label={spec.label}>
    <h3><Network size={17}/>{spec.label}</h3>
    <small>{spec.row.label} · {grid.lines.length}　{t.workRecord} · {matches.length}
      {spec.observed && <>　{spec.observed.label} · {matches.filter(c=>c.observed).length}</>}
      {!!grid.outside && <>　{t.totalOutside} · {grid.outside}</>}
      {!!grid.unmatched && <>　{t.matrixUnmatched} · {grid.unmatched}</>}
    </small>
    {analysis===null ? <p role="status">{t.pairInvalid}</p> : analysis &&
      <PairSummary result={analysis.result} view={view} t={t} at={analysis.at}/>}
    {grid.lines.map(({group,name,cells},i)=>{
      const pair=analysis?.result.lines[i]
      return <div className="desk-matrix-line" key={JSON.stringify([group,name])}>
      <div><small>{group}</small><b>{name}</b>
        {pair && (pair.reason ? <small className="desk-pair-reason"><CircleDashed size={13}/> {pair.evidence[0].reason===pair.evidence[1].reason?t['pairSkip_'+pair.reason]:t.pairExcluded}</small> :
          <strong>{pair.gap}%</strong>)}
      </div>
      <div>{cells.map((cell,index)=>{
        const level=spec.levels[index]
        if (!cell) return <span key={level}>{level} · {cell===null?t.matrixConflict:t.deskMissingValue}</span>
        const e=pair?.evidence[index]
        const delta=e?.at!==undefined && e.target!==undefined ? (e.at-e.target)/1000 : null
        return <div key={level} className="desk-pair-side">
        <button type="button" onClick={()=>locate(cell.id)}>
          <b>{level}<ArrowUpRight size={14}/></b>
          <time dateTime={cell.at}>{cell.at.replace('T',' ').replace(/:00(?=Z|[+-])/,'')}</time>
          <small>{view.captions?.states.get(cell.state) ?? cell.state}
            {spec.observed && <> · {spec.observed.label} {cell.observed ?? '—'}</>}
          </small>
          {cell.note && <em>{cell.note}</em>}
        </button>
        {e?.target!==undefined && <small>{t.pairTarget} <time>{new Date(e.target).toISOString()}</time></small>}
        {e?.at!==undefined && delta!==null && <small>{t.pairActual} <time>{new Date(e.at).toISOString()}</time>
          {' ('+(delta>0?'+':'')+(delta%60===0?delta/60+' min':delta+' s')+')'}</small>}
        {pair && e?.reason && e.reason!==pair.evidence[1-index].reason && <small>{t['pairSkip_'+e.reason]}</small>}
        {e?.id && analysis && <button type="button" className="desk-pair-ref"
          onClick={()=>open(analysis.result.spec.source,e.id!)}>
          {e.score===undefined?t.workRecord:analysis.result.spec.value.label+' · '+e.score} · {e.id.slice(-6)}<ArrowUpRight size={12}/>
        </button>}
        </div>
      })}</div>
    </div>})}
  </section>
}

function ObservationWindows({view,t,locate}:RecordSummaryProps) {
  const s=view.windows!
  const report=useMemo(()=>eventWindows(s,view.rows.map(r=>({id:r.id,state:r.state,values:r.values!})),Date.now()),[s,view])
  if (!report) return <p role="status">{t.windowInvalid}</p>
  const time=(value:number)=>new Date(value+s.offsetMinutes*60000).toISOString().slice(0,19).replace('T',' ')
  const link=(id:string,label:string)=><button type="button" onClick={()=>locate(id)}>
    {label} · {id.slice(-6)}<ArrowUpRight size={13}/>
  </button>
  return <section className="desk-total desk-windows" aria-label={s.label}>
    <h3><Clock3 size={17}/>{s.label}</h3>
    <small>{s.batchValue} · UTC{s.offsetMinutes>=0?'+':''}{s.offsetMinutes/60} · {t.windowLimit}</small>
    <div className="desk-periods">{report.windows.map((w,i)=><div key={i} className={'is-'+w.phase}>
      <strong>{w.label}</strong>
      <b>{w.count??'—'} <small>{t['window_'+w.phase]}</small></b>
      {w.start===undefined || w.end===undefined?<small>{s.at.label} · —</small>:<>
        <time>{time(w.start)}</time><time>→ {time(w.end)}</time>
      </>}
      {[...w.counts].map(([k,n])=><small key={k}>{displayValue(view,s.action,k)} · {n}</small>)}
      {s.intersection && <small>{t.windowShared} · {w.shared??'—'}</small>}
    </div>)}</div>
    <details>
      <summary>{t.windowAudit} · v{view.version}</summary>
      <small>{t.windowBefore} {s.beforeMinutes/60} h · {t.windowAfter} {s.afterMinutes/60} h · {displayValue(view,s.unit,s.unitValue)}</small>
      {s.intersection && <p>{t.windowShared} · {s.intersection.map(k=>displayValue(view,s.action,k)).join(' ∩ ')} · {s.targets[0].label}</p>}
      <div className="desk-period-links">
        {report.anchor && link(report.anchor,t.windowOrigin)}
        {report.sync && report.readAt!==undefined && link(report.sync,t.windowSync+' '+time(report.readAt))}
      </div>
      {report.windows.map((w,i)=>!w.actions.length?null:<details key={i}>
        <summary>{w.label} · {w.actions.length}</summary>
        {w.actions.map(a=><div key={a.id} className="desk-period-item">
          <div className="desk-period-links">
            {link(a.id,a.valid?displayValue(view,s.action,a.action):t.windowInvalid)}
            <time>{time(a.at)}</time>
          </div>
          {a.comparisons.map(c=><div key={c.target}>
            <b>{c.target} · {t['window_'+c.phase]}</b>
            <small> · {c.closed?t.windowClosed:t.windowDeadline} {time(c.deadline)}</small>
            <div className="desk-period-links">
              {c.before && link(c.before,t.windowBefore)}
              {c.after && link(c.after,t.windowAfter)}
            </div>
            <div className="desk-period-deltas">{c.delta.map((delta,j)=>
              <span key={j}>{s.metrics[j].label} <strong>{delta===null?'—':(+delta>0?'+':'')+delta}</strong></span>)}</div>
            {!!c.otherCount && <details><summary>{t.windowOverlap} · {c.otherCount}</summary>
              <div className="desk-period-links">{c.overlap.map(id=><div key={id}>{link(id,t.workRecord)}</div>)}</div>
              {c.otherCount>c.overlap.length && <small>{t.windowTruncated}</small>}
            </details>}
          </div>)}
        </div>)}
      </details>)}
    </details>
  </section>
}

function LatestRates({view,t,locate}:RecordSummaryProps) {
  const [metric,setMetric]=useState('')
  const [days,setDays]=useState('')
  const [comparison,setComparison]=useState('')
  const spec=view.latest
  if (!spec || !view.rates || !view.rows.length) return null
  const readings=view.rows.flatMap(r=>r.values && !r.origin ? [{id:r.id,state:r.state,values:r.values}] : [])
  if (readings.length!==view.rows.length) return null
  const results=latestRates(spec,view.rates,readings)
  if (!results) return null
  const labels={used:t.totalUsed,ambiguous:t.totalUnclear,excluded:t.totalOutside,older:t.totalOlder,
    zero:t.recordZeroBase,missing:t.deskMissingValue,invalid:t.recordInvalidCount}
  const filters=[...spec.where].map(([k,values])=>{
    const field=view.columns.find(f=>f.key===k)!
    return field.label+' · '+values.map(v=>displayValue(view,field,v)).join(' / ')
  })
  const history=spec.history
  const measure=history?.metrics.find(m=>m.key===metric) ?? history?.metrics[0]
  const validDays=!days || /^[1-9]\d{0,5}$/.test(days)
  const unit=history?.unit ?? history?.choices.find(f=>f.key===comparison)
  const report=recentRecords(spec,readings,measure && validDays ?
    {metric:measure.key,days:days ? Number(days) : undefined} : undefined,comparison)
  const chart=report?.chart
  const time=(stamp:number)=>new Date(stamp+(history?.offsetMinutes ?? 0)*60000).toISOString().slice(0,19).replace('T',' ')
  return <><section className="desk-total" aria-label={spec.label}>
    <h3><Layers3 size={16}/>{spec.label}</h3>
    <small>{spec.by.label} · {t.totalLatest} {spec.at.label}</small>
    <dl className="desk-rates">{results.map(({rate,value,used,a,b})=>
      <div key={rate.label}>
        <dt>{rate.label}</dt>
        <dd>{value===null ? <span>{t.deskMissingValue}</span> :
          <><strong>{value}</strong><small>{rate.numerator.label} {a} ÷ {rate.denominator.label} {b} × {rate.scale}</small></>}
          <div className="desk-coverage"><meter min={0} max={readings.length} value={used} aria-label={t.totalUsed}/>
            {t.totalUsed} {used} / {readings.length}</div>
        </dd>
      </div>
    )}</dl>
    <details>
      <summary>{t.totalEvidence}</summary>
      <small>{[...filters,spec.states.map(s=>view.captions?.states.get(s) ?? s).join(' / ')].join(' · ')}</small>
      {readings.map(row=><div key={row.id} className="desk-total-row">
        <button type="button" onClick={()=>locate(row.id)}>
          {formatField(row.values[spec.by.key])} · {row.id.slice(-6)} <ArrowUpRight size={14}/>
        </button>
        <time>{formatField(row.values[spec.at.key])}</time>
        {results.map(({rate,reasons})=><span key={rate.label}>{rate.label} · {labels[reasons.get(row.id)!]}</span>)}
      </div>)}
    </details>
  </section>
  {history && report && <section className="desk-total desk-recent" aria-label={history.label}>
    <h3><HistoryIcon size={16}/>{history.label}</h3>
    <small>{history.include.map(k=>displayValue(view,history.category,k)).join(' / ')} · {history.created.label} ↓
      {' · UTC'}{history.offsetMinutes>=0?'+':''}{history.offsetMinutes/60} · {t.recentLimit} {history.limit}</small>
    <div className="desk-coverage">
      <span>{t.recentShown} {report.entries.length}</span>
      {!!report.extra && <span>{t.recentMore} {report.extra}</span>}
      {!!report.outside && <span>{t.totalOutside} {report.outside}</span>}
      {!!report.unidentified && <span>{t.matrixUnmatched} {report.unidentified}</span>}
    </div>
    {measure && report.entries.length>0 && <div className="desk-ranking">
      <div className="desk-rank-tools">
        <label>{t.recentMetric}
          <select value={measure.key} onChange={e=>setMetric(e.target.value)}>
            {history.metrics.map(m=><option key={m.key} value={m.key}>{m.label}</option>)}
          </select>
        </label>
        <label>{t.recentDays}
          <input inputMode="numeric" maxLength={6} placeholder={t.recentAllDays} value={days}
            aria-invalid={!validDays} onChange={e=>setDays(e.target.value)}/>
        </label>
      </div>
      {!validDays && <p role="status">{t.recentInvalidDays}</p>}
      {chart && <>
        <div className="desk-rank-time" role="status">
          {chart.start!==null && <span>{time(chart.start)} – </span>}
          {t.recentAsOf} {time(chart.end)} · {t.recentCandidates} {chart.size}
          {!!chart.missing && <> · {t.recentMissing} {chart.missing}</>}
          {!!chart.omitted && <> · {t.recentOmitted} {chart.omitted}</>}
          {!!report.unresolved && <> · {t.recentUnclear} {report.unresolved}</>}
        </div>
        {chart.newest.length>0 && <div className="desk-rank-new">
          <Clock3 size={15}/><b>{t.recentNewest}{chart.newestCount>1 && ' × '+chart.newestCount}</b>
          {chart.newest.map(row=><button type="button" key={row.id} onClick={()=>locate(row.id)} title={row.key}>
            <span dir="auto">{row.body}</span><ArrowUpRight size={14}/>
          </button>)}
        </div>}
        <div className="desk-bars" role="group" aria-label={measure.label}>
          {!chart.bars.length && <small>{t.recentNoMetrics}</small>}
          {chart.bars.map(row=>
            <button type="button" key={row.id} title={row.key+' · '+row.body} data-peak={row.peak}
              onClick={()=>locate(row.id)}>
              <time dateTime={new Date(row.created).toISOString()}>{time(row.created).slice(0,10)}</time>
              <span dir="auto">{row.body}</span>
              <i aria-hidden="true"><i style={{width:row.share+'%'}}/></i>
              <strong>{row.value}</strong>
              {row.peak && <em>{chart.ties===1?t.recentTop:t.recentTie+' × '+chart.ties}</em>}
            </button>)}
        </div>
      </>}
    </div>}
    {!!report.unresolved && <details className="desk-recent-gaps">
      <summary>{t.recentUnclear} · {report.unresolved}</summary>
      {report.gaps.map(({key,id,fields})=><div className="desk-total-row" key={key}>
        {id ? <button type="button" onClick={()=>locate(id)}>{key}<ArrowUpRight size={14}/></button> : <span>{key}</span>}
        <span>{fields.length ? fields.map(k=>view.columns.find(c=>c.key===k)?.label).join(' · ') : t.recordState}</span>
      </div>)}
    </details>}
    {history.choices.length>0 && report.entries.some(r=>r.samples>1) && <div className="desk-read-pair">
      <div className="desk-rank-tools">
        <b><GitCompareArrows size={16}/>{t.readPair}</b>
        {history.unit ? <span>{t.readUnit} · {history.unit.label}</span> :
          <label>{t.readUnit}<select value={comparison} onChange={e=>setComparison(e.target.value)}>
            <option value="">{t.readChoose}</option>
            {history.choices.map(f=><option key={f.key} value={f.key}>{f.label}</option>)}
          </select></label>}
      </div>
      {unit && <small role="status">{!history.unit && t.readTrial+' · '}{t.readComparable} {report.entries.filter(r=>r.comparison).length}
        {' · '}{t.readGap} {report.entries.filter(r=>r.comparison===null).length} · {t.readScope}</small>}
    </div>}
    {report.entries.map(row=><div className="desk-recent-row" key={row.id}>
      <div>
        <button type="button" onClick={()=>locate(row.id)}>{row.key}<ArrowUpRight size={14}/></button>
        <small>{displayValue(view,history.category,row.category)} · <time dateTime={new Date(row.created).toISOString()}>{time(row.created)}</time></small>
        <p dir="auto">{row.body}</p>
        <small>{t.recentSamples} {row.samples} · {spec.at.label} <time dateTime={new Date(row.at).toISOString()}>{time(row.at)}</time></small>
        {unit && row.comparison && <button type="button" className="desk-read-prior" onClick={()=>locate(row.comparison!.id)}>
          <HistoryIcon size={14}/>{t.readPrior} · <time dateTime={new Date(row.comparison.at).toISOString()}>{time(row.comparison.at)}</time>
          {displayValue(view,unit,row.comparison.unit)}<ArrowUpRight size={14}/>
        </button>}
        {row.gap && <div className="desk-read-gap">
          {row.gap.id && row.gap.at!==undefined && <button type="button" className="desk-read-prior" onClick={()=>locate(row.gap!.id!)}>
            <HistoryIcon size={14}/>{t.readPrior} · <time dateTime={new Date(row.gap.at).toISOString()}>{time(row.gap.at)}</time>
            <ArrowUpRight size={14}/>
          </button>}
          <small>{t.readBlocked} · {[...(row.gap.state?[t.recordState]:[]),
            ...row.gap.fields.map(key=>view.columns.find(f=>f.key===key)?.label)].join(' / ')}</small>
        </div>}
      </div>
      <dl>{history.metrics.map((field,i)=>{
        const delta=row.comparison?.delta[i]
        return <div key={field.key}><dt>{field.label}</dt>
          <dd>{row.counts[i] ?? '—'}
            {row.comparison && <small>
              {t.readPrior} {row.comparison.counts[i] ?? '—'}
              <b data-trend={delta==null || delta==='0' ? 'flat' : delta.startsWith('-')?'down':'up'}>
                {t.readChange} {delta==null?'—':(delta==='0'||delta.startsWith('-')?'':'+')+delta}
              </b>
            </small>}
          </dd></div>
      })}</dl>
    </div>)}
  </section>}
  </>
}

function RecordTimeline({view, values, fieldLink, t}: {
  view: StudioView; values:Record<string,unknown>; fieldLink:(field:Field)=>React.ReactNode; t:Labels
}) {
  const [now, setNow]=useState(Date.now)
  const points=timelinePoints(view.timeline!,values,now)
  const next=points.find(p=>p.phase==='next')?.time
  useEffect(()=>{
    const update=()=>setNow(Date.now())
    const timer=next==null ? undefined : window.setTimeout(update, Math.min(2147483647,Math.max(0,next-Date.now())))
    document.addEventListener('visibilitychange',update)
    return ()=>{window.clearTimeout(timer);document.removeEventListener('visibilitychange',update)}
  },[next,now])
  return <ol className="desk-timeline" aria-label={t.recordTimeline}>
    {points.map(({at,item,note,phase,time})=>{
      const raw=formatField(values[at.key])
      return <li key={at.key} data-phase={phase}>
        <div><b>{at.label}</b>
          {phase==='next' && <strong><Clock3 size={13}/>{t.recordNextTime}</strong>}
          {phase==='past' && <span>{t.recordTimePassed}</span>}
        </div>
        {time===null ? <span>{raw}</span> :
          <time dateTime={raw} title={raw}>{raw.slice(11,19).replace(/:00$/, '')}<small>{raw.slice(0,10)} · {/z$/i.test(raw)?'UTC':raw.slice(-6)}</small></time>}
        {item && <div><span>{item.label} · </span>{fieldLink(item) ?? displayValue(view,item,values[item.key])}</div>}
        {note && <p><span>{note.label} · </span>{displayValue(view,note,values[note.key])}</p>}
      </li>
    })}
  </ol>
}

function Values({view, values, layout = studioLayout(view), fieldLink}: {
  view: StudioView; values: Record<string, unknown>; layout?: ReturnType<typeof studioLayout>
  fieldLink?: (field:Field)=>React.ReactNode
}) {
  const slots = layout?.slots ?? view.columns.map(field => ({kind:'Paragraph', field}))
  if (layout?.kind === 'Table') return <div className="bp-scroller" role="region" tabIndex={0} aria-label={view.object.label}>
    <table><thead><tr>{slots.map(({field}) => <th scope="col" key={field.key}>{field.label}</th>)}</tr></thead>
      <tbody><tr>{slots.map(({field}) => <td key={field.key}>{displayValue(view,field,values[field.key])}</td>)}</tr></tbody></table>
  </div>
  return <dl className="bp-slots">{slots.map(({kind, field}) =>
    <div className={'bp-slot-' + kind} key={field.key}>
      <dt>{field.label}</dt><dd>{fieldLink?.(field) ?? displayValue(view,field,values[field.key])}</dd>
    </div>)}</dl>
}

export function History({rows, view, t, chartCopy}: HistoryProps) {
  const panel = useRef<HTMLDivElement>(null)
  const [compare, setCompare] = useState(false)
  const [review, setReview] = useState('')
  const earlier = rows.slice(0, -1)
  const prior = earlier.find(r => r.review === review) ?? earlier.at(-1)
  const latest = rows.at(-1)
  const comparing = compare && prior && latest
  const title = (row: HistoryProps['rows'][number]) =>
    '#' + row.fence + ' · ' + (row.verdict === 'approve' ? chartCopy.dispatchApproved : chartCopy.dispatchReturned)
  const [preference, setPreference] = useState<boolean>()
  const [narrow, setNarrow] = useState(false)
  const layout = studioLayout(view)
  const table = layout?.kind === 'Table'
  const columns = view.columns.length
  useEffect(() => {
    if (!panel.current || !table || preference != null) return
    const observer = new ResizeObserver(([entry]) => setNarrow(entry.contentRect.width < columns * 200))
    observer.observe(panel.current)
    return () => observer.disconnect()
  }, [table, columns, preference])
  const reading = table && (preference ?? narrow)
  return <div className="bp-history" ref={panel}>
    {table && !comparing && <button type="button" aria-pressed={reading} onClick={()=>setPreference(!reading)}>
      {reading ? <LayoutDashboard size={14}/> : <FileText size={14}/>}{reading ? t.deskTable : t.deskReading}</button>}
    {prior && latest && <button type="button" className="desk-version-diff" aria-expanded={compare} onClick={()=>setCompare(!compare)}>
      <GitCompareArrows size={15}/>{t.deskCompare}{compare ? <X size={14}/> : <ChevronDown size={14}/>}
    </button>}
    {comparing ? <div className="desk-records">
      {prior.feedback && <div className="bp-review-note"><strong><ClipboardCheck size={15}/>{t.studioFeedback} · #{prior.fence}</strong>{prior.feedback}</div>}
      <section className="desk-compare-rows">
        <div className="desk-row-picks">
          {earlier.length > 1 ? <select aria-label={t.deskCompare} value={prior.review} onChange={e=>setReview(e.target.value)}>
            {earlier.map(row=><option value={row.review} key={row.review}>{title(row)}</option>)}
          </select> : <span><Undo2 size={15}/>{title(prior)}</span>}
          <span><CircleCheck size={15}/>{title(latest)}</span>
        </div>
        <FieldComparison differences={compareValues(view,prior.selected,latest.selected)} t={t} labels={[title(prior),title(latest)]}/>
      </section>
    </div> : rows.slice().reverse().map(row => <details key={row.review} open={row.verdict === 'approve'}>
      <summary>{title(row)}</summary>
      <Values view={view} values={row.selected} layout={reading ? null : layout}/>
      {row.feedback && <div className="bp-review-note"><strong><ClipboardCheck size={15}/>{t.studioFeedback}</strong>{row.feedback}</div>}
      <p><strong>{chartCopy.dispatchSubmissionUsage}</strong> · {chartCopy.dispatchTokens} · {submissionTokens(row, chartCopy)}</p>
      <p>{chartCopy.dispatchCostSource} · {submissionCost(row, chartCopy)}</p>
      <small>{row.review}</small>
    </details>)}
  </div>
}

function DeliveryPanel({company, ticket, run, view, t, chartCopy, accessFailed}: Omit<HistoryProps,'rows'> & {
  company: CompanyDetail; ticket: Ticket; run: FlowRun; accessFailed?: (error: unknown) => void
}) {
  const [state, setState] = useState<HistoryProps['rows'] | 'loading' | 'delivery_busy' | 'delivery_unavailable' | 'dispatch_unconfirmed'>()
  const active = useRef<AbortController | null>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    const close = () => { active.current?.abort(); active.current = null; setState(undefined) }
    const panel = trigger.current?.closest('details')
    const collapse = () => { if (!panel?.open) close() }
    const hide = () => { if (document.hidden) close() }
    panel?.addEventListener('toggle', collapse)
    document.addEventListener('visibilitychange', hide)
    window.addEventListener('pagehide', close)
    window.addEventListener('offline', close)
    return () => {
      active.current?.abort()
      panel?.removeEventListener('toggle', collapse)
      document.removeEventListener('visibilitychange', hide)
      window.removeEventListener('pagehide', close)
      window.removeEventListener('offline', close)
    }
  }, [])
  async function show() {
    if (active.current || Array.isArray(state)) {
      active.current?.abort()
      active.current = null
      setState(undefined)
      return
    }
    const control = new AbortController()
    active.current = control
    setState('loading')
    try {
      const delivery = await readDelivery(company, ticket, control.signal)
      if (!control.signal.aborted) setState(projectDelivery(run, view, delivery))
    } catch (error) {
      if (!control.signal.aborted) {
        setState(error instanceof CompanyError && error.status === 429 ? 'delivery_busy' :
          error instanceof CompanyError && error.status === 503 ? 'delivery_unavailable' : 'dispatch_unconfirmed')
        accessFailed?.(error)
      }
    } finally { if (active.current === control) active.current = null }
  }
  return <>
    <button ref={trigger} type="button" aria-expanded={Array.isArray(state)} onClick={() => void show()}>
      {state === 'loading' ? chartCopy.dispatchCancelRead : Array.isArray(state) ? chartCopy.dispatchHide : t.studioRead}
    </button>
    {typeof state === 'string' && state !== 'loading' && <p role="alert">{chartCopy[state]}</p>}
    {Array.isArray(state) && <History rows={state} view={view} t={t} chartCopy={chartCopy}/>}
  </>
}

type WorkFilter = 'all' | 'active' | 'completed' | 'closed'

function workState(run: FlowRun): Exclude<WorkFilter,'all'> {
  return run.result == null ? 'active' : approvedWork(run) ? 'completed' : 'closed'
}

// Anchor to the latest recorded start, never to an inferred date of publication.
function Activity({runs, t}: {runs: FlowRun[]; t: Labels}) {
  const stamps = runs.flatMap(run => run.trace?.[0]?.at == null ? [] : [run.trace[0].at])
  const bucket = 1800
  const end = (Math.floor(stamps.reduce((a,b) => Math.max(a,b), 0) / bucket) + 1) * bucket
  const bins = Array.from({length:12}, (_,i) => ({at:end - (12-i)*bucket, count:0}))
  for (const at of stamps) {
    const slot = bins[Math.floor((at - bins[0].at) / bucket)]
    if (slot) slot.count++
  }
  const peak = Math.max(1, ...bins.map(x => x.count))
  const clock = (at: number) => new Date(at*1000).toTimeString().slice(0,5)
  const day = (at: number) => new Date(at*1000).toLocaleDateString()
  const first = day(bins[0].at), last = day(end-1)
  return <div className="desk-activity">
    <header><h2>{t.deskTrend}</h2>{!!stamps.length &&
      <small>{first === last ? last : first + ' – ' + last} · {t.deskInterval}</small>}</header>
    <div className="desk-plot">
      {!stamps.length ? <span>{t.deskNoData}</span> : bins.map(({at,count}) =>
        <div key={at} title={day(at) + ' ' + clock(at) + ' – ' + clock(at+bucket) + ' · ' + count}>
          <i style={{height: (count/peak*77)+'%'}}>{count > 0 && <b>{count}</b>}</i>
          <small>{clock(at)}</small>
        </div>)}
    </div>
  </div>
}

function Portrait({label}: {label: string}) {
  const tone = Array.from(label).reduce((n,c) => (n*31 + c.codePointAt(0)!) % 5,0)
  return <span aria-hidden="true" className={'desk-face tone-' + tone}>
    {Array.from(label)[0] || '·'}</span>
}

// Only follow unique rows in the caller's published projection. A raw record
// of the same type, a shared label or a nearby timestamp cannot join two jobs.
function inputRow(run: FlowRun, views: StudioView[]) {
  const binding = run.work
  if (!binding) return
  const {request, artifact} = binding
  if (request.workflow!==run.version || (artifact && !approvedWork(run))) return
  const matches = views.filter(v => v.key === request.view && v.version === request.version)
  if (matches.length!==1) return
  const view = matches[0]
  const rows = view.rows.filter(row => row.id === request.source)
  if (rows.length!==1 || !request.fields.length || new Set(request.fields).size!==request.fields.length ||
      !request.fields.every(key=>view.columns.some(f=>f.key===key))) return
  const row = rows[0], prior = row.origin
  if (prior && (prior.author!==run.author || approvedWork(prior)?.id!==request.source ||
      prior.work?.request.version!==request.version || prior.work.request.output!==view.object.key)) return
  // A workflow may have been republished since this job. Its original version
  // belongs to the job, while the input contract belongs to the data definition.
  if (view.actions.length && !view.actions.some(({spec})=>spec.workflow===run.flow &&
      (spec.fromWorkflow ?? undefined)===prior?.flow && spec.output===request.output &&
      spec.skill===request.skill && spec.skillVersion===request.skillVersion &&
      !changedPaths(spec.fields,request.fields).length)) return
  return {view,row}
}

export function workPath(last: FlowRun, views: StudioView[], subject: string) {
  const path: FlowRun[] = []
  const seen = new Set<string>()
  let run: FlowRun | undefined = last
  while (run?.work && run.author === subject) {
    if (seen.has(run.id) || run.work.artifact?.id===run.work.request.source) return []
    seen.add(run.id)
    path.push(run)
    const parent: FlowRun | undefined = inputRow(run, views)?.row.origin
    if (!parent?.result || !parent.work?.artifact?.approval) break
    run = parent
  }
  return path.reverse()
}

type OutputItem = {
  id:string; run:FlowRun; ticket:Ticket; view:StudioView; excerpt:string; owner:string; reviewer:string
  input:NonNullable<ReturnType<typeof inputRow>>
}

// One selected document, one fresh authorization. Neither the list nor the
// page state has submission bodies, draft versions or review notes.
function OutputDocument({company, item, t, chartCopy, accessFailed, lineage, children}: {
  company:CompanyDetail; item:OutputItem; t:Labels; chartCopy:Labels
  accessFailed?:(error:unknown)=>void; lineage:React.ReactNode; children:React.ReactNode
}) {
  const {id,run,ticket,view,owner,reviewer} = item
  const [result,show] = useState<{values:Record<string,unknown>; changes:number}>()
  const [problem,fail] = useState('')
  const [request,reload] = useState(1)
  useEffect(()=>{
    if (!request) return
    show(undefined)
    const controller = new AbortController()
    const clear = ()=>{
      controller.abort()
      show(undefined)
      fail('')
      reload(0)
    }
    const hide = ()=>{if(document.hidden) clear()}
    if (document.hidden || !navigator.onLine) return clear()
    window.addEventListener('offline',clear)
    window.addEventListener('pagehide',clear)
    document.addEventListener('visibilitychange',hide)
    readDelivery(company,ticket,controller.signal).then(original=>{
      if (controller.signal.aborted) return
      const rows = projectDelivery(run,view,original)
      show({values:rows.at(-1)!.selected,changes:rows.length-1})
    }).catch(err=>{
      if (controller.signal.aborted) return
      fail(err instanceof CompanyError && err.status===429 ? 'delivery_busy' : 'delivery_unavailable')
      accessFailed?.(err)
    })
    return ()=>{
      controller.abort()
      window.removeEventListener('offline',clear)
      window.removeEventListener('pagehide',clear)
      document.removeEventListener('visibilitychange',hide)
    }
  },[company,ticket,run,view,accessFailed,request])
  const at = run.trace.at(-1)?.at
  const layout = studioLayout(view)
  const fields = layout?.slots ?? view.columns.map(field=>({kind:'',field}))
  return <article className="desk-document" data-output={id}>
    <header>
      <h2><FileText size={17}/>{view.object.label}<small>v{view.version} · #{run.work!.artifact!.fence}</small></h2>
      <span><CircleCheck size={14}/>{t.outputInternal}</span>
    </header>
    <div className="desk-signed">
      <Portrait label={owner}/>{t.deskOwner} {owner}<ArrowRight size={13}/>{t.deskReview} {reviewer}
      {at!=null && <time dateTime={new Date(at*1000).toISOString()}>{new Date(at*1000).toLocaleString()}</time>}
    </div>
    {result && lineage}
    {result ? <dl>
      {fields.map(({field,kind})=>Object.hasOwn(result.values,field.key) &&
        <div key={field.key} className={'bp-slot-'+kind}>
          <dt>{field.label}</dt><dd dir="auto">{formatField(result.values[field.key])}</dd>
        </div>)}
    </dl> : <>
      {problem && <p role="alert">{chartCopy[problem]}</p>}
      {!request || problem ?
        <button type="button" onClick={()=>{fail('');reload(n=>n+1)}}>{t.deskRead}</button> :
        <p role="status">{t.outputLoading}</p>}
    </>}
    <footer>
      {!!result?.changes && <span><Undo2 size={14}/>{t.outputReturned} × {result.changes}</span>}
      {result && <details className="desk-citation-key">
        <summary><Link2 size={14}/> {t.outputCite}</summary>
        <input aria-label={t.outputCite} readOnly value={'#output-'+id} onFocus={e=>e.currentTarget.select()}
          onClick={e=>e.currentTarget.select()}/>
      </details>}
      {children}
    </footer>
  </article>
}

// Walk the published input dependencies backwards. An ambiguous predecessor
// cannot join two steps, even if the labels or the output types happen to match.
export function businessRoutes(views: StudioView[], newest: FlowRun[], subject: string) {
  const steps = views.flatMap(view => view.actions.map(action => ({view,...action})))
  type Step = typeof steps[number]
  const parent = new Map<Step,Step>()
  for (const step of steps) {
    const candidates = steps.filter(s=>s.spec.workflow===step.spec.fromWorkflow && s.spec.output===step.view.object.key)
    if (candidates.length===1) parent.set(step,candidates[0])
  }
  function fits(step: Step, run: FlowRun) {
    const w = run.work, spec = step.spec
    return w && run.author===subject && run.flow===spec.workflow && step.workflow===run.version &&
      w.request.workflow===run.version && w.request.version===step.view.version && w.request.output===spec.output &&
      w.request.view===spec.view && w.request.skill===spec.skill && w.request.skillVersion===spec.skillVersion &&
      !changedPaths(w.request.fields,spec.fields).length &&
      (!w.artifact || !!approvedWork(run))
  }
  const upstream = new Set(parent.values())
  const linked = new Set<Step>()
  const routes: Step[][] = []
  for (const end of steps.filter(step=>!upstream.has(step))) {
    const route: Step[] = []
    let step: Step | undefined = end
    while (step && !route.includes(step)) {
      route.unshift(step)
      step=parent.get(step)
    }
    if (step) continue
    routes.push(route)
    route.forEach(s=>linked.add(s))
  }
  for (const step of steps) if (!linked.has(step)) routes.push([step])
  return routes.map(route=>{
    // Use one real chain, never one independent latest work item per column.
    let actual: FlowRun[] = []
    for (const run of newest) {
      const i = route.findIndex(step=>fits(step,run))
      if (i<0 || route[0].spec.fromWorkflow) continue
      const chain = workPath(run,views,subject)
      const source = chain.length && inputRow(chain[0],views)
      if (!source || source.row.origin || !source.row.values || chain.length!==i+1 ||
          !chain.every((r,j)=>fits(route[j],r) && steps.filter(s=>fits(s,r)).length===1 &&
            newest.filter(item=>item.id===r.id).length===1)) continue
      actual = chain
      break
    }
    return route.map((step,i)=>({...step,run:actual.at(i)}))
  })
}

type StaffDetails = { key?: KeyView; snapshot?: {backend:string;model:string} | null }
type Participants = {holder?:Staff; reviewer?:Staff}

export function workParticipants(runs:FlowRun[], staff:Staff[], queue?:Queue|null, company?:CompanyDetail|null) {
  const result = new Map<FlowRun,Participants>()
  for (const run of runs) {
    const a = run.work?.artifact
    if (!a || a.holder===a.reviewer) continue
    const ticket = studioTicket(run,queue,company)
    if (!ticket) continue
    result.set(run,{holder:staffAt(staff,ticket,a.holder),reviewer:staffAt(staff,ticket,a.reviewer)})
  }
  return result
}

export function executionFor(p: Staff, runs: FlowRun[], roster: Pick<Roster,'company'|'queue'>) {
  const e = p.execution
  if (!e || e.at>Date.now()/1000) return
  const matches = runs.filter(run=>run.work?.artifact?.run===e.run)
  if (matches.length!==1) return
  const a = matches[0].work!.artifact!
  const ticket = studioTicket(matches[0],roster.queue,roster.company)
  if (a.holder===p.agentId && a.reviewer!==a.holder && ticket?.workspaceId===p.workspaceId &&
      ticket.chartVersion===e.version) return e
}

function AccessRows({person,roster,t,detailed}: {person:Staff;roster:Roster;t:Record<string,string>;detailed:boolean}) {
  const details = roster.details.get(staffIdentity(person))
  const [clock,expire] = useState(0)
  const observed = person.readback
  const now = Date.now()/1000
  const directory = roster.directory
  const names = directory?.workspaceId===person.workspaceId ? directory.services : []
  const saved = details?.key && serviceSummary(details.key,names,now)
  const next = Math.min(...[saved?.until,observed?.until].filter((n):n is number=>!!n && n>now))
  useEffect(()=>{
    if (!Number.isFinite(next)) return
    const timer = window.setTimeout(()=>expire(Date.now()),Math.min(2147483647,Math.max(1,next*1000-Date.now()+1)))
    return ()=>window.clearTimeout(timer)
  },[next,clock])
  const services = (saved?.services ?? []).map(s=>({service:s,state:saved!.state,at:0,until:saved!.until}))
  if (observed && observed.at<=now) services.push({service:observed.service,
    state:observed.until>now ? 'observed' : 'expired',at:observed.at,until:observed.until})
  if (!detailed) return services.length ? <>{services.map(({service,state,at})=>
    <span className="staff-service staff-brief" key={service.id+'-'+at} title={t['staffStatus_'+state]}>
      <span><Blocks size={14}/>{service.label}</span>
      <small data-state={state}>
        {state==='verified' ? <CircleCheck size={13}/> : <Clock3 size={13}/>}
        {state==='observed' ? t.staffPast : state==='verified' ? t.staffBound : state==='unused' ? t.staffPending : t['staffStatus_'+state]}
        {' · '}{service.operations.map(op=>op.label).join(' / ')}
      </small>
    </span>)}</> : <span className="staff-service staff-brief">
      <span><Blocks size={14}/>{details ? t['staffStatus_'+(saved?.state ?? 'unconfirmed')] : t.loading}</span>
    </span>
  if (!services.length) return <span className="staff-service">
    <span><Blocks size={14}/>{t.staffService}</span>
    <b>{details ? t['staffStatus_'+(saved?.state ?? 'unconfirmed')] : t.loading}</b>
  </span>
  return <>{services.map(({service,state,at,until})=><span className="staff-service" key={service.id+'-'+at}>
    <span><Blocks size={14}/>{state==='verified' ? t.staffBound : t.staffService}</span>
    <b>{service.label}</b>
    <span className="staff-scopes"><KeyRound size={13}/>{t.staffScope}
      {service.operations.map(op=><em key={op.id}>{op.label}</em>)}
    </span>
    <small data-state={state} title={until ? t.staffUntil+' '+new Date(until*1000).toLocaleString() : undefined}>
      {state==='verified' ? <CircleCheck size={13}/> : <Clock3 size={13}/>}
      {t['staffStatus_'+state]}{at>0 && state==='observed' && ' · '+shortDate(at)}
    </small>
  </span>)}</>
}

function shortDate(at:number) {
  return new Date(at*1000).toLocaleString(undefined,{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit',hour12:false})
}

function DepartmentCards({roster,selected,select,t,runs,name,detailed,participants,steps}: {
  detailed:boolean
  roster:Roster;selected?:Staff;select:(p:Staff)=>void;t:Record<string,string>;runs:FlowRun[];name:(id:string)=>string
  participants: Map<FlowRun,Participants>; steps: ReturnType<typeof businessRoutes>[number]
}) {
  return <section className="staff-tree" data-mode={detailed?'detail':'simple'} aria-label={t.deskDuties}>
    <div className="staff-root">
      <Building2 size={18}/><strong>{roster.company.company.name}</strong>
      <span>{roster.groups.length} {t.staffDepts}</span>
    </div>
    <div className="staff-branches">
      {roster.groups.map((g,i)=>{
        const primary = g.staff[0].assigned
        const shared = primary && g.staff.every(p=>p.assigned?.role===primary.role && p.workspaceId===primary.workspaceId)
        const intake = (a:Assignment)=><small className="staff-intake" data-ready={a.ready}
          title={name(a.role)+' · '+(a.ready ? t.staffOnList : t.deskUnavailable)}>
          <CircleDashed size={12}/>{a.ready ? t.staffChecked : t.staffPaused}
        </small>
        const duties = shared ? steps.flatMap((s,j)=>s.workflow && s.spec.role===primary.role ? [
          <span key={j}><b>{j+1}</b>{s.spec.label}</span>] : []) : []
        return <section key={i} className="staff-unit">
        <header>
          <Network size={19}/><h2>{g.name}</h2>
          {shared ? intake(primary) : !g.staff.some(p=>p.assigned) && <small className="staff-intake">{t.staffPlan}</small>}
          <span><Users size={14}/>{g.staff.length}</span>
        </header>
        {shared && (duties.length>0 || g.name!==name(primary.role)) && <div className="staff-route staff-turns">
          {g.name!==name(primary.role) && <span><Route size={14}/>{name(primary.role)}</span>}
          {duties}
        </div>}
        {detailed && g.mission && <p>{g.mission}</p>}
        <div className="staff-people">
          {g.staff.map(p=>{
            const execution = executionFor(p,runs,roster)
            const details = roster.details.get(staffIdentity(p))
            const snapshot = details?.snapshot
            const unknown = !details ? t.loading : snapshot===null ? t.staffUnknown : t.staffPending
            const backend = execution?.backend || snapshot?.backend || (p.self ? t.staffSelf : unknown)
            const model = execution?.model || snapshot?.model || unknown
            const basis = execution ? t.staffRun+' · '+shortDate(execution.at) :
              snapshot ? t.staffSnapshot : snapshot===null ? t.staffNoRun : unknown
            const person = name(p.node)
            const turns = steps.flatMap(({run,spec},i)=>{
              const team = run && participants.get(run)
              const duty = team?.holder===p ? t.deskOwner : team?.reviewer===p ? t.deskReview : ''
              return duty ? [<span key={i} title={spec.label+' · '+duty}><b>{i+1}</b>{duty}</span>] : []
            })
            return <button key={p.node} type="button" className="staff-card" aria-pressed={p===selected}
              onClick={()=>select(p)} title={person+' · '+p.position+' · '+t.deskJobs}>
              <span className="staff-name"><Portrait label={person}/><strong>{person}</strong>
                {p.assigned?.leader && <em>{t.staffLead}</em>}<ArrowUpRight size={15}/>
              </span>
              <b className="staff-position">{p.position}</b>
              {!!steps.length && <span className="staff-turns">
                {turns.length ? turns : <small>{t.staffOther}</small>}
              </span>}
              {detailed && <span className="staff-duty">{p.duty}</span>}
              {detailed ? <span className="staff-engine">
                <span><Bot size={15}/>{t.staffBackend}<b>{backend}</b></span>
                <span><Cpu size={14}/>{t.staffModel}<b>{model}</b></span>
                <small>{basis}</small>
              </span> : <span className="staff-engine" title={basis}>
                <span><Bot size={15}/>{execution || snapshot ? backend+' · '+model :
                  (p.self ? backend+' · ' : '')+(snapshot===null ? t.staffMissing : t.staffModel+' · '+unknown)}</span>
              </span>}
              <AccessRows roster={roster} person={p} t={t} detailed={detailed}/>
              {detailed && <span className="staff-foot">
                <span>{t.deskOwner} <b>{runs.filter(r=>participants.get(r)?.holder===p).length}</b>　{t.deskReview} <b>{runs.filter(r=>participants.get(r)?.reviewer===p).length}</b></span>
                {p.assigned && <span>{t.staffOnList} · {name(p.assigned.role)}</span>}
              </span>}
              {!shared && p.assigned && intake(p.assigned)}
            </button>
          })}
        </div>
      </section>})}
    </div>
  </section>
}

type Roster = {chart:ChartView;queue?:Queue|null;company:CompanyDetail; data:Workspace
  people:Map<string,Map<string,string>>; unavailable:string[]; directory?:Directory
  groups:Group[]; details:Map<string,StaffDetails>; spaces:string[]; lookup?:Lookup}
type Lookup = {company:CompanyDetail; chart:ChartView; workspaceId:string; role:string}

function useRoster(chart: ChartView | null | undefined, company: CompanyDetail | null | undefined,
  queue: Queue | null | undefined, data: Workspace, enabled: boolean, cards:boolean, planned:string[],
  lookup?:Lookup, accessFailed?: (error:unknown)=>void) {
  const [checked, setChecked] = useState<Roster & {cards:boolean}>()
  useEffect(()=>{
    setChecked(undefined)
    if (!enabled || !chart?.active || company?.role!=='admin' || chart.subject!==company.subject ||
        (queue===undefined && data.workflows.runs.some(r=>r.author===company.subject && r.work)) ||
        chart.issuer!==company.issuer || chart.organizationId!==company.organizationId) return
    const controller = new AbortController()
    const candidates = new Map<string,Queue['tickets']>()
    const spaces = new Set<string>()
    for (const run of data.workflows.runs) {
      const ticket = studioTicket(run,queue,company)
      if (!ticket) continue
      if (ticket.workspaceId) spaces.add(ticket.workspaceId)
      if (ticket.chartVersion!==chart.version) continue
      const graph = data.workflows.versions.find(v=>v.revision===run.work?.request.workflow)?.graph
      const role = workNode(graph)?.action.role
      if (typeof role!=='string' || !chart.active.nodes.some(n=>n.id===role)) continue
      const entries = candidates.get(role) ?? []
      entries.push(ticket)
      candidates.set(role,entries)
    }
    async function read() {
      const people = new Map<string,Map<string,string>>(), unavailable: string[] = []
      const assignments = new Map<string,Map<string,Assignment>>()
      const signal = controller.signal
      let directory: Directory | undefined
      if (cards && import.meta.env.DEV && chart!.version) {
        try {
          const d = await companyCall(companyPath(company!.organizationId)+'/team/'+chart!.version,company!.subject,signal,fetch)
          if (directoryFor(d,company!,chart!.version) && (!lookup || d.workspaceId===lookup.workspaceId)) directory = d
        } catch (error) { if (!signal.aborted) accessFailed?.(error) }
      }
      // A workspace is a lookup hint only. Even before the first job, the
      // current admin must independently read the live department below.
      let suggested = directory?.workspaceId
      if (!lookup && cards && !suggested && planned.some(role=>!candidates.has(role)) && !signal.aborted) {
        try {
          const opening = await launch(company!,signal,'read')
          if (opening?.state==='ready' && opening.workspaceId) suggested = opening.workspaceId
        } catch (error) { if (!signal.aborted) accessFailed?.(error) }
      }
      if (suggested) spaces.add(suggested)
      const roles = lookup ? [lookup.role] : new Set([...candidates.keys(),...(cards ? planned : [])])
      for (const role of roles) {
        if (signal.aborted) return
        const target = rosterTarget(candidates.get(role) ?? [],suggested,lookup?.workspaceId)
        if (!target) continue
        const {workspaceId,ticket} = target
        try {
          const snapshot = await department(company!,workspaceId,role,signal)
          const members = ticket ? departmentRoster(chart!,ticket,role,snapshot) : mappedRoster(chart!,workspaceId,role,snapshot)
          if (members) {
            people.set(role,members)
            const agents = new Map<string,Assignment>()
            for (const party of snapshot.mapping!.parties) if (party.id.startsWith('agt_')) {
              agents.set(party.node,{agentId:party.id,leader:party.id===snapshot.leader!.id,
                role,relation:members.get(party.node)!,ready:snapshot.ready,
                workspaceId:snapshot.workspaceId,departmentId:snapshot.departmentId,revision:snapshot.revision})
            }
            assignments.set(role,agents)
            if (!snapshot.ready) unavailable.push(role)
          }
        } catch (error) { if (!signal.aborted) accessFailed?.(error) }
      }
      const groups = staffGroups(chart!,assignments,directory).flatMap(g=>{
        if (!lookup) return [g]
        const staff = g.staff.filter(p=>p.assigned)
        return staff.length ? [{...g,staff}] : []
      })
      const details = new Map<string,StaffDetails>()
      const publish = ()=>{ if (!signal.aborted) setChecked({company:company!,chart:chart!,queue,data,people,cards,
        unavailable,directory,groups,details:new Map(details),lookup,spaces:[...spaces]}) }
      publish()
      if (!cards) return
      for (const person of groups.flatMap(g=>g.staff)) {
        if (signal.aborted) return
        const identity = staffIdentity(person)
        if (details.has(identity)) continue
        const {agentId,workspaceId} = person
        const employee = {...company!,workspaceId,agentId}
        const row: StaffDetails = {}
        try {
          row.key = await employeeKey(employee,signal)
        } catch (error) { if (!signal.aborted) accessFailed?.(error) }
        if (!executionFor(person,data.workflows.runs,{queue,company:company!}) && !signal.aborted) try {
          const last = (await profileHistory(employee,signal)).receipts.at(-1)?.edit.change
          row.snapshot = last?.kind==='snapshot' ? {backend:last.backend,model:last.model} : null
        } catch (error) { if (!signal.aborted) accessFailed?.(error) }
        details.set(identity,row)
        publish()
      }
    }
    void read()
    return ()=>controller.abort()
  },[chart,company,queue,data,enabled,cards,planned,lookup,accessFailed])
  return enabled && checked?.cards===cards && checked.company===company && checked.chart===chart && checked.queue===queue &&
    checked.data===data && checked.lookup===lookup ? checked : undefined
}

function TeamMap({ chart, company, node, select, chartCopy, t, accessFailed, roles, roster, detailed, compare }: {
  detailed:boolean; compare:boolean
  chart: ChartView; company: CompanyDetail; node: string; select: (id:string) => void
  roles: string[]; roster: Map<string, Map<string,string>>
  chartCopy: Record<string,string>; t: Record<string,string>; accessFailed?: (error:unknown) => void
}) {
  const history = chartHistory(chart)
  const [version, choose] = useState(history[0]?.version)
  const point = history.find(p => p.version === version)
  const [previous, setPrevious] = useState<ChartView | null>()
  const at = compare ? point?.at : undefined
  useEffect(() => {
    setPrevious(undefined)
    if (at === undefined) return
    const request = new AbortController()
    organizationChart(company, request.signal, at).then(result => {
      if (!request.signal.aborted) setPrevious(result.version === version && result.revision === chart.revision &&
        result.active ? result : null)
    }).catch(error => {
      if (!request.signal.aborted) { accessFailed?.(error); setPrevious(null) }
    })
    return () => request.abort()
  }, [company, at, version, chart.revision, accessFailed])
  const current = chart.active!
  const prior = previous && previous.version === version && previous.at === at ? previous.active : null
  const changes = prior ? compareStructure(prior, current) : []
  const names = (graph: Chart) => new Map(graph.nodes.map(n => [n.id, n.label]))
  const oldNames = prior && names(prior)
  const newNames = names(current)
  function describe(item: StructureItem | undefined, labels: Map<string,string>) {
    if (!item) return '—'
    if (!('source' in item)) return item.label + ' · ' + item.kind
    return <>{labels.get(item.source) ?? item.source} <b>{item.kind}</b> {labels.get(item.target) ?? item.target}
      {item.label && item.label !== item.kind && <small>{item.label}</small>}</>
  }
  return <>
    {history.length > 0 && <div className="desk-compare">
      <label><HistoryIcon size={15}/>{t.deskCompare}
        <select value={version} onChange={e=>choose(Number(e.target.value))}>
          {history.map(p => <option value={p.version} key={p.version}>v{p.version}</option>)}
        </select>
      </label>
      <ArrowRight size={15}/><strong>v{chart.version}</strong>
      <span role="status">{previous === null ? t.deskHistoryError :
        !prior ? t.loading : changes.length ? t.deskChanges + ' · ' + changes.length : t.deskUnchanged}</span>
    </div>}
    <ChartMap chart={current} t={chartCopy} selected={node} select={select} changes={changes} roles={roles} roster={roster} detailed={detailed}/>
    {prior && oldNames && !!changes.length && <section className="desk-delta">
      <h3><GitCompareArrows size={16}/>{t.deskChanges}</h3>
      <div className="desk-diff-row"><small>v{version} · {new Date(at!*1000).toLocaleString()}</small>
        <span/><small>v{chart.version} · {new Date(chart.at*1000).toLocaleString()}</small></div>
      {changes.map(({type,before,after}) => {
        const scope = (a?: StructureItem) => a && 'scope' in a ? a.scope : undefined
        const scopeChanged = scope(before) !== scope(after)
        const timeChanged = before && after && (before.from !== after.from || before.until !== after.until)
        const period = (item: StructureItem) => (item.from ? new Date(item.from*1000).toLocaleString() : '…') +
          ' – ' + (item.until ? new Date(item.until*1000).toLocaleString() : '…')
        return <div className="desk-diff-row" key={type + ':' + (before ?? after)!.id}>
          <div>{describe(before, oldNames)}{scopeChanged && <small>{scope(before)}</small>}
            {timeChanged && <small>{period(before)}</small>}</div>
          <ArrowRight size={14}/>
          <div>{describe(after, newNames)}{scopeChanged && <small>{scope(after)}</small>}
            {timeChanged && <small>{period(after)}</small>}</div>
        </div>
      })}
    </section>}
  </>
}

export function StudioPanel({data, company, queue, changeCompany, settings, refresh, refreshing, recordsUnavailable, accessFailed, initialSection, initialView, initialHash, subject, published, companyHref, locked, t, write, navigate, recordForm, chart, chartCopy,listReceipt}:
  Pick<ListSources,'listReceipt'> &
  Props & {changeCompany?: string; settings?: React.ReactNode; refresh?: (automatic?: boolean) => void; refreshing?: boolean; recordsUnavailable?: boolean; initialSection?: string | null; accessFailed?: (error: unknown) => void; initialView?: string; initialHash?: string; company?: CompanyDetail | null; queue?: Queue | null; chart: ChartView | null | undefined; chartCopy: Record<string, string>; recordForm: (view: StudioView, contexts?: ReturnType<typeof studioRecords>) => React.ReactNode}) {
  const [selection, setSelection] = useState<{key:string; hash:string; group?:ListRequest}>({key: initialView ?? '', hash: initialHash ?? ''})
  const [stateFilter, setStateFilter] = useState('')
  const [criteria,setCriteria]=useState<RecordFilter>({})
  const [menu, showMenu] = useState(false)
  const menuToggle = useRef<HTMLButtonElement>(null)
  const content = useRef<HTMLDivElement>(null)
  function select(key: string, hash = '', group?:ListRequest) {
    const url = new URL(location.href)
    url.searchParams.delete('section')
    url.searchParams.set('view', key)
    url.hash = hash
    history.replaceState(history.state, '', url)
    showMenu(false)
    chooseScope(undefined)
    setPage('view')
    setStateFilter('')
    setCriteria({})
    highlight('')
    setSelection({key, hash, group})
    if (!hash && !group) window.scrollTo(0,0)
  }
  const [focus, highlight] = useState<string | Staff>('')
  const [scope, chooseScope] = useState<Lookup>()
  const [detailed,setDetailed] = useState(false)
  const map = useRef<HTMLDetailsElement>(null)
  const [mapOpen,setMapOpen] = useState(false)
  const views = useMemo(()=>studioViews(data,subject),[data,subject])
  const exact = selection.hash.startsWith('#record-')
  const view = views.find(v => v.key === selection.key) ?? (exact ? undefined : views[0])
  const recordId = (v: StudioView, id: string) => 'record-' + v.version + '-' + id
  const located = (v: StudioView,id: string) => '#' + recordId(v,id) === selection.hash
  const missingRecord = exact && view?.rows.filter(r => located(view,r.id)).length !== 1
  // A journal link may point inside a view that has not mounted yet. Focus only
  // a single matching row in the requested publication, including on reload.
  useEffect(() => {
    if (!exact || missingRecord || location.hash !== selection.hash) return
    const row = document.getElementById(selection.hash.slice(1))
    if (!row || !content.current?.contains(row)) return
    row.focus({preventScroll: true})
    row.scrollIntoView({block: 'start', inline: 'nearest'})
  }, [selection, exact, missingRecord])
  const mine = useMemo(()=>data.workflows.runs.filter(r => r.author === subject && r.work).reverse(),[data,subject])
  const unique = useMemo(()=>{
    const byId = new Map<string,FlowRun | null>()
    for (const run of mine) byId.set(run.id,byId.has(run.id) ? null : run)
    return byId
  },[mine])
  const layout = view && studioLayout(view)
  const timelineFields = new Set(layout?.kind==='Card' ? view?.timeline?.flatMap(p=>[p.at,p.item,p.note]) : [])
  const configured = published?.definition.handoffs != null
  const current = chart?.active
  function roleLink(id: string) {
    const target = current?.nodes.find(n => n.id === id)
    if (!target) return <span>{id}{chart && ' · ' + t.studioNoRole}</span>
    return <button type="button" className="bp-locate" onClick={() => {
      if (page !== 'view') openPage('team')
      highlight(id)
      if (map.current) {
        map.current.open = true
        map.current.scrollIntoView({block: 'nearest'})
        map.current.querySelector('summary')?.focus({preventScroll:true})
      }
    }} title={target.label + " · " + id}>{target.label}<ArrowUpRight size={14}/></button>
  }
  const name = (id: string) => current?.nodes.find(n => n.id === id)?.label ??
    (chart === undefined ? '…' : '…' + id.slice(-6))
  const movement = (status: string) => status === 'failed' ? t.studioFailed : t['studioStatus_' + status] ?? status
  function outputLink(id:string,label:string) {
    if (!company || company.subject!==subject) return null
    const query = new URLSearchParams({studio:'1',organization:company.organizationId,section:'outputs'})
    return <a className="bp-record-link" title={'#output-'+id} href={'?'+query+'#output-'+id}
      onClick={e=>{
        if (e.button!==0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return
        e.preventDefault()
        openPage('outputs','all',undefined,id)
      }}>{label} <ArrowUpRight size={14}/></a>
  }
  function recordLink(v: StudioView, id: string, label: string, short = false) {
    if (!company || company.subject !== subject || v.rows.filter(r => r.id === id).length !== 1 ||
        (queue && (queue.issuer !== company.issuer || queue.organizationId !== company.organizationId ||
          queue.subject !== subject))) return null
    if (v.version!==data.published) {
      const row = v.rows.find(r=>r.id===id)
      if (row?.origin) return outputLink(id,label+' · '+v.object.label+' v'+v.version)
      return <span>{label} · {v.object.label} v{v.version} · {id.slice(-6)}</span>
    }
    const query = new URLSearchParams({studio:'1', organization:company.organizationId, view:v.key})
    const hash = '#' + recordId(v, id)
    return <a className="bp-record-link" href={'?' + query + hash} onClick={e => {
      if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return
      e.preventDefault()
      select(v.key, hash)
    }} title={v.object.label+' · '+v.key+' · '+id}>{short ? label : label+' · '+v.object.label} <ArrowUpRight size={14}/></a>
  }
  const [filter, setFilter] = useState<WorkFilter>('all')
  const [query, search] = useState('')
  const [page, setPage] = useState<'home' | 'team' | 'jobs' | 'outputs' | 'view'>(() =>
    exact || views.some(v => v.key === initialView) ? 'view' :
      initialSection === 'team' || initialSection === 'jobs' || initialSection === 'outputs' ? initialSection : 'home')
  const library = page === 'outputs'
  const home = page === 'home'
  const team = page === 'team'
  const jobs = page === 'jobs'
  const processing = page==='view' && !!view?.object.transitions?.length
  const stateName = (key:string) => view?.captions?.states.get(key) ?? key
  const actionName = (key:string) => view?.captions?.transitions.get(key) ?? key
  const allowed = company?.role==='admin' && company.subject===subject && !recordsUnavailable &&
    published?.revision===data.published && (!queue || queue.organizationId===company.organizationId &&
      queue.issuer===company.issuer && queue.subject===subject)
  const contexts = useMemo(()=>allowed && (library || page==='view') ? studioRecords(data,views) : undefined,[allowed,page,library,data,views])
  const replacement = missingRecord && contexts && view && !refreshing && !locked
    ? migratedRecord(data,contexts,view,selection.hash) : null
  const linkedStates = useMemo(()=>contexts && processing ? transitionTargets(data,contexts) : undefined,[data,contexts,processing])
  const counts = new Map<string,number>()
  for (const row of view?.rows ?? []) counts.set(row.state,(counts.get(row.state) ?? 0)+1)
  const selectedState = processing && counts.has(stateFilter) ? stateFilter : ''
  const scoped=view?.rows.filter(row=>!selectedState || selectedState===row.state) ?? []
  const canFilter=view && page==='view' && !refreshing && view.rows.length>0 &&
    contexts?.get(view)?.size===view.rows.length
  const filterActive=!!(criteria.text?.trim() || criteria.value!==undefined || criteria.from || criteria.until)
  const result=canFilter ? filterRecords(view.columns,scoped,criteria,view.captions?.options) : null
  const rows=(canFilter || (filterActive && page==='view') ? result?.rows ?? [] : scoped).reverse()
  const showTotals=!home && !refreshing && !selectedState && !filterActive && view && layout && contexts?.get(view)?.size===view.rows.length
  const historyEnabled = !team && allowed && !refreshing && !!queue
  const documents = useMemo(()=>historyEnabled ? deliveryViews(data,subject,views) : views,
    [historyEnabled,data,subject,views])
  const roles = published?.definition.roles ?? []
  const targets = useMemo(()=>{
    const incoming = new Set(current?.edges.map(e=>e.target))
    return current?.nodes.filter(n=>incoming.has(n.id)) ?? []
  },[current])
  const planned = useMemo(()=>[...new Set(views.flatMap(v=>v.actions.flatMap(a=>
    a.workflow && targets.some(n=>n.id===a.spec.role) ? [a.spec.role] : [])))],[views,targets])
  const lookup = team && scope && scope.chart===chart && scope.company===company ? scope : undefined
  const roster = useRoster(chart,company,queue,data,company?.subject===subject && !refreshing && !recordsUnavailable,
    team || home,planned,lookup,accessFailed)
  const needsLookup = roster && (!roster.people.size || planned.some(id=>!roster.people.has(id)))
  const staff = roster?.groups.flatMap(g=>g.staff) ?? []
  // A card is a specific assignment in the current roster. A new roster
  // invalidates it, even if a new employee occupies the same chart node.
  const active = typeof focus!=='string' && staff.includes(focus) ? focus : undefined
  const node = typeof focus==='string' ? focus : active?.node ?? ''
  const participants = workParticipants(mine,staff,queue,company)
  function taskStatus(run: FlowRun, ticket = studioTicket(run,queue,company)) {
    if (workState(run)==='completed') return t.deskCompleted
    if (run.result!=null) return t.workStopped
    if (ticket?.status==='completed') return t.deskPendingDelivery
    if (!ticket && run.decisions?.length) {
      const permit = run.decisions[0]
      if (permit.revokedBy || permit.binding.deadline*1000<=Date.now()) return t.workStopped
      if (permit.status==='waiting') return t.workAwaitPermission
      if (permit.status!=='allowed') return t.workStopped
      return t.workCheckAuthority
    }
    return ticket ? movement(ticket.status) : t.workPending
  }
  type Side = keyof Participants
  function actorName(run:FlowRun,side:Side) {
    const person = participants.get(run)?.[side]
    return person ? name(person.node) : '…'+run.work!.artifact![side].slice(-6)
  }
  function actorButton(run:FlowRun,side:Side) {
    const person = participants.get(run)?.[side]
    const label = actorName(run,side)
    return <button type="button" disabled={!person} aria-pressed={!!person && active===person}
      onClick={()=>{if (person) selectPerson(person)}}>
      <Portrait label={label}/>{label}<small>{side==='holder'?t.deskOwner:t.deskReview}</small>
    </button>
  }
  function selectPerson(p:Staff) {
    if (home) openPage('team')
    highlight(active===p ? '' : p)
  }
  function selectNode(id:string) {
    if (home) openPage('team')
    const matches = staff.filter(p=>p.node===id)
    highlight(node===id ? '' : matches.length===1 ? matches[0] : id)
  }
  function involved(run:FlowRun) {
    const pair = participants.get(run)
    return !!active && (pair?.holder===active || pair?.reviewer===active)
  }
  const routes = home || team ? businessRoutes(views,mine,subject) : []
  const [routeIndex, chooseRoute] = useState(0)
  const route = routes[routeIndex] ?? routes[0]
  const titleOf = (r: FlowRun) => data.versions.find(v => v.revision === r.work?.request.version)
    ?.definition.objects.find(o => o.key === r.work?.request.output)?.label ?? r.flow
  const stats = [
    {key:'all', label:t.deskAll, icon:ListChecks},
    {key:'active', label:t.deskActive, icon:Clock3},
    {key:'completed', label:t.deskCompleted, icon:CircleCheck},
    {key:'closed', label:t.deskClosed, icon:CircleDashed},
  ] as const
  const taskCount = (k: WorkFilter) => k === 'all' ? mine.length : mine.filter(r => workState(r) === k).length
  const visible = mine.filter(r => {
    const a = r.work?.artifact
    if (team && active) return involved(r)
    if (team && node) {
      const graph = data.workflows.versions.find(v => v.revision === r.work?.request.workflow)?.graph
      if (workNode(graph)?.action.role !== node) return false
    }
    if (!jobs) return true
    return (filter === 'all' || filter === workState(r)) &&
      [titleOf(r), r.flow, ...(a ? [actorName(r,'holder'),actorName(r,'reviewer')] : [])]
        .some(v => v.toLowerCase().includes(query.trim().toLowerCase()))
  })
  function openPage(next: 'home'|'team'|'jobs'|'outputs', state: WorkFilter = 'all', target?:FlowRun, output?:string) {
    const url = new URL(location.href)
    url.searchParams.delete('view')
    if (next === 'home') url.searchParams.delete('section')
    else url.searchParams.set('section', next)
    url.hash = output && next==='outputs' ? '#output-'+output : target ? '#work-'+target.id : ''
    history.replaceState(history.state, '', url)
    setSelection({key:'',hash:url.hash})
    showMenu(false)
    setFilter(state)
    chooseKind('')
    if (next!=='team') chooseScope(undefined)
    setPage(next)
    if (next==='team' && page!=='team' && map.current) map.current.open = true
    highlight('')
    search('')
    if (!target) window.scrollTo(0,0)
  }
  const destination = jobs && selection.hash.startsWith('#work-') ? selection.hash.slice(6) : undefined
  const choices = visible.filter(r=>unique.get(r.id)===r)
  const chosen = destination===undefined ? choices[0] : unique.get(destination)
  const missingJob = destination!==undefined && !chosen
  const path = route ? route.flatMap(s=>s.run ? [s.run] : []) :
    chosen ? workPath(chosen, documents, subject) : []
  const {parents,children} = useMemo(()=>{
    const parents = new Map<FlowRun,FlowRun>(), children = new Map<FlowRun,FlowRun[]>()
    for (const child of mine) {
      const parent = inputRow(child,documents)?.row.origin
      if (!parent || parent===child || unique.get(child.id)!==child || unique.get(parent.id)!==parent ||
          !workPath(child,documents,subject).length) continue
      parents.set(child,parent)
      const list = children.get(parent) ?? []
      list.push(child)
      children.set(parent,list)
    }
    return {parents,children}
  },[mine,documents,subject,unique])
  const origin = path.length ? inputRow(path[0], documents) : undefined
  // Only preview a field that the current view and the original request both include.
  const firstField = origin?.view.columns.find(f => path[0].work?.request.fields.includes(f.key)
    && typeof origin.row.values?.[f.key] === 'string')
  const preview = firstField && !origin?.row.origin && company?.subject === subject &&
    (!queue || (company.issuer === queue.issuer && company.organizationId === queue.organizationId && queue.subject === subject))
    ? String(origin?.row.values?.[firstField.key]).trim().split(/\r?\n/, 2).join(' ') : ''
  const [jump, setJump] = useState(destination)
  function locateJob(run:FlowRun) {
    if (unique.get(run.id)!==run) return
    if (jobs && visible.includes(run)) selectJob(run.id)
    else openPage('jobs','all',run)
    setJump(run.id)
  }
  function selectJob(id:string) {
    if (id && !unique.get(id)) return
    const hash = id ? '#work-'+id : ''
    const url = new URL(location.href)
    url.hash = hash
    history.replaceState(history.state,'',url)
    setSelection({key:'',hash})
    setJump(undefined)
  }
  useEffect(() => {
    if (!jump || !jobs || !unique.get(jump)) return
    const row = document.getElementById('work-' + jump)
    if (row) {
      row.focus({preventScroll:true})
      row.scrollIntoView({block:'center'})
    }
    setJump(undefined)
  }, [jump,jobs,unique])
  function transferLink(from:FlowRun,to:FlowRun,incoming:boolean) {
    if (!company || company.subject!==subject || recordsUnavailable) return
    const origin = from.work!.artifact!
    const output = approvedWork(to)
    const first = studioTicket(from,queue,company), second = studioTicket(to,queue,company)
    const cited = first && second && output
    const target = incoming ? from : to
    const query = new URLSearchParams({studio:'1',organization:company.organizationId,section:'jobs'})
    const state = cited ? 'cited' : output ? 'unconfirmed' : 'requested'
    const status = cited ? t.studioCited : output ? t.staffPending : t.outputPending+' · '+taskStatus(to,second)
    return <a className="desk-transfer" key={target.id} data-state={state} data-source={origin.id}
      href={'?'+query+'#work-'+target.id} onClick={e=>{
        if (e.button!==0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return
        e.preventDefault()
        locateJob(target)
      }}>
      <span>{incoming ? t.studioUpstream : t.studioNext}</span>
      <strong>{titleOf(target)}</strong><ArrowUpRight size={14}/>
      <small>
        {first && <span>{t.studioClaim} #{origin.fence}</span>}
        {cited && <><ArrowRight size={13}/>{actorName(to,'holder')}</>}
        <b>{status}</b>
      </small>
    </a>
  }
  const recent = mine.filter(r => workState(r) === 'active')
  const [kind,chooseKind] = useState('')
  // A link to another revision on this page may change only the fragment.
  // Never leave an unrelated record's actions under the requested address.
  const onFragment = useEffectEvent(()=>{
    if (library) {
      chooseKind('')
      search('')
      setSelection({key:'',hash:location.hash})
      return
    }
    const hash=location.hash
    if (page!=='view' || (hash && !hash.startsWith('#record-'))) return
    const query=new URLSearchParams(location.search)
    const key=query.get('view') ?? ''
    if (content.current?.querySelector('form[data-edited]') &&
        (key!==selection.key || (hash && view?.rows.filter(r=>'#record-'+view.version+'-'+r.id===hash).length!==1))) {
      history.replaceState(history.state,'',location.pathname+location.search+selection.hash)
      return
    }
    setStateFilter('')
    setCriteria({})
    setSelection({key,hash})
    const requested=recordAddress(hash)
    if (requested && view && key===view.key && requested.version>view.version &&
        allowed && !locked && !refreshing && company.organizationId===query.get('organization')) {
      refresh?.(true)
    }
  })
  // The shell also handles this event. Re-subscribing during its render
  // can remove our listener before the browser dispatches to it.
  useLayoutEffect(()=>{
    const changed=()=>onFragment()
    window.addEventListener('hashchange',changed)
    return ()=>window.removeEventListener('hashchange',changed)
  },[])
  // A text field can cite a document by its exact library fragment. Offer a
  // link only after matching the projected value to a verified local output.
  // This identifies a reference, not a verified handoff or a delivery.
  const citations = useMemo(()=>contexts && !refreshing && queue ? outputCitations(contexts) : [],
    [contexts,refreshing,queue])
  const cited = new Set(citations.filter(c=>c.view===view).map(c=>c.id))
  const showPrevious = home && historyEnabled && route && !route.some(step=>step.run)
  const outputs:OutputItem[] = (library || cited.size>0 || showPrevious) && company?.role==='admin' && !recordsUnavailable && !refreshing ?
    choices.flatMap(run=>{
      const artifact = approvedWork(run)
      if (!library && !showPrevious && (!artifact || !cited.has(artifact.id))) return []
      const ticket = studioTicket(run,queue,company)
      if (!artifact || !ticket) return []
      const line = workPath(run,documents,subject)
      if (!line.length || line.slice(0,-1).some(r=>unique.get(r.id)!==r || !studioTicket(r,queue,company))) return []
      const input = inputRow(run,documents)
      const first = inputRow(line[0],documents)
      if (!input || !first?.row.values || first.row.origin) return []
      if (first.view.version!==data.published) {
        if (first.row.historyRevision===undefined || first.row.historyRevision!==line[0].work?.sourceRevision ||
            line.slice(1).some(r=>r.work?.sourceRevision!==0)) return []
      }
      const view = documents.find(v=>v.rows.some(row=>row.origin===run && row.id===artifact.id) &&
        v.rows.filter(row=>row.id===artifact.id).length===1)
      if (!view || mine.filter(r=>r.work?.artifact?.id===artifact.id).length!==1) return []
      const field = first.view.columns.find(f=>line[0].work!.request.fields.includes(f.key) &&
        typeof first.row.values?.[f.key]==='string')
      const excerpt = field ? String(first.row.values[field.key]).trim().split(/\r?\n/)[0].slice(0,240) : ''
      return [{id:artifact.id,run,view,input,excerpt,ticket,
        owner:actorName(run,'holder'),reviewer:actorName(run,'reviewer')}]
    }) : []
  // A prior publication is never an active task. Require one continuous
  // receipt-backed path, the original input and the same handoff at every step.
  function previousRoute() {
    if (!showPrevious || !route.length || route[0].spec.fromWorkflow) return
    const available=new Map(outputs.map(o=>[o.run,o]))
    const records=studioRecords(data,views).get(route[0].view)
    for (const output of outputs) {
      if (output.view.version>=route[0].view.version || output.run.version!==route.at(-1)?.workflow) continue
      const line=workPath(output.run,documents,subject)
      if (line.length!==route.length) continue
      const items=line.flatMap(r=>available.get(r) ?? [])
      if (items.length!==line.length || !items.every((item,i)=>
        item.view.version===output.view.version && item.run.flow===route[i].spec.workflow &&
        sameHandoff(route[i],item.run.version,item.input.view.actions))) continue
      const source=records?.get(items[0].input.row.id)
      if (source && unchangedRecord(data,source.instance,output.view.version)) return items
    }
  }
  const prior=previousRoute()
  const types = new Map(outputs.map(o=>[o.view.object.key,o.view.object.label]))
  const citedBy = new Map<FlowRun,number>()
  for (const {input} of outputs) {
    const parent = input.row.origin
    if (parent) citedBy.set(parent,(citedBy.get(parent) ?? 0)+1)
  }
  const results = outputs.filter(o=>(!kind || kind===o.view.object.key) &&
    [o.excerpt,o.owner,o.reviewer,o.view.object.label,o.id].some(s=>s.toLowerCase().includes(query.trim().toLowerCase())))
  const wanted = selection.hash.startsWith('#output-') ? selection.hash.slice(8) : selection.hash ? '' : undefined
  const selected = wanted===undefined ? (query.trim() ? undefined : results[0]) : results.find(o=>o.id===wanted)
  function deliveryPath(item: OutputItem) {
    // Follow approved sources, independently of list order and active filters.
    // A reference in a text field or an outstanding assignment is not adoption.
    const available = new Map(outputs.map(o=>[o.run,o]))
    const path = workPath(item.run,documents,subject).map(r=>available.get(r))
    const first = path[0]?.input
    if (!first || first.row.origin || path.some(o=>!o)) return null
    const next = outputs.filter(o=>o.input.row.origin===item.run)
    const step = (o:OutputItem) => <div key={o.id} aria-current={o===item ? 'step' : undefined}>
      {o===item ? <strong>{o.view.object.label}</strong> : outputLink(o.id,o.view.object.label)}
      <small>{o.owner} · {o.id.slice(-6)}</small>
    </div>
    // These are live references on the source record, not model inputs or approvals.
    const current = views.filter(v=>v.key===first.view.key && v.object.key===first.view.object.key)
    const source = current.length===1 && contexts?.get(current[0])?.get(first.row.id)
    const related = source && source.instance.history && unchangedRecord(data,source.instance,first.view.version) &&
      (source.instance.history.at(-1)?.revision ?? 0)===path[0]?.run.work?.sourceRevision
      ? source.outgoing : []
    const references = related.map(({view,id,via},i)=>{
      const groups=contexts ? referenceGroups(data,contexts,view,id) : []
      return <section key={i}>
        <div><span>{via}</span>{recordLink(view,id,view.object.label+' · '+id.slice(-6),true)}</div>
        {groups.map(({view:target,via,markers,clock,rows},index)=>{
          const entries=target && rows?.map(row=><li key={row.id}>
            {recordLink(target,row.id,target.object.label+' · '+row.id.slice(-6),true)}
            {clock && (row.at ? <time dateTime={row.at} title={clock+' · '+row.at}><Clock3 size={13}/>
              {new Date(row.at).toLocaleString(undefined,{timeZoneName:'short'})}</time> : <span>{clock} · —</span>)}
            <small>{row.state}</small>
          </li>)
          return <section className="desk-source-members" key={index}>
            <div><Layers3 size={14}/><strong>{via}{entries && ' · '+entries.length}</strong>
              {markers.map((marker,k)=><span key={k}>{marker}</span>)}</div>
            {entries ? <><ol>{entries.slice(0,3)}</ol>
              {entries.length>3 && <details>
                <summary>{via} +{entries.length-3}</summary>
                <ol start={4}>{entries.slice(3)}</ol>
              </details>}</> : <p>{t.outputIncompleteGroup}</p>}
          </section>
        })}
      </section>
    })
    const mentions=citations.filter(c=>c.id===item.id &&
      unchangedRecord(data,contexts?.get(c.view)?.get(c.row.id)?.instance,item.view.version))
    return <><nav className="desk-lineage" aria-label={t.outputPath}>
      <div className="desk-lineage-title"><Route size={15}/>{t.outputPath}</div>
      <div className="desk-lineage-flow">
        <div>
          {recordLink(first.view,first.row.id,first.view.object.label,true)}
          <small>{t.deskSource} · {first.row.id.slice(-6)}</small>
        </div>
        {path.map(o=>o && <div className="desk-lineage-step" key={o.id}>
          <ArrowRight size={16} aria-hidden="true"/>{step(o)}
        </div>)}
        {next.length>0 && <div className="desk-lineage-step">
          <ArrowRight size={16} aria-hidden="true"/><div className="desk-lineage-branches">{next.map(step)}</div>
        </div>}
      </div>
      {first.view.version!==data.published && first.row.values && <details className="desk-source-history">
        <summary>{t.deskSource} · {first.view.object.label} v{first.view.version}</summary>
        <dl className="bp-slots">
          {first.view.columns.filter(f=>path[0]?.run.work?.request.fields.includes(f.key)).map(field=>
            <div key={field.key}><dt>{field.label}</dt><dd>{displayValue(first.view,field,first.row.values?.[field.key])}</dd></div>)}
        </dl>
      </details>}
    </nav>
      {mentions.length>0 && <aside className="desk-citations" aria-label={t.outputMentions}>
        <div className="desk-lineage-title"><Link2 size={15}/>{t.outputMentions} · {mentions.length}</div>
        {mentions.map(c=><div className="desk-citation" key={c.view.key+':'+c.row.id}>
          <div><small>{c.view.object.label} · {c.row.id.slice(-6)}</small><strong>{c.state}</strong></div>
          {recordLink(c.view,c.row.id,c.title,true)}
          {c.links.map((l,i)=><div key={i}><span>{l.via}</span>
            {recordLink(l.view,l.id,l.title,true)}
          </div>)}
        </div>)}
        <small>{t.outputMentionScope}</small>
      </aside>}
      {references.length>0 && <aside className="desk-input-links" aria-label={t.outputInputLinks}>
        <div className="desk-lineage-title"><Network size={15}/>{t.outputInputLinks}</div>
        {references.slice(0,3)}
        {references.length>3 && <details>
          <summary>{t.outputInputLinks} +{references.length-3}</summary>
          {references.slice(3)}
        </details>}
      </aside>}
    </>
  }
  function fieldLink(v: StudioView, row: StudioView['rows'][number], field: Field) {
    const value = row.values?.[field.key]
    if (field.fieldType.kind==='reference') {
      const ref = contexts?.get(v)?.get(row.id)?.outgoing.find(r=>r.id===value)
      return ref && recordLink(ref.view,ref.id,ref.title,true)
    }
    const reference = citations.find(c=>c.view===v && c.row===row && c.fields.includes(field))
    const output = reference && outputs.find(o=>o.id===reference.id &&
      unchangedRecord(data,contexts?.get(v)?.get(row.id)?.instance,o.view.version))
    if (output) return outputLink(output.id,output.view.object.label+' · '+output.owner)
  }
  const waitingForIndex = refreshing || company===undefined || (company?.role==='admin' && !!mine.length && queue===undefined)
  function pickOutput(id:string,category=kind) {
    const url = new URL(location.href)
    url.hash = id ? '#output-'+id : ''
    history.replaceState(history.state,'',url)
    chooseKind(category)
    setSelection({key:'',hash:url.hash})
  }
  const attention = (recent.length ? recent : mine.filter(r => workState(r) === 'completed')).slice(0,2)
  const companyName = company?.company?.name ?? t.company
  const stages = new Map([
    ['backlog',Timer],['queued',Hourglass],['working',Play],['in_review',ClipboardCheck],
    ['completed',CircleCheck],['failed',CircleX],['canceled',CircleDashed],['rejected',CircleX],
  ])
  const done = taskCount('completed')
  const inProgress = taskCount('active')
  const arc = (n:number) => mine.length ? (100*n/mine.length)+'%' : '0%'
  const ring = mine.length
    ? 'conic-gradient(#138670 '+arc(done)+',#efad52 0 '+arc(done+inProgress)+',#dc7370 0)'
    : 'var(--line)'
  return <div className={'bp-studio desk-' + page}>
    <nav className="desk-rail" aria-label={t.studioViews} onKeyDown={event=>{
      if (menu && event.key === 'Escape') {
        showMenu(false)
        menuToggle.current?.focus()
      }
    }}>
      <a href={changeCompany} className="desk-company" title={t.companies}>
        <Building2 size={18}/><b>{companyName}</b><ChevronsUpDown size={15}/>
      </a>
      <button className="desk-menu" ref={menuToggle} aria-expanded={menu} onClick={()=>showMenu(!menu)}>
        {menu ? <X/> : <Menu/>}{t.deskMenu}
      </button>
      <button type="button" aria-current={home ? 'page' : undefined} onClick={() => openPage('home')}><LayoutDashboard/>{t.deskHome}</button>
      <button type="button" aria-current={jobs ? 'page' : undefined} onClick={() => openPage('jobs')}><ListChecks/>{t.deskJobs}</button>
      <button type="button" aria-current={library ? 'page' : undefined} onClick={() => openPage('outputs')}><FileText/>{t.outputTitle}</button>
      <button type="button" aria-current={team ? 'page' : undefined} onClick={() => openPage('team')}><Users/>{t.deskTeam}</button>
      <h2>{t.deskRecords}</h2>
      {views.map(v => <button key={v.key} aria-pressed={page === 'view' && v === view} onClick={() => select(v.key)}
        title={v.object.label + ' · ' + v.key}>
        {v.rows.some(r=>r.origin) ? <FileText/> : <Layers3/>}<span>{v.object.label}</span><b>{v.rows.length}</b>
      </button>)}
      <h2>{t.deskManage}</h2>
      <a href={companyHref}><Send/>{t.workQueue}</a>
      <button disabled={locked} onClick={() => navigate('model')}><SlidersHorizontal/>{t.studioConfigure}</button>
    </nav>
    <header className="desk-heading">
      <div><small>{home ? t.deskWork : companyName} <ChevronRight size={13}/> {home ? t.deskHome : t.deskWork}</small>
        <h1>{home ? companyName : jobs ? t.deskJobs : team ? t.deskTeam : library ? t.outputTitle : view?.object.label ?? t.studioViews}</h1>
      </div>
      <div className="desk-tools">
        {team && current && <ChartMode t={chartCopy} detailed={detailed} change={setDetailed}/>}
        {refresh && <button type="button" title={t.reload} aria-label={t.deskRefresh} disabled={refreshing} onClick={()=>refresh()}><RotateCw size={15}/>{t.deskRefresh}</button>}
        {settings && <details><summary aria-label={t.deskOptions} title={t.deskOptions}><Settings2 size={16}/>{t.deskOptions}<ChevronDown size={14}/></summary><div>{settings}</div></details>}
      </div>
    </header>
    {(home || (team && !route)) && roster?.directory && <p className="desk-purpose">{roster.directory.purpose}</p>}
    {library && <section className="desk-library">
      {waitingForIndex ? <p role="status">{t.loading}</p> :
      recordsUnavailable || company?.role!=='admin' || (!!mine.length && !historyEnabled) ?
        <p role="alert">{t.outputUnavailable}</p> : <>
      <div className="desk-filters">
        <input type="search" aria-label={t.outputSearch} placeholder={t.outputSearch} value={query}
          onChange={e=>{search(e.target.value);pickOutput('')}}/>
        <button type="button" aria-pressed={!kind} onClick={()=>pickOutput('','')}>{t.outputAll} · {outputs.length}</button>
        {Array.from(types,([key,label])=><button type="button" key={key}
          aria-pressed={kind===key} onClick={()=>pickOutput('',key)}>
          {label} · {outputs.filter(o=>o.view.object.key===key).length}
        </button>)}
      </div>
      <div className="desk-catalog">
        <div className="desk-shelf" role="group" aria-label={t.outputTitle}>
          {results.map(o=>{
            const at = o.run.trace.at(-1)?.at
            const date = at!=null ? new Date(at*1000) : null
            const uses = citedBy.get(o.run)
            return <button key={o.id} type="button" onClick={()=>pickOutput(o.id)}
              aria-current={selected===o ? 'true' : undefined}>
              <small><FileText size={14}/>{o.view.object.label}
                {date && Number.isFinite(date.getTime()) && <time dateTime={date.toISOString()}>
                  {date.toLocaleDateString()} {date.toLocaleTimeString(undefined,{hour:'2-digit',minute:'2-digit'})}
                </time>}</small>
              <b dir="auto">{o.excerpt || o.view.object.label}</b>
              <small>{o.owner}<span>· v{o.view.version} · {o.id.slice(-6)}</span>
                {uses && <span className="desk-cited"><Network size={13}/>{t.recordUsedBy} · {uses}</span>}</small>
            </button>
          })}
          {!results.length && <p>{t.deskNoMatches}</p>}
        </div>
        {selected ? <OutputDocument key={JSON.stringify([company.issuer,company.organizationId,subject,data.revision,
            selected.id,selected.ticket.ticket,selected.ticket.revision,selected.ticket.resultDigest])}
            company={company} item={selected} t={t} chartCopy={chartCopy} accessFailed={accessFailed}
            lineage={deliveryPath(selected)}>
          {selected.view.version===data.published && recordLink(selected.view,selected.id,t.outputVersions,true)}
          <button type="button" onClick={()=>locateJob(selected.run)}>{t.studioTrace}<ArrowUpRight size={14}/></button>
          <div className="desk-references">
            {recordLink(selected.input.view,selected.input.row.id,t.deskProcessInput)}
            {children.get(selected.run)?.map(child=>transferLink(selected.run,child,false))}
          </div>
        </OutputDocument> : <section className="desk-placeholder" role="status">
          <FileText size={32}/>{wanted!==undefined ? t.outputMissing : results.length ? t.outputPick : t.deskNoData}
        </section>}
      </div>
      </>}
    </section>}
    {route && <section className="desk-business" data-compact={team && !detailed || undefined}>
      <header>
        <h2><Route size={18}/>{t.deskBusiness} <small>v{route[0].view.version}</small></h2>
        {team && roster?.directory && <span className="desk-mission">{roster.directory.purpose}</span>}
        {routes.length>1 && <select aria-label={t.deskBusiness} value={routes.indexOf(route)} onChange={e=>chooseRoute(Number(e.target.value))}>
          {routes.map((p,i)=><option key={i} value={i}>{p.map(s=>s.spec.label).join(' → ')}</option>)}
        </select>}
        {team ? <button type="button" onClick={()=>openPage('home')}>{t.deskHome}<ArrowUpRight size={15}/></button> :
          <button type="button" onClick={()=>openPage('team')}><Users size={15}/>{t.deskDuties}<ArrowUpRight size={15}/></button>}
      </header>
      <div className="desk-process">
        <div className="desk-material">
          <Layers3 size={21}/>
          <small>{team && route[0].run ? t.staffSource : t.deskProcessInput}</small>
          <button type="button" onClick={()=>select(route[0].view.key)}>{route[0].view.object.label}<ArrowUpRight size={14}/></button>
          {team && route[0].run ? recordLink(route[0].view,route[0].run.work!.request.source,t.deskSource,true) :
            <small>{t.deskRecords} · {route[0].view.rows.length}</small>}
        </div>
        {route.map(({spec,run,task,output,workflow},i)=>{
          const a = run?.work?.artifact
          const target = views.find(v=>v.object.key===spec.output && v.rows.some(r=>r.origin===run && r.id===a?.id))
          return <div className="desk-step" key={i} data-related={(active ? run && involved(run) : node===spec.role) || undefined}>
            <ArrowRight size={18}/>
            <div>
              <header><h3><b>{i+1}</b>{spec.label}</h3>
                {team && !detailed ? <span className="desk-step-result"><FileText size={14}/>
                  {a && target ? recordLink(target,a.id,target.object.label,true) : output?.label ?? spec.output}</span> :
                  roleLink(spec.role)}
              </header>
              {(home || detailed || !task || !workflow) && <p>{task && workflow ? String(task.goal) : t.studioUnbound}</p>}
              {(home || detailed) && <div className="desk-output"><FileText size={14}/>{t.deskProduces} · {output?.label ?? spec.output}
                {a && target && recordLink(target,a.id,t.deskRead,true)}
              </div>}
              {run ? <div className="desk-actors">
                {a ? <>
                  {actorButton(run,'holder')}
                  <ArrowRight size={14}/>
                  {actorButton(run,'reviewer')}
                </> : <>
                  {team && !detailed && roleLink(spec.role)}
                  <span>{taskStatus(run)}</span>
                </>}
                <button type="button" onClick={()=>locateJob(run)}>{t.deskOpen}<ChevronRight size={14}/></button>
              </div> : <div className="desk-planned">
                {team && !detailed && <><Users size={14}/>{roleLink(spec.role)}</>}
                <small>{t.deskNoRun}</small>
              </div>}
            </div>
          </div>
        })}
      </div>
      {home && preview && <p className="desk-preview" dir="auto">{preview}</p>}
      {prior && <nav className="desk-prior" aria-label={t.previousRoute}>
        <strong><HistoryIcon size={15}/>{t.previousRoute} · v{prior[0].view.version}</strong>
        {prior.map(item=><div key={item.id}>
          <ArrowRight size={15}/>
          {outputLink(item.id,item.view.object.label)}
          <span>{t.deskOwner} · {item.owner}</span><span>{t.deskReview} · {item.reviewer}</span>
          <button type="button" onClick={()=>locateJob(item.run)}>{t.deskOpen}<ChevronRight size={13}/></button>
        </div>)}
      </nav>}
      {route[0].run && (home || detailed) && <footer><Clock3 size={14}/>{t.deskRunNote}
        {route[0].run.trace[0] && <time>{new Date(route[0].run.trace[0].at*1000).toLocaleString()}</time>}
        {home && recordLink(route[0].view,route[0].run.work!.request.source,t.deskSource,true)}
      </footer>}
    </section>}
    {home && <div className="desk-stats">
      {stats.map(({key,label,icon:Icon}) => <button className={'desk-stat is-'+key} key={key} onClick={() => openPage('jobs',key)}>
        <span><Icon size={17}/>{label}</span><strong>{taskCount(key)}</strong><ArrowUpRight size={16}/>
      </button>)}
    </div>}
    {home && <section className="desk-summary">
      <div className="desk-graphs">
        <Activity runs={mine} t={t}/>
        <div className="desk-split">
          <h2>{t.deskDistribution}</h2>
          <div className="desk-ring" aria-hidden="true" style={{background:ring}}>
            <div><strong>{mine.length ? Math.round(done*100/mine.length)+'%' : '—'}</strong><small>{t.deskCompleted}</small></div>
          </div>
          <div className="desk-key">
            {mine.length ? stats.slice(1).map(s=><button className={'is-'+s.key} key={s.key} onClick={()=>openPage('jobs',s.key)}
              aria-label={s.label+' · '+taskCount(s.key)}><i/><span>{s.label}</span><b>{taskCount(s.key)}</b></button>) : <small>{t.deskNoData}</small>}
          </div>
        </div>
      </div>
      <div className="desk-next">
        <h2>{recent.length ? t.deskWaiting : t.deskLatest}</h2>
        {!attention.length && <section className="desk-placeholder"><ClipboardCheck size={28}/><span>{t.deskNoData}</span></section>}
        {attention.map(r => {
          const a = r.work?.artifact
          const target = views.find(v => v.rows.some(row => row.origin === r))
          return <div key={r.id}>
            {a ? <Portrait label={actorName(r,'holder')}/> : <Clock3 size={18}/>}
            <div><b>{titleOf(r)}</b><small>{a ? actorName(r,'holder')+' → '+actorName(r,'reviewer') : t.workPending}</small></div>
            {a && target ? recordLink(target,a.id,t.deskRead,true) : <button type="button" onClick={()=>locateJob(r)}>{t.deskOpen}<ChevronRight size={15}/></button>}
          </div>
        })}
      </div>
    </section>}
    {jobs && <div className="desk-filters">
      <input type="search" aria-label={t.deskSearch} placeholder={t.deskSearch} value={query} onChange={e=>{selectJob('');search(e.target.value)}}/>
      {stats.map(({key,label})=><button key={key} aria-pressed={filter===key} onClick={()=>{selectJob('');setFilter(key)}}>{label} · {taskCount(key)}</button>)}
    </div>}
    {missingJob && <div className="desk-missing-job" role="status">{t.deskMissingJob}
      <button type="button" onClick={()=>openPage('jobs')}>{t.deskAllActivity}</button></div>}
    {(((home || team) && !route) || jobs) && chosen && !!path.length && <section className="desk-handoff">
      <header>
        <h2><Route size={17}/>{t.deskPath}</h2>
        {!jobs ? <button type="button" className="desk-more" onClick={()=>locateJob(chosen)}>
          {t.deskAllActivity}<ArrowUpRight size={15}/></button> :
        <select aria-label={t.deskTraceJob} value={chosen.id} onChange={e=>selectJob(e.target.value)}>
          {choices.map(r => <option key={r.id} value={r.id}>{titleOf(r)} · {r.id.slice(-6)}</option>)}
        </select>}
      </header>
      {preview && <p className="desk-preview" dir="auto">{preview}</p>}
      <div className="desk-route">
        {origin && !origin.row.origin && <div className="desk-origin">
          <Layers3 size={19}/><strong>{origin.view.object.label}</strong>
          {recordLink(origin.view, origin.row.id, t.deskSource, true)}
        </div>}
        {path.map(r=>{
          const owner = r.work!.artifact
          const started = r.trace?.[0]?.at
          return <div key={r.id} className="desk-hop">
            <ArrowRight size={18}/>
            <button type="button" className={'is-'+workState(r)} onClick={()=>locateJob(r)}>
              <strong>{titleOf(r)}<ArrowUpRight size={14}/></strong>
              {owner ? <span><Portrait label={actorName(r,'holder')}/>{actorName(r,'holder')}
                <ArrowRight size={14}/>{actorName(r,'reviewer')}</span> : <span>{taskStatus(r)}</span>}
              <small>{started != null ? new Date(started*1000).toLocaleString() : r.id.slice(-6)}</small>
            </button>
          </div>
        })}
      </div>
    </section>}
    {home && current && <header className="staff-toolbar">
      <h2><Network size={17}/>{t.deskTeam}</h2><ChartMode t={chartCopy} detailed={detailed} change={setDetailed}/>
    </header>}
    {team && company && chart && targets.length>0 && (roster || lookup) && (needsLookup || lookup || detailed) &&
      <details className="staff-lookup" key={[company.organizationId,chart.at,chart.version].join('/')}
        open={!!lookup || !!needsLookup}>
        <summary><Users size={15}/>{chartCopy.deptRead}<ChevronDown size={14}/></summary>
        <form onSubmit={event=>{
          event.preventDefault()
          const fields = new FormData(event.currentTarget)
          const role = String(fields.get('unit'))
          const workspaceId = String(fields.get('workspace')).trim()
          if (!workspaceId || !targets.some(n=>n.id===role)) return
          highlight('')
          chooseScope({company,chart,workspaceId,role})
        }}>
          <label>{t.staffUnit}<select name="unit" defaultValue={lookup?.role ?? planned.find(id=>!roster?.people.has(id)) ?? planned[0]}>
            {targets.map(n=><option key={n.id} value={n.id}>{n.label} · {n.kind}{
              targets.some(v=>v.id!==n.id && v.label===n.label && v.kind===n.kind) && ' · '+n.id}</option>)}
          </select></label>
          <label>{chartCopy.keyWorkspace}<input name="workspace" required list="team-spaces" autoComplete="off"
            pattern="wsp_[0-7][0-9a-hjkmnp-tv-z]{25}" placeholder="wsp_…"
            defaultValue={lookup?.workspaceId ?? (roster?.spaces.length===1 ? roster.spaces[0] : '')}/></label>
          <datalist id="team-spaces">{roster?.spaces.map(id=><option key={id} value={id}/>)}</datalist>
          <button type="submit" disabled={!roster}>{roster ? t.staffCheck : chartCopy.working}</button>
          {lookup && <button type="button" onClick={()=>{ highlight(''); chooseScope(undefined) }}>{t.staffReset}</button>}
        </form>
        {lookup && roster && <small role="status">{name(lookup.role)} · {lookup.workspaceId} · {
          roster.people.has(lookup.role) ? t.staffChecked : t.staffNotConfirmed}</small>}
      </details>}
    {(home || team) && !!roster?.groups.length && <DepartmentCards roster={roster} selected={active} name={name} runs={mine} t={t}
      detailed={detailed} select={selectPerson} participants={participants} steps={route ?? []}/>}
    {!jobs && !library && <div className={'bp-studio-content'+(processing ? ' desk-record-board' : '')} ref={content}>
      {team && node && <div className="desk-row-count desk-person">
            <strong>{name(node)} · {t.deskAll} {visible.length}</strong>
            {active && <span>{t.deskOwner} {visible.filter(r=>participants.get(r)?.holder===active).length} · {t.deskReview} {visible.filter(r=>participants.get(r)?.reviewer===active).length}</span>}
            <button onClick={()=>highlight('')}>{t.deskClear}</button>
          </div>}
      {!processing && <details className="bp-studio-chart" ref={map} key={home || team ? 'organization' : page} open={home || team}
        onToggle={e=>{if (e.target===e.currentTarget) setMapOpen(e.currentTarget.open)}}>
        <summary><Network size={17}/>{staff.length ? t.staffRelations : chartCopy.chartMap}{chart?.version && <small>v{chart.version}</small>}<ChevronDown size={16}/></summary>
        {chart && current ? <>
          {(team || home) && company ? <TeamMap key={chart.revision + '-' + chart.at} chart={chart} company={company}
            roles={roles} roster={roster?.people ?? new Map()} detailed={detailed}
            compare={mapOpen}
            t={t} node={node} select={selectNode} chartCopy={chartCopy} accessFailed={accessFailed}/> :
          <ChartMap chart={current} roles={roles} roster={roster?.people} detailed={detailed} t={chartCopy} selected={node} select={selectNode} />}
          <small>{chartCopy.chartActive} · {new Date(chart.at * 1000).toLocaleString()} · {t.studioMapHint}</small>
        </> : <section className="desk-placeholder">
          <Network size={38} aria-hidden="true" />
          <span>{chart === undefined ? t.loading : chart === null ? chartCopy.chartUnknown : chartCopy.chartNone}</span>
          {chart && company?.role === 'admin' && <a href={companyHref.split('#')[0] + '#chart'}>
            {chartCopy.chartTitle}<ArrowUpRight size={15}/></a>}
        </section>}
      </details>}
      {roster?.unavailable.map(role=><p key={role}>{name(role)} · {t.deskUnavailable}</p>)}
      {team && current && <p>{t.deskHint}</p>}
      {!team && <div>
      {missingRecord && refreshing ? <p role="status">{t.loading}</p> :
        replacement && view ? <section className="desk-migrated" role="status">
          <div><HistoryIcon size={18}/><b>v{replacement.version}</b><ArrowRight size={16}/><b>v{view.version}</b></div>
          <p>{t.studioMigratedRecord}</p>
          {recordLink(view,replacement.id,t.studioOpenCurrent,true)}
        </section> :
        missingRecord ? <p role="status" className="bp-problems">{t.studioMissingRecord}</p> :
        !view ? <section><h2>{t.studioEmpty}</h2><p>{t.workNeed_model}</p>
        <button className="primary-button" disabled={locked} onClick={() => navigate('model')}>{t.model} <ArrowRight size={16}/></button></section>
      : <details key={page + ':' + view.key} className="desk-data" open={!home || !view.rows.length}>
        <summary className="desk-caption"><Layers3 size={16}/>{home ? view.object.label : t.workRecord} · {view.rows.length}<ChevronDown size={16}/></summary>
        {canFilter && <RecordFilters view={view} t={t} filter={criteria} result={result}
          set={setCriteria} active={Object.values(criteria).some(v=>v!==undefined && v!=='')}/>}
        {showTotals && view.matrix &&
          <RecordMatrix view={view} t={t} records={contexts} open={(v,id)=>select(v.key,'#'+recordId(v,id))}
            locate={id=>select(view.key,'#'+recordId(view,id))}/>}
        {showTotals && view.latest &&
          view.rows.every(r=>contexts.get(view)?.get(r.id)?.paused===false) &&
          <LatestRates key={JSON.stringify([company?.organizationId,subject,view.version,view.key])} view={view} t={t} locate={id=>select(view.key,'#'+recordId(view,id))}/>}
        {showTotals && view.windows &&
          <ObservationWindows view={view} t={t} locate={id=>select(view.key,'#'+recordId(view,id))}/>}
        {processing && <div className="desk-filters" role="group" aria-label={t.recordState}>
          <button type="button" aria-pressed={!selectedState} onClick={()=>setStateFilter('')}>{t.recordAll} · {view.rows.length}</button>
          {view.object.states.map(s=><button key={s.key} type="button" aria-pressed={s.key===selectedState}
            disabled={!counts.has(s.key)} onClick={()=>setStateFilter(s.key)}>
            {stateName(s.key)} · {counts.get(s.key) ?? 0}
          </button>)}
        </div>}
        {!home && <RecordComparison key={JSON.stringify([view.version,subject,view.key,selection.group])}
          requested={selection.group} listReceipt={listReceipt} data={data}
          company={company===undefined ? undefined : allowed ? company : null} subject={subject} revision={data.revision} refreshing={refreshing}
          contexts={contexts} openSource={(key,id)=>select(key,'#'+recordId(view,id))}
          view={view} t={t} initial={view.rows.find(r=>located(view,r.id))?.id ?? ''}
          locate={id=>select(view.key,'#'+recordId(view,id),selection.group)}/>}
        {layout === null && <p role="status" className="bp-problems">{t.studioFallback}</p>}
        {(!view.actions.length || view.actions.some(a => !a.spec.fromWorkflow)) &&
          <details className="bp-grid bp-entry" open={!view.rows.length}>
            <summary>{t.newRecord} · {view.object.label}</summary>
            {recordForm(view,contexts)}
          </details>}
        {!configured && <p>{t.studioFree}</p>}
        {view.actions.map(({spec:a,workflow,output,task}) =>
          <div className="bp-studio-route" key={a.label}>
            <h3><Route size={16}/>{a.label}</h3>
            <p>{roleLink(a.role)} → {output?.label ?? a.output}</p>
            {workflow && task ? <details>
              <summary>{t.flow_goal} · {t.flow_acceptance}</summary>
              <dl><dt>{t.flow_goal}</dt><dd>{String(task.goal)}</dd>
                <dt>{t.flow_acceptance}</dt><dd>{String(task.acceptance)}</dd>
                <dt>{t.workFields}</dt><dd>{a.fields.map(k => view.columns.find(f => f.key === k)?.label ?? k).join(' · ')}</dd>
                <dt>{t.workSkill}</dt><dd>{a.skill} · {a.skillVersion}</dd>
                <dt>{t.studioTrace}</dt><dd>{a.fromWorkflow && a.fromWorkflow+' → '}{a.workflow} · v{workflow}</dd>
              </dl>
            </details> : <button disabled={locked} onClick={() => navigate('workflow')}>{t.studioUnbound} · {a.workflow}</button>}
          </div>)}
        {!view.rows.length && <p>{t.studioNoRows}</p>}
        {layout?.kind === 'Table' && view.rows.some(row => row.values) &&
          <div className="bp-scroller" role="region" tabIndex={0} aria-label={view.object.label}>
            <table><thead><tr><th>{t.workRecord}</th>
              {layout.slots.map(({field}) => <th key={field.key} scope="col">{field.label}</th>)}
            </tr></thead><tbody>
              {rows.map(row => row.values && <tr key={row.id} id={recordId(view, row.id)} tabIndex={-1}
                className={located(view,row.id) ? 'is-located' : undefined}>
                <th scope="row"><a href={'#actions-' + row.id}>{row.id.slice(-6)} ↘</a></th>
                {layout.slots.map(({field}) => <td key={field.key}>{fieldLink(view,row,field) ?? displayValue(view,field,row.values?.[field.key])}</td>)}
              </tr>)}
            </tbody></table>
          </div>}
        {rows.map(row => {
          const ticket = row.origin && studioTicket(row.origin, queue, company)
          const anchor = row.values && layout?.kind === 'Table' ? 'actions-' + row.id : recordId(view, row.id)
          const context = contexts?.get(view)?.get(row.id)
          const paused = context?.paused
          const groups=contexts && !refreshing && !home && context?.members.some(m=>m.multiple)
            ? referenceGroups(data,contexts,view,row.id) : []
          const outgoing=context?.outgoing.filter(link=>!link.group || home) ?? []
          const steps = processing && context ? view.object.transitions.filter(s=>s.from===row.state) : []
          const card = !home && context && !refreshing && (timelineFields.size>0 || view.rates) && layout
          const headings = card ? card.slots.filter(s=>s.kind==='Heading' && !timelineFields.has(s.field)) : []
          return <article key={row.id} id={anchor} tabIndex={-1}
            className={selection.hash==='#'+anchor ? 'is-located' : undefined}>
            <header><small title={row.id}>{view.object.label} · {row.id.slice(-6)}</small><strong>{row.origin ? t.deskReviewed : stateName(row.state)}</strong></header>
            {paused && <p role="status">{t.held}</p>}
            {card && row.values && <>
              {headings.length>0 && <Values view={view} values={row.values} layout={{...card,slots:headings}}
                fieldLink={field=>fieldLink(view,row,field)}/>}
              {view.rates && <RecordRates view={view} values={row.values} t={t}/>}
              {view.timeline && <RecordTimeline view={view} values={row.values} fieldLink={field=>fieldLink(view,row,field)} t={t}/>}
            </>}
            {!!steps.length && <div className="desk-actions" role="group" aria-label={t.recordNext}>
              {steps.map(step=>{
                const blockers = transitionBlockers(step.when,view.columns,row.values,linkedStates,view.version)
                const disabled = locked || paused || refreshing || blockers?.length!==0
                return <div key={step.key}>
                  <button type="button" data-transition={step.key} disabled={disabled} onClick={()=>{
                    if (disabled) return
                    setStateFilter('')
                    write({kind:'advance',id:row.id,transition:step.key})
                  }}>{actionName(step.key)} <ArrowRight size={14}/><span>{stateName(step.to)}</span></button>
                  {!blockers && <small>{t.recordRequires} {t.recordUnavailable}</small>}
                  {blockers?.map(rule=>{
                    const field = view.columns.find(f=>f.key===rule.field)!
                    const state = rule.kind==='referenceStateIn' && linkedStates?.get(String(row.values?.[field.key]))
                    return <small key={rule.field}>{t.recordRequires} {field.label}
                      {rule.kind==='choiceIn' && ' · '+rule.options.map(v=>displayValue(view,field,v)).join(' / ')}
                      {state && rule.kind==='referenceStateIn' && (rule.states.includes(state.state)
                        ? ' · '+t.recordRecheck
                        : <> · {state.labels.get(state.state)} → {rule.states.map(s=>state.labels.get(s)).join(' / ')}</>)}
                    </small>
                  })}
                </div>
              })}
            </div>}
            {groups.map(group=>{
              const target=group.view, members=group.rows
              if (!target || !members) return <p key={group.key}>{group.via} · {t.outputIncompleteGroup}</p>
              const same=members.every(r=>r.at===members[0].at) && members[0].at
              return <div className="desk-saved-group" key={group.key}>
                <div><Layers3 size={16}/><strong>{group.via} · {members.length}</strong>
                  {same && <time dateTime={same}><Clock3 size={14}/>{group.clock} · {same}</time>}
                  <button type="button" disabled={locked} onClick={()=>select(target.key,'',{key:group.key})}>
                    <ListChecks size={16}/>{t.deskCompareLists}<ArrowUpRight size={14}/>
                  </button>
                  {group.peer && <button type="button" className="desk-pair-link" disabled={locked}
                    onClick={()=>select(target.key,'',{key:group.key,peer:group.peer})}>
                    <GitCompareArrows size={16}/>{t.deskCompareWith} · {group.peer.label}
                  </button>}
                </div>
                <details>
                  <summary>{target.object.label} · {t.details}</summary>
                  <ol>{members.map(m=><li key={m.id}>{recordLink(target,m.id,m.title+' · '+m.id.slice(-6),true)}
                    {!same && m.at && <time dateTime={m.at}>{m.at}</time>}<small>{m.state}</small>
                  </li>)}</ol>
                </details>
              </div>
            })}
            {context && (!!outgoing.length || !!context.incoming.length) && <div className="desk-related">
              {(['outgoing','incoming'] as const).map(side=>(side==='outgoing' ? outgoing : context.incoming).map((ref,i)=>
                <div key={side+i}>
                  <span>{side==='outgoing' ? t.recordUses : t.recordUsedBy} · {ref.via}</span>
                  {recordLink(ref.view,ref.id,ref.title)}
                </div>))}
            </div>}
            {context && !!context.instance.history.length && <details className="desk-record-history">
              <summary><HistoryIcon size={15}/>{t.details} · {context.instance.history.length}</summary>
              <ol>{context.instance.history.map(step=><li key={step.revision}>
                #{step.revision} · {actionName(step.transition)} → {stateName(step.state)}
              </li>)}</ol>
            </details>}
            {row.origin && row.origin.work?.artifact && <>
              <div className="desk-pair"><Portrait label={actorName(row.origin,'holder')}/>{actorName(row.origin,'holder')}<ArrowRight size={15}/><Portrait label={actorName(row.origin,'reviewer')}/>{actorName(row.origin,'reviewer')}</div>
              {company && ticket && <DeliveryPanel key={JSON.stringify([ticket.key,ticket.revision,data.revision])}
                company={company} ticket={ticket} accessFailed={accessFailed} run={row.origin} view={view} t={t} chartCopy={chartCopy}/>}
            </>}
            {row.values && layout?.kind !== 'Table' && <Values view={view} values={row.values}
              layout={card ? {...card,slots:card.slots.filter(s=>s.kind!=='Heading' && !timelineFields.has(s.field))} : layout}
              fieldLink={field=>fieldLink(view,row,field)}/>}
            {view.actions.filter(({spec:a}) => (a.fromWorkflow ?? undefined) === row.origin?.flow).map(({spec:a,workflow,permission}) =>
              <details key={a.label}>
                <summary>{a.label} → {current?.nodes.find(n=>n.id===a.role)?.label ?? a.role}</summary>
                {!workflow ? <p>{t.studioUnbound}</p> :
                  <form onSubmit={e => {
                    e.preventDefault()
                    const key = permission ? String(new FormData(e.currentTarget).get('key') ?? '').trim() : crypto.randomUUID()
                    const change = studioRequest(view, row.id, a.label, key)
                    if (!locked && change) write(change)
                  }}>
                    {permission && <>
                      <p>{t.workPermission} · {permission.action} · {t.workLimit} {permission.amount}</p>
                      <label>{t.workAuthorizedKey}<input required pattern=".*\S.*" disabled={locked} name="key" autoComplete="off"/></label>
                    </>}
                    <p>{t.workFields} · {a.fields.map(k => view.columns.find(f => f.key === k)?.label ?? k).join(' · ')}</p>
                    {row.origin && <p>{t.workOptional}</p>}
                    <p>{t.workScope}</p>
                    {studioRequest(view, row.id, a.label, 'preview') ?
                      <button disabled={locked} className="primary-button">{t.workCreate}<ArrowRight size={15}/></button> :
                      <p>{t.unavailable_work_field}</p>}
                  </form>}
              </details>)}
          </article>
        })}
      </details>}
      </div>}
    </div>}
    {!library && !processing && <aside className="desk-inbox">
      <header><h2><Inbox size={17}/>{team && node ? name(node)+' · ' : ''}{t.studioTrail}</h2>
        {!jobs && <button onClick={()=>openPage('jobs')}>{t.deskAllActivity}<ArrowUpRight size={14}/></button>}</header>
      {queue === null && <p role="status">{chartCopy.dispatch_unconfirmed}</p>}
      {!mine.length && <section className="desk-placeholder">
        <div aria-hidden="true"><Layers3/><ArrowRight size={17}/><Users/><ArrowRight size={17}/><FileText/></div>
        <span>{t.workEmpty}</span>
      </section>}
      {!visible.length && !!mine.length && <p>{t.deskUnmatched}</p>}
      {visible.map((run,index) => {
        const { request, artifact } = run.work!
        const flow = data.workflows.versions.find(v => v.revision === request.workflow)
        const step = workNode(flow?.graph)
        const source = parents.get(run)
        const title = data.versions.find(v => v.revision === request.version)?.definition.objects.find(o => o.key === request.output)?.label
        const input = inputRow(run,views)?.view
        const targets = documents.filter(v => v.version === request.version && v.rows.some(r => r.origin === run))
        const ticket = studioTicket(run, queue, company)
        const linked = children.get(run) ?? []
        const id = unique.get(run.id)===run ? 'work-'+run.id : undefined
        return <article tabIndex={-1} key={id ?? index} id={id} aria-current={id && run.id===destination ? 'true' : undefined}>
          <header><h3>{title ?? request.output}</h3>
            <strong className={'desk-badge is-' + workState(run)}>{taskStatus(run,ticket)}</strong>
          </header>
          {artifact && <div className="desk-pair">
            <Portrait label={actorName(run,'holder')}/><span>{actorName(run,'holder')}<small>{t.deskOwner}</small></span>
            <ArrowRight size={17}/><Portrait label={actorName(run,'reviewer')}/><span>{actorName(run,'reviewer')}<small>{t.deskReview}</small></span>
          </div>}
          <div className="desk-jump">
            {input && recordLink(input, request.source, t.deskSource)}
            {artifact && targets.map(v => <div key={v.key}>{recordLink(v, artifact.id, t.deskRead)}</div>)}
          </div>
          {run.decisions?.map(({binding:b})=><div key={b.activation}>
            <p>{t.workPermission} · {b.action} · {t.workLimit} {b.amountMinor}</p>
            <p>{t.workKey} · {b.object} · {t.workRun} <code>{run.id}</code></p>
          </div>)}
          <p>{t.studioRole} · {roleLink(String(step?.action.role ?? '—'))}</p>
          {run.result == null && run.deadline != null &&
            <p>{t.deadline} · <time dateTime={new Date(run.deadline * 1000).toISOString()}>{new Date(run.deadline * 1000).toLocaleString()}</time></p>}
          {ticket && <>
            <ol className="desk-path" tabIndex={0} aria-label={chartCopy.dispatchHistory}>
              {ticket.movements.map((status,i) => {
                const back = status === 'queued' && ticket.movements[i-1] === 'in_review'
                const waiting = status==='completed' && workState(run)!=='completed'
                const Stage = waiting ? Hourglass : back ? Undo2 : stages.get(status) ?? CircleDashed
                const label = waiting ? t.deskPendingDelivery : back ? t.studioReturned : movement(status)
                return <li key={i}
                  className={back ? 'returned' : status === 'completed' && !waiting ? 'complete' : status === 'failed' ? 'failed' : ''}>
                  <Stage size={13} aria-hidden="true"/><span>{label}</span>
                </li>
              })}
            </ol>
            {ticket.observedAt != null && <small>{t.studioObserved} · <time dateTime={new Date(ticket.observedAt*1000).toISOString()}>
              {new Date(ticket.observedAt*1000).toLocaleString()}</time></small>}
          </>}
          {source && transferLink(source,run,true)}
          {linked.map(next=>transferLink(run,next,false))}
          <details><summary>{t.studioTrace}</summary>
            <small>{source?.flow ?? request.view} → {run.flow} · v{request.workflow}</small>
            {flow && <p>{t.workLimit} · {flow.graph.limits.budgetMinor}</p>}
            {ticket && <>
              <p>{chartCopy.dispatchTicket} · <code>{ticket.ticket}</code></p>
              <p>{chartCopy.chartMap} · v{ticket.chartVersion} · {ticket.departmentId}</p>
              {ticket.runs.map(id => <code key={id}>{id}</code>)}
            </>}
            <p>{t.workInput} · v{request.version} <code>{request.source}</code></p>
            <p>{t.workFields} · {request.fields.join(' · ')}</p>
            {ticket && artifact && input && <p>{t.studioCitedFields} · {input.columns
              .filter(f=>artifact.source.fields.includes(f.key)).map(f=>f.label).join(' · ')}</p>}
            <p>{t.workSkill} · {request.skill} / {request.skillVersion}</p>
            <code>{run.id}</code>
            {run.trace.map((x,i) => <p key={i}>{x.step} · {traceOutcome(t, x.outcome)} · {new Date(x.at * 1000).toLocaleString()}</p>)}
            {artifact && <>
              <p>{t.workReviewed} · {artifact.holder} → {artifact.reviewer}</p>
              <p>{t.workProof} · {artifact.run} / {artifact.fence} / {artifact.approval}</p>
              <code>{artifact.id}</code>
            </>}
          </details>
        </article>
      })}
    </aside>}
  </div>
}
