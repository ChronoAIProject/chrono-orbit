import { companyCall, CompanyError } from './companies.ts'
import { employeePath } from './employeeKeys.ts'
import type { Employee } from './employeeKeys.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export const capabilities = ['model','prompt','skills','tools','memory','streaming','cancellation','cost','destination','recovery'] as const
type Gap = { contractRevision: string | null; blocker: string; requirements: string[] }
type Register = { kind: 'register'; runtimeId: string; witnessId: string; runId: string; profileVersion: number; protocol: string; required: string[] }
type Move = { kind: 'move'; registration: string; sourceRevision: number }
export type BackendCommand = { expectedRevision: number; requestId: string; change: Register | Move }
type Command = BackendCommand & { issuer: string; subject: string }
type Binding = { agentId: string; runtimeId: string; externalId: string; revision: number; access: string }
type Work = { id: string; revision: number; fence: number | null; runId: string | null; history: string[]; status: string }
type Plan = {
  command: Command & { change: Register }; source: Binding; state: 'ready' | 'blocked'
  capabilities: Record<string, string>; work: Work[]; blockers: string[]; scopes: string[]
  evidenceWorkId: string; spendSource: string | null; spendMicros: number | null
}
type Receipt = { command: Command; before: Plan; after: Binding; work: Work[]; observedAt: number }
export type BackendView = Pick<Employee, 'issuer' | 'subject' | 'organizationId' | 'workspaceId' | 'agentId'> & {
  unavailable: Record<string, Gap>
  revision: number; registration: Plan | null; pending: Command | null; moves: Receipt[]; registrations: Command[]
}
function unknown(): never { throw new CompanyError(503, 'backend_unconfirmed') }
function sameRequest(c: Command, e: Employee, input: BackendCommand) {
  const a = c?.change
  const b = input.change
  return c?.subject === e.subject && c.issuer === e.issuer && c.requestId === input.requestId &&
    c.expectedRevision === input.expectedRevision && (b.kind === 'move' ?
      a?.kind === 'move' && a.sourceRevision === b.sourceRevision && a.registration === b.registration :
      a?.kind === 'register' && a.runtimeId === b.runtimeId && a.witnessId === b.witnessId &&
      a.runId === b.runId && a.profileVersion === b.profileVersion && a.protocol === b.protocol &&
      JSON.stringify(a.required) === JSON.stringify(b.required))
}

export async function employeeBackend(e: Employee, signal: AbortSignal, input?: BackendCommand, request = fetch): Promise<BackendView> {
  const { issuer, subject } = e
  const v: BackendView = await companyCall(employeePath(e) + '/backend', subject, signal, request,
    input && { ...input, issuer, subject })
  if (v?.issuer !== issuer || v.subject !== subject || v.organizationId !== e.organizationId || v.workspaceId !== e.workspaceId ||
    v.agentId !== e.agentId || !Number.isSafeInteger(v.revision) || v.revision < 0 || !Array.isArray(v.registrations) ||
    !Array.isArray(v.moves) || !v.moves.every(m => m?.after?.agentId === e.agentId && m.before?.source?.agentId === e.agentId &&
      m.after.revision === m.before.source.revision + 1 && m.after.runtimeId === m.before.command?.change?.runtimeId &&
      m.after.externalId === m.before.source.externalId && Array.isArray(m.work))) unknown()
  if (!v.unavailable || typeof v.unavailable !== 'object' || Array.isArray(v.unavailable) ||
      !['nyxBot','cma','heca','managed','self'].every(k => {
        const gap = v.unavailable[k]
        return typeof gap?.blocker === 'string' && gap.blocker && Array.isArray(gap.requirements) &&
          gap.requirements.every(x => typeof x === 'string') &&
          (gap.contractRevision === null || /^[a-f0-9]{40}$/.test(gap.contractRevision))
      })) unknown()
  const r = v.registration
  if (r !== null && (r?.source?.agentId !== e.agentId || !['ready','blocked'].includes(r.state) ||
    r.command?.change?.kind !== 'register' || !uuid(r.command.requestId) || !Array.isArray(r.work) ||
    !Array.isArray(r.scopes) || !Array.isArray(r.blockers) || (r.state === 'ready' && (r.blockers.length > 0 || r.command.change.protocol !== 'guildNative')) ||
    !capabilities.every(c => ['observed','unknown'].includes(r.capabilities?.[c])))) unknown()
  if (v.pending !== null && (!r || !uuid(v.pending?.requestId) || v.pending?.change?.kind !== 'move' ||
    v.pending.change.registration !== r.command.requestId || v.pending.change.sourceRevision !== r.source.revision ||
    v.pending.subject !== r.command.subject || v.pending.issuer !== issuer)) unknown()
  if (input && (!(v.revision > input.expectedRevision) ||
    ![...v.registrations, ...v.moves.map(m => m.command), ...(v.pending ? [v.pending] : [])].some(c => sameRequest(c, e, input)))) unknown()
  return v
}
