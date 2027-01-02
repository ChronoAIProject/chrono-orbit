import { validServiceAccountSubject as uuid } from './permissions.ts'
import { companyCall, CompanyError, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'

type Job = {
  key: string; run: string; step: string; role: string; goal: string; acceptance: string
  parent: string | null; blockers: string[]; subject: string; deadline: number; version: number
}
export type Target = { key: string; workspaceId: string; chartVersion: number }
export type Operation = Target & { action: 'create' | 'start' | 'reconcile' }
type Ticket = Target & {
  run: string; observedAt: number | null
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
// Missing counters also round-trip as a pair of zeros. Keep the observed
// numbers, but don't present those defaults as evidence of zero usage.
export function submissionTokens({inputTokens, outputTokens}: Pick<Submission, 'inputTokens' | 'outputTokens'>, t: Record<string, string>) {
  const counts = (inputTokens ?? '—') + ' / ' + (outputTokens ?? '—')
  return inputTokens === 0 && outputTokens === 0 ? t.dispatchUnconfirmedTokens + ' · ' + counts : counts
}

// Only Guild's two reported sources can establish a charge, including zero.
export function submissionCost(row: Pick<Submission, 'spendSource' | 'spendMicros'>, t: Record<string, string>) {
  const {spendSource, spendMicros} = row
  if ((spendSource !== 'holder' && spendSource !== 'reporter') || spendMicros == null ||
      !Number.isSafeInteger(spendMicros) || spendMicros < 0) return t.dispatchUnknownCost
  return spendSource + ' · ' + spendMicros
}

export type Delivery = Pick<Queue, 'issuer' | 'subject' | 'organizationId'> &
  Pick<Ticket, 'workspaceId' | 'key' | 'ticket' | 'approval' | 'resultDigest'> &
  { submissions: Submission[]; runsOfUnknownCost: number | null }

function independentSubmissions(row: Ticket, submissions: Submission[]) {
  if (!Array.isArray(submissions) || !Array.isArray(row.runs) || submissions.at(-1)?.review !== row.approval) return false
  // The ticket contains every claim in fence order, including attempts without a draft.
  if (new Set(row.runs).size !== row.runs.length || submissions.at(-1)?.fence !== row.runs.length) return false
  const reviews = new Set<string>()
  // Independence covers the whole work item, including earlier drafts and later revisions.
  const holders = new Set(submissions.map(s => s?.holder))
  for (const [i, s] of submissions.entries()) {
    if (typeof s?.summary !== 'string' || !s.summary.trim() ||
        ![s.holder, s.reviewer, s.run, s.review].every(id => typeof id === 'string' && id.length > 0) ||
        holders.has(s.reviewer) || reviews.has(s.review) || !Number.isSafeInteger(s.fence) ||
        s.fence <= (submissions[i - 1]?.fence ?? 0) || row.runs[s.fence - 1] !== s.run ||
        s.verdict !== (i === submissions.length - 1 ? 'approve' : 'request_changes')) return false
    reviews.add(s.review)
  }
  return true
}

export async function readDelivery(company: CompanyDetail, row: Ticket, signal: AbortSignal, request = fetch): Promise<Delivery> {
  const path = companyPath(company.organizationId) + '/dispatches/' + encodeURIComponent(row.key) + '/delivery'
  const report: Delivery = await companyCall(path, company.subject, signal, request)
  if (report?.issuer !== company.issuer || report.subject !== company.subject || report.organizationId !== company.organizationId ||
      report.key !== row.key || report.workspaceId !== row.workspaceId || !report.ticket || report.ticket !== row.ticket ||
      !row.approval || report.approval !== row.approval || !row.resultDigest || report.resultDigest !== row.resultDigest ||
      !independentSubmissions(row, report.submissions)) {
    throw new CompanyError(503, 'dispatch_unconfirmed')
  }
  return report
}
