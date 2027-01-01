import { companyCall, companyPath, CompanyError, equalFields } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

type Identity = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'>

export const actions = {
  route: 'product material steps critical',
  substitute: 'route material until record',
  startLot: 'instance purchase schedule batch lot quantity record',
  outsideProof: 'batch supplier record',
  exchange: 'waybill serial replacement record',
  begin: 'batch route material lot quantity line record',
  perform: 'batch step work record',
  witness: 'batch step record',
  inspect: 'batch accepted rework scrap record',
  stop: 'line reason owner record',
  repair: 'case record',
  retest: 'case passed record',
  resume: 'case record',
  intake: 'batch warehouse serials until record',
  transfer: 'serial destination record',
  arrive: 'serial destination record',
  count: 'warehouse observed record',
  reserve: 'serial order customer',
  unreserve: 'serial order',
  ship: 'serial order waybill',
  trace: 'waybill serial order record',
  sign: 'waybill record',
  refuse: 'waybill record',
  return: 'waybill warehouse record',
  dispose: 'serial record',
  recall: 'batch reason record',
  acceptAsset: 'asset location owner record',
  book: 'asset batch start end credential record',
  hazard: 'asset reason record',
  maintain: 'asset costMinor record',
  checkAsset: 'asset credential passed record',
  restart: 'asset record',
  offer: 'asset owner location record',
  handover: 'asset owner location record',
  retire: 'asset residualMinor destination erasure recovery record',
}
export type Action = keyof typeof actions
type Change = { kind: Action } & Record<string, string | number | boolean | string[] | null>
export type PlantCommand = Identity & { expectedRevision: number; requestId: string; change: Change }
export type PlantView = Identity & {
  revision: number
  production: {
    routes: { revision: number; product: string; material: string; steps: string[]; critical: string[] }[]
    substitutions: { route: number; material: string; until: number; record: string }[]
    batches: { batch: string; route: number; material: string; lot: string; line: string; quantity: number; substitute: string | null
      steps: { step: string; work: { ticket: string; approval: string } | null; independentRecord: string | null; record: string }[]
      inspection: { accepted: number; scrap: number; rework: number; record: string } | null
    }[]
    stops: { line: string; case: string; owner: string; reason: string; repair: string | null; retest: string | null; first: string | null }[]
  }
  notices: { asset: string; blocked: boolean; batches: string[] }[]
  facilities: {
    cards: { asset: string; owner: string; location: string; due: number; costMinor: number
      rule: { line: string; product: string; licence: string; qualification: string; until: number; initialMinor: number; currency: string; version: number }
      offer: { owner: string; location: string; record: string } | null
      bookings: { cancelled: boolean; batch: string; operator: string; start: number; end: number }[]
      isolation: { case: string; repair: string | null; check: string | null } | null
      disposal: { custodian: string; residualMinor: number; destination: string; erasure: string; recovery: string; record: string } | null
    }[]
    incidents: { case: string; asset: string; region: string; response: string; report: string; owner: string; affected: string[]; resolution: string | null }[]
  }
  balances: { warehouse: string; book: number; available: number; reserved: number; inTransit: number; quarantined: number; delivered: number; scrapped: number }[]
  stock: {
    units: { serial: string; batch: string; warehouse: string; state: { kind: string; order?: string; customer?: string; destination?: string }; until: number }[]
    waybills: { waybill: string; batch: string; serial: string; customer: string; order: string; owner: string
      carrier: string | null; signed: string | null; refused: string | null; returned: string | null }[]
    recalls: { batch: string; affectedOrders: string[]; customers: string[]; reason: string; record: string }[]
    counts: { warehouse: string; observed: number; book: number; record: string }[]
  }
  history: { revision: number; input: PlantCommand; at: number }[]
}

export function fieldType(name: string) {
  if (['route', 'schedule', 'quantity', 'accepted', 'rework', 'scrap', 'observed', 'costMinor', 'residualMinor'].includes(name)) return 'number'
  if (['until', 'start', 'end'].includes(name)) return 'datetime-local'
  if (name === 'passed') return 'checkbox'
  return 'text'
}

export function plantAction(kind: Action, form: FormData) {
  const change: Change = { kind }
  for (const name of actions[kind].split(' ')) {
    const value = String(form.get(name) ?? '').trim()
    if (['steps', 'critical', 'serials'].includes(name)) change[name] = value ? value.split(/[,，]/).map(v => v.trim()) : []
    else if (fieldType(name) === 'number') {
      if (!value || !Number.isSafeInteger(Number(value))) throw new Error('invalid')
      change[name] = Number(value)
    } else if (fieldType(name) === 'datetime-local') {
      const seconds = Date.parse(value + 'Z') / 1000
      if (!Number.isSafeInteger(seconds)) throw new Error('invalid')
      change[name] = seconds
    } else if (fieldType(name) === 'checkbox') change[name] = form.has(name)
    else change[name] = value || null
  }
  return change
}

export function pendingPlant(company: CompanyDetail, storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> = sessionStorage) {
  const { issuer, organizationId, subject } = company
  const key = JSON.stringify(['orbit-operations', issuer, organizationId, subject])
  function read(): PlantCommand | undefined {
    const raw = storage.getItem(key)
    if (raw === null) return
    const cmd = JSON.parse(raw)
    if (cmd?.issuer !== issuer || cmd.organizationId !== organizationId || cmd.subject !== subject ||
        !cmd.requestId || !cmd.change?.kind || !Number.isSafeInteger(cmd.expectedRevision)) throw new Error('unconfirmed')
    return cmd
  }
  return {
    read,
    save(input: PlantCommand) {
      const saved = read()
      if (saved && !equalFields(saved, input)) throw new Error('unconfirmed')
      storage.setItem(key, JSON.stringify(input))
    },
    clear(input: PlantCommand) { if (equalFields(read(), input)) storage.removeItem(key) },
  }
}

export class PlantRejected extends CompanyError {}

export async function operations(company: CompanyDetail, signal: AbortSignal, input?: PlantCommand, request = fetch): Promise<PlantView> {
  const { issuer, subject, organizationId } = company
  const path = companyPath(organizationId) + '/operations'
  let receipt
  if (input) {
    if (input.issuer !== issuer || input.organizationId !== organizationId || input.subject !== subject) throw new CompanyError(409, 'account_changed')
    try {
      receipt = await companyCall(path, subject, signal, request, input, 'POST')
    } catch (e) {
      if (e instanceof CompanyError && e.status < 500) throw new PlantRejected(e.status, e.message)
      throw e
    }
    if (!equalFields(receipt?.input, input) || receipt.revision !== input.expectedRevision + 1) throw new CompanyError(503, 'unconfirmed')
  }
  const book: PlantView = await companyCall(path, subject, signal, request)
  if (book?.issuer !== issuer || book.subject !== subject || book.organizationId !== organizationId || !Array.isArray(book.history) ||
      book.history.length !== book.revision || !book.history.every((r, i) => r.revision === i + 1 && r.input?.issuer === issuer && r.input.organizationId === organizationId) ||
      !Array.isArray(book.notices) || !Array.isArray(book.facilities?.cards) || !Array.isArray(book.facilities.incidents) ||
      !Array.isArray(book.balances) || !Array.isArray(book.stock?.units) || !Array.isArray(book.stock.waybills) ||
      !Array.isArray(book.production?.routes) || !Array.isArray(book.production.batches) || !Array.isArray(book.production.stops) || (receipt && !book.history.some(r => equalFields(r, receipt)))) {
    throw new CompanyError(503, 'unconfirmed')
  }
  return book
}

export type Fulfillment = Identity & {
  revision: number
  blueprintRevision: number
  purchaseRevision: number
  exercise: boolean
  externalConfirmed: boolean
  terms: { instance: string; order: string; version: number; currency: string; supplier: string; product: string
    material: string; customer: string; outsourced: boolean; unitMinor: number; processingMinor: number; totalMinor: number }
  plan: { revision: number; requested: number; resource: string; currency: string; due: string
    completeBy: string | null; allocated: number; productionLimit: number; onTime: number; delayMinor: number }
  purchase: string
  heldMinor: number
  matched: number
  payableMinor: number
  rawLots: { lot: string; accepted: number; issued: number; remaining: number | null }[]
  supplierReturned: number
  rawReceived: number
  rawRemaining: number
  lots: { lot: string; batch: string; quantity: number; accepted: number; scrap: number; rework: number; uninspected: number
    stocked: number; delivered: number; returned: number; recalled: boolean; isolated: number; outstandingRecall: number
    awaitingOutsideProof: boolean; schedule: number; purchaseRevision: number; costMinor: number; waybills: string[]
    replacements: Record<string, string> }[]
  issued: number
  delivered: number
  open: number
  costMinor: number
  deliveryValueMinor: number
  marginMinor: number
  recognizedDeltaMinor: number | null
  posting: null | { sale: number; instance: string; currency: string; net: number; recognized: number; cash: number
    receivable: number; badDebt: number; tax: number; remaining: number; returned: number }
}

export async function fulfillment(company: CompanyDetail, instance: string, revision: number, signal: AbortSignal, request = fetch): Promise<Fulfillment> {
  const { issuer, organizationId, subject } = company
  const path = companyPath(organizationId) + '/operations/fulfillment/' + encodeURIComponent(instance)
  const f: Fulfillment = await companyCall(path, subject, signal, request)
  const uncertain = new CompanyError(503, 'unconfirmed')
  if (!f || f.issuer !== issuer || f.organizationId !== organizationId || f.subject !== subject ||
      f.terms?.instance !== instance || f.revision !== revision || f.exercise !== true || f.externalConfirmed !== false ||
      f.plan?.currency !== f.terms.currency || f.plan?.resource !== f.terms.product || !Array.isArray(f.lots) || !f.lots.length) throw uncertain
  const total = (field: 'quantity' | 'delivered' | 'costMinor') => f.lots.reduce((n, lot) => n + lot[field], 0)
  const valid = (n: number) => Number.isSafeInteger(n) && n >= 0
  if (![f.supplierReturned, f.rawReceived, f.rawRemaining, f.issued, f.delivered, f.open, f.costMinor, f.deliveryValueMinor,
        f.plan.requested, f.plan.allocated, f.plan.productionLimit, f.heldMinor, f.payableMinor, f.matched, f.terms.unitMinor, f.terms.totalMinor].every(valid) ||
      f.plan.productionLimit > f.plan.allocated || f.plan.allocated > f.plan.requested || f.rawReceived !== f.rawRemaining + f.issued || f.plan.requested !== f.delivered + f.open ||
      f.terms.totalMinor !== f.plan.requested * f.terms.unitMinor || f.deliveryValueMinor !== f.delivered * f.terms.unitMinor ||
      f.marginMinor !== f.deliveryValueMinor - f.costMinor || total('costMinor') !== f.costMinor ||
      f.issued !== total('quantity') || f.delivered !== total('delivered') || new Set(f.lots.map(l => l.batch)).size !== f.lots.length ||
      !f.lots.every(l => l.quantity === l.accepted + l.rework + l.scrap + l.uninspected &&
        l.stocked <= l.accepted && l.delivered + l.returned <= l.stocked && (!l.recalled || !l.delivered) &&
        Array.isArray(l.waybills) && l.replacements && typeof l.replacements === 'object' &&
        [l.quantity, l.accepted, l.rework, l.scrap, l.uninspected, l.stocked, l.delivered, l.returned, l.costMinor, l.outstandingRecall, l.isolated].every(valid))) throw uncertain
  const raw = new Map<string, number>()
  for (const l of f.lots) raw.set(l.lot, (raw.get(l.lot) ?? 0) + l.quantity)
  if (!Array.isArray(f.rawLots) || new Set(f.rawLots.map(v => v.lot)).size !== f.rawLots.length ||
      f.rawLots.reduce((n, v) => n + v.accepted, 0) !== f.rawReceived + f.supplierReturned ||
      f.rawLots.reduce((n, v) => n + v.issued, 0) !== f.issued ||
      f.rawLots.some(v => !valid(v.accepted) || !valid(v.issued) || v.accepted < v.issued || (raw.get(v.lot) ?? 0) !== v.issued ||
        v.remaining !== (f.supplierReturned ? null : v.accepted - v.issued))) throw uncertain
  const p = f.posting
  if (p === null ? f.recognizedDeltaMinor !== null : !p || p.instance !== instance || p.currency !== f.terms.currency ||
      p.net !== f.terms.totalMinor || f.recognizedDeltaMinor !== f.deliveryValueMinor - p.recognized ||
      ![p.cash, p.receivable, p.badDebt, p.tax, p.recognized, p.returned, p.remaining].every(valid) ||
      p.net !== p.recognized + p.remaining + p.returned || p.net + p.tax !== p.cash + p.receivable + p.returned + p.badDebt) throw uncertain
  return f
}
