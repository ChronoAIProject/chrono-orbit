import type { CompanyDetail } from './companies.ts'
import type { KeyView } from './employeeKeys.ts'
import type { ChartView } from './chart.ts'
import type { Department } from './departments.ts'
import { validClaimValue as label, validServiceAccountSubject as uuid } from './permissions.ts'

// An operator's display directory has no authority to grant access or assign work.
// A service name is a dictionary entry. Access requires a separate scoped receipt.
type Operation = { id: string; label: string }
type Service = { id: string; label: string; operations: Operation[] }
type Readback = { departmentId: string; revision: number; at: number; until: number; service: Service }
export type Person = {
  node: string; agentId: string; position: string; duty: string; self?: boolean
  execution?: { backend: string; model: string; run: string; at: number; version: number }
  readback?: Readback
}
export type Directory = Pick<CompanyDetail,'issuer'|'subject'|'organizationId'> & {
  version: number; workspaceId: string; purpose: string; services: Service[]
  departments: { name: string; mission: string; staff: Person[] }[]
}

function fields(item: object, allowed: string) {
  return !!item && typeof item === 'object' && !Array.isArray(item) &&
    Object.keys(item).every(key => allowed.split(' ').includes(key))
}
function positive(n: number) { return Number.isSafeInteger(n) && n > 0 }
function distinct<T>(values: T[], key: (v: T) => string) {
  return Array.isArray(values) && new Set(values.map(key)).size === values.length
}
function service(s: Service) {
  return fields(s,'id label operations') && uuid(s.id) && label(s.label) &&
    distinct(s.operations,o=>o.id) && s.operations.every(o=>fields(o,'id label') && uuid(o.id) && label(o.label))
}

// Fail closed on unexpected fields, including nested ones. Raw authorization
// records, work content and model credentials never belong in this schema.
export function directoryFor(d: Directory, company: CompanyDetail, version: number): boolean {
  try {
    if (company.role !== 'admin' || !fields(d,'issuer subject organizationId version workspaceId purpose services departments') ||
        d.subject !== company.subject || d.organizationId !== company.organizationId || d.issuer !== company.issuer ||
        !positive(version) || d.version !== version || !label(d.purpose) || !label(d.workspaceId) ||
        !/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(d.workspaceId) ||
        !distinct(d.services,s=>s.id) || !d.services.every(service) || !Array.isArray(d.departments) ||
        !d.departments.every(g=>fields(g,'name mission staff') && label(g.name) && label(g.mission) &&
          Array.isArray(g.staff) && g.staff.length)) return false
    const staff = d.departments.flatMap(g=>g.staff)
    return distinct(staff,p=>p.node) && distinct(staff,p=>p.agentId) && staff.every(p=>{
      const e = p.execution, r = p.readback
      return fields(p,'node agentId position duty execution readback self') && (p.self===undefined || typeof p.self==='boolean') &&
        label(p.node) && label(p.agentId) && /^agt_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(p.agentId) &&
        label(p.position) && label(p.duty) &&
        (e===undefined || (fields(e,'backend model run at version') && label(e.backend) && label(e.model) &&
          label(e.run) && positive(e.at) && positive(e.version) && e.version<=version)) &&
        (r===undefined || (fields(r,'departmentId revision at until service') && label(r.departmentId) &&
          positive(r.revision) && positive(r.at) && positive(r.until) && r.until>r.at &&
          service(r.service) && r.service.operations.length===1))
    })
  } catch { return false }
}

export type Assignment = Pick<Department,'workspaceId'|'departmentId'|'revision'> & { agentId: string; leader: boolean }
export type Group = { name: string; mission: string; staff: (Person & { workspaceId: string; assigned?: Assignment })[] }

export function staffGroups(chart: ChartView, assignments: Map<string,Map<string,Assignment>>, directory?: Directory): Group[] {
  const nodes = new Map(chart.active?.nodes.map(n=>[n.id,n.label]))
  const groups: Group[] = []
  const used = new Set<string>()
  if (directory) for (const group of directory.departments) {
    const staff = group.staff.flatMap(p=>{
      if (!nodes.has(p.node)) return []
      const rows = [...assignments.values()].flatMap(map=>map.get(p.node) ?? [])
      if (rows.some(a=>a.workspaceId!==directory.workspaceId || a.agentId!==p.agentId)) return []
      const assigned = rows.length===1 ? rows[0] : undefined
      const r = p.readback
      const readback = r && assigned?.departmentId===r.departmentId && assigned.revision===r.revision ? r : undefined
      used.add(p.node)
      return [{...p,workspaceId:directory.workspaceId,assigned,readback}]
    })
    if (staff.length) groups.push({name:group.name,mission:group.mission,staff})
  }
  // A company with no local directory still has its verified roster.
  for (const [role,members] of assignments) {
    const staff = [...members].flatMap(([node,assigned])=>{
      if (used.has(node) || !nodes.has(node)) return []
      const edge = chart.active?.edges.find(e=>e.source===node && e.target===role)
      return [{node,assigned,agentId:assigned.agentId,workspaceId:assigned.workspaceId,
        position:edge?.label || edge?.kind || '',duty:edge?.scope || ''}]
    })
    if (staff.length) groups.push({name:nodes.get(role)!,mission:'',staff})
  }
  return groups
}

export function serviceSummary(view: KeyView, names: Service[], now: number) {
  const change = view.receipt?.update.change
  if (change?.kind!=='assign' || view.state==='revoked') return {state:view.state,services:[]}
  const {access,validUntil} = change.grant
  const services = access.map(row=>{
    const service = names.find(s=>s.id===row.serviceId)
    return {id:row.serviceId,label:service?.label ?? row.serviceId,operations:row.endpointIds.map(id=>
      service?.operations.find(o=>o.id===id) ?? {id,label:id})}
  })
  return {state:validUntil<=now ? 'expired' : view.state,services,until:validUntil}
}
