import { CompanyError, companyPath } from './companies.ts'
import type { CompanyDetail } from './companies.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

type Period = { from: number; until: number | null }
export type Chart = {
  nodeKinds: string[]
  nodes: (Period & { id: string; kind: string; label: string })[]
  relations: { kind: string; acyclic: boolean; maxOutgoing: number | null; maxIncoming: number | null }[]
  edges: (Period & { id: string; label?: string; kind: string; source: string; target: string; scope: string })[]
  agreements: (Period & { id: string; peer: string; scope: string })[]
}
export type ChartView = {
  issuer: string; subject: string; organizationId: string; revision: number; at: number
  version: number | null; active: Chart | null; draft: Chart | null
  schedule: { version: number; draft: number; effectiveAt: number }[]
}
export type ChartEdit = {
  requestId: string; expectedRevision: number
  change: { kind: 'draft'; chart: Chart } | { kind: 'publish'; draft: number; effectiveAt: number }
}
export class ChartProblem extends CompanyError {
  path: string
  constructor(status: number, message: string, path: string) {
    super(status, message)
    this.path = path
  }
}

export function unix(value: string) {
  return value ? Math.floor(Date.parse(value) / 1000) : 0
}
export function localDate(value: number | null) {
  if (!value) return ''
  const date = new Date(value * 1000)
  return new Date(date.getTime() - date.getTimezoneOffset() * 60000).toISOString().slice(0, 19)
}

export async function organizationChart(company: CompanyDetail, signal: AbortSignal, at?: number,
  edit?: ChartEdit, request = fetch): Promise<ChartView> {
  const { issuer, subject, organizationId } = company
  const path = companyPath(organizationId) + '/chart'
  const options = { signal, credentials: 'same-origin', cache: 'no-store' } as const
  const headers = { Accept: 'application/json', 'X-Orbit-Subject': subject }
  const decode = async (response: Response) => {
    const data = await response.json().catch(() => null)
    signal.throwIfAborted()
    if (!response.ok) throw new ChartProblem(response.status, data?.error ?? 'unavailable', data?.path ?? '')
    return data
  }
  if (at !== undefined && !(Number.isSafeInteger(at) && at >= 0 && at < 253402300800)) {
    throw new CompanyError(400, 'invalid_time')
  }
  if (edit) {
    if (!uuid(edit.requestId) || !Number.isSafeInteger(edit.expectedRevision) || edit.expectedRevision < 0) {
      throw new CompanyError(400, 'invalid_chart')
    }
    const receipt = await decode(await request(path, { ...options, method: 'PUT',
      headers: { ...headers, 'Content-Type': 'application/json' }, body: JSON.stringify({ ...edit, issuer, subject }),
    }))
    if (receipt?.requestId !== edit.requestId || receipt.revision !== edit.expectedRevision + 1) {
      throw new CompanyError(503, 'chart_unconfirmed')
    }
  }
  const view: ChartView = await decode(await request(path + (at === undefined ? '' : '?at=' + at),
    { ...options, method: 'GET', headers }))
  if (view?.issuer !== issuer || view.subject !== subject || view.organizationId !== organizationId ||
      (at !== undefined && view.at !== at) || !Number.isSafeInteger(view.revision) ||
      view.revision < (edit ? edit.expectedRevision + 1 : 0) || !Array.isArray(view.schedule) ||
      (view.version === null) !== (view.active === null)) throw new CompanyError(503, 'chart_unconfirmed')
  return view
}

// Layout only. Multi-parent edges and cycles remain in the original graph.
export function chartLevels({ nodes, edges }: {
  nodes: { id: string }[]; edges: { source: string; target: string }[]
}): string[][] {
  const remaining = new Map(nodes.map(n => [n.id, 0]))
  const outgoing = new Map(nodes.map(n => [n.id, [] as string[]]))
  for (const {source,target} of edges) {
    if (!remaining.has(source) || !remaining.has(target)) continue
    outgoing.get(source)!.push(target)
    remaining.set(target, remaining.get(target)! + 1)
  }
  let ready = [...remaining.keys()].filter(id => remaining.get(id) === 0)
  const levels: string[][] = []
  while (remaining.size) {
    // The chart can permit cycles. Start at the first unplaced node of a closed group.
    const level = ready.length ? ready : [remaining.keys().next().value!]
    levels.push(level)
    ready = []
    for (const id of level) remaining.delete(id)
    for (const id of level) for (const child of outgoing.get(id)!) {
      if (!remaining.has(child)) continue
      const next = remaining.get(child)! - 1
      remaining.set(child, next)
      if (!next) ready.push(child)
    }
  }
  return levels
}

// One snapshot per effective publication. A later publication at the same
// instant supersedes the other version before it can ever be read.
export function chartHistory(chart: Pick<ChartView, 'schedule' | 'version' | 'at'>) {
  const schedule = chart.schedule.filter(p => p.effectiveAt <= chart.at)
    .sort((a,b) => b.effectiveAt - a.effectiveAt || b.version - a.version)
  const result: { version: number; at: number }[] = []
  if (schedule[0]?.version !== chart.version) return result
  let end = schedule[0].effectiveAt
  for (const publication of schedule) {
    if (publication.effectiveAt === end) continue
    result.push({ version: publication.version, at: end - 1 })
    end = publication.effectiveAt
  }
  return result
}

export type StructureItem = Chart['nodes'][number] | Chart['edges'][number]
export type StructureChange = {
  type: 'node' | 'edge'
  before?: StructureItem
  after?: StructureItem
}

// Compare the two visible graphs only. Neither the latest private draft nor
// the set of permitted relationship types is evidence of an actual change.
export function compareStructure(before: Chart, after: Chart) {
  const changes: StructureChange[] = []
  for (const type of ['node', 'edge'] as const) {
    const key = type === 'node' ? 'nodes' : 'edges'
    const prior = new Map<string, StructureItem>(before[key].map(item => [item.id, item]))
    for (const item of after[key]) {
      const old = prior.get(item.id)
      prior.delete(item.id)
      if (!old || item.label !== old.label || item.kind !== old.kind || item.from !== old.from ||
          item.until !== old.until || ('source' in item && 'source' in old &&
          (item.source !== old.source || item.target !== old.target || item.scope !== old.scope))) {
        changes.push({type, before:old, after:item})
      }
    }
    for (const item of prior.values()) changes.push({type, before:item})
  }
  return changes
}
