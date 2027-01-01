import { companyCall, CompanyError, companyPath, equalFields } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

// Preserve the exact publication across a session refresh. Only a scoped server response confirms it.
export function capacityRecovery(company: CompanyDetail, year: number, storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> = sessionStorage) {
  const key = JSON.stringify(['orbit-capacity', company.issuer, company.organizationId, company.subject, year])
  function read(): CapacityCommand | undefined {
    const raw = storage.getItem(key)
    if (raw === null) return
    const saved = JSON.parse(raw)
    if (saved?.issuer !== company.issuer || saved.subject !== company.subject || saved.organizationId !== company.organizationId ||
        !saved.publish || !saved.requestId || !saved.schedule?.start?.startsWith(year + '-')) throw new Error('unconfirmed')
    return saved
  }
  return {
    read,
    save(input: CapacityCommand) {
      const saved = read()
      if (!input.publish || (saved && !equalFields(saved, input))) throw new Error('unconfirmed')
      if (!saved) storage.setItem(key, JSON.stringify(input))
    },
    clear(input: CapacityCommand) {
      if (equalFields(read(), input)) storage.removeItem(key)
    },
  }
}

type Basis = { year: number; planVersion: number; baseline: number; edition: number; currency: string; demand: number }
export type SupplyPeriod = { through: string; forecast: number; wip: number; material: number; late: number; equipment: number; outage: number }
export type FirmOrder = { id: string; due: string; quantity: number; converted: number; priority: number; lateMinor: number; outsideMinor: number | null }
export type Schedule = {
  resource: string; unit: string; source: string; reason: string; start: string; freezeUntil: string; stock: number
  service: null | { workspaceId: string; skill: string; version: string }
  periods: SupplyPeriod[]; orders: FirmOrder[]
}
export type CapacityCommand = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'> & {
  schedule: Schedule; requestId: string; publish: boolean; planVersion: number; edition: number; expectedRevision: number; staffingRevision: number | null
}
type Balance = {
  through: string; forecast: number; firm: number; converted: number; demand: number; backlog: number; opening: number; wip: number
  capacity: number; promised: number; forecastCover: number; gap: number; closing: number
}
type Commitment = {
  id: string; due: string; quantity: number; onTime: number; remaining: number; allocations: { through: string; quantity: number }[]
  completeBy: string | null; lateMinor: number; outsideMinor: number | null
}
export type CapacityReceipt = {
  revision: number; input: CapacityCommand; basis: Basis; balances: Balance[]; commitments: Commitment[]; staffingRevision: number | null
  affected: string[]; frozen: boolean; at: number
}
export type CapacityView = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'> & { basis: Basis; revision: number; history: CapacityReceipt[] }

function valid(row: CapacityReceipt, company: CompanyDetail, year: number) {
  return row?.input?.issuer === company.issuer && row.input.organizationId === company.organizationId &&
    row.basis?.year === year && row.basis.planVersion === row.input.planVersion && row.basis.edition === row.input.edition &&
    row.revision === row.input.expectedRevision + Number(row.input.publish) &&
    Array.isArray(row.balances) && row.balances.length > 0 && row.balances.length === row.input.schedule.periods.length &&
    row.balances.every((b, i) => b.through === row.input.schedule.periods[i].through &&
      [b.demand, b.promised, b.forecastCover, b.gap].every(n => Number.isSafeInteger(n) && n >= 0) &&
      b.promised + b.forecastCover + b.gap === b.demand && b.promised + b.forecastCover <= b.opening + b.wip + b.capacity) &&
    Array.isArray(row.affected) && Array.isArray(row.commitments) && row.commitments.length === row.input.schedule.orders.length
}

export async function readCapacity(company: CompanyDetail, year: number, signal: AbortSignal, request = fetch): Promise<CapacityView> {
  const data = await companyCall(companyPath(company.organizationId) + '/capacity/' + year, company.subject, signal, request)
  if (data?.issuer !== company.issuer || data.subject !== company.subject || data.organizationId !== company.organizationId ||
      data.basis?.year !== year || !Array.isArray(data.history) || data.history.length !== data.revision ||
      !data.history.every((r: CapacityReceipt, i: number) => valid(r, company, year) && r.revision === i + 1 && r.input.publish && !r.frozen)) {
    throw new CompanyError(503, 'invalid_capacity_view')
  }
  return data
}

export async function scheduleCapacity(company: CompanyDetail, year: number, signal: AbortSignal, input: CapacityCommand, request = fetch): Promise<CapacityReceipt> {
  if (input.organizationId !== company.organizationId || input.issuer !== company.issuer || input.subject !== company.subject) {
    throw new CompanyError(409, 'account_changed')
  }
  const row = await companyCall(companyPath(company.organizationId) + '/capacity/' + year, company.subject, signal, request, input, 'POST')
  if (!valid(row, company, year) || !equalFields(input, row.input) || (input.publish && row.frozen)) {
    throw new CompanyError(503, 'invalid_capacity_receipt')
  }
  return row
}
