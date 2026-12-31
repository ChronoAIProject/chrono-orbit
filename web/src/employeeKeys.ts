import { companyCall, CompanyError, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export type Employee = CompanyDetail & { workspaceId: string; agentId: string }
type Access = { serviceId: string; endpointIds: string[] }
type Grant = { keyId: string; access: Access[]; validUntil: number; maxCostMinor: number }
type Change = { kind: 'assign'; grant: Grant } | { kind: 'revoke' }
export type Update = { issuer: string; subject: string; requestId: string; expectedRevision: number; change: Change }
type Receipt = { keyId: string; revision: number; update: Update }
const states = ['unassigned', 'revoked', 'ineligible', 'requiresPerson', 'needsLink', 'unconfirmed', 'unused', 'refused', 'verified'] as const
type Query = { revision: number } | { revision: number; serviceId: string; endpointId: string; costMinor: number }
export type KeyView = Pick<Employee, 'issuer' | 'subject' | 'organizationId' | 'workspaceId' | 'agentId'> &
  { revision: number; receipt: Receipt | null; state: typeof states[number]; removalConfirmed: boolean }

function invalid(): never { throw new CompanyError(400, 'invalid_employee_key') }
function unknown(): never { throw new CompanyError(503, 'employee_key_unconfirmed') }
function amount(value: number) { return Number.isSafeInteger(value) && value >= 0 }

export function employeePath(employee: Employee) {
  const { organizationId, workspaceId, agentId } = employee
  if (!/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(workspaceId) || !/^agt_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(agentId)) invalid()
  return companyPath(organizationId) + '/workspaces/' + workspaceId + '/agents/' + agentId
}

function path(employee: Employee) { return employeePath(employee) + '/key' }

export function pendingEmployeeKey(employee: Employee) {
  return JSON.stringify(['orbit-employee-key', employee.issuer, employee.subject, path(employee)])
}

function validateAccess(rows: Access[]) {
  if (!Array.isArray(rows) || !rows.length || new Set(rows.map(row => row?.serviceId)).size !== rows.length) invalid()
  return rows.map(row => {
    if (!uuid(row?.serviceId) || !Array.isArray(row.endpointIds) || !row.endpointIds.length ||
        !row.endpointIds.every(uuid) || new Set(row.endpointIds).size !== row.endpointIds.length) invalid()
    return { serviceId: row.serviceId, endpointIds: [...row.endpointIds] }
  })
}

export function parseAccess(input: string) {
  return validateAccess(input.trim().split(/\r?\n/).map(line => {
    const [serviceId, ...endpointIds] = line.trim().split(/\s+/)
    return { serviceId, endpointIds }
  }))
}

// Rebuild the exact allowed fields before storing a request or sending it to the authority.
export function keyRequest(account: Pick<Employee, 'issuer' | 'subject'>, requestId: string, expectedRevision: number, change: Change): Update {
  const { issuer, subject } = account
  if (!uuid(requestId) || !amount(expectedRevision)) invalid()
  const identity = { issuer, subject, requestId, expectedRevision }
  if (change?.kind === 'revoke') return { ...identity, change: { kind: 'revoke' } }
  if (change?.kind !== 'assign' || !change.grant) invalid()
  const { keyId, access, validUntil, maxCostMinor } = change.grant
  if (!uuid(keyId) || !amount(validUntil) || !validUntil || !amount(maxCostMinor) || !maxCostMinor) invalid()
  return { ...identity, change: { kind: 'assign', grant: { keyId, access: validateAccess(access), validUntil, maxCostMinor } } }
}

function normalize(employee: Employee, op: Update) {
  if (op?.issuer !== employee.issuer || op?.subject !== employee.subject) invalid()
  return keyRequest(employee, op.requestId, op.expectedRevision, op.change)
}

function receipt(row: Receipt, revision: number) {
  if (!uuid(row?.keyId) || revision < 1 || row.revision !== revision ||
      row.update?.expectedRevision !== revision - 1 || !row.update.subject ||
      (row.update.change?.kind === 'assign' && row.keyId !== row.update.change.grant?.keyId)) unknown()
  try { return keyRequest(row.update, row.update.requestId, revision - 1, row.update.change) }
  catch { return unknown() }
}

export async function changeKey(employee: Employee, op: Update, signal: AbortSignal, request = fetch): Promise<Receipt> {
  const input = normalize(employee, op)
  const result = await companyCall(path(employee), employee.subject, signal, request, input)
  if (JSON.stringify(receipt(result, input.expectedRevision + 1)) !== JSON.stringify(input)) unknown()
  return result
}

export async function employeeKey(employee: Employee, signal: AbortSignal, query?: Query, request = fetch): Promise<KeyView> {
  const { subject, issuer, organizationId, workspaceId, agentId } = employee
  const check = query && 'serviceId' in query
  if (query && (!amount(query.revision) || !query.revision)) invalid()
  if (check && (!uuid(query.serviceId) || !uuid(query.endpointId) || !amount(query.costMinor))) invalid()
  const target = path(employee) + (check ? '/check' : query ? '/guild' : '')
  const body = query ? { issuer, subject, revision: query.revision, ...(check ?
    { serviceId: query.serviceId, endpointId: query.endpointId, costMinor: query.costMinor } : {}) } : undefined
  const view: KeyView = await companyCall(target, subject, signal, request, body, check ? 'POST' : query ? 'PUT' : 'GET')
  if (view?.issuer !== issuer || view.subject !== subject || view.organizationId !== organizationId ||
      view.workspaceId !== workspaceId || view.agentId !== agentId || !amount(view.revision) ||
      !states.includes(view.state) || typeof view.removalConfirmed !== 'boolean' ||
      (query && query.revision !== view.revision) || (view.removalConfirmed && view.state !== 'revoked')) unknown()
  if (view.revision === 0) {
    if (view.receipt !== null || view.state !== 'unassigned') unknown()
  } else {
    if (!view.receipt || view.state === 'unassigned') unknown()
    const saved = receipt(view.receipt, view.revision)
    if (saved.issuer !== issuer || (saved.change.kind === 'revoke') !== (view.state === 'revoked')) unknown()
    if (view.state === 'verified' && (saved.change.kind !== 'assign' || saved.change.grant.validUntil <= Date.now() / 1000)) unknown()
  }
  if (check && view.state !== 'verified') unknown()
  return view
}
