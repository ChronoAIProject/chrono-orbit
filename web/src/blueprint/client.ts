export type FieldType =
  | { kind: 'text' | 'dateTime' }
  | { kind: 'money'; currency: string }
  | { kind: 'choice'; options: string[] }
  | { kind: 'localized'; languages: string[] }
  | { kind: 'reference'; object: string }
  | { kind: 'attachment'; media: string[]; maxBytes: number }

export type Field = { key: string; label: string; required: boolean; fieldType: FieldType }
export type ObjectType = {
  key: string
  label: string
  fields: Field[]
  initial: string
  states: { key: string; terminal: boolean }[]
  transitions: { key: string; from: string; to: string; when: { kind: 'always' } | { kind: 'fieldPresent'; field: string } }[]
}
export type Definition = {
  objects: ObjectType[]
  edges: { key: string; from: string; to: string; maxTargets: number }[]
  views: { key: string; object: string; columns: string[]; countByState: boolean }[]
}
export type Version = { revision: number; namespace: string; author: string; source: string; draft: number | null; definition: Definition }
export type RecordInput = { object: string; values: Record<string, unknown>; links: { edge: string; target: string }[] }
export type Instance = {
  id: string
  state: string
  version: number
  record: RecordInput
  history: { revision: number; author: string; transition: string; state: string }[]
}
export type Workspace = {
  revision: number
  published: number | null
  versions: Version[]
  instances: Instance[]
  views: { key: string; counts: Record<string, number>; rows: { id: string; state: string; values: Record<string, unknown> }[] }[]
}
export type Change =
  | { kind: 'draft' | 'import'; definition: Definition }
  | { kind: 'publish'; draft: number }
  | { kind: 'advance'; id: string; transition: string }
  | { kind: 'create'; version: number; record: RecordInput }
export type Receipt = { revision: number; version: number; instance: string | null }
export type Problem = { path: string; code: string }
export type Preview = { status: 'completed' | 'rejected' | 'timeout'; trace: string[]; estimatedMinor: number | null; problems: Problem[] }
export type Pending = { key: string; body: { expectedRevision: number; change: Change } }

export class BlueprintError extends Error {
  status: number
  problems: Problem[]
  constructor(code: string, status: number, problems: Problem[] = []) {
    super(code)
    this.status = status
    this.problems = problems
  }
}

export function blueprintClient(subject: string, organization: string, signal: AbortSignal, request = fetch, hosted = true) {
  const root = '/api/v1/companies/' + encodeURIComponent(organization) + '/blueprint'
  async function send<T>(path: string, body?: unknown, key?: string): Promise<T> {
    const headers = new Headers({
      Accept: 'application/json',
      'X-Orbit-Subject': subject,
    })
    // The portal's extra subject check only accepts the hosted discovery issuer.
    // Company authorization checks X-Orbit-Subject for every issuer.
    if (hosted) headers.set('X-Chrono-Expected-Subject', encodeURIComponent(subject))
    if (body !== undefined) headers.set('Content-Type', 'application/json')
    if (key) headers.set('Idempotency-Key', key)
    const response = await request(root + path, {
      signal, headers, method: body === undefined ? 'GET' : 'POST',
      credentials: 'same-origin', cache: 'no-store', body: JSON.stringify(body),
    })
    if (!response.ok) {
      const result = await response.json().catch(() => null)
      throw new BlueprintError(result?.error ?? (response.status === 413 ? 'blueprint_capacity' : 'network'),
        response.status, result?.problems)
    }
    return await response.json() as T
  }
  return {
    load: () => send<Workspace>(''),
    commit: (op: Pending) => send<Receipt>('', op.body, op.key),
    reconcile: (key: string) => send<Receipt>('/operations/' + encodeURIComponent(key)),
    preview: (input: unknown) => send<Preview>('/preview', input),
  }
}

export function sampleDefinition(zh: boolean): Definition {
  return {
    objects: [{
      key: 'brief', label: zh ? '运营简报' : 'Editorial brief', initial: 'draft',
      fields: [
        { key: 'title', label: zh ? '标题' : 'Title', required: true, fieldType: { kind: 'text' } },
        { key: 'cost', label: zh ? '费用' : 'Cost', required: false, fieldType: { kind: 'money', currency: 'CNY' } },
      ],
      states: [{ key: 'draft', terminal: false }, { key: 'review', terminal: false }, { key: 'accepted', terminal: true }],
      transitions: [
        { key: 'submit', from: 'draft', to: 'review', when: { kind: 'fieldPresent', field: 'title' } },
        { key: 'approve', from: 'review', to: 'accepted', when: { kind: 'always' } },
      ],
    }],
    edges: [
      { key: 'cites', from: 'brief', to: 'brief', maxTargets: 3 },
      { key: 'replaces', from: 'brief', to: 'brief', maxTargets: 1 },
    ],
    views: [{ key: 'pipeline', object: 'brief', columns: ['title', 'cost'], countByState: true }],
  }
}

export function recordInput(definition: Definition, type: ObjectType, data: FormData): RecordInput {
  const values: Record<string, unknown> = {}
  for (const { key, fieldType } of type.fields) {
    if (fieldType.kind === 'localized') {
      const entries = fieldType.languages.map(lang => [lang, data.get(key + ':' + lang)])
      if (entries.some(([, value]) => Boolean(value))) values[key] = Object.fromEntries(entries)
      continue
    }
    const raw = data.get(key)
    if (typeof raw !== 'string' || !raw) continue
    switch (fieldType.kind) {
      case 'money': values[key] = { currency: fieldType.currency, minor: raw }; break
      case 'attachment': values[key] = { media: 'text/plain', text: raw }; break
      default: values[key] = raw
    }
  }
  const links = definition.edges.filter(edge => edge.from === type.key).flatMap(edge =>
    data.getAll('edge:' + edge.key).filter(Boolean).map(id => ({ edge: edge.key, target: String(id) })))
  return { object: type.key, values, links }
}

export function portable(version: Version): string {
  return JSON.stringify(version.definition, null, 2)
}

// Compare data as JSON. Key order in an object does not change its meaning.
// Array positions matter because the simulator selects the first enabled transition.
export function changedPaths(before: unknown, after: unknown, path = ''): string[] {
  if (before === after) return []
  if (!before || !after || typeof before !== 'object' || typeof after !== 'object'
    || Array.isArray(before) !== Array.isArray(after)) return [path || '/']
  const left = before as Record<string, unknown>
  const right = after as Record<string, unknown>
  return [...new Set([...Object.keys(left), ...Object.keys(right)])].flatMap(key =>
    changedPaths(Object.hasOwn(left, key) ? left[key] : undefined, Object.hasOwn(right, key) ? right[key] : undefined,
      path + '/' + key.replaceAll('~', '~0').replaceAll('/', '~1')))
}

export function formatField(value: unknown): string {
  if (value == null) return '—'
  if (typeof value !== 'object') return String(value)
  if ('minor' in value && 'currency' in value) return String(value.minor) + ' ' + String(value.currency)
  if ('media' in value && 'text' in value) return String(value.text)
  return Object.entries(value).map(([key, item]) => key + ' · ' + item).join(' / ')
}
