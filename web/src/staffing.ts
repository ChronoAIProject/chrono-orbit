import type { PerformanceBook, ReviewOrder } from './performance.ts'
import type { DutyBook, DutyOrder } from './duty.ts'
import { companyCall, CompanyError, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export type Job = {
  id: string; title: string; need: string; qualification: string; scope: string; seats: number
  node: string; version: number; budgetMinor: number; excludes: string[]
  skills: { name: string; version: string }[]; services: { serviceId: string; endpointId: string }[]
  samples: { left: number; right: number }[]; pass: number
}
export type StaffingAction =
  | { kind: 'performance'; order: ReviewOrder }
  | { kind: 'duty'; order: DutyOrder }
  | { kind: 'approve'; position: Job }
  | { kind: 'resize'; position: string; seats: number }
  | { kind: 'trial'; position: string; agentId: string; validUntil: number; evidence: string; answers: number[] }
  | { kind: 'hire'; trial: string; share: number; costMinor: number }
  | { kind: 'onboard'; appointment: string }
  | { kind: 'retire'; position: string }
export type StaffingCommand = { requestId: string; expectedRevision: number; change: StaffingAction }
export type Appointment = {
  id: string; agentId: string; from: number; until: number | null; share: number; position: string
  trial: string; costMinor: number; validUntil: number; onboardedAt: number | null
}
type Context = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'> & { workspaceId: string; revision: number }
export type StaffingView = Context & {
  performance: PerformanceBook
  duty: DutyBook
  positions: { job: Job; departmentId: string; retired: boolean }[]
  trials: { id: string; agentId: string; position: string; score: number; validUntil: number; evidence: string }[]
  appointments: Appointment[]
  history: { input: StaffingCommand & { subject: string }; receipt: { requestId: string; revision: number; at: number } }[]
}
type Selection = { position: string; scope: string }
export type Route = Context & Selection & { state: 'waiting' | 'ready'; handler: 'organizationAdmin' | null; agents: string[] }

function invalid(): never { throw new CompanyError(400, 'invalid_staffing') }
function uncertain(): never { throw new CompanyError(503, 'staffing_unconfirmed') }
export function parseSamples(value: string) {
  return value.split(',').map(v => {
    const match = v.trim().match(/^(-?\d+)\s*\+\s*(-?\d+)$/)
    if (!match) return invalid()
    return { left: Number(match[1]), right: Number(match[2]) }
  })
}
export function parsePairs(value: string) {
  return value ? value.split(',').map(row => {
    const pair = row.trim().split('@').map(v => v.trim())
    if (pair.length !== 2 || pair.some(v => !v)) return invalid()
    return pair
  }) : []
}

function root(company: CompanyDetail, workspace: string) {
  if (!/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(workspace)) return invalid()
  return companyPath(company.organizationId) + '/workspaces/' + workspace + '/staffing'
}
function current(data: Context, company: CompanyDetail, workspace: string) {
  return data?.issuer === company.issuer && data.subject === company.subject && data.organizationId === company.organizationId &&
    data.workspaceId === workspace && Number.isSafeInteger(data.revision) && data.revision >= 0
}
export async function staffing(company: CompanyDetail, workspace: string, signal: AbortSignal, input?: StaffingCommand, request = fetch): Promise<StaffingView> {
  const path = root(company, workspace)
  const { subject, issuer } = company
  if (input) {
    if (!uuid(input.requestId) || !Number.isSafeInteger(input.expectedRevision) || input.expectedRevision < 0) return invalid()
    const receipt = await companyCall(path, subject, signal, request, { ...input, issuer, subject })
    if (receipt?.revision !== input.expectedRevision + 1 || receipt.requestId !== input.requestId) return uncertain()
  }
  const result: StaffingView = await companyCall(path, subject, signal, request)
  if (!current(result, company, workspace) || !Array.isArray(result.positions) || !Array.isArray(result.trials) ||
    !Array.isArray(result.performance?.results) || !Array.isArray(result.performance.incentives) || !Array.isArray(result.performance.training) ||
    !Array.isArray(result.duty?.cases) || !Array.isArray(result.duty.slots) || !Array.isArray(result.duty.suspended) ||
    !Array.isArray(result.duty.departed) || !Array.isArray(result.appointments) || !Array.isArray(result.history) ||
    (input && !result.history.some(r => r.receipt.requestId === input.requestId && r.receipt.revision === input.expectedRevision + 1))) return uncertain()
  return result
}
export async function staffingRoute(company: CompanyDetail, workspace: string, signal: AbortSignal, selection: Selection, request = fetch): Promise<Route> {
  const path = root(company, workspace) + '/route?' + new URLSearchParams(selection)
  const v: Route = await companyCall(path, company.subject, signal, request)
  if (!current(v, company, workspace) || v.scope !== selection.scope || v.position !== selection.position ||
    !Array.isArray(v.agents) || (v.agents.length ? v.state !== 'ready' || v.handler !== null : v.state !== 'waiting' || v.handler !== 'organizationAdmin')) return uncertain()
  return v
}
