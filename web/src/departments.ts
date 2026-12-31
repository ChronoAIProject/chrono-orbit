import { companyCall, CompanyError, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import type { Chart } from './chart.ts'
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
