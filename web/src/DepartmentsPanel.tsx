import { useEffect, useRef, useState } from 'react'
import { ChevronDown, UsersRound } from 'lucide-react'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { organizationChart } from './chart'
import type { Chart } from './chart'
import { assignments, department } from './departments'
import type { Decision, Department, Mapping } from './departments'

type Props = { company: CompanyDetail; t: Record<string, string>; reload: () => void }
type Review = { chart: Chart; view: Department }

export function DepartmentsPanel({ company, t, reload }: Props) {
  const [workspace, setWorkspace] = useState('')
  const [node, setNode] = useState('')
  const [review, setReview] = useState<Review>()
  const [lead, setLead] = useState('')
  const [member, setMember] = useState('')
  const [routing, setRouting] = useState<Mapping['routing']>('open')
  const [ids, setIds] = useState(new Map<string, string>())
  const [pending, setPending] = useState<Decision>()
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function run(command?: Decision) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setNotice('')
    setReview(undefined)
    if (command) setPending(command)
    try {
      const view = await department(company, workspace, node, controller.signal, command)
      const graph = await organizationChart(company, controller.signal)
      if (controller.signal.aborted) return
      if (view.version !== graph.version || !graph.active) throw new CompanyError(409, 'chart_conflict')
      setReview({ chart: graph.active, view })
      setLead(view.mapping?.leaderRelation ?? '')
      setMember(view.mapping?.memberRelation ?? '')
      setRouting(view.mapping?.routing ?? 'open')
      setIds(new Map(view.mapping?.parties.map(p => [p.node, p.id])))
      if (view.state === 'pending' && view.requestId && view.mappedVersion) {
        setPending({ requestId: view.requestId, expectedRevision: view.revision, version: view.mappedVersion, mapping: view.mapping })
      } else setPending(undefined)
    } catch (e) {
      if (controller.signal.aborted) return
      if (e instanceof CompanyError && (e.status === 401 || e.message === 'account_changed')) {
        reload()
        return
      }
      if (e instanceof CompanyError && e.status < 500) setPending(undefined)
      setNotice(e instanceof CompanyError && t[e.message] ? t[e.message] : t.department_unconfirmed)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  const view = review?.view
  const chart = review?.chart
  const unit = chart?.nodes.find(n => n.id === node)
  const incoming = chart?.edges.filter(e => e.target === node) ?? []
  const sources = assignments(incoming, node, lead, member)
  const leaders = incoming.filter(e => e.kind === lead)
  const relations = chart?.relations.map(r => <option key={r.kind}>{r.kind}</option>)
  const allowed = lead && member && lead !== member && leaders.length === 1 && !sources.includes(node)
  const send = (mapping: Mapping | null) => {
    if (view) void run({ requestId: crypto.randomUUID(), version: view.version, expectedRevision: view.revision, mapping })
  }
  const reset = () => { setReview(undefined); setNotice('') }
  return <details className="employee-keys chart-panel department-panel" aria-busy={busy}>
    <summary><UsersRound size={19} />{t.deptTitle}<ChevronDown size={18} /></summary>
    <p>{t.deptIntro}</p>
    <form className="employee-fields" onSubmit={e => { e.preventDefault(); void run() }}>
      <div className="chart-entry">
        <label>{t.keyWorkspace}<input name="workspace" placeholder="wsp_…" value={workspace} required
          disabled={busy || !!pending} onChange={e => { reset(); setWorkspace(e.target.value.trim()) }} /></label>
        <label>{t.deptNode}<input name="node" value={node} required
          disabled={busy || !!pending} onChange={e => { reset(); setNode(e.target.value) }} /></label>
        <button className="company-link" disabled={busy}>{busy ? t.working : t.deptRead}</button>
      </div>
    </form>
    {notice && <p role="alert">{notice}</p>}
    {pending && !busy && <button className="company-link" onClick={() => void run(pending)}>{t.repeat} · {pending.requestId}</button>}
    {view && chart && <div className="department-review">
      <h3>{unit?.label ?? node} · {t.chartActive} #{view.version}</h3>
      <div role="status" className="company-notice">
        <strong>{t['dept_' + view.state]}</strong>
        {view.state === 'matched' && <p>{view.ready ? t.deptReady : t.deptBlocked}</p>}
        {view.differences.length > 0 && <p>{t.deptDelta} · {view.differences.map(k => t['delta_' + k] ?? k).join(' · ')}</p>}
      </div>
      <dl>
        <div><dt>{t.deptId}</dt><dd><code>{view.departmentId ?? '—'}</code> · #{view.revision}</dd></div>
        <div><dt>{t.deptExternal}</dt><dd><code>{view.externalId}</code></dd></div>
        {view.departmentId && <>
          <div><dt>{t.deptActual}</dt><dd>{view.name} · {view.routing}</dd></div>
          <div><dt>{t.deptLeader}</dt><dd><code>{view.leader?.id ?? '—'}</code></dd></div>
          <div><dt>{t.deptMembers}</dt><dd>{view.members.map(p => <code key={p.id}>{p.id}</code>)}</dd></div>
        </>}
      </dl>
      {!pending && view.state !== 'archived' && (unit ? <form className="employee-fields" onSubmit={e => {
        e.preventDefault()
        if (allowed) send({ leaderRelation: lead, memberRelation: member, routing, parties: sources.map(source => ({ node: source, id: ids.get(source) ?? '' })) })
      }}>
        <h3>{t.deptDesired}</h3>
        <div className="chart-entry">
          <label>{t.deptLeadEdge}<select required value={lead} onChange={e => setLead(e.target.value)}><option value="">—</option>{relations}</select></label>
          <label>{t.deptMemberEdge}<select required value={member} onChange={e => setMember(e.target.value)}><option value="">—</option>{relations}</select></label>
          <label>{t.deptRouting}<select value={routing} onChange={e => setRouting(e.target.value === 'open' ? 'open' : 'leader')}>
            <option value="open">{t.deptOpen}</option><option value="leader">{t.deptRouteLeader}</option>
          </select></label>
        </div>
        {allowed ? sources.map(source => <label key={source}>
          {source === leaders[0].source ? t.deptLeader : t.deptMember} · {chart.nodes.find(n => n.id === source)?.label} <code>{source}</code>
          <input name={source} required placeholder={source === leaders[0].source ? 'agt_…' : 'agt_… / mem_…'}
            value={ids.get(source) ?? ''} onChange={e => setIds(new Map(ids).set(source, e.target.value.trim()))} />
        </label>) : <p>{t.deptEdges}</p>}
        <button className="primary-button" disabled={!allowed || busy}>{t.deptConfirm} · #{view.revision}</button>
      </form> : view.departmentId ? <>
        <p>{t.deptArchiveHint}</p>
        <button className="company-link" onClick={() => send(null)}>{t.deptArchive} · #{view.revision}</button>
      </> : <p>{t.deptMissing}</p>)}
      {view.work.length > 0 && <section><h3>{t.deptWork}</h3>{view.work.map(w => <article key={w.id}>
        <code>{w.id}</code> · {w.status} · <strong>{t['dept_' + w.decision]}</strong>
      </article>)}</section>}
    </div>}
  </details>
}
