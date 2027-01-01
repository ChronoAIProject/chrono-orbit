import { CompanyError, equalFields } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

export type Scope = Record<'department' | 'project' | 'employee' | 'root', string>
type Limits = Record<keyof Scope | 'company', number>
type Rate = { currency: string; original: number; source: string; period: number; numerator: number; denominator: number }
export type Command =
  | { kind: 'open'; currency: string; limits: Limits }
  | { kind: 'reserve'; scope: Scope; amount: number }
  | { kind: 'quote'; reservation: string; backend: string; amount: number }
  | { kind: 'usage'; reservation: string; unit: string; quantity: number; backend?: string }
  | { kind: 'settle'; reservation: string; amount: number; rate?: Rate }
  | { kind: 'revalue'; invoice: string; previous: string; rate: Rate }
  | { kind: 'refund'; invoice: string; amount: number }
export type Entry = { key: string; period: number; command: Command }
export type Receipt = {
  revision: number; subject: string; entry: Entry; scope: Scope | null
  holdDelta: number; costDelta: number; balance: { held: number; spent: number; available: number }
}
export type Book = { revision: number; receipts: Receipt[]; protectedEffects?: string[] }

function matches(receipt: Receipt | undefined, subject: string, entry: Entry) {
  return receipt?.subject === subject && equalFields(receipt.entry, entry)
}

export function budgetOutcome(book: Book, subject: string, entry: Entry) {
  const receipt = book.receipts.find(r => r.entry.key === entry.key)
  if (!receipt) return 'missing'
  return matches(receipt, subject, entry) ? 'confirmed' : 'budget_conflict'
}

export function budgetAccessLost(error: unknown) {
  return error instanceof CompanyError && ([401, 403, 404].includes(error.status) ||
    (error.status === 409 && error.message === 'account_changed') || error.message === 'organization_unavailable')
}

export class EntryRejected extends CompanyError {}

// Keep the original request across a focus refresh, even if the POST was still in flight.
// Storage is local to this tab. Only server receipts can confirm a write.
export function pendingBudget(company: CompanyDetail, period: number,
  storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> = sessionStorage) {
  const id = JSON.stringify(['orbit-budget', company.issuer, company.organizationId, company.subject, period])
  function read(): Entry | null {
    const raw = storage.getItem(id)
    if (raw === null) return null
    const entry = JSON.parse(raw)
    if (entry?.period !== period || typeof entry?.key !== 'string' ||
        !['open', 'reserve', 'quote', 'usage', 'settle', 'revalue', 'refund'].includes(entry.command?.kind)) throw new Error('storage')
    return entry
  }
  return {
    read,
    begin(entry: Entry) {
      const saved = read()
      if (entry.period !== period || (saved && !equalFields(saved, entry))) throw new Error('budget_unconfirmed')
      if (!saved) storage.setItem(id, JSON.stringify(entry))
    },
    finish(entry: Entry) {
      if (equalFields(read(), entry)) storage.removeItem(id)
    },
  }
}

export function budgetEntry(form: FormData, period: number, kind: Command['kind']): Entry {
  function text(name: string) { return String(form.get(name) ?? '').trim() }
  function units(name: string) {
    const raw = text(name)
    if (!/^[0-9]+$/.test(raw) || !Number.isSafeInteger(Number(raw))) throw new CompanyError(400, 'invalid_budget')
    return Number(raw)
  }
  function rate(): Rate {
    const numerator = units('numerator'), denominator = units('denominator')
    const billed = units('period')
    if (!numerator || !denominator || Math.max(numerator, denominator) > 4294967295 ||
        billed < period || billed > 999912 || billed % 100 < 1 || billed % 100 > 12) throw new CompanyError(400, 'invalid_budget')
    return { period: billed, original: units('original'), currency: text('currency'),
      numerator, denominator, source: text('source') }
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
    case 'quote': return { key, period, command: { kind, reservation: text('reservation'), backend: text('backend'), amount: units('amount') } }
    case 'usage': return { key, period, command: { kind, reservation: text('reservation'), unit: text('unit'), quantity: units('quantity'),
      ...(text('backend') ? { backend: text('backend') } : {}) } }
    case 'settle': return { key, period, command: { kind, reservation: text('reservation'), amount: units('amount'),
      ...(form.has('original') ? { rate: rate() } : {}) } }
    case 'revalue': return { key, period, command: { kind, invoice: text('invoice'), previous: text('previous'), rate: rate() } }
    case 'refund': return { key, period, command: { kind, invoice: text('invoice'), amount: units('amount') } }
  }
}

export async function budgetRequest(company: CompanyDetail, period: number, signal: AbortSignal,
  entry?: Entry, request = fetch): Promise<Book> {
  const { issuer, organizationId, subject } = company
  const url = '/api/v1/companies/' + encodeURIComponent(organizationId) + '/budget'
  const headers = { Accept: 'application/json', 'X-Orbit-Subject': subject }
  const options = { signal, credentials: 'same-origin', cache: 'no-store' } as const
  async function decode(response: Response, writing = false) {
    const value = await response.json().catch(() => null)
    signal.throwIfAborted()
    if (!response.ok) {
      const Failure = writing && [400, 409, 422].includes(response.status) ? EntryRejected : CompanyError
      throw new Failure(response.status, value?.error ?? 'unavailable')
    }
    return value
  }
  signal.throwIfAborted()
  let committed = 0
  if (entry) {
    if (entry.period !== period) throw new CompanyError(400, 'invalid_budget')
    const receipt = await decode(await request(url, {
      ...options, method: 'POST', headers: { ...headers, 'Content-Type': 'application/json' },
      body: JSON.stringify({ issuer, subject, entry }),
    }), true)
    if (!matches(receipt, subject, entry) ||
        !Number.isSafeInteger(receipt.revision) || receipt.revision < 1) throw new CompanyError(503, 'budget_unconfirmed')
    committed = receipt.revision
  }
  const book = await decode(await request(url + '?period=' + period, { ...options, headers }))
  if (!Array.isArray(book?.receipts) || book.revision !== book.receipts.length || book.revision < committed ||
      !book.receipts.every((r: Receipt, i: number) => r?.entry?.period === period && r.revision === i + 1) ||
      (entry && !matches(book.receipts[committed - 1], subject, entry))) throw new CompanyError(503, 'budget_unconfirmed')
  return book
}

// Gross invoice versus the single original quote. Never infer a price from a meter reading.
export function budgetDifferences(book: Book) {
  const totals = new Map<string, { quote?: number; billed?: number }>()
  const invoices = new Map<string, string>()
  for (const { entry: { key, command: c }, costDelta } of book.receipts) {
    switch (c.kind) {
      case 'reserve': totals.set(key, {}); break
      case 'quote': totals.set(c.reservation, { quote: c.amount }); break
      case 'settle':
        invoices.set(key, c.reservation)
        totals.set(c.reservation, { ...totals.get(c.reservation), billed: costDelta })
        break
      case 'revalue': {
        const reservation = invoices.get(c.invoice)
        const line = reservation && totals.get(reservation)
        if (line && line.billed !== undefined) line.billed += costDelta
        break
      }
    }
  }
  return new Map(Array.from(totals, ([key, v]) => [key,
    v.billed === undefined || v.quote === undefined ? null : v.billed - v.quote] as const))
}

// Preserve field boundaries even when a source name or unit contains punctuation.
export function budgetEvidence(c: Command): [string, string | number | null][] {
  const facts: [string, string | number | null][] = []
  if ('reservation' in c) facts.push(['reservation', c.reservation])
  if ('invoice' in c) facts.push(['invoice', c.invoice])
  if (c.kind === 'revalue') facts.push(['previous', c.previous])
  if (c.kind === 'usage') facts.push(['quantity', c.quantity], ['unit', c.unit], ['backend', c.backend ?? null])
  if (c.kind === 'quote') facts.push(['quoted', c.amount], ['backend', c.backend])
  if ('rate' in c && c.rate) {
    const rate = c.rate
    facts.push(['period', rate.period], ['source', rate.source], ['originalCurrency', rate.currency],
      ['original', rate.original], ['numerator', rate.numerator], ['denominator', rate.denominator])
  }
  return facts
}
