import { CompanyError, companyCall, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

export type LaunchInput = {
  issuer: string; subject: string; requestId: string; period: number; budgetRevision: number; blueprintVersion: number
}
export type Action = 'read' | 'draft' | 'confirm' | 'cancel'
const states = ['draft', 'accepted', 'awaitingAuthorization', 'pendingVerification', 'ready', 'cancelled'] as const
type State = typeof states[number]
export type Launch = {
  organizationId: string; input: LaunchInput; workspaceName: string; externalId: string; keyPrefix: string
  workspaceId: string | null; sent: boolean; state: State; revision: number
  steps: { at: number; stage: string; state: State }[]
  plan: { namespace: string; companyLimit: number; available: number; currency: string
    resources: { key: string; label: string; initial: string; transitions: string[] }[] }
  instances: { id: string; workspaceId: string; object: string; state: string }[]
  firstTask: { id: string; instanceId: string; assignedTo: string; state: string } | null
}

function positive(n: number) { return Number.isSafeInteger(n) && n > 0 }
function month(n: number) { return positive(n) && n >= 100001 && n <= 999912 && n % 100 > 0 && n % 100 <= 12 }

export async function prepareLaunch(company: CompanyDetail, period: number, requestId: string,
  signal: AbortSignal, request = fetch): Promise<LaunchInput> {
  if (!month(period) || !uuid(requestId)) throw new CompanyError(400, 'invalid_plan')
  const base = companyPath(company.organizationId)
  const { issuer, subject } = company
  const [blueprint, budget] = await Promise.all([
    companyCall(base + '/blueprint', subject, signal, request),
    companyCall(base + '/budget?period=' + period, subject, signal, request),
  ])
  if (!positive(blueprint?.published) || !positive(budget?.revision)) throw new CompanyError(409, 'missing_plan')
  return { issuer, subject, requestId, period, budgetRevision: budget.revision, blueprintVersion: blueprint.published }
}

function valid(input: LaunchInput) {
  return uuid(input?.requestId) && month(input.period) && positive(input.budgetRevision) && positive(input.blueprintVersion)
}

export async function launch(company: CompanyDetail, signal: AbortSignal, action: Action, expected?: LaunchInput, request = fetch): Promise<Launch | null> {
  const { issuer, subject, organizationId } = company
  if (action !== 'read' && (!expected || expected.subject !== subject || expected.issuer !== issuer || !valid(expected))) {
    throw new CompanyError(409, 'account_changed')
  }
  const suffix = action === 'confirm' || action === 'cancel' ? '/' + action : ''
  const url = companyPath(organizationId) + '/launch' + suffix
  const row: Launch | null = await companyCall(url, subject, signal, request, action === 'read' ? undefined : expected)
  if (row === null && action === 'read') return null
  if (!row || row.organizationId !== organizationId || !valid(row.input) || row.input.issuer !== issuer ||
      !row.input.subject || !states.includes(row.state) || !positive(row.revision) ||
      row.externalId !== 'orbit-' + organizationId + '-' + row.input.requestId ||
      !Array.isArray(row.steps) || row.steps.length !== row.revision || row.steps.at(-1)?.state !== row.state ||
      !Array.isArray(row.plan?.resources) || !row.plan.resources.length || !Array.isArray(row.instances) ||
      !positive(row.plan.available) || row.plan.available > row.plan.companyLimit ||
      (expected && Object.keys(expected).some(field => expected[field as keyof LaunchInput] !== row.input[field as keyof LaunchInput])) ||
      (row.state === 'ready' && (!row.sent || !row.workspaceId || !/^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(row.workspaceId) ||
       row.firstTask?.assignedTo !== row.input.subject || row.instances[0]?.id !== row.firstTask.instanceId ||
       row.instances.length !== row.plan.resources.length ||
       row.instances.some((r, i) => r.workspaceId !== row.workspaceId || r.object !== row.plan.resources[i].key)))) {
    throw new CompanyError(503, 'launch_unconfirmed')
  }
  return row
}
