import { companyCall, companyPath, CompanyError, equalFields } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

type Identity = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'>
type Vendor = { id: string; qualification: string; until: number; related: boolean; payee: string }
type Bid = { supplier: string; version: number; reference: string; unitMinor: number; freightMinor: number; until: number }
type Need = { id: string; item: string; department: string; project: string; currency: string; period: number; quantity: number; quotes: Bid[]; exception: string | null }
export type Mandate = { action: string; key: string; brief: string; subject: string; amountMinor: number }
export type PurchaseAction =
  | { kind: 'supplier'; profile: Vendor }
  | { kind: 'request'; need: Need }
  | { kind: 'approve' | 'approveMatch'; order: string; run: string }
  | { kind: 'submitMatch'; order: string }
  | { kind: 'receive'; order: string; reference: string; quantity: number; accepted: number }
  | { kind: 'invoice'; order: string; reference: string; quantity: number; unitMinor: number }
  | { kind: 'return'; order: string; reference: string; quantity: number }
  | { kind: 'cancel'; order: string; reason: string }

export type PurchaseCommand = Identity & { expectedRevision: number; requestId: string; change: PurchaseAction }
type PurchaseOrder = {
  need: Need; buyer: string; approval: Mandate; signer: string | null; run: string | null; matchRequest: Mandate | null; matchRun: string | null
  delivered: number; qualified: number; returned: number; cancelled: boolean; invoiced: number; disputed: number; matched: number
  payableMinor: number; heldMinor: number; hold: string | null
}
export type PurchaseView = Identity & {
  revision: number; orders: PurchaseOrder[]; suppliers: { profile: Vendor; revision: number }[]
  history: { revision: number; input: PurchaseCommand; payableMinor: number; heldMinor: number }[]
}

export function pendingPurchase(company: CompanyDetail, storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> = sessionStorage) {
  const { issuer, organizationId, subject } = company
  const key = JSON.stringify(['orbit-purchase', issuer, organizationId, subject])
  function read(): PurchaseCommand | undefined {
    const raw = storage.getItem(key)
    if (raw === null) return
    const cmd = JSON.parse(raw)
    if (cmd?.issuer !== issuer || cmd.organizationId !== organizationId || cmd.subject !== subject ||
        !cmd.requestId || !cmd.change?.kind || !Number.isSafeInteger(cmd.expectedRevision)) throw new Error('unconfirmed')
    return cmd
  }
  return {
    read,
    save(input: PurchaseCommand) {
      const saved = read()
      if (saved && !equalFields(saved, input)) throw new Error('unconfirmed')
      storage.setItem(key, JSON.stringify(input))
    },
    clear(input: PurchaseCommand) { if (equalFields(read(), input)) storage.removeItem(key) },
  }
}

export class PurchaseRejected extends CompanyError {}

export async function procurement(company: CompanyDetail, signal: AbortSignal, input?: PurchaseCommand, request = fetch): Promise<PurchaseView> {
  const { issuer, subject, organizationId } = company
  const path = companyPath(organizationId) + '/procurement'
  let receipt
  if (input) {
    if (input.issuer !== issuer || input.organizationId !== organizationId || input.subject !== subject) throw new CompanyError(409, 'account_changed')
    try {
      receipt = await companyCall(path, subject, signal, request, input, 'POST')
    } catch (e) {
      if (e instanceof CompanyError && e.status < 500) throw new PurchaseRejected(e.status, e.message)
      throw e
    }
    if (!equalFields(receipt?.input, input) || receipt.revision !== input.expectedRevision + 1) throw new CompanyError(503, 'unconfirmed')
  }
  const book: PurchaseView = await companyCall(path, subject, signal, request)
  if (book?.issuer !== issuer || book.subject !== subject || book.organizationId !== organizationId || !Array.isArray(book.history) ||
      book.history.length !== book.revision || !book.history.every((r, i) => r.revision === i + 1 && r.input?.issuer === issuer && r.input.organizationId === organizationId) ||
      !Array.isArray(book.suppliers) || !Array.isArray(book.orders) || (receipt && !book.history.some(r => equalFields(r, receipt)))) {
    throw new CompanyError(503, 'unconfirmed')
  }
  return book
}

export function bidRequest(data: FormData, view: PurchaseView): PurchaseAction {
  const text = (key: string) => String(data.get(key) ?? '').trim()
  const n = (key: string) => Number(text(key))
  const quotes = data.getAll('version').map((v, i) => {
    const vendor = view.suppliers.find(row => row.revision === Number(v))
    if (!vendor) throw new Error('supplier')
    return { supplier: vendor.profile.id, version: vendor.revision, unitMinor: n('unit' + i), freightMinor: n('freight' + i),
      reference: text('quote' + i), until: Date.parse(text('until' + i) + 'Z') / 1000 }
  })
  if (new Set(quotes.map(q => q.supplier)).size !== quotes.length) throw new Error('supplier')
  return { kind: 'request', need: { id: text('id'), item: text('item'), period: n('period'), department: text('department'),
    project: text('project'), currency: text('currency'), quantity: n('quantity'), exception: text('exception') || null, quotes } }
}
