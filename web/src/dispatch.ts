import { validServiceAccountSubject as uuid } from './permissions.ts'
import { companyCall, CompanyError, companyPath, equalFields } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

type Job = {
  key: string; run: string; step: string; role: string; goal: string; acceptance: string
  parent: string | null; blockers: string[]; subject: string; deadline: number; version: number
}
export type Target = { key: string; workspaceId: string; chartVersion: number }
export type Operation = Target & { action: 'create' | 'start' | 'reconcile' }
type Ticket = Target & {
  ticket: string | null; revision: number; departmentId: string; status: string
  movements: string[]; runs: string[]; approval: string | null; resultDigest: string | null
  receipt: { revision: number; version: number; instance: string } | null
}
export type Queue = Pick<CompanyDetail, 'issuer' | 'subject' | 'organizationId'> & { pending: Job[]; tickets: Ticket[] }

// A write that lost its response must be resolved from the scoped journal.
// The UI never supplies the ticket, the result or the state.
export async function dispatches(company: CompanyDetail, signal: AbortSignal, op?: Operation, request = fetch): Promise<Queue> {
  const { issuer, subject, organizationId } = company
  const path = companyPath(organizationId) + '/dispatches'
  if (op) {
    const { key, chartVersion, workspaceId, action } = op
    if (!Number.isSafeInteger(chartVersion) || chartVersion < 1 || !/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(workspaceId)) {
      throw new CompanyError(400, 'invalid_dispatch')
    }
    const result = await companyCall(path, subject, signal, request, { key, chartVersion, workspaceId, action, issuer, subject })
    if (result?.key !== key || result.workspaceId !== workspaceId || result.chartVersion !== chartVersion) {
      throw new CompanyError(503, 'dispatch_unconfirmed')
    }
  }
  const queue: Queue = await companyCall(path, subject, signal, request)
  if (queue?.issuer !== issuer || queue.subject !== subject || queue.organizationId !== organizationId ||
      !Array.isArray(queue.pending) || !Array.isArray(queue.tickets) ||
      queue.pending.some(j => !j?.key || !Array.isArray(j.blockers)) ||
      queue.tickets.some(t => !t?.key || !Array.isArray(t.movements) || !Array.isArray(t.runs)) ||
      (op && !queue.tickets.some(t => t.key === op.key && t.workspaceId === op.workspaceId && t.chartVersion === op.chartVersion))) {
    throw new CompanyError(503, 'dispatch_unconfirmed')
  }
  return queue
}

export type Submission = {
  run: string; fence: number; holder: string; summary: string; review: string
  reviewer: string; verdict: 'approve' | 'request_changes'; feedback: string | null
  inputTokens: number | null; outputTokens: number | null; spendSource: string; spendMicros: number | null
}
export type Delivery = Pick<Queue, 'issuer' | 'subject' | 'organizationId'> &
  Pick<Ticket, 'workspaceId' | 'key' | 'ticket' | 'approval' | 'resultDigest'> &
  { submissions: Submission[]; runsOfUnknownCost: number | null }

export async function readDelivery(company: CompanyDetail, row: Ticket, signal: AbortSignal, request = fetch): Promise<Delivery> {
  const path = companyPath(company.organizationId) + '/dispatches/' + encodeURIComponent(row.key) + '/delivery'
  const report: Delivery = await companyCall(path, company.subject, signal, request)
  if (report?.issuer !== company.issuer || report.subject !== company.subject || report.organizationId !== company.organizationId ||
      report.key !== row.key || report.workspaceId !== row.workspaceId || !report.ticket || report.ticket !== row.ticket ||
      !row.approval || report.approval !== row.approval || !row.resultDigest || report.resultDigest !== row.resultDigest ||
      !Array.isArray(report.submissions) || report.submissions.at(-1)?.review !== row.approval ||
      report.submissions.some((s, i, all) => !s?.summary || !s.holder || !s.reviewer || s.holder === s.reviewer ||
        !row.runs.includes(s.run) || !s.review || !Number.isSafeInteger(s.fence) || s.fence <= (all[i-1]?.fence ?? 0) ||
        s.verdict !== (i === all.length - 1 ? 'approve' : 'request_changes'))) {
    throw new CompanyError(503, 'dispatch_unconfirmed')
  }
  return report
}

type TrialTarget = { serviceId: string; period: number; approval: string; ticket: string; resultDigest: string }
type TrialCommand = { action: 'prepare' | 'deliver'; serviceId: string; period: number }
export type Trial = Pick<Queue, 'issuer' | 'subject' | 'organizationId'> & {
  key: string; simulation: true; target: TrialTarget | null; count: 0 | 1; postedAt: number | null
}

export async function testChannel(report: Delivery, signal: AbortSignal, cmd?: TrialCommand, request = fetch): Promise<Trial> {
  const { issuer, subject, key, organizationId, ticket, approval, resultDigest } = report
  const path = companyPath(organizationId) + '/dispatches/' + encodeURIComponent(key) + '/test-channel'
  const valid = (service: string, period: number) => uuid(service) && Number.isSafeInteger(period) &&
    period >= 100001 && period <= 999912 && period % 100 >= 1 && period % 100 <= 12
  if (!ticket || !approval || !resultDigest || (cmd && !valid(cmd.serviceId, cmd.period))) throw new CompanyError(400, 'invalid_dispatch')
  const target = cmd && { ticket, approval, resultDigest, serviceId: cmd.serviceId, period: cmd.period }
  const result: Trial = await companyCall(path, subject, signal, request, cmd && { issuer, subject, action: cmd.action, target })
  const t = result?.target
  if (result?.issuer !== issuer || result.organizationId !== organizationId || result.subject !== subject ||
    result.key !== key || result.simulation !== true || (cmd && !equalFields(target, t)) ||
    (t !== null && (!t || !valid(t.serviceId, t.period) || t.ticket !== ticket || t.approval !== approval || t.resultDigest !== resultDigest)) ||
    (result.count === 0 ? result.postedAt !== null || cmd?.action === 'deliver' :
      result.count !== 1 || !t || !Number.isSafeInteger(result.postedAt) || Number(result.postedAt) <= 0)) {
    throw new CompanyError(503, 'dispatch_unconfirmed')
  }
  return result
}
