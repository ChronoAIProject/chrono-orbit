import { companyCall, CompanyError } from './companies.ts'
import { employeePath } from './employeeKeys.ts'
import type { Employee } from './employeeKeys.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export const capabilities = ['model','prompt','skills','tools','memory','streaming','cancellation','cost','destination','recovery'] as const
type Gap = { contractRevision: string | null; blocker: string; requirements: string[] }
type Register = { kind: 'register'; runtimeId: string; witnessId: string; runId: string; profileVersion: number; protocol: string; required: string[] }
type WorkCheck = { kind: 'verifyWork'; movement: string; workId: string }
type Move = { kind: 'move'; registration: string; sourceRevision: number }
export type BackendCommand = { expectedRevision: number; requestId: string; change: Register | Move | WorkCheck }
type Command = BackendCommand & { issuer: string; subject: string }
type Binding = { agentId: string; runtimeId: string; externalId: string; revision: number; access: string }
type Work = { arrival?: WorkObservation; id: string; revision: number; fence: number | null; runId: string | null; history: string[]; status: string }
type Plan = {
  command: Command & { change: Register }; source: Binding; state: 'ready' | 'blocked'
  capabilities: Record<string, string>; work: Work[]; blockers: string[]; scopes: string[]
  evidenceWorkId: string; spendSource: string | null; spendMicros: number | null
}
type Receipt = { command: Command; before: Plan; after: Binding; work: Work[]; observedAt: number }
type Observation = WorkObservation & { command: Command & { change: WorkCheck } }
type WorkObservation = {
  moveSequence: string; claimSequence: string; submissionSequence: string | null; interruptionSequence?: string
  agentRevision: number; workRevision: number; status: 'working' | 'waiting' | 'queued' | 'in_review' | 'completed'
  runId: string; fence: number; progress: number | null; checkedFields: number | null
  inputTokens: number | null; outputTokens: number | null; spendSource: 'reporter' | 'holder' | 'unknown' | null
  spendMicros: number | null; observedAt: number
}
export type BackendView = Pick<Employee, 'issuer' | 'subject' | 'organizationId' | 'workspaceId' | 'agentId'> & {
  checks: Observation[]
  unavailable: Record<string, Gap>
  revision: number; registration: Plan | null; pending: Command | null; moves: Receipt[]; registrations: Command[]
}
function unknown(): never { throw new CompanyError(503, 'backend_unconfirmed') }
function sameRequest(c: Command, e: Employee, input: BackendCommand) {
  const a = c?.change
  const b = input.change
  return c?.subject === e.subject && c.issuer === e.issuer && c.requestId === input.requestId &&
    c.expectedRevision === input.expectedRevision && (b.kind === 'verifyWork' ?
      a?.kind === 'verifyWork' && a.movement === b.movement && a.workId === b.workId :
      b.kind === 'move' ?
      a?.kind === 'move' && a.sourceRevision === b.sourceRevision && a.registration === b.registration :
      a?.kind === 'register' && a.runtimeId === b.runtimeId && a.witnessId === b.witnessId &&
      a.runId === b.runId && a.profileVersion === b.profileVersion && a.protocol === b.protocol &&
      JSON.stringify(a.required) === JSON.stringify(b.required))
}

function observed(o: WorkObservation, move: Receipt | undefined) {
  const count = (v: number | null) => v === null || (Number.isSafeInteger(v) && v >= 0)
  const sequence = (v: unknown): v is string => typeof v === 'string' && /^\d{19}$/.test(v)
  const interrupted = o.status === 'waiting' || o.status === 'queued'
  if (interrupted) {
    if (!sequence(o.interruptionSequence) || o.interruptionSequence <= (o.submissionSequence ?? o.claimSequence)) return false
  } else if (o.interruptionSequence !== undefined) return false
  return /^run_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(o.runId) &&
    move && o.agentRevision >= move.after.revision && [o.agentRevision,o.workRevision,o.fence,o.observedAt].every(v => Number.isSafeInteger(v) && v > 0) &&
    sequence(o.moveSequence) && sequence(o.claimSequence) && o.moveSequence < o.claimSequence &&
    [o.checkedFields,o.progress,o.inputTokens,o.outputTokens,o.spendMicros].every(count) && (o.progress ?? 0) <= 100 &&
    (o.spendMicros === null || o.spendSource === 'holder' || o.spendSource === 'reporter') &&
    (o.status === 'working' || o.status === 'waiting'
      ? o.submissionSequence === null && o.checkedFields === null
      : ['in_review','completed','queued'].includes(o.status) && o.checkedFields !== null &&
        sequence(o.submissionSequence) && o.submissionSequence > o.claimSequence)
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
  if (v.moves.some(m => m.work.some(w => w.arrival !== undefined && (!w.arrival || !observed(w.arrival,m) ||
    w.arrival.interruptionSequence !== undefined ||
    w.arrival.workRevision !== w.revision || w.arrival.fence !== 1 || w.fence !== 1 || w.arrival.status !== w.status ||
    (w.status === 'working' && w.arrival.runId !== w.runId))))) unknown()
  if (!Array.isArray(v.checks) || !v.checks.every(c => c?.command?.change?.kind === 'verifyWork' &&
    c.command.issuer === issuer && uuid(c.command.requestId) &&
    /^wrk_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(c.command.change.workId) &&
    observed(c, v.moves.find(m => m.command.requestId === c.command.change.movement)))) unknown()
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
    ![...v.registrations, ...v.checks.map(c => c.command), ...v.moves.map(m => m.command), ...(v.pending ? [v.pending] : [])].some(c => sameRequest(c, e, input)))) unknown()
  return v
}
