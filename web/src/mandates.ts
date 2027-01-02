import { companyCall, CompanyError, companyPath, equalFields } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import { validClaimValue, validServiceAccountSubject as uuid } from './permissions.ts'
import type { Workspace } from './blueprint/client.ts'
import type { ChartView } from './chart.ts'
import type { Queue } from './dispatch.ts'

export const mandateFields = ['role', 'goal', 'acceptance'] as const
export type Limit = Record<typeof mandateFields[number], boolean> & { until: number }
export type Delegate = {
  organizationId: string; workspaceId: string; subject: string
  agentId: string; appointmentId: string; scope: string
}
export type AppointmentRef = Omit<Delegate,'subject'>
export type Grant = {
  delegate: Delegate; workspaceId: string; workflow: string; version: number; step: string
  action: 'draft' | 'publish'; from: number
}
export type MandateChange = { kind: 'grant'; grant: Grant; limit: Limit }
  | {kind: 'narrow'; limit: Limit} | {kind: 'revoke'}
export type MandateRef = { mandateId: string; expectedRevision: number; requestId: string }
export type Edit = MandateRef & { change: MandateChange }
export type Mandate = { mandateId: string; revision: number; grant: Grant; limit: Limit; revoked: boolean }
type Context = Pick<CompanyDetail,'issuer'|'subject'|'organizationId'>
export type MandateReceipt = Context & Omit<Edit, 'expectedRevision'> & {
  revision: number; recordedAt: number; channel: 'browser' | 'service'
}
export type MandatePage = Context & { at: number; items: Mandate[]; next: string | null }
export type Representation = Context & {
  target: string; at: number; mandate: Mandate; publicationScope?: 'withinScope' | 'blocked'
}

function invalid(): never { throw new CompanyError(400, 'invalid_mandate') }
function unknownResult(): never { throw new CompanyError(503, 'mandate_unconfirmed') }
function positive(n: unknown): n is number { return Number.isSafeInteger(n) && Number(n) > 0 }
// A stored reference is only a GET locator. Never deserialize a command for re-submission.
export function mandateRef(value: unknown): MandateRef | undefined {
  if (!value || typeof value !== 'object') return
  const { mandateId,requestId,expectedRevision } = value as Partial<MandateRef>
  if (!uuid(mandateId) || !uuid(requestId) || typeof expectedRevision !== 'number' ||
      !Number.isSafeInteger(expectedRevision) || !positive(expectedRevision + 1) ||
      (expectedRevision === 0) !== (mandateId === requestId)) return
  return { mandateId, requestId, expectedRevision }
}
function validLimit(l: Limit) {
  return positive(l?.until) && l.until < 253402300800 && mandateFields.every(k => typeof l[k] === 'boolean') &&
    mandateFields.some(k => l[k])
}
const workspaceId = (id: string) => /^wsp_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(id)
function validAppointment(a: AppointmentRef) {
  return uuid(a?.organizationId) && uuid(a.appointmentId) && validClaimValue(a.scope) &&
    workspaceId(a.workspaceId) && /^agt_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(a.agentId)
}
// Contact information only. A copied reference cannot set the reader or authorize an action.
export function appointmentRef(text: string): AppointmentRef | undefined {
  if (text.length > 2048) return
  try {
    const row = JSON.parse(text)
    if (validAppointment(row) && Object.keys(row).length === 5) return row
  } catch { /* The form still accepts individually entered fields. */ }
}
function validGrant(g: Grant) {
  const d = g?.delegate
  return uuid(d?.subject) && validAppointment(d) && workspaceId(g.workspaceId) &&
    validClaimValue(g.workflow) && validClaimValue(g.step) &&
    positive(g.version) && (g.action === 'draft' || g.action === 'publish') && Number.isSafeInteger(g.from) && g.from >= 0
}
function validSummary(m: Mandate) {
  return uuid(m?.mandateId) && positive(m.revision) && validGrant(m.grant) &&
    validLimit(m.limit) && m.limit.until > m.grant.from && typeof m.revoked === 'boolean'
}
function matches(c: Context, row: Context) {
  return row?.issuer === c.issuer && row.organizationId === c.organizationId && row.subject === c.subject
}

// Both inputs are scoped by the issuing company's current administrator.
// Historical workspaces are editable hints, never proof of a live mapping.
export function mandateWorkspaces(c: Context, chart: Pick<ChartView, keyof Context | 'version'>,
  queue?: Context & { tickets: Pick<Queue['tickets'][number], 'workspaceId'|'chartVersion'>[] }) {
  if (!queue || !matches(c,chart) || !matches(c,queue) || !positive(chart.version)) return []
  return [...new Set(queue.tickets.filter(row => row.chartVersion === chart.version &&
    workspaceId(row.workspaceId)).map(row => row.workspaceId))]
}

export function mandateTargets(w: Pick<Workspace,'workflows'|'versions'|'published'>,
  nodes: {id:string;label:string}[] = []) {
  const labels = w.versions.find(v => v.revision === w.published)?.definition.handoffs ?? []
  const latest = new Map<string, Workspace['workflows']['versions'][number]>()
  for (const v of w.workflows.versions) {
    if ((latest.get(v.graph.key)?.revision ?? 0) < v.revision) latest.set(v.graph.key, v)
  }
  return Array.from(latest.values()).flatMap(v => {
    const steps = v.graph.nodes.filter(n => n.action.kind === 'guild')
    return steps.map(n => ({
      workflow: v.graph.key, label: labels.find(h => h.workflow === v.graph.key)?.label ?? v.graph.key,
      version: v.revision, step: n.key, multiStep: steps.length > 1, published: v.published,
      role: String(n.action.role), department: nodes.find(node => node.id === n.action.role)?.label,
    }))
  })
}

function root(c: Context) { return companyPath(c.organizationId) + '/mandates' }

export async function mandates(c: Context, signal: AbortSignal, after?: string, request = fetch) {
  if (after !== undefined && !uuid(after)) return invalid()
  const page: MandatePage = await companyCall(root(c) + (after ? '?after=' + after : ''), c.subject, signal, request)
  if (!matches(c,page) || !positive(page.at) || !Array.isArray(page.items) || page.items.length > 20 ||
      !page.items.every((m,i) => validSummary(m) && m.mandateId > (i ? page.items[i-1].mandateId : after ?? '')) ||
      (page.next !== null && (!uuid(page.next) || page.items.at(-1)?.mandateId !== page.next))) return unknownResult()
  return page
}

export async function mandateHistory(c: Context, id: string, signal: AbortSignal, request = fetch): Promise<MandateReceipt[]> {
  if (!uuid(id)) return invalid()
  const record = await companyCall(root(c) + '/' + id, c.subject, signal, request)
  const rows: MandateReceipt[] = record?.history
  const seen = new Set<string>()
  if (record?.mandateId !== id || !Array.isArray(rows) || !rows.length || record.revision !== rows.length ||
      !rows.every((r,i) => {
        if (r?.mandateId !== id || r.issuer !== c.issuer || r.organizationId !== c.organizationId ||
            !uuid(r.subject) || !uuid(r.requestId) || seen.has(r.requestId) || r.revision !== i + 1 ||
            !positive(r.recordedAt) || (r.channel !== 'browser' && r.channel !== 'service')) return false
        seen.add(r.requestId)
        const change = r.change
        if (i === 0) return r.requestId === id && change?.kind === 'grant' && validGrant(change.grant) &&
          validLimit(change.limit) && change.grant.from < change.limit.until && change.limit.until > r.recordedAt
        if (change?.kind === 'revoke') return i === rows.length-1
        const prior = rows[i-1].change
        const first = rows[0].change
        return first.kind === 'grant' && prior.kind !== 'revoke' && change?.kind === 'narrow' &&
          validLimit(change.limit) && change.limit.until > Math.max(first.grant.from, r.recordedAt) &&
          change.limit.until <= prior.limit.until && mandateFields.every(k => !change.limit[k] || prior.limit[k]) &&
          !equalFields(change.limit,prior.limit)
      })) return unknownResult()
  return rows
}

export async function recoverMandate(c: Context, op: MandateRef | Edit, signal: AbortSignal, request = fetch) {
  if (!mandateRef(op)) return invalid()
  const rows = await mandateHistory(c, op.mandateId, signal, request)
  const r = rows.find(row => row.requestId === op.requestId)
  if (!r || r.subject !== c.subject || r.revision !== op.expectedRevision + 1 ||
      ('change' in op && !equalFields(r.change, op.change))) return unknownResult()
  return { receipt: r, history: rows }
}

export async function writeMandate(c: Context, op: Edit, signal: AbortSignal, request = fetch) {
  const { mandateId, expectedRevision, change, requestId } = op
  if (!mandateRef(op) || (expectedRevision === 0) !== (change.kind === 'grant') ||
      (change.kind !== 'revoke' && !validLimit(change.limit)) ||
      (change.kind === 'grant' && (!validGrant(change.grant) ||
        change.grant.delegate.subject === c.subject || change.grant.from >= change.limit.until))) return invalid()
  const r: MandateReceipt = await companyCall(root(c) + '/' + mandateId, c.subject, signal, request, {
    issuer: c.issuer, subject: c.subject, expectedRevision, requestId, change,
  })
  if (!matches(c,r) || r.mandateId !== mandateId || r.requestId !== requestId ||
      r.revision !== expectedRevision+1 || !equalFields(r.change,change)) return unknownResult()
  const saved = await recoverMandate(c,op,signal,request)
  if (!equalFields(r,saved.receipt)) return unknownResult()
  return saved
}

export async function representation(c: Context, target: string, id: string, signal: AbortSignal, request = fetch) {
  if (!uuid(target) || !uuid(id)) return invalid()
  const row: Representation = await companyCall(companyPath(c.organizationId) + '/representations/' + target + '/' + id,
    c.subject, signal, request)
  const m = row?.mandate
  if (!matches(c,row) || row.target !== target || !positive(row.at) || !validSummary(m) || m.revoked ||
      m.mandateId !== id || m.grant.delegate.subject !== c.subject || m.grant.delegate.organizationId !== c.organizationId ||
      m.grant.from > row.at || m.limit.until <= row.at ||
      (m.grant.action === 'publish' ? row.publicationScope !== 'withinScope' && row.publicationScope !== 'blocked'
        : row.publicationScope !== undefined)) return unknownResult()
  return row
}
