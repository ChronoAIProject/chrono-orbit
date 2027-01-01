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
  roles?: string[]
  objects: ObjectType[]
  edges: { key: string; from: string; to: string; maxTargets: number }[]
  views: { key: string; object: string; columns: string[]; countByState: boolean }[]
}
export type Goal = {
  mission: string; product: string; customers: string[]; jurisdiction: string; timezone: string
  resources: string[]; reserved: string[]; currency: string; budgetMinor: number
  minMinor: number | null; maxMinor: number | null; reviewer: string | null; qualification: boolean
  requestedPermissions: string[]; allowedPermissions: string[]
}
export type Outline = {
  charter: string; team: string; operator: string; reviewer: string; metric: string
  skills: string[]; services: string[]; steps: string[]; sample: string; assumptions: string[]
}
export type PlanRequest = {
  mode: 'blank' | 'template' | 'dialogue'; base: number | null; instruction: string | null; goal: Goal; synthetic: boolean
}
export type GeneratedPlan = {
  requestId: number; generator: string; request: PlanRequest; model: string; outline: Outline; sample: RecordInput; object: string
  usage: { turns: number; tools: number; inputTokens: number; outputTokens: number }
}
export type Version = {
  revision: number; namespace: string; author: string; source: string; draft: number | null
  definition: Definition; parent?: number | null; plan?: GeneratedPlan | null
}
export type RecordInput = { object: string; values: Record<string, unknown>; links: { edge: string; target: string }[] }
export type Instance = {
  id: string
  state: string
  version: number
  record: RecordInput
  history: { revision: number; author: string; transition: string; state: string }[]
}
export type Workspace = {
  templates: TemplateBook
  workflows: FlowBook
  revision: number
  pendingPlans: number[]
  published: number | null
  versions: Version[]
  instances: Instance[]
  views: { key: string; counts: Record<string, number>; rows: { id: string; state: string; values: Record<string, unknown> }[] }[]
}
export type Change =
  | { kind: 'requestWork'; request: WorkRequest }
  | { kind: 'flow'; action: FlowAction }
  | { kind: 'template'; action: TemplateAction }
  | { kind: 'requestPlan'; request: PlanRequest }
  | { kind: 'revisePlan'; base: number; outline: Outline }
  | { kind: 'edit'; base: number; definition: Definition }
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
  const company = '/api/v1/companies/' + encodeURIComponent(organization)
  async function send<T>(path: string, body?: unknown, key?: string, root = company + '/blueprint'): Promise<T> {
    signal.throwIfAborted()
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
      signal.throwIfAborted()
      throw new BlueprintError(result?.error ?? (response.status === 413 ? 'blueprint_capacity' : 'network'),
        response.status, result?.problems)
    }
    const result = await response.json() as T
    signal.throwIfAborted()
    return result
  }
  async function annual<T extends AnnualView>(path:string,year:number) {
    const view=await send<T>(path+'?year='+year)
    if(!view.issuer||view.organizationId!==organization||view.subject!==subject||view.year!==year)
      throw new BlueprintError('account_changed',409)
    return view
  }
  return {
    relationship:async(year:number,counterparty:string)=>{
      const query=new URLSearchParams({year:String(year),counterparty})
      const v=await send<Inheritance>('/lifecycle/relationship?'+query)
      if(!v.issuer||v.subject!==subject||v.organizationId!==organization||organization===counterparty||v.counterparty!==counterparty||v.terms?.peer!==counterparty||v.year!==year)
        throw new BlueprintError('account_changed',409)
      return v
    },
    lifecycle:(year:number)=>annual<LifecycleView>('/lifecycle',year),
    commitLifecycle:(key:string,cmd:LifecycleCommand)=>send<Receipt>('/lifecycle',cmd,key),
    load: () => send<Workspace>(''),
    controls: async (need?:DutyNeed) => {
      const view=await send<ControlView>('/controls'+(need?'?need='+encodeURIComponent(JSON.stringify(need)):''))
      if(!view.issuer||view.organizationId!==organization||view.subject!==subject)throw new BlueprintError('account_changed',409)
      return view
    },
    control: (key:string,command:ControlCommand) => send<Receipt>('/controls',command,key),
    governance: async (at?:number) => {
      const view = await send<GovernanceView>('/governance'+(at==null?'':'?at='+at))
      if(!view.issuer || view.organizationId!==organization || view.subject!==subject || (at!=null && view.at!==at))
        throw new BlueprintError('account_changed',409)
      return view
    },
    govern: (key:string, expectedRevision:number, action:GovernanceAction) =>
      send<Receipt>('/governance',{expectedRevision,action},key),
    commit: (op: Pending) => send<Receipt>('', op.body, op.key),
    reconcile: (key: string) => send<Receipt>('/operations/' + encodeURIComponent(key)),
    job: (id: number, wait = false) => send<{ job: { id: number; result: number | null } }>(
      '/plans/' + id + (wait ? '?wait=true' : '')),
    previewUpgrade: (plan: UpgradePlan) => send<UpgradeReport>('/upgrades/preview', plan),
    previewFlow: (input: FlowSample) => send<FlowRun>('/flows/preview', input),
    preview: (input: unknown) => send<Preview>('/preview', input),
  }
}

export function planScenario(plan: Pick<GeneratedPlan, 'request' | 'sample'>) {
  const { budgetMinor, maxMinor, reviewer, qualification, allowedPermissions, requestedPermissions } = plan.request.goal
  return { sample: plan.sample, budgetMinor, estimatedMinor: maxMinor, reviewer, qualification,
    allowedPermissions, requestedPermissions, stepLimit: 8 }
}

export function planRequest(data: FormData, version?: Version): PlanRequest {
  const text = (key: string) => String(data.get(key) ?? '').trim()
  const list = (key: string) => text(key).split(/[,，\n]/).map(item => item.trim()).filter(Boolean)
  const amount = (key: string) => text(key) === '' ? null : Number(text(key))
  const mode = text('mode') as PlanRequest['mode']
  return {
    mode, synthetic: data.has('synthetic'), base: mode === 'blank' ? null : version?.revision ?? null,
    instruction: mode === 'dialogue' ? text('instruction') : null,
    goal: {
      mission: text('mission'), product: text('product'), customers: list('customers'), jurisdiction: text('jurisdiction'),
      timezone: text('timezone'), resources: list('resources'), reserved: list('reserved'), currency: text('currency'),
      budgetMinor: Number(text('budgetMinor')), minMinor: amount('minMinor'), maxMinor: amount('maxMinor'),
      reviewer: text('reviewer') || null, qualification: data.has('qualification'),
      requestedPermissions: list('requestedPermissions'), allowedPermissions: list('allowedPermissions'),
    },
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

export function assumptionSource(versions: Version[], version: Version, text: string) {
  // Follow only immutable parent links. Another branch can independently make the same assumption.
  let source = version
  for (let i = versions.length - 1; i >= 0; --i) {
    const parent = versions[i]
    if (parent.revision !== source.parent) continue
    if (source.source === 'codex' || !parent.plan?.outline.assumptions.includes(text)) break
    source = parent
  }
  return source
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

export type FlowTrigger = 'manual' | 'event' | 'callback' | 'daily'
export type FlowBranch = { key: string; role: string; subject?: string | null }
export type Seat = { role: string; principal: string; delegate?: {subject: string; start: number; until: number} | null }
export type Verdict = {kind: 'permit'|'deny'|'evidence'|'escalate'} | {kind:'review'; serial:boolean; veto:boolean; quorum:number; seats:Seat[]}
export type DecisionRow = {key:string; priority:number; minimum:number; ceiling?:number|null; conditions:{field:string; test:{kind:'equal'|'missing'|'null'; value?:string}}[]; verdict:Verdict}
export type DecisionTable = {action:string; seconds:number; validUntil:number; rows:DecisionRow[]}
export type DecisionBinding = {run:string; subject:string; object:string; action:string; amountMinor:number; digest:string; deadline:number; version:number; step:string; activation:number}
export type DecisionRecord = {binding:DecisionBinding; hits:string[]; selected:string|null; reason:string; status:string; revokedBy:string|null; answers:{subject:string;seat:number;approved:boolean;at:number}[]}
export type StepKind = 'decision' | 'step' | 'condition' | 'join' | 'wait' | 'call' | 'guild' | 'exit'
export type StepRule = { kind: StepKind; branches?: FlowBranch[]; table?:DecisionTable; [key: string]: DecisionTable | string | string[] | number | boolean | FlowBranch[] | null | undefined }
export type FlowNode = { key: string; costMinor: number; action: StepRule }
export type FlowGraph = {
  key: string; entry: string; fields: string[]; triggers: FlowTrigger[]
  limits: { starts: number; depth: number; budgetMinor: number }; nodes: FlowNode[]
}
export type FlowInput = { facts?: Record<string,string|null>; amountMinor: number; values: Record<string, string> }
export type FlowVersion = { revision: number; published: boolean; base: number | null; author: string; graph: FlowGraph }
export type FlowSignal = {kind:'decide';reply:{binding:DecisionBinding;seat:number;approved:boolean}} | { kind: 'event'; name: string } | { kind: 'vote'; branch: string; approved: boolean }
export type SampleEvent = { kind: 'timeout' } | { kind: 'signal'; subject: string; signal: FlowSignal }
export type FlowSample = { at?: number; graph: FlowGraph; input: FlowInput; events: SampleEvent[] }
type WorkRequest = {
  workflow: number; key: string; version: number; source: string; view: string; fields: string[]
  output: string; skill: string; skillVersion: string
}
type WorkBinding = {
  request: WorkRequest; sourceRevision: number
  artifact?: { id: string; source: { id: string; version: number; fields: string[] }
    holder: string; reviewer: string; run: string; fence: number; approval: string }
}
export type FlowRun = {
  author: string; work?: WorkBinding
  decisions: DecisionRecord[]
  id: string; flow: string; version: number; activation: number; starts: number; spentMinor: number
  key: string; input: FlowInput; trigger: FlowTrigger; sequence: number | null; result: boolean | null
  deadline: number | null; reason: string | null; paused: string[]; stack: { version: number; step: string }[]
  votes: { subject: string; branch: string; approved: boolean }[]
  trace: { version: number; activation: number; step: string; at: number; outcome: string; author: string }[]
  reports: { ticket: string; state: string; evidence: string }[]
}
type Calendar = { zone: string; first: string; days: number; hour: number; minute: number }
type EffectFunding = {period:number; currency:string; reservation:string}
export type EffectRequest =
  | {kind:'prepare'; run:string; key:string; owner:string; funding?:EffectFunding}
  | {kind:'recover'; key:string}
  | {kind:'compensate'; key:string; reason:string}
export type EffectIntent = {
  funding?: EffectFunding
  key:string; owner:string; binding:DecisionBinding; provider:'syntheticOrder'|'syntheticPublication'|'syntheticBlind'|'unavailable'
  phase:'prepared'|'checking'|'confirmed'|'compensating'|'reversed'|'corrected'|'frozen'
  attempts:{generation:number;holder:string;step:string;started:number;until:number;armed:boolean}[]
  proofs:{reference:string;step:string;previous:string|null;observedAt:number}[]
  compensation:string|null
}
export type FlowBook = {
  effects:EffectIntent[]
  versions: FlowVersion[]; runs: FlowRun[]
  schedules: { version: number; flow: string; consumed: number; slots: number[]; calendar: Calendar; paused: boolean }[]
}
export type FlowAction =
  | { kind:'effect'; request:EffectRequest }
  | { kind:'revoke'; run:string; activation:number }
  | { kind: 'save'; graph: FlowGraph; base: number | null }
  | { kind: 'publish'; draft: number }
  | { kind: 'start'; version: number; input: FlowInput; trigger: FlowTrigger; key: string; sequence: number | null }
  | { kind: 'schedule'; version: number; input: FlowInput; calendar: Calendar }
  | { kind: 'signal'; run: string; activation: number; key: string; signal: FlowSignal }
  | { kind: 'migrate'; run: string; version: number }
  | { kind: 'resume'; run: string }

export function stepRule(kind: StepKind): StepRule {
  const exits = { success: 'done', failure: 'refused' }
  const wait = { seconds: 3600, timeout: 'late' }
  switch (kind) {
    case 'decision': return {kind, allow:'done', deny:'refused', evidence:'refused', escalate:'refused', expired:'late', timeout:'late',
      table:{action:'order', seconds:3600, validUntil:Math.floor(Date.now()/1000)+86400, rows:[
        {key:'small',priority:10,minimum:0,ceiling:1000,conditions:[],verdict:{kind:'permit'}},
        {key:'large',priority:10,minimum:1000,conditions:[],verdict:{kind:'review',serial:false,veto:false,quorum:1,seats:[{role:'finance',principal:'reviewer'}]}},
      ]}}
    case 'condition': return { kind, thresholdMinor: 1000, below: 'done', otherwise: 'review' }
    case 'join': return { kind, branches: [{ key: 'check', role: 'reviewer' }], mode: 'all', required: 1, distinct: true, ...wait, ...exits }
    case 'call': return { kind, version: 0, times: 1, ...exits }
    case 'wait': return { kind, event: 'confirmed', next: 'done', ...wait }
    case 'guild': return { kind, role: 'author', goal: '', acceptance: '', parent: null, blockers: [], ...wait,
      completed: 'done', rejected: 'refused', failed: 'refused', canceled: 'refused' }
    case 'exit': return { kind, ok: true }
    case 'step': return { kind, next: 'done' }
  }
}

export function workflowExample(kind: 'decision' | 'purchase' | 'brief' | 'blank' | 'work', zh: boolean): FlowGraph {
  const node = (key: string, action: StepRule): FlowNode => ({ key, costMinor: 0, action })
  const done = node('done', stepRule('exit'))
  const ends = [done, node('refused', { kind: 'exit', ok: false }), node('late', { kind: 'exit', ok: false })]
  const base: FlowGraph = { key: kind, entry: 'begin', fields: ['brief'], triggers: ['manual', 'event', 'callback', 'daily'],
    limits: { depth: 4, starts: 16, budgetMinor: 5000 }, nodes: [] }
  if (kind === 'decision') return { ...base, nodes: [node('begin', stepRule('decision')), ...ends] }
  if (kind === 'blank') return { ...base, nodes: [node('begin', stepRule('step')), done] }
  if (kind === 'work') return { ...base, fields: [], triggers: ['manual'],
    nodes: [node('begin', { ...stepRule('guild'), role: '' }), ...ends] }
  if (kind === 'purchase') return { ...base, nodes: [node('begin', stepRule('condition')), node('review', stepRule('join')), ...ends] }
  const assignment = (key: string, role: string, goal: string, acceptance: string, completed: string, rejected = 'refused') =>
    node(key, { ...stepRule('guild'), role, goal, acceptance, completed, rejected })
  const check = zh ? '核对来源与事实' : 'Verify sources and facts'
  const signed = zh ? '附核验记录' : 'Review record attached'
  const sources = zh ? '附可核对的来源' : 'Verifiable sources attached'
  return { ...base, nodes: [
    assignment('begin', 'author', zh ? '起草简报' : 'Write the brief', sources, 'verify', 'revise'),
    assignment('verify', 'reviewer', check, signed, 'confirm', 'revise'),
    assignment('revise', 'author', zh ? '按核验意见修订一次' : 'Revise once using the review', sources, 'recheck'),
    assignment('recheck', 'reviewer', check, signed, 'confirm'),
    node('confirm', stepRule('wait')), ...ends,
  ] }
}

export function workFlows(versions: FlowVersion[]) {
  const current = new Map(versions.filter(v => v.published).map(v => [v.graph.key, v]))
  return [...current.values()].filter(({graph}) => {
    const entry = graph.nodes.find(n => n.key === graph.entry)?.action
    if (entry?.kind !== 'guild' || !graph.triggers.includes('manual') || graph.fields.length ||
        graph.nodes.some(n => n.action.kind === 'call')) return false
    return ['completed','failed','rejected','canceled','timeout'].every(edge => {
      const end = graph.nodes.find(n => n.key === entry[edge])?.action
      return end?.kind === 'exit' && end.ok === (edge === 'completed')
    })
  })
}

type WorkInput = { id: string; version: number; view: string; object: string; artifact: boolean; fields: Field[] }
type PriorWork = { author: string; result: boolean | null
  work?: { request: Pick<WorkRequest, 'version' | 'output'>; artifact?: {id: string} } }
export function workInputs({revision, definition}: Pick<Version, 'revision' | 'definition'>,
  instances: Instance[], runs: PriorWork[], subject: string): WorkInput[] {
  const inputs: WorkInput[] = []
  function add(id: string, object: string, values?: Record<string, unknown>) {
    const type = definition.objects.find(o => o.key === object)
    if (!type) return
    for (const view of definition.views) {
      if (view.object !== object) continue
      // Artifact values never enter the workspace snapshot. The API checks optional fields at submission.
      const fields = type.fields.filter(f => view.columns.includes(f.key) && f.fieldType.kind !== 'reference' &&
        f.fieldType.kind !== 'attachment' && (!values || Object.hasOwn(values, f.key)))
      if (fields.length) inputs.push({id, version: revision, view: view.key, object, artifact: !values, fields})
    }
  }
  for (const item of instances) {
    if (item.version === revision) add(item.id, item.record.object, item.record.values)
  }
  for (const { author, result, work } of runs) {
    if (author === subject && result === true && work?.artifact && work.request.version === revision) {
      add(work.artifact.id, work.request.output)
    }
  }
  return inputs
}

export function workRequest(input: WorkInput, workflow: number, output: string, form: FormData): Change | undefined {
  const fields = form.getAll('field').map(String)
  const read = (name: string) => String(form.get(name) ?? '').trim()
  const key = read('key'), skill = read('skill'), skillVersion = read('skillVersion')
  if (!key || !skill || !skillVersion || !output || !fields.length || fields.length > 16 ||
      new Set(fields).size !== fields.length || !fields.every(k => input.fields.some(f => f.key === k))) return
  return {kind: 'requestWork', request: {workflow, key, version: input.version, source: input.id,
    view: input.view, fields, output, skill, skillVersion}}
}

export function workflowStart(version: number, input: FlowInput, data: FormData): FlowAction {
  const read = (key: string) => String(data.get(key) ?? '').trim()
  const trigger = read('trigger') as FlowTrigger
  if (trigger === 'daily') {
    const [hour, minute] = read('time').split(':').map(Number)
    return { kind: 'schedule', version, input, calendar: { zone: read('zone'), first: read('first'), days: Number(read('days')), hour, minute } }
  }
  return { kind: 'start', version, input, trigger, key: read('key'), sequence: trigger === 'manual' ? null : Number(read('sequence')) }
}

export type MigrationChoice = { id: string; disposition: 'keep' | 'map' | 'pause'; state?: string | null
  rename?: Record<string, string>; fill?: Record<string, unknown> }
export type UpgradePlan = { base: number; local: number; target: number; choices: MigrationChoice[] }
export type UpgradeReport = {
  definition: Definition; affected: number
  changes: { path: string; origin: string }[]
  problems: { path: string; code: string; instances: string[]; runs: string[] }[]
  inventory: { id: string; version: number; state: string; destination: string | null; disposition: MigrationChoice['disposition'] }[]
}
export type TemplateBook = {
  origins: { revision: number; source: string; release: string }[]
  retired: { version: number; author: string; revision: number }[]
  jobs: { id: number; author: string; plan: UpgradePlan; phase: 'staged' | 'active' | 'reverted' | 'finished'
    publication: number | null; closed: number | null; before: Instance[]; copies: Instance[] }[]
  paused: string[]
}
export type TemplateAction =
  | { kind: 'import'; source: string; release: string; definition: Definition }
  | { kind: 'fork' | 'deprecate'; version: number }
  | { kind: 'stage'; plan: UpgradePlan }
  | { kind: 'activate' | 'finish' | 'rollback'; job: number }
  | { kind: 'backfill'; job: number; offset: number; batch: number }
  | { kind: 'resume'; instance: string }

export function sourceRevision(workspace: Pick<Workspace, 'templates' | 'versions' | 'published'>) {
  let version = workspace.published
  while (version) {
    const job = workspace.templates.jobs.find(j => j.phase === 'finished' && j.publication === version)
    if (job) return job.plan.target
    const parent = workspace.versions.find(v => v.revision === version)?.parent
    if (!parent || parent >= version) break
    version = parent
  }
  return version
}

export function migrationPlan(data: Workspace, form: FormData): UpgradePlan {
  const base = sourceRevision(data)
  const local = data.published
  const target = data.versions.at(-1)?.revision
  if (!base || !local || !target) throw new BlueprintError('upgrade_source_changed', 409)
  const choices = data.instances.map(({ id }): MigrationChoice => {
    const disposition = form.get('mode-' + id)
    if (disposition === 'map') return { id, disposition, state: String(form.get('state-' + id) ?? ''),
      rename: JSON.parse(String(form.get('rename-' + id) || '{}')), fill: JSON.parse(String(form.get('fill-' + id) || '{}')) }
    if (disposition === 'keep' || disposition === 'pause') return { id, disposition }
    throw new BlueprintError('missing_instance', 422)
  })
  return { base, local, target, choices }
}

export type Procedure = {
  weighted:boolean; numerator:number; denominator:number; quorum:number; noticeSeconds:number; countWindowSeconds:number; written:boolean; proxy:boolean; vetoClass:string|null
}
export type Charter = {
  controls?:{officers:string[];rules:DutyRule[]}
  purpose:string; scope:string; jurisdiction:string; legalBasis:string; reviewer:string
  holdings:{subject:string;class:string;units:number}[]
  assemblies:{key:string;convener:string;seats:string[];procedure:Procedure}[]
  articles:{key:string;text:string;source:string;owner:string;level:'statute'|'charter'|'department';action:string;limit:'delegable'|'reserved'|'qualified'|'prohibited';assembly:string|null}[]
}
type BallotChoice='yes'|'no'|'abstain'|'recuse'
export type Proposal=
  | {kind:'charter';document:Charter;effectiveAt:number}
  | {kind:'issue';to:string;units:number}
  | {kind:'transfer';from:string;to:string;units:number}
  | {kind:'mandate';action:string;text:string;executor:string}
export type GovernanceAction=
  | {kind:'convene';base:number|null;opens:number;closes:number;written:boolean;proposal:Proposal}
  | {kind:'review'|'report';motion:number;evidence:string}
  | {kind:'vote';motion:number;principal:string;choice:BallotChoice}
  | {kind:'delegate';motion:number;agent:string;until:number}
  | {kind:'withdraw'|'conclude';motion:number}
type Minute={actor:string;at:number;evidence:string}
export type Motion={
  id:number;base:number|null;author:string;at:number;opens:number;closes:number;written:boolean;assembly:string|null
  proposal:Proposal;procedure:Procedure;electorate:{subject:string;weight:number;class:string|null}[]
  proxies:{principal:string;agent:string;until:number}[];votes:{principal:string;actor:string;choice:BallotChoice;at:number}[]
  review:Minute|null;withdrawnAt:number|null
  outcome:{version:number;at:number;count:{yes:number;no:number;eligible:number;participants:number;passed:boolean;veto:boolean}
    task:{id:number;executor:string;report:Minute|null;signatureVerified:boolean}|null}|null
}
export type GovernanceView={
  subject:string;issuer:string;organizationId:string;creator:boolean;at:number;active:number|null;revision:number
  book:{motions:Motion[];editions:{version:number;motion:number;publishedAt:number;effectiveAt:number;charter:Charter}[]}
}

export function foundingTerms(model:'sole'|'partners'|'board',people:string[],reviewer:string): Charter {
  const seats=people.slice(0,model==='sole'?1:model==='partners'?2:3)
  const owner=seats[0]
  const procedure={weighted:model!=='board',numerator:model==='sole'?1:2,denominator:model==='sole'?1:3,
    quorum:model==='sole'?1:2,noticeSeconds:0,countWindowSeconds:86400,written:true,proxy:model!=='sole',vetoClass:null}
  return {
    purpose:'',scope:'',jurisdiction:'',legalBasis:'',reviewer,
    holdings:seats.map((subject,i)=>({subject,class:'ordinary',units:seats.length===1?100:seats.length===2?50:[60,30,10][i]})),
    assemblies:[{key:model,convener:owner,seats,procedure}],
    articles:[
      {key:'signature',text:'',source:'',owner:reviewer,level:'statute',action:'sign',limit:'qualified',assembly:null},
      ...['amend','issue','transfer','publish'].map(action=>({key:action,text:'',source:'',owner,level:'charter' as const,action,limit:'reserved' as const,assembly:model}))
    ]
  }
}

export type DutyNeed = {
  workspace?:string|null; position?:string|null; scope:string; agent?:string|null
  node?:string|null; edge?:string|null; version?:number|null
}
export type DutyGrant = {
  key:string;subject:string;role:'handle'|'approve'|'review'|'consult'|'inform';via:string|null
  objects:string[];amountMinor:number;from:number;until:number;delegate:boolean;need:DutyNeed
}
export type DutyRule = {
  action:string;obligation:'internal'|'signature'|'medical'|'delivery';lowImpact:boolean;reversible:boolean
  separate:boolean;review:boolean;perItem:number;total:number;emergencyMax:number;grants:DutyGrant[]
}
export type BusinessObject = {object:string;amountMinor:number;run:string|null;emergency:number|null}
type DutyStep = {revision:number;edition:number;actor:string;at:number;chain:DutyGrant[];facts:{chart:number|null;staffing:number|null;present:boolean}}
type DutyCase = {action:string;item:BusinessObject;stage:'awaitApproval'|'awaitReview'|'authorized'|'handoff'|'prohibited';steps:DutyStep[]}
export type StopTarget = {kind:'company'}|{kind:'flow';flow:string}|{kind:'employee';agent:string}
type Recovery = {revision:number;actor:string;at:number;disposition:string;open:string[]}
type StopOrder = {id:number;edition:number;actor:string;at:number;target:StopTarget;reason:string;recovery:Recovery|null}
type Emergency = {id:number;edition:number;actor:string;at:number;action:string;subject:string;object:string;reason:string;amountMinor:number;until:number}
type Exposure = {key:string;status:string;references:string[];unresolved:boolean}
export type ControlView = {
  issuer:string;organizationId:string;subject:string;revision:number;edition:number;officer:boolean;rules:DutyRule[]
  selectors:DutyNeed[];next:{action:string;object:string|null;grant:string}[]
  book:{cases:DutyCase[];stops:StopOrder[];emergencies:Emergency[]};exposures:Exposure[]
}
export type ControlAction =
 | {kind:'process';action:string;grant:string;entries:BusinessObject[]}
 | {kind:'stop';target:StopTarget;reason:string}
 | {kind:'resume';stop:number;disposition:string;open:string[]}
 | {kind:'emergency';action:string;subject:string;object:string;reason:string;amountMinor:number;until:number}
export type ControlCommand = {expectedRevision:number;edition:number;need:DutyNeed;action:ControlAction}

export type AnnualView={issuer:string;organizationId:string;subject:string;edition:number;revision:number;year:number}
type Terms={peer:string;source:string;destination:string;permit:string;until:number}
type StateRecord={revision:number;motion:number;actor:string;edition:number;at:number;directive:string;terms:Terms|null}
type Inventory={category:string;key:string;owner:string;since:number;due:number;source:string;filing:string;amount:number;reviewed:number|null;reviewer:string|null;evidence:string|null;retained:boolean}
export type Inheritance={issuer:string;subject:string;organizationId:string;counterparty:string;year:number;firstMotion:number;secondMotion:number;directive:string;terms:Terms}
type LifecycleView=AnnualView&{roles:string[];mode:string;resumed:number;history:StateRecord[];inventory:Inventory[];blockers:{category:string;reason:string}[]}
export type LifecycleCommand={year:number;expectedRevision:number;edition:number;action:
 |{kind:'decide';directive:string;terms:Terms|null;motion:number}
 |{kind:'file';key:string;category:string;owner:string;amount:number;since:number;due:number;source:string}
 |{kind:'verify';key:string;evidence:string;retained:boolean}}
export function lifecycleInput(f:FormData):LifecycleCommand['action']{
 const v=(k:string)=>String(f.get(k)??'').trim()
 const sec=(k:string)=>Math.floor(Date.parse(v(k))/1000)
 const kind=v('kind'),key=v('key')
 if(kind==='file')return {kind,key,category:v('category'),owner:v('owner'),amount:Number(v('amount')),since:sec('since'),due:sec('due'),source:v('source')}
 if(kind==='verify')return {kind,key,evidence:v('evidence'),retained:v('retained')==='yes'}
 const directive=v('directive')
 const terms=['group','split','merge','withdraw'].includes(directive)?{peer:v('peer'),source:v('source'),destination:v('destination'),permit:v('permit'),until:sec('until')}:null
 return {kind:'decide',motion:Number(v('motion')),directive,terms}
}
export function lifecycleMotion(year:number,revision:number,f:FormData){
 const a=lifecycleInput(f)
 if(a.kind!=='decide')return ''
 const t=a.terms
 const suffix=t?[t.peer,t.source,t.destination,t.permit,t.until||'…']:[]
 return [year,revision,a.directive.charAt(0).toUpperCase()+a.directive.slice(1),...suffix].join(' ')
}
