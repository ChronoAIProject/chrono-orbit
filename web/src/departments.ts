import { companyCall, CompanyError, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import type { Chart, ChartView } from './chart.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export type Mapping = {
  leaderRelation: string; memberRelation: string; routing: 'open' | 'leader'
  parties: { node: string; id: string }[]
}
export type Decision = { requestId: string; expectedRevision: number; version: number; mapping: Mapping | null }
type Party = { type: 'agent' | 'member'; id: string }
export type Department = {
  issuer: string; organizationId: string; workspaceId: string; subject: string; node: string
  version: number; mappedVersion: number | null; requestId: string | null; revision: number; mapping: Mapping | null
  departmentId: string | null; externalId: string; name: string | null; routing: string | null
  leader: Party | null; members: Party[]; ready: boolean; differences: string[]
  state: 'unmapped' | 'diverged' | 'archived' | 'matched' | 'pending'
  work: { id: string; status: string; decision: 'wait' | 'reassigned' | 'continue' | 'terminal' }[]
}

export function assignments(edges: Chart['edges'], node: string, leader: string, member: string) {
  return [...new Set(edges.filter(e => e.target === node && (e.kind === leader || e.kind === member)).map(e => e.source))]
}

type Binding = {workspaceId:string;departmentId:string;chartVersion:number}

// Never substitute a suggested workspace for conflicting dispatches. An
// explicit selection narrows the lookup but keeps all known bindings in it.
export function rosterTarget(tickets: Binding[], suggested?: string, selected?: string) {
  const matching = selected ? tickets.filter(t=>t.workspaceId===selected) : tickets
  const first = matching[0]
  if (first) {
    if (!first.workspaceId || !first.departmentId || matching.some(t=>t.workspaceId!==first.workspaceId ||
        t.chartVersion!==first.chartVersion || t.departmentId!==first.departmentId)) return
    return {workspaceId:first.workspaceId,ticket:first}
  }
  const workspaceId = selected || suggested
  if (workspaceId) return {workspaceId,ticket:undefined}
}

// A dispatch identifies the department to look up, not the people currently in it.
export function departmentRoster(chart: ChartView, ticket: Binding,
  node: string, department: Department) {
  if (chart.version !== ticket.chartVersion || !ticket.departmentId || ticket.departmentId !== department.departmentId) return null
  return mappedRoster(chart,ticket.workspaceId,node,department)
}

// The first lookup can precede any dispatch. The company endpoint resolves
// the department for this exact workspace and node under the current admin.
export function mappedRoster(chart: ChartView, workspaceId: string, node: string, department: Department) {
  const {mapping, members, leader} = department
  const aligned = department.state === 'matched' && department.differences.length === 0
  const ineligible = department.state === 'diverged' && !department.ready &&
    department.differences.length === 1 && department.differences[0] === 'eligibility'
  if (!mapping || !chart.active || !leader || (!aligned && !ineligible) || department.routing !== mapping.routing ||
      chart.subject !== department.subject || chart.organizationId !== department.organizationId || chart.issuer !== department.issuer ||
      !chart.version || chart.version !== department.version || chart.version !== department.mappedVersion ||
      !workspaceId || workspaceId !== department.workspaceId || !department.departmentId ||
      mapping.leaderRelation === mapping.memberRelation ||
      node !== department.node || department.name !== chart.active.nodes.find(n => n.id === node)?.label) return null
  const expected = assignments(chart.active.edges,node,mapping.leaderRelation,mapping.memberRelation)
  const heads = chart.active.edges.filter(e=>e.target===node && e.kind===mapping.leaderRelation)
  const ids = new Set(members.map(p=>p.id))
  if (heads.length!==1 || ids.size!==members.length || leader.type!=='agent') return null
  ids.add(leader.id)
  const result = new Map<string,string>()
  for (const person of mapping.parties) {
    const head = heads[0].source===person.node
    if (!expected.includes(person.node) || !ids.delete(person.id) || result.has(person.node) ||
      head !== (person.id===leader.id) || !/^(agt|mem)_/.test(person.id) ||
      members.some(m=>m.id===person.id && m.type!==(person.id.startsWith('agt_')?'agent':'member'))) return null
    result.set(person.node,head ? mapping.leaderRelation : mapping.memberRelation)
  }
  return !ids.size && expected.length===result.size ? result : null
}

export async function department(company: CompanyDetail, workspace: string, node: string, signal: AbortSignal,
  decision?: Decision, request = fetch): Promise<Department> {
  if (!/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(workspace) || !node || node.trim() !== node ||
      node === '.' || node === '..' || (decision && !uuid(decision.requestId))) {
    throw new CompanyError(400, 'invalid_department')
  }
  const { subject, issuer, organizationId } = company
  const path = companyPath(organizationId) + '/workspaces/' + workspace + '/departments/' + encodeURIComponent(node)
  const v: Department = await companyCall(path, subject, signal, request, decision && { ...decision, issuer, subject })
  if (v?.subject !== subject || v.issuer !== issuer || v.organizationId !== organizationId ||
      v.workspaceId !== workspace || v.node !== node || !Number.isSafeInteger(v.revision) || v.revision < 0 ||
      !Number.isSafeInteger(v.version) || v.version < 1 || !Array.isArray(v.differences) ||
      !Array.isArray(v.members) || !Array.isArray(v.work) || typeof v.ready !== 'boolean' ||
      !['unmapped', 'diverged', 'archived', 'matched', 'pending'].includes(v.state) ||
      (v.ready && (!v.departmentId || v.state !== 'matched' || v.differences.length || v.version !== v.mappedVersion)) ||
      (decision && (v.requestId !== decision.requestId || v.mappedVersion !== decision.version))) {
    throw new CompanyError(503, 'department_unconfirmed')
  }
  return v
}
