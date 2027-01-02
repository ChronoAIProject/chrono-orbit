export type FieldType =
  | { kind: 'text' | 'dateTime' }
  | { kind: 'money'; currency: string }
  | { kind: 'choice'; options: string[] }
  | { kind: 'localized'; languages: string[] }
  | { kind: 'reference'; object: string }
  | { kind: 'attachment'; media: string[]; maxBytes: number }

export type Field = { key: string; label: string; required: boolean; fieldType: FieldType }
type Presence = {kind:'fieldPresent';field:string}
type FieldRule = Presence | {kind:'choiceIn';field:string;options:string[]} |
  {kind:'referenceStateIn';field:string;states:string[];recheckEntry?:boolean|null}
type Condition = {kind:'always'} | Presence | {kind:'allOf';rules:FieldRule[]}

// A null result means we cannot explain this action from the current projection.
// Only an explicit reference can depend on a second record. Captions never decide eligibility.
export function transitionBlockers(when: Condition, columns: Field[], values?: Record<string, unknown>,
    targets?: ReturnType<typeof transitionTargets>, version?: number, checkingEntry = false): FieldRule[] | null {
  if (when.kind==='always') return []
  const rules = when.kind==='fieldPresent' ? [when] : when.kind==='allOf' ? when.rules : undefined
  if (!rules?.length || rules.length>32 || new Set(rules.map(r=>r.field)).size!==rules.length) return null
  const missing: FieldRule[] = []
  for (const rule of rules) {
    const field = columns.find(c=>c.key===rule.field)
    if (!field) return null
    const present = !!values && Object.hasOwn(values,field.key)
    if (rule.kind==='fieldPresent') {
      if (!present) missing.push(rule)
    } else if (rule.kind==='choiceIn') {
      const type = field.fieldType
      if (type.kind!=='choice' || !rule.options?.length || rule.options.length>32 ||
          new Set(rule.options).size!==rule.options.length || !rule.options.every(o=>type.options.includes(o))) return null
      const value = values?.[field.key]
      if (!present || typeof value!=='string' || !rule.options.includes(value)) missing.push(rule)
    } else if (rule.kind==='referenceStateIn') {
      const type = field.fieldType
      if (type.kind!=='reference' || !targets || version===undefined || !rule.states?.length ||
          rule.states.length>32 || new Set(rule.states).size!==rule.states.length) return null
      if (!present) { missing.push(rule); continue }
      const id = values?.[field.key]
      const target = typeof id==='string' && targets.get(id)
      if (!target || target.version!==version || target.object!==type.object ||
          !rule.states.every(s=>target.labels.has(s))) return null
      if (rule.recheckEntry!=null && typeof rule.recheckEntry!=='boolean') return null
      if (!rule.states.includes(target.state)) missing.push(rule)
      else if (rule.recheckEntry) {
        if (checkingEntry || !target.entry) return null
        const blocked = transitionBlockers(target.entry.when,target.columns,target.values,targets,version,true)
        if (blocked===null) return null
        if (blocked.length) missing.push(rule)
      }
    } else return null
  }
  return missing
}

export type ObjectType = {
  key: string
  label: string
  fields: Field[]
  initial: string
  states: { key: string; terminal: boolean }[]
  transitions: { key: string; from: string; to: string; when: Condition }[]
}
export type Handoff = {
  label: string; workflow: string; role: string; view: string; fields: string[]
  output: string; skill: string; skillVersion: string; fromWorkflow?: string | null
}
type ReadRequirement = {
  key:string; label:string; service:string; operation:string; role:string; view:string
  fields:string[]; choices:{field:string; options:string[]}[]; limit:number
  links?:{edge:string;view:string;state:string;memberOf?:{group:string;edge:string;fields:string[]}|null}[]
}
export type Definition = {
  handoffs?: Handoff[] | null
  reads?: ReadRequirement[] | null
  roles?: string[]
  objects: ObjectType[]
  edges: { key: string; from: string; to: string; maxTargets: number }[]
  views: { key: string; object: string; columns: string[]; countByState: boolean; openUi?: string | null }[]
}
export type Outline = { definition: Definition; sampleJson: string; assumptions: string[] }
export type PlanRequest = {
  mode: 'blank' | 'template' | 'dialogue'; base: number | null; instruction: string | null
  input: Record<string, string>; synthetic: boolean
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
  | { kind: 'installWork'; package: WorkPackage }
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
    commit: async (op: Pending) => {
      if (op.body.change.kind === 'installWork') checkPackage(op.body.change.package, '/change/package')
      return send<Receipt>('', op.body, op.key)
    },
    reconcile: (key: string) => send<Receipt>('/operations/' + encodeURIComponent(key)),
    job: (id: number, wait = false) => send<{ job: { id: number; result: number | null } }>(
      '/plans/' + id + (wait ? '?wait=true' : '')),
    previewUpgrade: (plan: UpgradePlan) => send<UpgradeReport>('/upgrades/preview', plan),
    previewFlow: (input: FlowSample) => send<FlowRun>('/flows/preview', input),
    preview: (input: unknown) => send<Preview>('/preview', input),
  }
}

export function planScenario({ sample }: Pick<GeneratedPlan, 'sample'>) {
  return { sample, budgetMinor: 0, estimatedMinor: null, stepLimit: 8 }
}

export function planRequest(data: FormData, version?: Version): PlanRequest {
  const mode = data.get('mode') as PlanRequest['mode']
  const keys = data.getAll('field').map(key => String(key).trim())
  const values = data.getAll('value')
  if (!keys.length || keys.length > 16 || new Set(keys).size !== keys.length ||
    keys.length !== values.length || keys.some(key => !/^[a-z][a-z0-9_]{0,47}$/.test(key)) ||
    values.some(value => typeof value !== 'string' || !value.trim())) throw Error('invalid_plan_input')
  return {
    mode, synthetic: data.has('synthetic'), base: mode === 'blank' ? null : version?.revision ?? null,
    instruction: mode === 'dialogue' ? String(data.get('instruction') ?? '').trim() : null,
    input: Object.fromEntries(keys.map((key, index) => [key, String(values[index])])),
  }
}

export function emptyDefinition(): Definition {
  return { roles: [], objects: [], edges: [], views: [], handoffs: [] }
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
export type DecisionTable = {action:string; simulation?:'local'|'localCorrection'|'unavailable'; seconds:number; validUntil:number; rows:DecisionRow[]}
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
export function traceOutcome(t: Record<string, string>, outcome: string) {
  if (outcome.startsWith('guild:')) {
    const status = outcome.slice(6).toLowerCase()
    return status === 'failed' ? t.studioFailed : t['studioStatus_' + status] ?? t.flow_guild
  }
  return t['flow_' + outcome] ?? outcome
}

export type FlowRun = {
  author: string; work?: WorkBinding
  decisions: DecisionRecord[]
  id: string; flow: string; version: number; activation: number; starts: number; spentMinor: number
  key: string; input: FlowInput; trigger: FlowTrigger; sequence: number | null; result: boolean | null
  deadline: number | null; reason: string | null; paused: string[]; stack: { version: number; step: string }[]
  votes: { subject: string; branch: string; approved: boolean }[]
  trace: { version: number; activation: number; step: string; at: number; outcome: string; author: string }[]
  reports: { key?: string; ticket: string; state: string; evidence: string }[]
}
type Calendar = { zone: string; first: string; days: number; hour: number; minute: number }
type EffectFunding = {period:number; currency:string; reservation:string}
export type EffectRequest =
  | {kind:'prepare'; run:string; key:string; owner:string; funding?:EffectFunding}
  | {kind:'recover'; key:string}
  | {kind:'compensate'; key:string; reason:string}
export type EffectIntent = {
  funding?: EffectFunding
  key:string; owner:string; binding:DecisionBinding; provider:'local'|'localCorrection'|'unavailable'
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
      table:{action:'', seconds:3600, validUntil:Math.floor(Date.now()/1000)+86400, rows:[
        {key:'rule_1',priority:0,minimum:0,conditions:[],verdict:{kind:'deny'}},
      ]}}
    case 'condition': return { kind, thresholdMinor: 0, below: 'done', otherwise: 'refused' }
    case 'join': return { kind, branches: [{ key: 'check', role: '' }], mode: 'all', required: 1, distinct: true, ...wait, ...exits }
    case 'call': return { kind, version: 0, times: 1, ...exits }
    case 'wait': return { kind, event: 'confirmed', next: 'done', ...wait }
    case 'guild': return { kind, role: '', goal: '', acceptance: '', parent: null, blockers: [], ...wait,
      completed: 'done', rejected: 'refused', failed: 'refused', canceled: 'refused' }
    case 'exit': return { kind, ok: true }
    case 'step': return { kind, next: 'done' }
  }
}

export function newWorkflow(kind: 'decision' | 'blank' | 'work'): FlowGraph {
  const node = (key: string, action: StepRule): FlowNode => ({ key, costMinor: 0, action })
  const entry = stepRule(kind === 'blank' ? 'step' : kind === 'work' ? 'guild' : 'decision')
  const nodes = [node('begin', entry), node('done', stepRule('exit'))]
  if (kind !== 'blank') {
    for (const key of ['refused', 'late']) nodes.push(node(key, { kind: 'exit', ok: false }))
  }
  return { key: '', entry: 'begin', fields: [], triggers: ['manual'],
    limits: { depth: 4, starts: 16, budgetMinor: 0 }, nodes }
}

// Only the allow edge may reach the worker. Project the same node in the
// package preview, dispatch form, staff view and the recorded work history.
const blockedEdges = ['deny','evidence','escalate','expired','timeout']
export function workNode(graph?: FlowGraph) {
  if (!graph || !graph.triggers.includes('manual') || graph.fields.length ||
      graph.nodes.some(n => n.action.kind === 'call')) return
  const node = (key:unknown) => graph.nodes.find(n => n.key === key)
  let task = node(graph.entry)
  let budget = graph.limits.budgetMinor
  const exit = (key:unknown, success:boolean) => {
    const end = node(key)
    return end?.action.kind==='exit' && end.action.ok===success && end.costMinor<=budget
  }
  if (task?.action.kind==='decision') {
    const gate = task.action
    const table = gate.table
    budget -= task.costMinor
    if (!table || (table.simulation!=null && table.simulation!=='unavailable') ||
        table.rows.some(r=>r.conditions.length) || !blockedEdges.every(key=>exit(gate[key],false))) return
    task = node(gate.allow)
  }
  if (task?.action.kind!=='guild') return
  budget -= task.costMinor
  const worker = task.action
  if (exit(worker.completed,true) && ['failed','rejected','canceled','timeout'].every(k=>exit(worker[k],false))) return task
}

export function workFlows(versions: FlowVersion[]) {
  const current = new Map<string,FlowVersion>()
  const ambiguous = new Set<string>()
  for (const v of versions) {
    if (!v.published) continue
    const prior = current.get(v.graph.key)
    if (!prior || prior.revision < v.revision) {
      current.set(v.graph.key,v)
      ambiguous.delete(v.graph.key)
    } else if (prior.revision === v.revision) ambiguous.add(v.graph.key)
  }
  return [...current.values()].filter(({graph}) => !ambiguous.has(graph.key) && workNode(graph))
}

export type WorkPackage = {format:'orbit.work/1'|'orbit.work/2'; definition:Definition; workflows:FlowGraph[]}

const identifier = (value:unknown) => typeof value==='string' && /^[a-z][a-z0-9_]{0,47}$/.test(value)
const caption = (value:unknown) => typeof value==='string' && !!value.trim() && new TextEncoder().encode(value.trim()).length<=200

// Resolve only declarations, never the importing company's permissions.
export function readRequirements(d:Definition, path='/reads') {
  if (d.reads===undefined) return undefined
  requirePart(Array.isArray(d.reads),path)
  named(d.reads,path,64)
  const views = uniqueBy(d.views,v=>v.key)
  const objects = uniqueBy(d.objects,o=>o.key)
  const edges = uniqueBy(d.edges,e=>e.key)
  return d.reads.map((r,i)=>{
    const at=path+'/'+i
    members(r,at,'key label service operation role view fields choices links limit')
    const view = views.get(r.view)
    const object = view && objects.get(view.object)
    requirePart(caption(r.label),at+'/label')
    requirePart(identifier(r.service),at+'/service')
    requirePart(identifier(r.operation),at+'/operation')
    requirePart(caption(r.role) && d.roles?.includes(r.role),at+'/role')
    requirePart(Number.isInteger(r.limit) && r.limit>=1 && r.limit<=64,at+'/limit')
    requirePart(view && object && caption(object.label) && Array.isArray(view.columns),at+'/view')
    distinct(r.fields,at+'/fields',32)
    requirePart(r.fields.length && object.fields.every(f=>!f.required || r.fields.includes(f.key)),at+'/fields')
    requirePart(Array.isArray(r.choices),at+'/choices')
    distinct(r.choices.map(c=>c?.field),at+'/choices',32)
    const fields = uniqueBy(object.fields,f=>f.key)
    const columns = r.fields.map((key,j)=>{
      const field=fields.get(key)
      requirePart(view.columns.includes(key) && field && caption(field.label) &&
        ['text','choice','dateTime'].includes(field.fieldType.kind),at+'/fields/'+j)
      return field
    })
    const captions=viewPresentation(view,object,d.edges).captions
    const choices=r.choices.map((c,j)=>{
      const pos=at+'/choices/'+j
      members(c,pos,'field options')
      const field=columns.find(f=>f.key===c.field)
      const type=field?.fieldType
      requirePart(field && type?.kind==='choice' && Array.isArray(type.options),pos+'/field')
      distinct(c.options,pos+'/options',32,v=>identifier(v) && type.options.includes(v))
      requirePart(c.options.length,pos+'/options')
      return {field,options:c.options.map(key=>captions?.options.get(c.field)?.get(key) ?? key)}
    })
    if (r.links!==undefined) {
      requirePart(Array.isArray(r.links),at+'/links')
      distinct(r.links.map(l=>l?.edge),at+'/links',64)
    }
    const links=(r.links??[]).map((l,j)=>{
      const pos=at+'/links/'+j
      members(l,pos,'edge view state memberOf')
      const edge=edges.get(l.edge)
      const dest=views.get(l.view)
      const target=dest && objects.get(dest.object)
      requirePart(edge && edge.from===object.key && Number.isInteger(edge.maxTargets) &&
        edge.maxTargets>=1 && edge.maxTargets<=64,pos+'/edge')
      requirePart(identifier(l.view) && dest && target && edge.to===target.key && caption(target.label),pos+'/view')
      requirePart(identifier(l.state) && target.states.filter(s=>s.key===l.state).length===1,pos+'/state')
      const labels=viewPresentation(dest,target,d.edges).captions
      const link={key:l.edge,edge:captions?.edges.get(l.edge)??l.edge,object:target.label,state:labels?.states.get(l.state)??l.state}
      const member=l.memberOf
      if (member==null) return {...link,member:undefined}
      const memberPath=pos+'/memberOf'
      members(member,memberPath,'group edge fields')
      const group=r.links?.find(g=>g.edge===member.group)
      const owner=group && views.get(group.view)
      const relation=edges.get(member.edge)
      requirePart(r.limit===1,at+'/limit')
      requirePart(owner && group?.memberOf==null && identifier(member.group),memberPath+'/group')
      requirePart(relation && relation.from===owner.object && relation.to===target.key &&
        Number.isInteger(relation.maxTargets) && relation.maxTargets>=1 && relation.maxTargets<=64 &&
        identifier(member.edge),memberPath+'/edge')
      distinct(member.fields,memberPath+'/fields',32)
      requirePart(member.fields.length,memberPath+'/fields')
      const available=uniqueBy(target.fields,f=>f.key)
      const checks=member.fields.map((key,k)=>{
        const field=available.get(key)
        requirePart(dest.columns.includes(key) && field && caption(field.label) &&
          ['text','choice','dateTime'].includes(field.fieldType.kind),memberPath+'/fields/'+k)
        return field.label
      })
      return {...link,member:{group:captions?.edges.get(member.group)??member.group,checks}}
    })
    return {rule:r,object,columns,choices,links}
  })
}

// Report locations, never values. The same check runs on file preview, export and
// submission. Publication, permissions and all state changes remain server-side.
function requirePart(ok: unknown, path: string): asserts ok {
  if (!ok) throw new BlueprintError('invalid_work_package', 422, [{path, code:'invalid_work_package'}])
}

function members(value: unknown, path: string, names: string) {
  requirePart(value && typeof value === 'object' && !Array.isArray(value), path)
  const allowed = names.split(' ')
  for (const key of Object.keys(value))
    requirePart(allowed.includes(key), path + '/' + key.replaceAll('~','~0').replaceAll('/','~1'))
}

function named<T extends {key:string}>(items: T[], path: string, max: number) {
  requirePart(Array.isArray(items) && items.length <= max, path)
  const index = new Map<string,T>()
  items.forEach((item,i) => {
    requirePart(identifier(item?.key) && !index.has(item.key), path+'/'+i+'/key')
    index.set(item.key,item)
  })
  return index
}

function distinct(values: string[], path: string, max: number, valid: (v:string)=>boolean = identifier) {
  requirePart(Array.isArray(values) && values.length <= max, path)
  const seen = new Set<string>()
  values.forEach((v,i) => {
    requirePart(valid(v) && !seen.has(v), path+'/'+i)
    seen.add(v)
  })
}

function checkObject(object: ObjectType, path: string, objects: Map<string,ObjectType>) {
  members(object,path,'key label fields initial states transitions')
  requirePart(caption(object.label),path+'/label')
  requirePart(identifier(object.initial),path+'/initial')
  const fields = named(object.fields,path+'/fields',32)
  const states = named(object.states,path+'/states',32)
  named(object.transitions,path+'/transitions',64)
  object.states.forEach((state,i) => {
    members(state,path+'/states/'+i,'key terminal')
    requirePart(typeof state.terminal === 'boolean',path+'/states/'+i+'/terminal')
  })
  object.fields.forEach((f,i) => {
    const at = path+'/fields/'+i
    members(f,at,'key label required fieldType')
    requirePart(caption(f.label),at+'/label')
    requirePart(typeof f.required === 'boolean',at+'/required')
    const type = f.fieldType, p = at+'/fieldType'
    switch(type?.kind) {
      case 'dateTime': case 'text': members(type,p,'kind'); break
      case 'choice':
        members(type,p,'kind options')
        distinct(type.options,p+'/options',32)
        requirePart(type.options.length,p+'/options')
        break
      case 'reference':
        members(type,p,'kind object')
        requirePart(objects.has(type.object),p+'/object')
        break
      case 'money':
        members(type,p,'kind currency')
        requirePart(typeof type.currency==='string' && /^[A-Z]{3}$/.test(type.currency),p+'/currency')
        break
      case 'localized':
        members(type,p,'kind languages')
        distinct(type.languages,p+'/languages',32,caption)
        requirePart(type.languages.length,p+'/languages')
        break
      case 'attachment':
        members(type,p,'kind media maxBytes')
        requirePart(Array.isArray(type.media) && type.media.length===1 && type.media[0]==='text/plain',p+'/media')
        requirePart(Number.isInteger(type.maxBytes) && type.maxBytes>0 && type.maxBytes<=32768,p+'/maxBytes')
        break
      default: requirePart(false,p+'/kind')
    }
  })
  object.transitions.forEach((t,i) => {
    const at = path+'/transitions/'+i
    members(t,at,'key from to when')
    requirePart(states.has(t.from),at+'/from')
    requirePart(states.has(t.to),at+'/to')
    const rule = t.when, p = at+'/when'
    if (rule?.kind==='always') return members(rule,p,'kind')
    if (rule?.kind==='fieldPresent') {
      members(rule,p,'kind field')
      return requirePart(fields.has(rule.field),p+'/field')
    }
    requirePart(rule?.kind==='allOf',p+'/kind')
    members(rule,p,'kind rules')
    requirePart(Array.isArray(rule.rules) && rule.rules.length,p+'/rules')
    distinct(rule.rules.map(r=>r?.field),p+'/rules',32,key=>fields.has(key))
    rule.rules.forEach((r,j) => {
      const pos=p+'/rules/'+j
      const type=fields.get(r.field)!.fieldType
      if (r.kind==='fieldPresent') return members(r,pos,'kind field')
      if (r.kind==='choiceIn') {
        members(r,pos,'kind field options')
        requirePart(type.kind==='choice',pos+'/field')
        distinct(r.options,pos+'/options',32,o=>type.options.includes(o))
        requirePart(r.options.length,pos+'/options')
        return
      }
      requirePart(r.kind==='referenceStateIn',pos+'/kind')
      members(r,pos,'kind field states recheckEntry')
      requirePart(type.kind==='reference',pos+'/field')
      requirePart(r.recheckEntry==null || typeof r.recheckEntry==='boolean',pos+'/recheckEntry')
      const target=objects.get(type.object)!
      distinct(r.states,pos+'/states',32,s=>target.states.some(entry=>entry.key===s))
      requirePart(r.states.length,pos+'/states')
    })
  })
}

function checkGraph(g:FlowGraph, path:string) {
  members(g,path,'key entry fields triggers limits nodes')
  requirePart(Array.isArray(g.triggers) && g.triggers.length===1 && g.triggers[0]==='manual',path+'/triggers')
  requirePart(Array.isArray(g.fields) && !g.fields.length,path+'/fields')
  const count = (v:unknown, min:number, max=Number.MAX_SAFE_INTEGER) =>
    typeof v==='number' && Number.isSafeInteger(v) && v>=min && v<=max
  members(g.limits,path+'/limits','depth starts budgetMinor')
  requirePart(count(g.limits.depth,1,8),path+'/limits/depth')
  requirePart(count(g.limits.starts,1,64),path+'/limits/starts')
  requirePart(count(g.limits.budgetMinor,0),path+'/limits/budgetMinor')
  const nodes = named(g.nodes,path+'/nodes',64)
  requirePart(nodes.has(g.entry),path+'/entry')
  const destinations = new Set([g.entry])
  const entry = nodes.get(g.entry)!.action
  const worker = entry.kind==='decision' ? entry.allow : g.entry
  g.nodes.forEach((node,i)=>{
    const at=path+'/nodes/'+i
    members(node,at,'key costMinor action')
    requirePart(count(node.costMinor,0),at+'/costMinor')
    const action=node.action, p=at+'/action'
    if (node.key===g.entry && action.kind==='decision') {
      members(action,p,'kind table allow deny evidence escalate expired timeout')
      for (const edge of ['allow', ...blockedEdges]) {
        const dest=action[edge]
        requirePart(typeof dest==='string' && nodes.has(dest),p+'/'+edge)
        destinations.add(dest)
      }
      const t=action.table
      const where=p+'/table'
      requirePart(t,where)
      members(t,where,'action seconds validUntil rows simulation')
      requirePart(identifier(t.action) && count(t.seconds,1,31_536_000) && count(t.validUntil,1),where)
      requirePart(t.simulation==null || t.simulation==='unavailable',where+'/simulation')
      named(t.rows,where+'/rows',64)
      requirePart(t.rows.length,where+'/rows')
      t.rows.forEach((r,j)=>{
        const at=where+'/rows/'+j
        members(r,at,'key priority minimum ceiling conditions verdict')
        requirePart(count(r.priority,0,0xffff_ffff) && count(r.minimum,0) &&
          (r.ceiling==null || count(r.ceiling,r.minimum+1)),at)
        requirePart(Array.isArray(r.conditions) && !r.conditions.length,at+'/conditions')
        members(r.verdict,at+'/verdict','kind')
        requirePart(['permit','deny','escalate','evidence'].includes(r.verdict.kind),at+'/verdict')
      })
      return
    }
    if (node.key!==worker) {
      members(action,p,'kind ok')
      requirePart(action.kind==='exit',p+'/kind')
      return requirePart(typeof action.ok==='boolean',p+'/ok')
    }
    members(action,p,'kind role assigneeNode reviewerNode goal acceptance parent blockers seconds completed failed rejected canceled timeout')
    requirePart(action.kind==='guild',p+'/kind')
    if (action.assigneeNode!=null || action.reviewerNode!=null) {
      requirePart(identifier(action.assigneeNode),p+'/assigneeNode')
      requirePart(identifier(action.reviewerNode) && action.assigneeNode!==action.reviewerNode,p+'/reviewerNode')
    }
    for (const key of ['role','goal','acceptance']) requirePart(caption(action[key]),p+'/'+key)
    requirePart(action.parent==null,p+'/parent')
    requirePart(Array.isArray(action.blockers) && action.blockers.length===0,p+'/blockers')
    requirePart(count(action.seconds,1,31_536_000),p+'/seconds')
    for (const key of ['completed','failed','rejected','canceled','timeout']) {
      const dest=action[key]
      requirePart(typeof dest==='string' && nodes.has(dest),p+'/'+key)
      destinations.add(dest)
    }
  })
  requirePart(destinations.size===nodes.size && workNode(g),path+'/nodes')
}

function checkPackage(pack:WorkPackage, root:string) {
  members(pack,root,'format definition workflows')
  const d=pack.definition, path=root+'/definition'
  members(d,path,'roles objects edges views handoffs reads')
  requirePart(pack.format===(d.reads===undefined ? 'orbit.work/1' : 'orbit.work/2'),root+'/format')
  const roles=d.roles
  requirePart(Array.isArray(roles),path+'/roles')
  distinct(roles,path+'/roles',16,caption)
  const objects=named(d.objects,path+'/objects',32)
  d.objects.forEach((o,i)=>checkObject(o,path+'/objects/'+i,objects))
  named(d.edges,path+'/edges',64)
  d.edges.forEach((edge,i)=>{
    const at=path+'/edges/'+i
    members(edge,at,'key from to maxTargets')
    requirePart(objects.has(edge.from),at+'/from')
    requirePart(objects.has(edge.to),at+'/to')
    requirePart(Number.isInteger(edge.maxTargets) && edge.maxTargets>0 && edge.maxTargets<=64,at+'/maxTargets')
  })
  const views=named(d.views,path+'/views',32)
  d.views.forEach((view,i)=>{
    const at=path+'/views/'+i
    members(view,at,'key object columns countByState openUi')
    const object=objects.get(view.object)
    requirePart(object,at+'/object')
    requirePart(typeof view.countByState==='boolean',at+'/countByState')
    requirePart(view.openUi==null || typeof view.openUi==='string',at+'/openUi')
    distinct(view.columns,at+'/columns',32,k=>object.fields.some(f=>f.key===k))
  })
  readRequirements(d,path+'/reads')

  const graphs=named(pack.workflows,root+'/workflows',64)
  pack.workflows.forEach((g,i)=>checkGraph(g,root+'/workflows/'+i))
  const steps=d.handoffs
  requirePart(Array.isArray(steps) && steps.length && steps.length===graphs.size,path+'/handoffs')
  const jobs=uniqueBy(steps,s=>s?.workflow)
  const labels=new Set<string>()
  const scalar=(f:Field)=>f.fieldType.kind!=='reference' && f.fieldType.kind!=='attachment'
  steps.forEach((s,i)=>{
    const at=path+'/handoffs/'+i
    members(s,at,'label workflow fromWorkflow role view fields output skill skillVersion')
    for(const k of ['label','skill','skillVersion'] as const) requirePart(caption(s[k]),at+'/'+k)
    const graph=graphs.get(s.workflow)
    requirePart(graph && jobs.get(s.workflow),at+'/workflow')
    requirePart(roles.includes(s.role) && workNode(graph)?.action.role===s.role,at+'/role')
    const view=views.get(s.view)
    requirePart(view,at+'/view')
    const key=JSON.stringify([s.view,s.label])
    requirePart(!labels.has(key),at+'/label')
    labels.add(key)
    const input=objects.get(view.object)!
    const output=objects.get(s.output)
    requirePart(output?.fields.length && output.fields.every(scalar),at+'/output')
    distinct(s.fields,at+'/fields',16,k=>view.columns.includes(k) && input.fields.some(f=>f.key===k && scalar(f)))
    requirePart(s.fields.length,at+'/fields')
    if (s.fromWorkflow==null) return
    requirePart(jobs.get(s.fromWorkflow)?.output===view.object,at+'/fromWorkflow')
    const seen=new Set([s.workflow])
    let cursor: string|null|undefined=s.fromWorkflow
    while(cursor!=null) {
      requirePart(!seen.has(cursor),at+'/fromWorkflow')
      seen.add(cursor)
      cursor=jobs.get(cursor)?.fromWorkflow
    }
  })
}

export function inspectWork(text:string): {pack?: WorkPackage|null; problem?: Problem} {
  let value
  try { value=JSON.parse(text) } catch { return {} }
  if (!value || typeof value!=='object' || !('format' in value || 'workflows' in value || 'definition' in value)) return {}
  try {
    checkPackage(value,'')
    return {pack:value}
  } catch(error) {
    return {pack:null,problem:error instanceof BlueprintError ? error.problems[0] : undefined}
  }
}

// undefined leaves a plain definition in the normal editor. A bad envelope cannot fall back to a draft.
export function previewWork(text:string) { return inspectWork(text).pack }

export function portableWork(data: Pick<Workspace,'published'|'versions'|'workflows'>): WorkPackage | null {
  const current=data.versions.filter(v=>v.revision===data.published)
  if (current.length!==1 || current[0].draft==null) return null
  const definition=current[0].definition
  if (!definition.handoffs?.length) return null
  try {
    const keys=new Set(definition.handoffs.map(step=>step.workflow))
    const workflows=workFlows(data.workflows.versions).filter(v=>keys.has(v.graph.key)).map(v=>v.graph)
    const pack: WorkPackage={format:definition.reads===undefined ? 'orbit.work/1' : 'orbit.work/2',definition,workflows}
    checkPackage(pack,'')
    return pack
  } catch { return null }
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

// Optional display text belongs to the publication. Never take an operation,
// target, input or extra column from a caption or from the layout.
type Captions = {
  states: Map<string,string>; transitions: Map<string,string>; edges: Map<string,string>
  options: Map<string,Map<string,string>>
}
type TimelinePoint = {at:Field; item?:Field; note?:Field}
type DisplayRate = {label:string; numerator:Field; denominator:Field; scale:number; digits:number}
type RecordHistory = {label:string; created:Field; category:Field; include:string[]; body:Field; metrics:Field[];
  limit:number; offsetMinutes:number; unit?:Field; choices:Field[]}
type Latest = {label:string; by:Field; at:Field; states:string[]; where:Map<string,string[]>; history?:RecordHistory}
type Matrix = {label:string; group:Field; row:Field; column:Field; levels:string[]; at:Field;
  observed?:Field; note?:Field; where:Map<string,string[]>; pairs?:unknown}

export function unsignedCount(v:unknown):v is string {
  return typeof v==='string' && /^(0|[1-9]\d{0,17})$/.test(v)
}

function countsFor(rate:DisplayRate, values:Record<string,unknown>) {
  const a=values[rate.numerator.key], b=values[rate.denominator.key]
  if (a==null || b==null) return {error:'missing'} as const
  if (!unsignedCount(a) || !unsignedCount(b)) return {error:'invalid'} as const
  if (b==='0') return {error:'zero'} as const
  return {a:BigInt(a),b:BigInt(b)}
}

// Round only after summing the original counts. The totals can exceed 18 digits.
function scaledRate(rate:DisplayRate,a:bigint,divisor:bigint) {
  const scaled=a*BigInt(rate.scale)*10n**BigInt(rate.digits)
  const raw=String((scaled+divisor/2n)/divisor).padStart(rate.digits+1,'0')
  return rate.digits ? raw.slice(0,-rate.digits)+'.'+raw.slice(-rate.digits) : raw
}

export function displayRate(rate:DisplayRate, values:Record<string,unknown>) {
  const counts=countsFor(rate,values)
  return counts.error ? counts : {value:scaledRate(rate,counts.a,counts.b)}
}

// Browser dates accept local times and silently roll e.g. February 30 into March.
// Keep incomplete or ambiguous instants visible but outside the time comparison.
export function instant(value:unknown) {
  if (typeof value!=='string' ||
      !/^\d{4}-\d\d-\d\dT(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)$/i.test(value)) return null
  const time=Date.parse(value)
  if (!Number.isFinite(time) || new Date(value.slice(0,10)+'T00:00:00Z').toISOString().slice(0,10)!==value.slice(0,10)) return null
  return time
}

export function timelinePoints(points: TimelinePoint[], values: Record<string,unknown>, now: number) {
  const ordered=points.map(point=>({...point,time:instant(values[point.at.key])}))
    .sort((a,b)=>(a.time??Infinity)-(b.time??Infinity))
  const next=ordered.find(p=>p.time!==null && p.time>now)?.time
  return ordered.map(p=>({...p,phase:p.time===null?'unknown':p.time<=now?'past':p.time===next?'next':'future'}))
}

export type Reading = {id:string; state:string; values:Record<string,unknown>}
export function inScope(row:Reading,where:Map<string,string[]>) {
  for(const [key,options] of where){
    const value=row.values[key]
    if(typeof value!=='string' || !options.includes(value)) return false
  }
  return true
}

type Cell = {id:string; state:string; at:string; observed?:string; note?:string}
export function matrixRows(spec:Matrix,rows:Reading[]) {
  if (new Set(rows.map(r=>r.id)).size!==rows.length) return null
  const index=new Map<string,{group:string; name:string; cells:(Cell|null|undefined)[]}>()
  let unmatched=0,outside=0
  for (const row of rows) {
    if (!inScope(row,spec.where)) {outside++; continue}
    const read=(field?:Field)=>{
      const raw=field && row.values[field.key]
      return typeof raw==='string' && raw.trim() ? raw : undefined
    }
    const group=read(spec.group),name=read(spec.row),column=read(spec.column)
    const slot=column ? spec.levels.indexOf(column) : -1
    if (!group || !name || slot<0) {unmatched++; continue}
    const key=JSON.stringify([group,name])
    const line=index.get(key) ?? {group,name,cells:spec.levels.map(()=>undefined)}
    const at=read(spec.at),observed=read(spec.observed)
    // A missing slot stays empty. Any ambiguous or invalid slot stays unavailable.
    line.cells[slot]=line.cells[slot]!==undefined || !at || instant(at)===null || (observed && instant(observed)===null)
      ? null : {id:row.id,state:row.state,at,observed,note:read(spec.note)}
    index.set(key,line)
  }
  return {lines:[...index.values()],outside,unmatched}
}

// Select the last observation of each key before inspecting the numbers or the state.
// Invalid times prevent ordering that key. A tie at the latest instant has no winner.
type Omission = 'ambiguous'|'excluded'|'older'|'missing'|'zero'|'invalid'
function latestIndex(spec:Latest,rows:Reading[]) {
  if (new Set(rows.map(r=>r.id)).size!==rows.length) return null
  const winners=new Map<string,{at:number; id:string|null}>()
  const classified=rows.map(row=>{
    const key=row.values[spec.by.key]
    if (!inScope(row,spec.where)) return {row,reason:'excluded' as const}
    if (typeof key!=='string' || !key.trim()) return {row,reason:'ambiguous' as const}
    const at=instant(row.values[spec.at.key]) ?? Infinity
    const winner=winners.get(key)
    if (!winner || at>winner.at) winners.set(key,{at,id:Number.isFinite(at)?row.id:null})
    else if (winner.at===at) winner.id=null
    return {row,key}
  })
  return {winners,classified}
}

type HistoryFocus = {metric:string;days?:number}
type PreviousReading = {id:string;at:number;unit:string;counts:(string|null)[];delta:(string|null)[]}
type ReadingGap = {id?:string; at?:number; fields:string[]; state:boolean}
type HistoryEntry = {id:string;key:string;at:number;created:number;body:string;category:string;counts:(string|null)[];samples:number;
  comparison?:PreviousReading|null;gap?:ReadingGap}

function readCounts(history:RecordHistory,row:Reading) {
  return history.metrics.map(m=>{
    const n=row.values[m.key]
    return unsignedCount(n)?n:null
  })
}

// Pick the predecessor by time first. A gap, tie or unit change must not
// silently move the baseline back to an older, more convenient observation.
function previousReading(spec:Latest,history:RecordHistory,unit:Field,list:Reading[],row:Reading,entry:HistoryEntry):PreviousReading|ReadingGap {
  let at=-Infinity, prior:Reading|undefined
  const ambiguous={fields:[spec.at.key],state:false}
  for (const sample of list) {
    if (sample.id===row.id) continue
    const stamp=instant(sample.values[spec.at.key])
    if (stamp===null || stamp>=entry.at) return ambiguous
    if (stamp>at) {at=stamp;prior=sample}
    else if (stamp===at) prior=undefined
  }
  if (!prior) return ambiguous
  const value=row.values[unit.key],fields=[]
  const state=!spec.states.includes(prior.state)
  if (unit.fieldType.kind!=='choice' || typeof value!=='string' || !unit.fieldType.options.includes(value) ||
      prior.values[unit.key]!==value) fields.push(unit.key)
  if (prior.values[history.category.key]!==entry.category) fields.push(history.category.key)
  if (prior.values[history.body.key]!==entry.body) fields.push(history.body.key)
  if (instant(prior.values[history.created.key])!==entry.created) fields.push(history.created.key)
  if (fields.length || state || typeof value!=='string') return {id:prior.id,at,fields,state}
  const counts=readCounts(history,prior)
  const delta=entry.counts.map((now,i)=>{
    const before=counts[i]
    return now===null || before===null ? null : String(BigInt(now)-BigInt(before))
  })
  return delta.every(d=>d===null)
    ? {id:prior.id,at,fields:history.metrics.map(f=>f.key),state}
    : {id:prior.id,at,unit:value,counts,delta}
}

// Use the last eligible observation as a reproducible cutoff. The list limit
// only affects display, never which rows can supply the maximum.
function compareHistory(history:RecordHistory,entries:HistoryEntry[],focus:HistoryFocus) {
  const metric=history.metrics.findIndex(m=>m.key===focus.metric)
  const end=entries.reduce((last,row)=>Math.max(last,row.at),-Infinity)
  const span=focus.days===undefined ? null : focus.days*86400000
  if (metric<0 || !Number.isFinite(end) || (span!==null &&
      (!Number.isSafeInteger(focus.days) || span<=0 || !Number.isSafeInteger(span) || end-span < -8640000000000000))) return null
  const start=span===null ? null : end-span
  const eligible=entries.filter(row=>start===null || row.created>=start)
  const newest=eligible.filter(row=>row.created===eligible[0].created)
  const ranked=eligible.flatMap(row=>{
    const value=row.counts[metric]
    return value===null ? [] : [{id:row.id,key:row.key,body:row.body,created:row.created,value}]
  })
  // Stable sort keeps the more recent entry first on a tie.
  ranked.sort((a,b)=>a.value===b.value ? 0 : BigInt(a.value)>BigInt(b.value) ? -1 : 1)
  const maximum=ranked[0]?.value
  const bars=ranked.slice(0,history.limit).map(row=>({...row,peak:row.value===maximum,
    share:maximum==='0'?0:Number(BigInt(row.value)*10000n/BigInt(maximum))/100}))
  return {start,end,bars,newest:newest.slice(0,history.limit),newestCount:newest.length,
    ties:ranked.filter(row=>row.value===maximum).length,size:eligible.length,
    missing:eligible.length-ranked.length,omitted:ranked.length-bars.length}
}

// Order entities by their own creation time, not by the time we last read them.
// A later missing metric must remain missing, even when an earlier sample has it.
export function recentRecords(spec:Latest,rows:Reading[],focus?:HistoryFocus,compareBy?:string) {
  const history=spec.history
  if (!history) return null
  const unit=history.unit ?? history.choices.find(f=>f.key===compareBy)
  const index=latestIndex(spec,rows)
  if (!index) return null
  const groups=new Map<string,Reading[]>()
  const gaps:{key:string; id?:string; fields:string[]}[]=[]
  let unidentified=0,outside=0
  for (const {key,row,reason} of index.classified) {
    if (key===undefined) {
      if (reason==='ambiguous') unidentified++
      continue
    }
    const list=groups.get(key) ?? []
    list.push(row)
    groups.set(key,list)
  }
  const entries=[]
  for (const [key,list] of groups) {
    const winner=index.winners.get(key)
    const row=list.find(r=>r.id===winner?.id)
    if (!winner || !row) {
      gaps.push({key,id:undefined,fields:[spec.at.key]})
      continue
    }
    if (!spec.states.includes(row.state)) {
      gaps.push({key,id:row.id,fields:[]})
      continue
    }
    const created=instant(row.values[history.created.key])
    const category=row.values[history.category.key]
    const body=row.values[history.body.key]
    const fields=new Set<string>()
    if (created===null) fields.add(history.created.key)
    if (typeof category!=='string' || history.category.fieldType.kind!=='choice' ||
        !history.category.fieldType.options.includes(category)) fields.add(history.category.key)
    if (typeof body!=='string' || !body.trim()) fields.add(history.body.key)
    for (const sample of list) {
      const t=sample.values[history.created.key],c=sample.values[history.category.key]
      const at=instant(sample.values[spec.at.key])
      if (t!=null && instant(t)!==created) fields.add(history.created.key)
      if (c!=null && c!==category) fields.add(history.category.key)
      if (at===null || (created!==null && at<created)) fields.add(spec.at.key)
    }
    if (fields.size || created===null || typeof category!=='string' || typeof body!=='string') {
      gaps.push({key,id:row.id,fields:[...fields]})
      continue
    }
    if (!history.include.includes(category)) {outside++;continue}
    const entry:HistoryEntry={key,id:row.id,created,category,body,at:winner.at,counts:readCounts(history,row),samples:list.length}
    if (unit && list.length>1) {
      const previous=previousReading(spec,history,unit,list,row,entry)
      if ('fields' in previous) {
        entry.gap=previous
        entry.comparison=null
      } else entry.comparison=previous
    }
    entries.push(entry)
  }
  entries.sort((a,b)=>b.created-a.created || (a.key<b.key?-1:1))
  gaps.sort((a,b)=>a.key<b.key?-1:1)
  return {entries:entries.slice(0,history.limit),extra:Math.max(0,entries.length-history.limit),unidentified,
    unresolved:gaps.length,gaps,outside,chart:focus?compareHistory(history,entries,focus):null}
}

export function latestRates(spec:Latest,rates:DisplayRate[],rows:Reading[]) {
  const index=latestIndex(spec,rows)
  if (!index) return null
  const {winners,classified}=index
  return rates.map(rate=>{
    let a=0n,b=0n,used=0
    const reasons=new Map<string,Omission|'used'>()
    for (const {row,key,reason} of classified) {
      const winner=key===undefined ? undefined : winners.get(key)
      if (reason || !winner?.id) reasons.set(row.id,reason ?? 'ambiguous')
      else if (winner.id!==row.id) reasons.set(row.id,'older')
      else if (!spec.states.includes(row.state)) reasons.set(row.id,'excluded')
      else {
        const counts=countsFor(rate,row.values)
        if (counts.error) reasons.set(row.id,counts.error)
        else {
          reasons.set(row.id,'used')
          a+=counts.a
          b+=counts.b
          used++
        }
      }
    }
    return {rate,used,reasons,a:used?String(a):null,b:used?String(b):null,value:used?scaledRate(rate,a,b):null}
  })
}

export type WindowSpec = {
  label:string; by:Field; at:Field; read:Field; batch:Field; batchValue:string; kind:Field
  origin:string; sync:string; event:string; sample:string; states:string[]; where:Map<string,string[]>
  unit:Field; unitValue:string; action:Field; targets:Field[]; metrics:Field[]; intersection?:string[]
  beforeMinutes:number; afterMinutes:number; offsetMinutes:number; ranges:{label:string;start?:number;minutes:number;count:number}[]
}
export function viewPresentation(view: Definition['views'][number], object: ObjectType, edges: Definition['edges']):
  {openUi?: string | null; captions?: Captions; timeline?:TimelinePoint[]; rates?:DisplayRate[]; latest?:Latest; matrix?:Matrix; windows?:WindowSpec} {
  const source = view.openUi
  if (!source?.trimStart().startsWith('{')) return {openUi:source}
  function entries(value: unknown, keys: string[]): [string,unknown][] {
    if (!value || typeof value !== 'object' || Array.isArray(value) ||
        Object.keys(value).some(k => !keys.includes(k))) throw Error()
    return Object.entries(value)
  }
  function label(text:unknown) {
    if (typeof text !== 'string' || !text.trim() || text.length > 80 || /[\p{Cc}\p{Cf}<>]/u.test(text)) throw Error()
    return text
  }
  function labels(value: unknown, keys: string[]) {
    const result = new Map<string,string>()
    for (const [key,text] of entries(value === undefined ? {} : value,keys)) {
      result.set(key,label(text))
    }
    return result
  }
  try {
    if (source.length > 4096 || view.object !== object.key) throw Error()
    const envelope = JSON.parse(source)
    entries(envelope,['layout','captions','timeline','rates','latest','matrix','windows'])
    if (typeof envelope.layout !== 'string' || !envelope.layout) throw Error()
    if ((envelope.timeline!==undefined || envelope.rates!==undefined || envelope.matrix!==undefined || envelope.windows!==undefined) &&
        !/^root=Card\(/.test(envelope.layout.replace(/\s/g,''))) throw Error()
    function visible(key:unknown, kind:FieldType['kind']) {
      if (typeof key!=='string' || !view.columns.includes(key)) throw Error()
      const fields=object.fields.filter(f=>f.key===key)
      if (fields.length!==1 || fields[0].fieldType.kind!==kind) throw Error()
      return fields[0]
    }
    let rates:DisplayRate[]|undefined
    if (envelope.rates!==undefined) {
      if (!Array.isArray(envelope.rates) || !envelope.rates.length || envelope.rates.length>4) throw Error()
      const seen=new Set<string>()
      rates=envelope.rates.map((r:Record<string,unknown>)=>{
        entries(r,['label','numerator','denominator','scale','digits'])
        const name=label(r.label).trim()
        const {scale,digits}=r
        if (seen.has(name) || r.numerator===r.denominator ||
            typeof scale!=='number' || !Number.isInteger(scale) || scale<1 || scale>1000000 ||
            typeof digits!=='number' || !Number.isInteger(digits) || digits<0 || digits>6) throw Error()
        seen.add(name)
        return {label:name,scale,digits,numerator:visible(r.numerator,'text'),denominator:visible(r.denominator,'text')}
      })
    }
    function subset(list:unknown,known:string[]) {
      if (!Array.isArray(list) || !list.length || list.length>32 || new Set(list).size!==list.length ||
        !list.every(k=>known.includes(k))) throw Error()
      return list as string[]
    }
    function choices(source:unknown) {
      const where=new Map<string,string[]>()
      for (const [k,allowed] of entries(source,view.columns)) {
        const type=visible(k,'choice').fieldType
        if (type.kind!=='choice') throw Error()
        where.set(k,subset(allowed,type.options))
      }
      return where
    }
    let windows:WindowSpec|undefined
    if (envelope.windows!==undefined) {
      const w=envelope.windows
      entries(w,['label','by','at','read','batch','batchValue','kind','origin','sync','event','sample','states','where',
        'unit','unitValue','action','targets','metrics','intersection','beforeMinutes','afterMinutes','offsetMinutes','ranges'])
      const kind=visible(w.kind,'choice'),unit=visible(w.unit,'choice')
      if (kind.fieldType.kind!=='choice' || unit.fieldType.kind!=='choice') throw Error()
      const [origin,sync,event,sample]=subset([w.origin,w.sync,w.event,w.sample],kind.fieldType.options)
      const [unitValue]=subset([w.unitValue],unit.fieldType.options)
      const where=choices(w.where),targets=subset(w.targets,view.columns),metrics=subset(w.metrics,view.columns)
      const keys=[w.by,w.at,w.read,w.batch,w.kind,w.unit,w.action,...targets,...metrics,...where.keys()]
      if (new Set(keys).size!==keys.length || targets.length>4 || metrics.length>8 ||
          !Array.isArray(w.ranges) || !w.ranges.length || w.ranges.length>8) throw Error()
      function limit(value:unknown,max=525600) {
        if (typeof value!=='number' || !Number.isInteger(value) || value<1 || value>max) throw Error()
        return value
      }
      const names=new Set<string>()
      let total=0
      const ranges=w.ranges.map((r:Record<string,unknown>)=>{
        entries(r,['label','start','minutes','count'])
        const name=label(r.label).trim(),start=r.start===undefined?undefined:instant(r.start)
        const count=r.count===undefined?1:limit(r.count,32)
        total+=count
        if (names.has(name) || start===null || total>32) throw Error()
        names.add(name)
        return {label:name,start,minutes:limit(r.minutes),count}
      })
      const offsetMinutes=w.offsetMinutes===undefined?0:w.offsetMinutes
      if (!Number.isInteger(offsetMinutes) || Math.abs(offsetMinutes)>840) throw Error()
      const action=visible(w.action,'choice')
      if (action.fieldType.kind!=='choice') throw Error()
      const intersection=w.intersection===undefined?undefined:subset(w.intersection,action.fieldType.options)
      if (intersection && intersection.length!==2) throw Error()
      windows={label:label(w.label),by:visible(w.by,'text'),at:visible(w.at,'dateTime'),read:visible(w.read,'dateTime'),
        batch:visible(w.batch,'text'),batchValue:label(w.batchValue),kind,origin,sync,event,sample,
        states:subset(w.states,object.states.map(s=>s.key)),where,unit,unitValue,action,intersection,
        targets:targets.map(k=>visible(k,'text')),metrics:metrics.map(k=>visible(k,'text')),
        beforeMinutes:limit(w.beforeMinutes),afterMinutes:limit(w.afterMinutes),offsetMinutes,ranges}
    }
    let latest:Latest|undefined
    if (envelope.latest!==undefined) {
      const l=envelope.latest
      entries(l,['label','by','at','states','where','history'])
      if (!rates || rates.some(r=>r.numerator.key===l.by || r.denominator.key===l.by)) throw Error()
      latest={label:label(l.label),by:visible(l.by,'text'),at:visible(l.at,'dateTime'),
        states:subset(l.states,object.states.map(s=>s.key)),where:choices(l.where)}
      if (l.history!==undefined) {
        const h=l.history
        entries(h,['label','created','category','include','body','metrics','limit','offsetMinutes','unit'])
        const category=visible(h.category,'choice'),metrics=subset(h.metrics,view.columns)
        const keys=[l.by,l.at,h.created,h.category,h.body,...metrics]
        if (category.fieldType.kind!=='choice' || new Set(keys).size!==keys.length ||
            !Number.isSafeInteger(h.limit) || h.limit<1 || metrics.length>8 ||
            !Number.isInteger(h.offsetMinutes) || Math.abs(h.offsetMinutes)>840) throw Error()
        const choices=object.fields.filter(f=>f.fieldType.kind==='choice' && view.columns.includes(f.key) &&
          !keys.includes(f.key) && !latest!.where.has(f.key))
        const unit=choices.find(f=>f.key===h.unit)
        if (h.unit!==undefined && (!unit || visible(h.unit,'choice')!==unit)) throw Error()
        latest.history={label:label(h.label),created:visible(h.created,'dateTime'),category,choices,unit,
          include:subset(h.include,category.fieldType.options),body:visible(h.body,'text'),
          metrics:metrics.map(m=>visible(m,'text')),limit:h.limit,offsetMinutes:h.offsetMinutes}
      }
    }
    let matrix:Matrix|undefined
    if (envelope.matrix!==undefined) {
      const m=envelope.matrix
      entries(m,['label','group','row','column','at','observed','note','levels','where','pairs'])
      const fields=[m.group,m.row,m.column,m.at,m.observed,m.note].filter(k=>k!==undefined)
      if (new Set(fields).size!==fields.length || !Array.isArray(m.levels) ||
          m.levels.length<2 || m.levels.length>8) throw Error()
      const levels=m.levels.map((v:unknown)=>label(v).trim())
      if(new Set(levels).size!==levels.length) throw Error()
      matrix={label:label(m.label),group:visible(m.group,'text'),row:visible(m.row,'text'),
        column:visible(m.column,'text'),at:visible(m.at,'dateTime'),levels,where:choices(m.where),pairs:m.pairs,
        observed:m.observed===undefined?undefined:visible(m.observed,'dateTime'),
        note:m.note===undefined?undefined:visible(m.note,'text')}
    }
    let timeline: TimelinePoint[] | undefined
    if (envelope.timeline!==undefined) {
      const points=envelope.timeline
      if (!Array.isArray(points) || !points.length || points.length>8) throw Error()
      const remaining=new Set(view.columns)
      function take(key:unknown, kind:FieldType['kind']) {
        if (typeof key!=='string' || !remaining.delete(key)) throw Error()
        return visible(key,kind)
      }
      timeline=points.map(p=>{
        entries(p,['at','item','note'])
        return {at:take(p.at,'dateTime'),item:p.item===undefined?undefined:take(p.item,'reference'),
          note:p.note===undefined?undefined:take(p.note,'text')}
      })
    }
    const c = envelope.captions
    entries(c,['states','transitions','edges','options'])
    const options: Captions['options'] = new Map()
    for (const [key,choices] of entries(c.options === undefined ? {} : c.options,view.columns)) {
      const type = object.fields.find(f=>f.key===key)?.fieldType
      if (type?.kind !== 'choice') throw Error()
      options.set(key,labels(choices,type.options))
    }
    return {openUi:envelope.layout,timeline,rates,latest,matrix,windows,captions:{
      states:labels(c.states,object.states.map(s=>s.key)),
      transitions:labels(c.transitions,object.transitions.map(s=>s.key)),
      edges:labels(c.edges,edges.filter(e=>e.from===object.key).map(e=>e.key)), options,
    }}
  } catch { return {openUi:''} }
}

// Compute available work from the current publications, never from a saved tab or a display label.
// Only the server can verify the original values behind a reviewed artifact.
export function studioViews(data: Workspace, subject: string) {
  const version = data.versions.find(v => v.revision === data.published)
  if (!version) return []
  const { definition } = version
  const flows = workFlows(data.workflows.versions)
  const handoffs = definition.handoffs ?? []
  return definition.views.flatMap(view => {
    const object = definition.objects.find(o => o.key === view.object)
    const current = data.views.find(row => row.key === view.key)
    if (!object || !current) return []
    const columns = view.columns.flatMap(k => object.fields.filter(f => f.key === k))
    const actions = handoffs.filter(a => a.view === view.key).map(a => {
      const flow = flows.find(v => v.graph.key === a.workflow)
      const task = workNode(flow?.graph)?.action
      const entry = flow?.graph.nodes.find(n => n.key === flow.graph.entry)?.action
      const permission = entry?.kind==='decision' ? {action:entry.table!.action,amount:flow!.graph.limits.budgetMinor} : undefined
      const output = definition.objects.find(o => o.key === a.output)
      const connected = flow && output && definition.roles?.includes(a.role) && task?.role === a.role
      return { spec: a, output, task, permission, workflow: connected ? flow.revision : undefined }
    })
    const rows = current.rows.map(r => ({
      id: r.id, state: r.state, values: r.values as Record<string, unknown> | undefined,
      origin: undefined as FlowRun | undefined,
      historyRevision: undefined as number | undefined,
    }))
    for (const run of data.workflows.runs) {
      const binding = run.work
      if (run.author === subject && binding?.artifact && approvedWork(run) &&
          binding.request.version === version.revision && binding.request.output === object.key) {
        rows.push({ id: binding.artifact.id, state: '', values: undefined, origin: run, historyRevision:undefined })
      }
    }
    return [{ ...view, ...viewPresentation(view,object,definition.edges), object, columns, rows, actions, version: version.revision }]
  })
}

export type StudioView = ReturnType<typeof studioViews>[number]

export type RecordFilter = {
  text?:string; field?:string; by?:string; value?:string|null
  at?:string; from?:string; until?:string; distinct?:string
}

// A view can carry other fields on its backing instances. Even a count or
// the absence of a hit must depend only on the published column projection.
export function filterRecords<T extends {values?:Record<string,unknown>}>(
  columns:Field[], rows:T[], filter:RecordFilter, labels?:Map<string,Map<string,string>>,
) {
  const index=uniqueBy(columns,f=>f.key)
  const dimension=filter.by && index.get(filter.by)?.fieldType
  if (index.size!==columns.length || (filter.field && !index.get(filter.field)) ||
      (filter.distinct && index.get(filter.distinct)?.fieldType.kind!=='text') ||
      (filter.at && index.get(filter.at)?.fieldType.kind!=='dateTime') ||
      (!filter.at && (filter.from || filter.until)) ||
      (filter.by && (!dimension || dimension.kind!=='choice')) ||
      (filter.value!==undefined && (!dimension || dimension.kind!=='choice' ||
        (filter.value!==null && !dimension.options.includes(filter.value))))) return null
  const start=filter.from ? instant(filter.from+'T00:00:00Z') : -Infinity
  const end=filter.until ? instant(filter.until+'T00:00:00Z') : Infinity
  if (start===null || end===null || start>=end) return null
  const query=filter.text?.trim().toLowerCase()
  const search=filter.field ? [filter.field] : columns.map(f=>f.key)
  const counts=new Map<string|null,number>()
  const unique=new Set<string>()
  const visible:T[]=[]
  let undated=0,missing=0
  for (const row of rows) {
    const values=row.values
    if (!values) return null
    const read=(key:string)=>Object.hasOwn(values,key) ? values[key] : undefined
    if (query && !search.some(key=>{
      const value=read(key)
      const label=typeof value==='string' && labels?.get(key)?.get(value)
      return value!=null && (label || formatField(value)).toLowerCase().includes(query)
    })) continue
    if (filter.at && (filter.from || filter.until)) {
      const at=instant(read(filter.at))
      if (at===null) {undated++;continue}
      if (at<start || at>=end) continue
    }
    if (filter.by && dimension && dimension.kind==='choice') {
      const value=read(filter.by) ?? null
      if (value!==null && (typeof value!=='string' || !dimension.options.includes(value))) return null
      counts.set(value,(counts.get(value) ?? 0)+1)
      if (filter.value!==undefined && filter.value!==value) continue
    }
    if (filter.distinct) {
      const value=read(filter.distinct)
      if (typeof value==='string' && value.trim()) unique.add(value)
      else missing++
    }
    visible.push(row)
  }
  return {rows:visible,counts,undated,distinct:unique.size,missing}
}

// Build both directions once per loaded workspace. Only ordinary records with
// an unambiguous, matching projection may be changed or used as link targets.
type RecordLink = { view: StudioView; id: string; title: string; via: string; group?:string }
type MemberSet = {edge: string; via: string; to: string; multiple: boolean; ids: string[] | null}
type RecordContext = {
  instance: Instance; title: string; paused:boolean; members: MemberSet[]; outgoing: RecordLink[]; incoming: RecordLink[]
}
function uniqueBy<T>(items: T[], key: (item:T)=>string) {
  const index = new Map<string,T | null>()
  for (const item of items) {
    const k = key(item)
    index.set(k,index.has(k) ? null : item)
  }
  return index
}

export function studioRecords(data: Workspace, views: StudioView[]) {
  const records = new Map<StudioView,Map<string,RecordContext>>()
  const versions = data.versions.filter(v=>v.revision===data.published)
  if (versions.length!==1 || versions[0].draft==null) return records
  const {definition} = versions[0]
  const edges = uniqueBy(definition.edges,e=>e.key)
  const instances = uniqueBy(data.instances,i=>i.id)
  const snapshots = uniqueBy(data.views,v=>v.key)
  const paused = new Set(data.templates?.paused)
  const artifacts = new Set(data.workflows.runs.map(r=>r.work?.artifact?.id))
  type Location = {view: StudioView; context: RecordContext}
  const targets = new Map<string, Location | null>()
  for (const view of uniqueBy(views,v=>v.key).values()) {
    if (!view) continue
    const raw = snapshots.get(view.key)
    if (!raw || view.version!==data.published) continue
    const projected = uniqueBy(raw.rows,r=>r.id)
    const contexts = new Map<string,RecordContext>()
    records.set(view,contexts)
    for (const [id,row] of uniqueBy(view.rows,r=>r.id)) {
      const instance = instances.get(id)
      const snapshot = projected.get(id)
      if (!row?.values || row.origin || artifacts.has(id) || !instance || instance.version!==view.version ||
          !view.object.states.some(s=>s.key===row.state) ||
          instance.record.object!==view.object.key || instance.state!==row.state || snapshot?.state!==row.state) continue
      const {values} = row
      if (view.columns.some(({key})=>{
        const has = Object.hasOwn(instance.record.values,key)
        return Object.hasOwn(snapshot.values,key)!==has || Object.hasOwn(values,key)!==has ||
          has && (changedPaths(instance.record.values[key],snapshot.values[key]).length ||
            changedPaths(snapshot.values[key],values[key]).length)
      })) continue
      const lead = view.columns.find(f=>f.fieldType.kind==='text' && Object.hasOwn(values,f.key))
      const title = lead ? formatField(values[lead.key]).slice(0,64) : id.slice(-6)
      const context: RecordContext = {instance,title,paused:paused.has(id),members:[],outgoing:[],incoming:[]}
      contexts.set(id,context)
      const groups = new Map<string,string[]>()
      for (const {edge,target} of instance.record.links) {
        const group = groups.get(edge) ?? []
        group.push(target)
        groups.set(edge,group)
      }
      for (const [key,ids] of groups) {
        const edge = edges.get(key)
        if (!edge || edge.from!==view.object.key || !Number.isSafeInteger(edge.maxTargets) ||
            edge.maxTargets<1 || edge.maxTargets>64) continue
        const valid = ids.length<=edge.maxTargets && new Set(ids).size===ids.length
        const via = view.captions?.edges.get(key) ?? key
        context.members.push({edge:key,via,to:edge.to,multiple:edge.maxTargets>1,ids:valid ? ids : null})
      }
      targets.set(id,targets.has(id) ? null : {view,context})
    }
  }
  for (const source of targets.values()) {
    if (!source) continue
    const {view,context} = source
    const {id,record} = context.instance
    function link(target: unknown, object:string, via:string, group?:string) {
      if (typeof target!=='string' || target===id) return
      const to = targets.get(target)
      if (!to || to.view.object.key!==object) return
      context.outgoing.push({view:to.view,id:target,title:to.context.title,via,group})
      to.context.incoming.push({view,id,title:context.title,via})
    }
    for (const field of view.columns) {
      if (field.fieldType.kind==='reference' && Object.hasOwn(record.values,field.key)) {
        link(record.values[field.key],field.fieldType.object,field.label)
      }
    }
    for (const {ids,to,via,edge,multiple} of context.members) {
      if (ids) for (const target of ids) link(target,to,via,multiple ? edge : undefined)
    }
  }
  return records
}

// The index describes text references in the current projection only. The
// caller still needs a verified delivery and an unchanged publication path.
export function outputCitations(records:ReturnType<typeof studioRecords>) {
  const fragment=/^#output-[a-f0-9]{24}$/
  return [...records].flatMap(([view,contexts])=>{
    const text=view.columns.filter(f=>f.fieldType.kind==='text')
    return view.rows.flatMap(row=>{
      const context=contexts.get(row.id)
      if (!context || context.paused || !row.values) return []
      const fieldsById=new Map<string,Field[]>()
      let title=''
      for (const field of text) {
        const value=row.values[field.key]
        if (typeof value!=='string') continue
        if (fragment.test(value)) {
          const id=value.slice(8)
          const fields=fieldsById.get(id) ?? []
          fields.push(field)
          fieldsById.set(id,fields)
        } else if (!title) title=value.trim().slice(0,64)
      }
      if (!fieldsById.size) return []
      const links=context.outgoing.filter(link=>!link.group &&
        records.get(link.view)?.get(link.id)?.paused===false)
      const state=view.captions?.states.get(row.state) ?? row.state
      return [...fieldsById].map(([id,fields])=>({view,row,id,fields,state,links,title:title || view.object.label}))
    })
  })
}

// The editor has the authorized record inventory. The desk further restricts it
// to records checked against a unique current projection by studioRecords.
export function transitionTargets(data: Workspace, contexts?: ReturnType<typeof studioRecords>) {
  const targets = new Map<string,{version:number; object:string; state:string; labels:Map<string,string>
    entry?:ObjectType['transitions'][number]; columns:Field[]; values:Record<string,unknown>}>()
  const paused = new Set(data.templates.paused)
  const versions = uniqueBy(data.versions,v=>String(v.revision))
  const visible = contexts && uniqueBy([...contexts].flatMap(([view,rows])=>
    [...rows.keys()].map(id=>({id,view}))),row=>row.id)
  for (const [id,row] of uniqueBy(data.instances,row=>row.id)) {
    if (!row || paused.has(id)) continue
    const view = visible?.get(id)?.view
    if (visible && (!view || view.version!==row.version || view.object.key!==row.record.object)) continue
    const version = versions.get(String(row.version))
    const object = version?.definition.objects.find(o=>o.key===row.record.object)
    if (version?.draft==null || !object || !object.states.some(s=>s.key===row.state)) continue
    const last = row.history?.at(-1)
    const previous = row.history?.at(-2)?.state ?? object.initial
    const entry = last?.state===row.state ? object.transitions.find(t=>
      t.key===last.transition && t.from===previous && t.to===row.state) : undefined
    const columns = view?.columns ?? object.fields
    const values = view ? Object.fromEntries(columns.filter(f=>Object.hasOwn(row.record.values,f.key))
      .map(f=>[f.key,row.record.values[f.key]])) : row.record.values
    targets.set(id,{version:row.version,object:object.key,state:row.state,entry,columns,values,
      labels:new Map(object.states.map(s=>[s.key,view?.captions?.states.get(s.key) ?? s.key]))})
  }
  return targets
}

function choiceMarkers(source:StudioView,context:RecordContext) {
  return source.columns.flatMap(field=>{
    if (field.fieldType.kind!=='choice') return []
    const value = context.instance.record.values[field.key]
    if (typeof value!=='string' || !field.fieldType.options.includes(value)) return []
    return [field.label+' · '+(source.captions?.options.get(field.key)?.get(value) ?? value)]
  })
}

// An observation time is a shortcut for choosing visible records, not a
// business key. Keep the exact spelling (Date.parse loses sub-ms precision).
export function memberOptions(data:Workspace, records:ReturnType<typeof studioRecords>, owner:StudioView,
    edge:Definition['edges'][number]) {
  if (!records.has(owner) || owner.version!==data.published || edge.from!==owner.object.key ||
      !Number.isSafeInteger(edge.maxTargets) || edge.maxTargets<2 || edge.maxTargets>64) return null
  const targets=data.versions.find(v=>v.revision===owner.version)?.definition.views.filter(v=>v.object===edge.to)
  const view=targets?.length===1 ? [...records.keys()].find(v=>v.key===targets[0].key && v.version===owner.version) : undefined
  const clock=view?.latest?.at
  if (!view || !clock) return null
  const byTime=new Map<string,string[]>()
  const history=view.latest?.history
  const category=view.columns.find(f=>f.fieldType.kind==='choice')
  const rows=[...records.get(view)!].flatMap(([id,{instance,title,paused}])=>{
    if (!id || paused) return []
    const raw=instance.record.values[clock.key]
    const at=typeof raw==='string' && instant(raw)!==null ? raw : undefined
    if (at) {
      const group=byTime.get(at) ?? []
      group.push(id)
      byTime.set(at,group)
    }
    const body=history && instance.record.values[history.body.key]
    const excerpt=typeof body==='string' ? body.trim().slice(0,160) : undefined
    const tag=[history?.category,category].flatMap(field=>{
      if (!field || field.fieldType.kind!=='choice') return []
      const value=instance.record.values[field.key]
      return typeof value==='string' && field.fieldType.options.includes(value)
        ? [view.captions?.options.get(field.key)?.get(value) ?? value] : []
    })[0]
    return [{id,title,at,tag,excerpt,state:view.captions?.states.get(instance.state) ?? instance.state}]
  })
  // Never offer a smaller group as though a missing member did not exist.
  const complete=rows.every(r=>r.at) && rows.length===view.rows.filter(r=>!r.origin).length &&
    rows.length===data.instances.filter(i=>i.record.object===edge.to && i.version===view.version).length
  const groups=complete ? Array.from(byTime,([at,ids])=>({at,ids})).sort((a,b)=>instant(b.at)!-instant(a.at)!) : []
  return {clock:clock.label,object:view.object.label,rows,groups}
}

export function addMembers(selected:Set<string>, ids:string[], limit:number) {
  if (new Set(ids).size!==ids.length) return null
  const next=new Set([...selected,...ids])
  return next.size<=limit ? next : null
}

function memberKey(source:StudioView,id:string,edge:string,ids:string[]|null) {
  return JSON.stringify([source.key,id,edge,ids?.slice().sort()])
}

// A self-reference supplies the other set, never its date or a claim of
// completeness. Resolve only a single explicit hop on the very same edge.
function comparisonPeer(records:ReturnType<typeof studioRecords>, owner:StudioView, source:RecordContext,
    edge:string, target:StudioView, ids:string[]) {
  const refs=owner.columns.filter(f=>f.fieldType.kind==='reference' && f.fieldType.object===owner.object.key)
  const match=target.latest?.by.key
  if (refs.length!==1 || !match) return
  const {key,label}=refs[0]
  const other=source.instance.record.values[key]
  if (typeof other!=='string' || !other || other===source.instance.id ||
      !source.outgoing.some(link=>link.view===owner && link.id===other)) return
  const peer=records.get(owner)?.get(other)
  const members=peer?.members.find(m=>m.edge===edge && m.multiple && m.to===target.object.key)?.ids
  if (!peer || peer.paused || !members?.length || members.includes(other)) return
  // An unknown edge or a rejected group may have silently shortened either side.
  if ([source,peer].some(row=>row.members.reduce((n,m)=>n+(m.ids?.length ?? 0),0)!==row.instance.record.links.length)) return
  for (const group of [ids,members]) {
    const seen=new Set<string>()
    for (const id of group) {
      const row=records.get(target)?.get(id)
      const value=row?.instance.record.values[match]
      if (!id || !row || row.paused || typeof value!=='string' || !value.trim() || seen.has(value)) return
      seen.add(value)
    }
  }
  return {key:memberKey(owner,other,edge,members),label,match}
}

// Show one level of current, projected membership. A partial join must never
// make a smaller set look like the entire reference on a delivered document.
export function referenceGroups(data:Workspace, records:ReturnType<typeof studioRecords>, owner:StudioView,id:string) {
  const source=records.get(owner)?.get(id)
  if (!source || owner.version!==data.published || source.paused) return []
  const version=data.versions.find(v=>v.revision===owner.version)
  return source.members.filter(m=>m.multiple).map(({via,to,ids,edge})=>{
    const targets=version?.definition.views.filter(v=>v.object===to)
    const view=targets?.length===1 ? [...records.keys()].find(v=>v.key===targets[0].key && v.version===owner.version) : undefined
    const clock=view?.latest?.at
    const rows=ids?.flatMap(member=>{
      if (!view || !member || member===id) return []
      const record=records.get(view)?.get(member)
      if (!record || record.paused) return []
      const {state}=record.instance
      const value=clock && record.instance.record.values[clock.key]
      const at=typeof value==='string' && instant(value)!==null ? value : undefined
      return [{id:member,title:record.title,at,state:view.captions?.states.get(state) ?? state}]
    })
    const available=rows?.length && rows.length===ids?.length ? rows : null
    const peer=available && ids && view && version && version.source!=='rollback'
      ? comparisonPeer(records,owner,source,edge,view,ids) : undefined
    return {key:memberKey(owner,id,edge,available && ids),via,view,clock:clock?.label,peer,
      markers:choiceMarkers(owner,source),rows:available}
  })
}

// Use the complete declared relationship. Navigation links may omit a target
// when its view is missing or ambiguous, and therefore cannot prove membership.
export function linkedLists(records: ReturnType<typeof studioRecords>, target: StudioView) {
  const available = records.get(target)
  if (!available) return []
  return [...records].flatMap(([source,rows])=>[...rows].flatMap(([id,context])=>
    context.members.flatMap(({edge,via,to,ids,multiple})=>{
      if (!multiple || !id || to!==target.object.key || source.version!==target.version) return []
      const state = context.instance.state
      const members = !context.paused && ids?.every(member=>member && member!==id && available.get(member)?.paused===false) ? ids : null
      const markers = choiceMarkers(source,context)
      return [{key:memberKey(source,id,edge,members),via,id,view:source.key,title:context.title,markers,
        state:source.captions?.states.get(state) ?? state,ids:members}]
    })))
}

export function sameHandoff(current:{spec:Handoff;workflow?:number}, version:number, previous:{spec:Handoff}[]) {
  const matches=previous.filter(p=>p.spec.workflow===current.spec.workflow)
  return current.workflow===version && matches.length===1 && !changedPaths(current.spec,matches[0].spec).length
}

// A current link may accompany an older output only when every completed
// migration preserved this verified record. Never substitute it for the original.
export function unchangedRecord(data: Workspace, current: Instance | undefined, publication: number): boolean {
  if (!current || current.version!==data.published || data.templates.paused.includes(current.id)) return false
  let version = current.version
  let end = data.revision
  while (publication<version) {
    const jobs = data.templates.jobs.filter(j=>j.publication===version)
    const versions = data.versions.filter(v=>v.revision===version)
    const job = jobs[0]
    if (jobs.length!==1 || versions.length!==1 || versions[0].source!=='upgrade' ||
        versions[0].draft!==job.id || versions[0].parent!==job.id || job.phase!=='finished' ||
        !job.closed || !(job.plan.local<job.id && job.id<version && version<job.closed && job.closed<=end)) return false
    const choices = job.plan.choices.filter(c=>c.id===current.id)
    const rows = job.before.filter(r=>r.id===current.id)
    const old = rows[0]
    if (choices.length!==1 || choices[0].disposition!=='map' || choices[0].state!==current.state ||
        rows.length!==1 || old.version!==job.plan.local || old.state!==current.state ||
        changedPaths(old.record,current.record).length || changedPaths(old.history,current.history).length) return false
    version = old.version
    end = job.id-1
  }
  return version===publication
}

export function recordAddress(hash:string) {
  const match=/^#record-([1-9][0-9]{0,15})-([a-f0-9]{24})$/.exec(hash)
  const version=Number(match?.[1])
  return match && Number.isSafeInteger(version) ? {version,id:match[2]} : null
}

// Offer an explicit link to today's projection. Never render today's row
// under a historical address or expose a field outside the original view.
export function migratedRecord(data:Workspace, records:ReturnType<typeof studioRecords>, view:StudioView, hash:string) {
  const from=recordAddress(hash)
  if (!from || from.version>=view.version || view.version!==data.published) return null
  const current=records.get(view)?.get(from.id)?.instance
  if (!current || !unchangedRecord(data,current,from.version)) return null
  const versions=data.versions.filter(v=>v.revision===from.version)
  if (versions.length!==1 || !versions[0].draft) return null
  const source=versions[0].definition.views.filter(v=>v.key===view.key)
  if (source.length!==1 || source[0].object!==view.object.key ||
      changedPaths(source[0].columns,view.columns.map(f=>f.key)).length) return null
  return from
}

// Read a migrated source only from its own completed checkpoint. The current
// instance can establish uniqueness, but cannot supply the old column values.
function historicalInputs(data: Workspace, publication: number) {
  const live = uniqueBy(data.instances,r=>r.id)
  const versions = uniqueBy(data.versions,v=>String(v.revision))
  const rows = data.instances.filter(r=>r.version===publication)
  for (const job of data.templates?.jobs ?? []) {
    if (job.phase!=='finished' || job.plan.local!==publication || !job.publication || !job.closed ||
        !(publication<job.id && job.id<job.publication && job.publication<job.closed && job.closed<=data.revision)) continue
    const published = versions.get(String(job.publication))
    if (published?.source!=='upgrade' || published.draft!==job.id || published.parent!==job.id) continue
    const choices = uniqueBy(job.plan.choices,c=>c.id)
    for (const old of job.before) {
      const now = live.get(old.id)
      if (old.version===publication && choices.get(old.id)?.disposition==='map' &&
          now && now.version>=job.publication && now.record.object===old.record.object) rows.push(old)
    }
  }
  return uniqueBy(rows,r=>r.id)
}

// Only for the signed-in administrator's history and output reader. Keep the
// current forms and actions on studioViews.
export function deliveryViews(data: Workspace, subject: string, current: StudioView[]): StudioView[] {
  const revisions = new Set(data.workflows.runs.flatMap(run=>run.author===subject && approvedWork(run)
    ? [run.work!.request.version] : []))
  const published = data.versions.find(v=>v.revision===data.published)
  if (!published?.draft || ![...revisions].some(r=>r<published.revision)) return current
  const counts = new Map<string,number>()
  for (const id of [...data.instances.map(i=>i.id),...data.workflows.runs.map(r=>r.work?.artifact?.id)]) {
    if (id) counts.set(id,(counts.get(id) ?? 0)+1)
  }
  const history = data.versions.flatMap(old=>{
    if (!old.draft || old.revision>=published.revision || !revisions.has(old.revision) ||
        data.versions.filter(v=>v.revision===old.revision).length!==1) return []
    const definitions = old.definition.views.flatMap(v=>{
      const matches = current.filter(c=>c.version===published.revision && c.key===v.key && c.object.key===v.object)
      const model = old.definition.objects.find(o=>o.key===v.object)
      if (!model || matches.length!==1) return []
      const columns = v.columns.filter(key=>{
        const original = model.fields.find(f=>f.key===key)
        const live = matches[0].columns.find(f=>f.key===key)
        return original && live && !changedPaths(original.fieldType,live.fieldType).length
      })
      return columns.length ? [{...v,columns,openUi:null}] : []
    })
    const sources = historicalInputs(data,old.revision)
    const original = [...sources.values()].filter((i): i is Instance=>!!i && counts.get(i.id)===1)
    const views = definitions.map(v=>({
      key:v.key, counts:{},
      rows:original.filter(i=>i.record.object===v.object)
        .map(i=>({id:i.id,state:i.state,values:Object.fromEntries(v.columns.filter(k=>Object.hasOwn(i.record.values,k))
          .map(k=>[k,i.record.values[k]]))})),
    }))
    const version = {...old,definition:{...old.definition,views:definitions}}
    return studioViews({...data,versions:[version],published:old.revision,views},subject).map(view=>({
      ...view,object:{...view.object,fields:view.columns},rows:view.rows.filter(r=>counts.get(r.id)===1)
        .map(r=>{
          if (r.origin) return r
          const history = sources.get(r.id)?.history
          return {...r,historyRevision:history ? (history.at(-1)?.revision ?? 0) : undefined}
        }),
      // Retain the original handoff constraints for source checks, never enable submission.
      actions:view.actions.map(a=>({...a,workflow:undefined})),
    }))
  })
  return current.concat(history)
}

// A request identifies the intended input. Only the approved output identifies
// which fields the author actually cited. They may be a subset in any order.
export function citesInput(request: WorkRequest, source: {id:string;version:number;fields:string[]}) {
  return !!request.source && source?.id===request.source && source.version===request.version &&
    Array.isArray(source.fields) && source.fields.length>0 && new Set(source.fields).size===source.fields.length &&
    source.fields.every(key=>request.fields.includes(key))
}

export function approvedWork(run: FlowRun) {
  const work = run.work, a = work?.artifact
  if (work && a && run.result===true && work.request.workflow===run.version &&
      a.id && a.holder && a.reviewer && a.holder!==a.reviewer && a.approval && a.run &&
      Number.isSafeInteger(a.fence) && a.fence>0 && citesInput(work.request,a.source)) return a
}

export type ListRow = { id: string; state: string; values: Record<string, unknown> }
type RecordList = { scope: string; rows: Map<string, ListRow> }

// Project before taking a copy. A visible label, row position or total is never an identity.
export function recordList(view: StudioView, owner: string, match: string, selected?: Set<string>): RecordList | null {
  if (!owner || !view.columns.length || (match && !view.columns.some(f => f.key === match && f.fieldType.kind === 'text'))) return null
  const rows = new Map<string, ListRow>()
  const ids = new Set<string>()
  for (const row of view.rows) {
    if (!row.id || ids.has(row.id)) return null
    ids.add(row.id)
    if (row.origin || (selected && !selected.has(row.id))) continue
    const source = row.values
    if (!source) return null
    const values = Object.fromEntries(view.columns.filter(f => Object.hasOwn(source,f.key)).map(f => [f.key,source[f.key]]))
    const key = match ? values[match] : row.id
    if (typeof key !== 'string' || !key.trim() || rows.has(key)) return null
    rows.set(key,{id:row.id, state:row.state, values})
  }
  if (selected && rows.size !== selected.size) return null
  return {scope:JSON.stringify([owner,view.version,view.key,view.object.key,view.columns.map(f => f.key),match]),rows}
}

// The key, but not a pending command body, survives a reload. Resolve the
// original action from the owner's scoped receipt and the published ledger.
function createdList(data:Workspace,receipt:Receipt) {
  const {revision,version,instance}=receipt
  if (!instance || version!==data.published ||
      !Number.isSafeInteger(data.revision) || !Number.isSafeInteger(revision) ||
      revision<=version || revision>data.revision || data.templates.paused.includes(instance) ||
      data.workflows.runs.some(r=>r.id===instance || r.work?.artifact?.id===instance)) return null
  const instances=data.instances.filter(i=>i.id===instance)
  if (instances.length!==1 || instances[0].version!==version) return null
  const parent=instances[0]
  const publication=data.versions.find(v=>v.revision===version)
  const jobs=data.templates.jobs.filter(j=>j.publication===version)
  if (!publication || publication.source==='rollback' || jobs.length!==(publication.source==='upgrade'?1:0)) return null
  const job=jobs[0]
  if (job && (job.phase!=='finished' || !job.closed || !Number.isSafeInteger(job.closed) ||
      !(version<job.closed && job.closed<revision) || job.id!==publication.draft || job.id!==publication.parent ||
      !Array.isArray(job.before) || job.before.some(i=>i.id===instance))) return null
  const model=publication.definition.objects.find(o=>o.key===parent.record.object)
  if (!model || !Array.isArray(parent.history) || !parent.record.links.some(link=>
    publication.definition.edges.some(e=>e.from===model.key && e.key===link.edge && e.maxTargets>1))) return null
  const seen=new Set([revision])
  let state=model.initial,last=revision
  for (const step of parent.history) {
    if (!Number.isSafeInteger(step.revision) || step.revision<=last || step.revision>data.revision ||
        !model.transitions.some(t=>t.from===state && t.key===step.transition && t.to===step.state)) return null
    last=step.revision
    seen.add(last)
    state=step.state
  }
  return state===parent.state ? {parent,seen,job} : null
}

export function isListCreation(data:Workspace,receipt:Receipt) {
  return !!createdList(data,receipt)
}

// Within a publication Create fixes the values and links. Advance appends
// a step without changing them. Do not carry a baseline across a migration.
export function listAtReceipt(data:Workspace, records:ReturnType<typeof studioRecords>, view:StudioView,
    owner:string, match:string, key:string, receipt:Receipt):RecordList|null {
  const {revision,version,instance}=receipt
  const creation=createdList(data,receipt)
  if (!creation || view.version!==version || !instance) return null
  const {parent,seen,job}=creation
  const group=linkedLists(records,view).find(g=>g.key===key && g.id===instance)
  if (!group?.ids?.length) return null
  const source=[...records.keys()].find(v=>v.key===group.view)
  if (!source || records.get(source)?.get(instance)?.instance!==parent) return null
  const list=recordList(view,owner,match,new Set(group.ids))
  if (!list) return null
  for (const row of list.rows.values()) {
    const member=records.get(view)?.get(row.id)?.instance
    if (!member || !Array.isArray(member.history)) return null
    let state=view.object.initial, last=version, history=member.history
    const prior=job?.before.filter(i=>i.id===row.id)
    if (prior?.length) {
      if (prior.length!==1 || !Array.isArray(prior[0].history) || !Array.isArray(job.plan?.choices)) return null
      const mapped=job.plan.choices.filter(c=>c.id===row.id)
      if (mapped.length!==1 || mapped[0].disposition!=='map' || !mapped[0].state) return null
      const initial=prior[0].history
      if (changedPaths(initial,history.slice(0,initial.length)).length) return null
      history=history.slice(initial.length)
      state=mapped[0].state
      last=job.closed!
    }
    if (!view.object.states.some(s=>s.key===state)) return null
    let saved=state
    for (const step of history) {
      if (!Number.isSafeInteger(step.revision) || step.revision<=last || step.revision>data.revision ||
          seen.has(step.revision)) return null
      const edges=view.object.transitions.filter(t=>t.key===step.transition)
      if (edges.length!==1 || edges[0].from!==state || edges[0].to!==step.state) return null
      seen.add(step.revision)
      last=step.revision
      state=step.state
      if (last<revision) saved=state
    }
    if (state!==row.state) return null
    row.state=saved
  }
  return list
}

// After checking the comparison's scope, locate a snapshot by immutable ID
// across the whole view. Its business key may now belong to a different row.
export function comparedSource(snapshot:ListRow, inventory:RecordList|null) {
  const live=inventory?.rows.get(snapshot.id)
  return !!live && live.id===snapshot.id && live.state===snapshot.state && !changedPaths(snapshot.values,live.values).length
}

export function compareLists(first: RecordList, second: RecordList) {
  if (first.scope !== second.scope) return null
  const beforeIds = new Set([...first.rows.values()].map(row => row.id))
  const afterKeysById = new Map([...second.rows].map(([key, row]) => [row.id, key]))
  const remaining = new Map(second.rows)
  function difference(key: string, before?: ListRow, after?: ListRow) {
    const kind = !before ? 'added' : !after ? 'removed' :
      before.id !== after.id || before.state !== after.state || changedPaths(before.values,after.values).length ? 'changed' : 'same'
    return {key, before, after, kind} as const
  }
  const changes = []
  for (const [key, before] of first.rows) {
    // Keep a surviving record paired by ID. A matching value may have moved
    // to a different row, and can only pair a removal with an addition.
    const sameId = afterKeysById.get(before.id)
    const match = second.rows.get(key)
    const afterKey = sameId ?? (match && !beforeIds.has(match.id) ? key : undefined)
    const after = afterKey === undefined ? undefined : remaining.get(afterKey)
    if (afterKey !== undefined) remaining.delete(afterKey)
    changes.push(difference(afterKey ?? key,before,after))
  }
  return changes.concat([...remaining].map(([key, after]) => difference(key,undefined,after)))
}

// Count pairs only. A change in presence is a difference, but absence on
// either side cannot establish that the two readings were equal.
export function changedColumns(view:StudioView, changes:NonNullable<ReturnType<typeof compareLists>>) {
  const columns=view.columns.map(({key,label})=>({key,label,changed:0,missing:0}))
  let pairs=0,replaced=0,states=0
  for (const {before,after} of changes) {
    if (!before || !after) continue
    pairs++
    if (before.id!==after.id) replaced++
    if (before.state!==after.state) states++
    for (const column of columns) {
      const {key}=column
      const a=Object.hasOwn(before.values,key) ? before.values[key] : undefined
      const b=Object.hasOwn(after.values,key) ? after.values[key] : undefined
      if (a==null || b==null) column.missing++
      if (changedPaths(a,b).length) column.changed++
    }
  }
  return {pairs,replaced,states,columns}
}

export function studioRequest(view: StudioView, id: string, label: string, key: string): Change | undefined {
  const action = view.actions.find(a => a.spec.label === label)
  const rows = view.rows.filter(r => r.id === id)
  if (!action?.workflow || rows.length!==1 || !key.trim()) return
  const row = rows[0]
  if (row.origin && approvedWork(row.origin)?.id!==id) return
  const a = action.spec
  if ((a.fromWorkflow ?? undefined) !== row.origin?.flow ||
      !a.fields.every(k => view.columns.some(f => f.key === k) &&
        (row.values === undefined || Object.hasOwn(row.values, k)))) return
  return { kind: 'requestWork', request: {
    workflow: action.workflow, version: view.version, source: row.id, view: view.key,
    fields: a.fields, output: a.output, skill: a.skill, skillVersion: a.skillVersion, key,
  } }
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

export function foundingTerms(f: FormData, creator: string): Charter {
  const read = (key: string) => String(f.get(key) ?? '').trim()
  const holdings = read('people').split(/\r?\n/).map(row => {
    const [subject, units, group, ...extra] = row.trim().split(/\s+/)
    if (extra.length || !group || !/^[1-9]\d*$/.test(units) || !Number.isSafeInteger(Number(units))) throw Error()
    return { subject, class: group, units: Number(units) }
  })
  const seats = holdings.map(h => h.subject)
  if (seats[0] !== creator || new Set(seats).size !== seats.length) throw Error()
  const assembly = read('assembly')
  const procedure = { weighted: f.has('weighted'), numerator: Number(read('numerator')),
    denominator: Number(read('denominator')), quorum: Number(read('quorum')), noticeSeconds: 0,
    countWindowSeconds: Number(read('window')), written: true, proxy: false, vetoClass: null }
  return {
    purpose: '', scope: '', jurisdiction: '', legalBasis: '', reviewer: read('reviewer'), holdings,
    assemblies: [{ key: assembly, convener: creator, seats, procedure }],
    articles: [
      { key: '', text: '', source: '', owner: '', level: 'statute', action: '', limit: 'prohibited', assembly: null },
      { key: 'amend', text: '', source: '', owner: creator, level: 'charter', action: 'amend', limit: 'reserved', assembly },
    ],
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
  action:string;obligation:string;lowImpact:boolean;reversible:boolean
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
type StateRecord={revision:number;motion:number;actor:string;edition:number;at:number;directive:string}
type Inventory={category:string;retain:boolean;key:string;owner:string;since:number;due:number;source:string;filing:string;amount:number;reviewed:number|null;reviewer:string|null;evidence:string|null;retained:boolean}
type LifecycleView=AnnualView&{roles:string[];mode:string;resumed:number;history:StateRecord[];inventory:Inventory[];blockers:{reason:string}[]}
export type LifecycleCommand={year:number;expectedRevision:number;edition:number;action:
 |{kind:'decide';directive:'pause'|'resume'|'windDown'|'archive';motion:number}
 |{kind:'file';key:string;category:string;retain:boolean;owner:string;amount:number;since:number;due:number;source:string}
 |{kind:'verify';key:string;evidence:string;retained:boolean}}
export function lifecycleInput(f:FormData):LifecycleCommand['action']{
 const v=(k:string)=>String(f.get(k)??'').trim()
 const sec=(k:string)=>Math.floor(Date.parse(v(k))/1000)
 const kind=v('kind'),key=v('key')
 if(kind==='file')return {kind,key,category:v('category'),retain:v('retain')==='yes',owner:v('owner'),amount:Number(v('amount')),since:sec('since'),due:sec('due'),source:v('source')}
 if(kind==='verify')return {kind,key,evidence:v('evidence'),retained:v('retained')==='yes'}
 const directive=v('directive')
 if(kind!=='decide'||(directive!=='pause'&&directive!=='resume'&&directive!=='windDown'&&directive!=='archive'))throw new Error('invalid_schema')
 return {kind,motion:Number(v('motion')),directive}
}
export function lifecycleMotion(year:number,revision:number,f:FormData){
 if(f.get('kind')!=='decide'||!f.get('directive'))return ''
 const a=lifecycleInput(f)
 if(a.kind!=='decide')return ''
 return [year,revision,a.directive.charAt(0).toUpperCase()+a.directive.slice(1)].join(' ')
}
