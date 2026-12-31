import { CompanyError } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

export type Scope = Record<'department' | 'project' | 'employee' | 'root', string>
type Limits = Record<keyof Scope | 'company', number>
export type Command =
  | { kind: 'open'; currency: string; limits: Limits }
  | { kind: 'reserve'; scope: Scope; amount: number }
  | { kind: 'usage'; reservation: string; unit: string; quantity: number }
  | { kind: 'settle'; reservation: string; amount: number }
  | { kind: 'refund'; invoice: string; amount: number }
export type Entry = { key: string; period: number; command: Command }
export type Receipt = {
  revision: number; subject: string; entry: Entry; scope: Scope | null
  holdDelta: number; costDelta: number; balance: { held: number; spent: number; available: number }
}
export type Book = { revision: number; receipts: Receipt[] }

export function budgetEntry(form: FormData, period: number, kind: Command['kind']): Entry {
  function text(name: string) { return String(form.get(name) ?? '').trim() }
  function units(name: string) {
    const raw = text(name)
    if (!/^[0-9]+$/.test(raw) || !Number.isSafeInteger(Number(raw))) throw new CompanyError(400, 'invalid_budget')
    return Number(raw)
  }
  const key = text('key')
  switch (kind) {
    case 'open': return { key, period, command: { kind, currency: text('currency'), limits: {
      company: units('company'), department: units('department'), project: units('project'),
      employee: units('employee'), root: units('root'),
    } } }
    case 'reserve': return { key, period, command: { kind, amount: units('amount'), scope: {
      department: text('department'), project: text('project'), employee: text('employee'), root: text('root'),
    } } }
    case 'usage': return { key, period, command: { kind, reservation: text('reservation'), unit: text('unit'), quantity: units('quantity') } }
    case 'settle': return { key, period, command: { kind, reservation: text('reservation'), amount: units('amount') } }
    case 'refund': return { key, period, command: { kind, invoice: text('invoice'), amount: units('amount') } }
  }
}

export async function budgetRequest(company: CompanyDetail, period: number, signal: AbortSignal,
  entry?: Entry, request = fetch): Promise<Book> {
  const { issuer, organizationId, subject } = company
  const url = '/api/v1/companies/' + encodeURIComponent(organizationId) + '/budget'
  const headers = { Accept: 'application/json', 'X-Orbit-Subject': subject }
  const options = { signal, credentials: 'same-origin', cache: 'no-store' } as const
  async function decode(response: Response) {
    const value = await response.json().catch(() => null)
    signal.throwIfAborted()
    if (!response.ok) throw new CompanyError(response.status, value?.error ?? 'unavailable')
    return value
  }
  signal.throwIfAborted()
  let committed = 0
  if (entry) {
    if (entry.period !== period) throw new CompanyError(400, 'invalid_budget')
    const receipt = await decode(await request(url, {
      ...options, method: 'POST', headers: { ...headers, 'Content-Type': 'application/json' },
      body: JSON.stringify({ issuer, subject, entry }),
    }))
    if (receipt?.entry?.key !== entry.key || receipt.entry.period !== period || receipt.subject !== subject ||
        !Number.isSafeInteger(receipt.revision) || receipt.revision < 1) throw new CompanyError(503, 'budget_unconfirmed')
    committed = receipt.revision
  }
  const book = await decode(await request(url + '?period=' + period, { ...options, headers }))
  if (!Array.isArray(book?.receipts) || book.revision !== book.receipts.length || book.revision < committed ||
      !book.receipts.every((r: Receipt, i: number) => r?.entry?.period === period && r.revision === i + 1) ||
      (entry && book.receipts[committed - 1]?.entry.key !== entry.key)) throw new CompanyError(503, 'budget_unconfirmed')
  return book
}
