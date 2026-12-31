import { companyCall, CompanyError, equalFields } from './companies.ts'
import { employeePath } from './employeeKeys.ts'
import type { Employee } from './employeeKeys.ts'

export const layers = ['mission', 'values', 'boundaries', 'language', 'output', 'position', 'task'] as const
export type Layers = Record<typeof layers[number], string>
type Change =
  | { kind: 'publish'; profile: Layers; topic: string; limit: number }
  | { kind: 'snapshot'; backend: string; model: string; topic: string; limit: number }
  | { kind: 'restore'; version: number }
export type Edit = { issuer: string; subject: string; requestId: string; expectedRevision: number; change: Change }
type Receipt = { revision: number; version: number; edit: Edit; rendered: Layers; digest: string }
export type History = { revision: number; receipts: Receipt[] }

function validLayers(data: Layers) {
  return layers.every(field => typeof data?.[field] === 'string' && data[field].length > 0)
}
function uncertain(): never { throw new CompanyError(503, 'profile_unconfirmed') }

export function profileReceipt(history: History, edit: Edit) {
  const row = history.receipts.find(r => r.edit.requestId === edit.requestId)
  if (!row) return null
  if (!equalFields(row.edit, edit)) {
    throw new CompanyError(409, 'profile_conflict')
  }
  return row
}

export async function profileHistory(employee: Employee, signal: AbortSignal, request = fetch): Promise<History> {
  const book = await companyCall(employeePath(employee) + '/profile', employee.subject, signal, request)
  if (book?.issuer !== employee.issuer || book.subject !== employee.subject ||
    book.organizationId !== employee.organizationId || book.workspaceId !== employee.workspaceId ||
    book.agentId !== employee.agentId || !Array.isArray(book.receipts) || book.receipts.length !== book.revision ||
    !book.receipts.every((r: Receipt, i: number) => r?.revision === i + 1 && r.edit?.expectedRevision === i &&
      r.edit.issuer === employee.issuer && Number.isInteger(r.version) && r.version > 0 && r.version <= r.revision &&
      book.receipts[r.version - 1]?.edit?.change?.kind === 'publish' && validLayers(r.rendered) &&
      /^[0-9a-f]{64}$/.test(r.digest))) uncertain()
  return book
}

export async function profileChange(employee: Employee, edit: Edit, save: boolean, signal: AbortSignal, request = fetch): Promise<Layers> {
  if (employee.issuer !== edit.issuer || employee.subject !== edit.subject) throw new CompanyError(409, 'account_changed')
  const target = employeePath(employee) + '/profile' + (save ? '' : '/preview')
  const result = await companyCall(target, employee.subject, signal, request, edit, save ? 'PUT' : 'POST')
  if (!save) return validLayers(result) ? result : uncertain()
  if (result?.revision !== edit.expectedRevision + 1 || !validLayers(result.rendered) ||
    !profileReceipt({ revision: result.revision, receipts: [result] }, edit)) uncertain()
  return result.rendered
}
