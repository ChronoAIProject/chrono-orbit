import { companyCall, CompanyError } from './companies.ts'
import { employeePath } from './employeeKeys.ts'
import type { Employee } from './employeeKeys.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export const scopes = ['personal', 'position', 'project', 'company'] as const
export type Scope = typeof scopes[number]
type Access = { appointment: string; profileVersion: number; project: string | null }
export type MemoryTarget = Employee & { access: Access }
export type Entry = { text: string; source: string; progress: string; until: number; transfer: boolean }
export type Fact = { id: string; version: number; scope: Scope; entry: Entry }
export type MemoryChange =
  | { kind: 'record'; scope: Scope; entry: Entry }
  | { kind: 'correct'; id: string; version: number; entry: Entry }
  | { kind: 'withdraw'; id: string; version: number }
  | { kind: 'grant'; until: number; evidence: string }
  | { kind: 'revoke' | 'export' }
export type MemoryCommand = { expectedRevision: number; requestId: string; change: MemoryChange }
type Head = Pick<Employee, 'subject' | 'issuer' | 'organizationId' | 'workspaceId' | 'agentId'> & { revision: number }
export type Receipt = {
  requestId: string; subject: string; operation: MemoryChange['kind']; at: number
  revision: number; profileVersion: number; fact: string | null
}
export type MemoryView = Head & {
  access: Access; validUntil: number; facts: Fact[]; audit: Receipt[]; privateSession: 'unavailable'; excluded: number
}

function invalid(): never { throw new CompanyError(400, 'invalid_memory') }
function unknown(): never { throw new CompanyError(503, 'memory_unconfirmed') }
const revision = (v: number) => Number.isSafeInteger(v) && v >= 0
const present = (v: string) => typeof v === 'string' && v.trim().length > 0
function declared(a: Access) {
  return Object.keys(a).every(k => k === 'appointment' || k === 'profileVersion' || k === 'project')
}
function root(target: MemoryTarget) {
  const a = target.access
  if (!uuid(a.appointment) || !revision(a.profileVersion) || a.profileVersion < 1 ||
    !declared(a) || (a.project !== null && !uuid(a.project))) invalid()
  return employeePath(target) + '/memory'
}
function current(v: Head, t: MemoryTarget) {
  return v?.issuer === t.issuer && v.subject === t.subject && v.organizationId === t.organizationId &&
    v.workspaceId === t.workspaceId && v.agentId === t.agentId && revision(v.revision)
}
function receipt(r: Receipt) {
  return uuid(r?.requestId) && present(r.subject) && revision(r.at) && revision(r.profileVersion) &&
    revision(r.revision) && r.revision > 0 && (r.fact === null || uuid(r.fact)) &&
    ['record', 'correct', 'withdraw', 'grant', 'revoke', 'export'].includes(r.operation)
}

export async function readMemoryRevision(t: MemoryTarget, signal: AbortSignal, request = fetch): Promise<number> {
  const result = await companyCall(root(t), t.subject, signal, request)
  if (!current(result, t)) unknown()
  return result.revision
}

export async function updateMemory(t: MemoryTarget, signal: AbortSignal, input: MemoryCommand, request = fetch): Promise<Receipt> {
  const { issuer, subject, access } = t
  if (!uuid(input.requestId) || !revision(input.expectedRevision)) invalid()
  const r: Receipt = await companyCall(root(t), subject, signal, request, { ...input, issuer, subject, access })
  const expectedFact = input.change.kind === 'record' ? input.requestId : 'id' in input.change ? input.change.id : null
  if (!receipt(r) || r.subject !== subject || r.requestId !== input.requestId || r.fact !== expectedFact ||
    r.operation !== input.change.kind || r.revision !== input.expectedRevision + 1 || r.profileVersion !== access.profileVersion) unknown()
  return r
}

export async function getMemory(t: MemoryTarget, signal: AbortSignal, term: string, pack: string | null, request = fetch): Promise<MemoryView> {
  if (pack !== null && (!uuid(pack) || term)) invalid()
  const { subject, issuer, access } = t
  const v: MemoryView = await companyCall(root(t) + '/context', subject, signal, request,
    { issuer, subject, access, term, package: pack }, 'POST')
  if (!current(v, t) || v.access?.appointment !== access.appointment || v.access.profileVersion !== access.profileVersion ||
    v.access.project !== access.project || !declared(v.access) || v.privateSession !== 'unavailable' ||
    !revision(v.excluded) || !revision(v.validUntil) || v.validUntil * 1000 <= Date.now() ||
    !Array.isArray(v.audit) || !v.audit.every(r => receipt(r) && r.revision <= v.revision) ||
    !Array.isArray(v.facts) || !v.facts.every(f => uuid(f?.id) && revision(f.version) && f.version > 0 &&
      f.version <= v.revision && scopes.includes(f.scope) && (f.scope !== 'project' || access.project) &&
      present(f.entry?.text) && present(f.entry.source) && present(f.entry.progress) &&
      revision(f.entry.until) && f.entry.until >= v.validUntil && f.entry.until < 253402300800 &&
      typeof f.entry.transfer === 'boolean' && (!pack || (f.scope !== 'personal' && f.entry.transfer)))) unknown()
  return v
}
