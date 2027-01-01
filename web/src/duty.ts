import { companyCall, CompanyError, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export const categories = ['run', 'schedule', 'work', 'knowledge', 'credential', 'approval', 'asset', 'expense'] as const
type Entry = { category: string; reference: string }
export type DutyOrder =
  | { kind: 'shift'; appointment: string; zone: string; start: string; end: string }
  | { kind: 'leave'; appointment: string; delegate: string | null; start: string; end: string }
  | { kind: 'cancel'; slot: string }
  | { kind: 'suspend' | 'resume'; agentId: string }
  | { kind: 'exit'; agentId: string; items: Entry[] }
  | { kind: 'transfer'; appointment: string; items: Entry[] }
  | { kind: 'stopOffers'; case: string; guildRevision: number }
  | { kind: 'assign'; case: string; item: number; recipient: string }
  | { kind: 'accept'; case: string; item: number; evidence: string }
type Item = {
  category: string; reference: string | null; handler: string; recipient: string | null; owner: string | null; evidence: string | null
}
export type DutyBook = {
  zone: string | null
  suspended: string[]
  departed: string[]
  slots: { id: string; position: string; appointment: string; from: number; until: number; delegate: string | null; leave: boolean; cancelled: boolean }[]
  cases: { id: string; agentId: string; appointment: string | null; at: number; items: Item[] }[]
}
export type Handover = {
  organizationId: string; issuer: string; subject: string; workspaceId: string; agentId: string; revision: number; case: string
  state: 'pending' | 'accepted'; waiting: number; openWork: string[]; runs: string[]; openAsks: string[]
  scheduleSlots: string[]
  guildSchedules: { id: string; revision: number; role: 'assignee' | 'reviewer' }[] | null
  guildRevision: number; activeRuns: number | null; guildDisabled: boolean; guildKeys: number; localKeyClosed: boolean; unresolved: string[]
}
export function inventory(value: string): Entry[] {
  return value.split(/\r?\n/).map(v => v.trim()).filter(Boolean).map(line => {
    const [category, ...rest] = line.split(/\s+/)
    if (!categories.some(k => k === category) || !rest.length) throw new CompanyError(400, 'invalid_staffing')
    return { category, reference: rest.join(' ') }
  })
}
function guildIds(value: unknown, prefix: string): boolean {
  return Array.isArray(value) && new Set(value).size === value.length && value.every(id =>
    typeof id === 'string' && id.startsWith(prefix) && /^[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(id.slice(prefix.length)))
}

function schedules(v: Handover, transfer: boolean): boolean {
  const slots = v.scheduleSlots
  if (!Array.isArray(slots) || new Set(slots).size !== slots.length ||
    !slots.every(id => typeof id === 'string' && uuid(id))) return false
  const pending = v.unresolved.includes('schedule')
  const unknown = v.unresolved.includes('scheduleUnknown')
  if (transfer) return v.guildSchedules === null && !pending && !unknown
  if (unknown) return v.guildSchedules === null && !pending
  const rows = v.guildSchedules
  return Array.isArray(rows) && (rows.length > 0) === pending && rows.every(row => row && Number.isSafeInteger(row.revision) &&
    row.revision > 0 && (row.role === 'assignee' || row.role === 'reviewer')) && guildIds(rows.map(row => row.id), 'trg_')
}

export function scheduleSummary(v: Handover, t: Record<string, string>): string | null {
  if (v.guildSchedules === null) return v.unresolved.includes('scheduleUnknown') ? t.duty_scheduleUnknown : null
  return t.dutyScheduleTargets + ' · ' + v.guildSchedules.length
}

type AuditCase = Pick<DutyBook['cases'][number], 'id' | 'appointment' | 'agentId'>
export async function handover(company: CompanyDetail, workspace: string, row: AuditCase, revision: number, signal: AbortSignal, request = fetch): Promise<Handover> {
  const id = row.id
  if (!/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(workspace) || !uuid(id)) throw new CompanyError(400, 'invalid_staffing')
  const path = companyPath(company.organizationId) + '/workspaces/' + workspace + '/staffing/handover?case=' + id
  const v: Handover = await companyCall(path, company.subject, signal, request)
  if (v?.issuer !== company.issuer || v.subject !== company.subject || v.organizationId !== company.organizationId ||
    v.workspaceId !== workspace || v.case !== id || v.revision !== revision || !['pending', 'accepted'].includes(v.state) ||
    v.agentId !== row.agentId || !Array.isArray(v.unresolved) || !schedules(v, row.appointment !== null) ||
    !guildIds(v.openWork, 'wrk_') || !guildIds(v.runs, 'run_') || !guildIds(v.openAsks, 'ask_') ||
    !Number.isSafeInteger(v.guildRevision) || v.guildRevision < 1 ||
    (v.activeRuns !== null && (!Number.isSafeInteger(v.activeRuns) || v.activeRuns < 0)) ||
    !Number.isSafeInteger(v.waiting) || !Number.isSafeInteger(v.guildKeys) || typeof v.localKeyClosed !== 'boolean' ||
    typeof v.guildDisabled !== 'boolean') throw new CompanyError(503, 'staffing_unconfirmed')
  return v
}
