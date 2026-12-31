import { validClaimValue, validServiceAccountSubject as uuid } from './permissions.ts'

export type Company = { name: string; revision: number }
export type Organization = {
  organizationId: string
  organizationName: string
  role: 'admin' | 'member' | 'viewer'
  company: Company | null
}
export type CompanyService = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'> & { serviceId: string; slug: string }
export type OpeningInput = { issuer: string; subject: string; requestId: string; name: string }
export type Opening = OpeningInput & (
  { state: 'draft' | 'pending'; organizationId: null } | { state: 'created'; organizationId: string }
)
export type CompanyDirectory = { issuer: string; subject: string; organizations: Organization[]; openings: Opening[] }
export type CompanyDetail = Pick<Organization, 'organizationId' | 'role'> & {
  issuer: string; subject: string; company: Company
}
export type Binding = OpeningInput & { organizationId: string }
export type BindingReceipt = Pick<Binding, 'issuer' | 'organizationId' | 'requestId'> & { company: Company }

const root = '/api/v1/companies'
const roles = ['admin', 'member', 'viewer']

export class CompanyError extends Error {
  readonly status: number
  constructor(status: number, code: string) {
    super(code)
    this.status = status
  }
}

function company(value: unknown): value is Company {
  return !!value && typeof value === 'object' && 'name' in value && validClaimValue(value.name) &&
    'revision' in value && Number.isSafeInteger(value.revision) && Number(value.revision) > 0
}

export function companyPath(id: string) {
  if (!uuid(id)) throw new CompanyError(404, 'not_found')
  return root + '/' + id
}

async function call(path: string, subject: string, signal: AbortSignal, request: typeof fetch, body?: object, method: 'GET' | 'PUT' | 'POST' = body ? 'PUT' : 'GET') {
  signal.throwIfAborted()
  const response = await request(path, {
    method, credentials: 'same-origin', cache: 'no-store',
    headers: { Accept: 'application/json', 'X-Orbit-Subject': subject, ...(body ? { 'Content-Type': 'application/json' } : {}) },
    signal, body: body ? JSON.stringify(body) : undefined,
  })
  const data = await response.json().catch(() => null)
  // A response can finish decoding after a tab has changed account or company.
  signal.throwIfAborted()
  if (!response.ok) throw new CompanyError(response.status, data?.error ?? 'unavailable')
  return data
}

export { call as companyCall }

// A receipt and a saved operation can have different JSON field order.
export function equalFields(a: unknown, b: unknown): boolean {
  if (a === b) return true
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object' || Array.isArray(a) !== Array.isArray(b)) return false
  return Object.keys(a).length === Object.keys(b).length &&
    Object.entries(a).every(([key, value]) => Object.hasOwn(b, key) && equalFields(value, Reflect.get(b, key)))
}

export async function listCompanies(subject: string, signal: AbortSignal, request = fetch): Promise<CompanyDirectory> {
  const result = await call(root, subject, signal, request)
  if (result?.subject !== subject || !result.issuer || typeof result.issuer !== 'string' ||
      !Array.isArray(result.openings) || !result.openings.every((row: Opening) => opening(row, result.issuer, subject)) ||
      !Array.isArray(result.organizations) || !result.organizations.every((org: Organization) =>
        uuid(org?.organizationId) && typeof org.organizationName === 'string' && org.organizationName &&
        roles.includes(org.role) && (org.company === null || company(org.company)))) {
    throw new CompanyError(503, 'invalid_directory')
  }
  return result
}

export async function readCompany(subject: string, id: string, signal: AbortSignal, request = fetch): Promise<CompanyDetail> {
  const result = await call(companyPath(id), subject, signal, request)
  if (result?.subject !== subject || result.organizationId !== id || typeof result.issuer !== 'string' ||
      !result.issuer || !roles.includes(result.role) || !company(result.company)) {
    throw new CompanyError(503, 'invalid_company')
  }
  return result
}

export async function readCompanyService(company: CompanyDetail, serviceId: string, signal: AbortSignal, request = fetch): Promise<CompanyService> {
  if (!uuid(serviceId)) throw new CompanyError(400, 'invalid_service')
  const { subject, organizationId, issuer } = company
  const result = await call(companyPath(organizationId) + '/services/' + serviceId, subject, signal, request)
  if (result?.subject !== subject || result.organizationId !== organizationId || result.issuer !== issuer ||
      result.serviceId !== serviceId || !validClaimValue(result.slug)) throw new CompanyError(503, 'invalid_service_receipt')
  return result
}

export function validOpeningName(value: unknown): value is string {
  return validClaimValue(value) && [...value].length <= 128
}

function opening(row: Opening | null, issuer: string, subject: string): row is Opening {
  return !!row && row.issuer === issuer && row.subject === subject && uuid(row.requestId) &&
    validOpeningName(row.name) && (row.state === 'created' ? uuid(row.organizationId)
      : (row.state === 'draft' || row.state === 'pending') && row.organizationId === null)
}

export async function companyOpening(input: OpeningInput, action: 'draft' | 'confirm' | 'check', signal: AbortSignal, request = fetch): Promise<Opening> {
  const { issuer, subject, requestId, name } = input
  if (!uuid(requestId) || !validOpeningName(name)) throw new CompanyError(400, 'invalid_input')
  const path = '/api/v1/company-openings/' + requestId + (action === 'confirm' ? '/confirmation' : '')
  const result = await call(path, subject, signal, request, action === 'check' ? undefined : { issuer, subject, name })
  if (!opening(result, issuer, subject) || result.requestId !== requestId || result.name !== name) {
    throw new CompanyError(503, 'opening_unconfirmed')
  }
  return result
}

// The pending operation survives a reload in this tab. Only a live authorized query can confirm it.
export function pendingKey(issuer: string, subject: string, id: string) {
  return JSON.stringify(['orbit-binding', issuer, subject, id])
}

export function pendingBinding(saved: string | null, issuer: string, subject: string, organizationId: string): Binding | null {
  if (!saved) return null
  const op = JSON.parse(saved)
  if (!uuid(op?.requestId) || !validClaimValue(op.name)) throw new CompanyError(503, 'invalid_binding')
  return { issuer, subject, organizationId, requestId: op.requestId, name: op.name }
}

export async function bindingReceipt(op: Binding, write: boolean, signal: AbortSignal, request = fetch): Promise<BindingReceipt> {
  const { issuer, subject, organizationId, requestId, name } = op
  if (!uuid(requestId) || !validClaimValue(name)) throw new CompanyError(400, 'invalid_input')
  const receipt = await call(companyPath(organizationId) + '/bindings/' + requestId, subject, signal, request,
    write ? { issuer, subject, name } : undefined)
  if (receipt?.requestId !== requestId || receipt.issuer !== issuer || receipt.organizationId !== organizationId ||
      !company(receipt.company) || receipt.company.name !== name) throw new CompanyError(503, 'binding_unconfirmed')
  return receipt
}
