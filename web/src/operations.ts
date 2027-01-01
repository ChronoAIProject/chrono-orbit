import { companyCall, companyPath, CompanyError, equalFields } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

type Identity = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'>

export const actions = {
  route: 'product material steps critical',
  substitute: 'route material until record',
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
    recalls: { batch: string; customers: string[]; reason: string; record: string }[]
    counts: { warehouse: string; observed: number; book: number; record: string }[]
  }
  history: { revision: number; input: PlantCommand; at: number }[]
}

export function fieldType(name: string) {
  if (['route', 'quantity', 'accepted', 'rework', 'scrap', 'observed', 'costMinor', 'residualMinor'].includes(name)) return 'number'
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
