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
  state: 'pending' | 'accepted'; waiting: number; openWork: string[]; runs: string[]
  guildRevision: number; activeRuns: number | null; guildDisabled: boolean; guildKeys: number; localKeyClosed: boolean; unresolved: string[]
}
export function inventory(value: string): Entry[] {
  return value.split(/\r?\n/).map(v => v.trim()).filter(Boolean).map(line => {
    const [category, ...rest] = line.split(/\s+/)
    if (!categories.some(k => k === category) || !rest.length) throw new CompanyError(400, 'invalid_staffing')
    return { category, reference: rest.join(' ') }
  })
}
export async function handover(company: CompanyDetail, workspace: string, id: string, revision: number, signal: AbortSignal, request = fetch): Promise<Handover> {
  if (!/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(workspace) || !uuid(id)) throw new CompanyError(400, 'invalid_staffing')
  const path = companyPath(company.organizationId) + '/workspaces/' + workspace + '/staffing/handover?case=' + id
  const v: Handover = await companyCall(path, company.subject, signal, request)
  if (v?.issuer !== company.issuer || v.subject !== company.subject || v.organizationId !== company.organizationId ||
    v.workspaceId !== workspace || v.case !== id || v.revision !== revision || !['pending', 'accepted'].includes(v.state) ||
    !Array.isArray(v.unresolved) || !Array.isArray(v.openWork) || !Array.isArray(v.runs) ||
    !Number.isSafeInteger(v.guildRevision) || v.guildRevision < 1 ||
    (v.activeRuns !== null && (!Number.isSafeInteger(v.activeRuns) || v.activeRuns < 0)) ||
    !Number.isSafeInteger(v.waiting) || !Number.isSafeInteger(v.guildKeys) || typeof v.localKeyClosed !== 'boolean' ||
    typeof v.guildDisabled !== 'boolean') throw new CompanyError(503, 'staffing_unconfirmed')
  return v
}
