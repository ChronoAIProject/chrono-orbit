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
type MarketStamp = { revision: number; actor: string; at: number }
type Purpose = 'marketing' | 'service'
type Stage = 'nurture' | 'qualified' | 'handoff' | 'lost'
type Assignment = { owner: string; due: number; evidence: string }
type Channel = { purpose: Purpose; channel: string }
export type MarketAction =
  | ({ kind: 'capture'; customer: string; instance: string; segment: string; campaign: string | null } & Assignment)
  | ({ kind: 'separate'; customer: string; target: string; instance: string } & Assignment)
  | ({ kind: 'advance'; customer: string; stage: Stage } & Assignment)
  | ({ kind: 'consent'; customer: string; evidence: string; until: number | null } & Channel)
  | ({ kind: 'queue'; customer: string } & Channel)
  | { kind: 'simulate'; customer: string; queued: number }
  | { kind: 'measure'; from: number; until: number }

export type MarketBook = {
  customers: {
    key: string
    sources: (Assignment & { stamp: MarketStamp; instance: string; version: number; customer: string; segment: string; campaign: string | null })[]
    steps: (Assignment & { stamp: MarketStamp; stage: Stage })[]
    permissions: (Channel & { stamp: MarketStamp; evidence: string; until: number | null })[]
    messages: (Channel & { stamp: MarketStamp; permission: number; status: 'queued' | 'suppressed' | 'simulated'; decision: MarketStamp | null })[]
  }[]
  corrections: { stamp: MarketStamp; customer: string; target: string; instance: string; evidence: string }[]
  reports: { stamp: MarketStamp; from: number; until: number; cohort: string[]; converted: number; conversionBps: number | null
    credits: { customer: string; qualification: number; campaign: string | null; basisPoints: number }[] }[]
}

export function marketAction(form: FormData): MarketAction {
  const field = (name: string) => String(form.get(name) ?? '').trim()
  const time = (name: string) => {
    const seconds = Date.parse(field(name) + 'Z') / 1000
    if (!Number.isSafeInteger(seconds) || seconds < 0) throw new BlueprintError('market_conflict', 422)
    return seconds
  }
  const kind = field('kind')
  const customer = field('customer')
  const instance = field('instance')
  const evidence = field('evidence')
  const assignment = () => ({ owner: field('owner'), due: time('due'), evidence })
  if (kind === 'measure') return { kind, from: time('from'), until: time('until') }
  if (kind === 'capture') return { kind, customer, instance, ...assignment(), segment: field('segment'), campaign: field('campaign') || null }
  if (kind === 'separate') return { kind, customer, instance, ...assignment(), target: field('target') }
  const stage = field('stage')
  if (kind === 'advance' && (stage === 'qualified' || stage === 'handoff' || stage === 'lost' || stage === 'nurture'))
    return { kind, customer, stage, ...assignment() }
  const purpose = field('purpose')
  if (purpose === 'service' || purpose === 'marketing') {
    const channel = field('channel')
    if (kind === 'queue') return { kind, customer, purpose, channel }
    if (kind === 'consent' || kind === 'withdraw')
      return { kind: 'consent', customer, purpose, channel, evidence, until: kind === 'withdraw' ? null : time('until') }
  }
  throw new BlueprintError('market_conflict', 422)
}

type ProductRate = {
  sku: string; unit: string; price: number; floor: number; taxBps: number; discountLimitBps: number
}
type Prices = { gross: number; discount: number; net: number; tax: number; total: number }
type RateCard = { revision: number; actor: string; currency: string; source: string; rates: ProductRate[] }
type QuoteLine = {
  sku: string; mode: 'once' | 'recurring' | 'metered'; quantity: number; periods: number; discountBps: number
}
type Milestone = { milestone: string; item: string; standard: string; prerequisite: string | null; due: number }
type DeliveryBook = {
  bookings: {
    order: number; revision: number; owner: string; at: number; item: string; run: string | null
    resource: string; calendar: string; start: number; end: number
    inspection: { inspector: string; at: number; evidence: string; ticket: string; digest: string; accept: string; reject: string } | null
    response: { accepted: boolean; actor: string; at: number; proof: Signer; minor: number; eligibleTotal: number } | null
  }[]
  handovers: { order: number; actor: string; serviceOwner: string; documentation: string; eligibleTotal: number; at: number }[]
}
type DeliveryStep =
  | { kind:'reserve'; item:string; resource:string; calendar:string; start:number; end:number }
  | { kind:'start'; item:string; workflow:number }
  | { kind:'inspect'; item:string; evidence:string }
  | { kind:'respond'; item:string; accepted:boolean; signature:string }
  | { kind:'handover'; serviceOwner:string; documentation:string }
type CycleTerms = { start:number; trialDays:number; graceDays:number; autoRenew:boolean; meterSku:string|null; retentionDays:number }
type ServiceStep =
  | { kind:'usage'; event:string; occurred:number; units:number; evidence:string }
  | { kind:'seal' }
  | { kind:'dispute'|'resolve'|'cancel'; evidence:string }
  | { kind:'archive'; export:string; retention:string }
type ServiceStatus = {
  order:number; periods:{sku:string; from:number; until:number; daily:number; amount:number}[]
  status:string; currentSku:string|null; trialEnd:number; graceEnd:number; end:number; retentionEnd:number
  base:number; meterRate:number|null; unbilled:number; sealed:number[]; canceled:boolean
  disputed:boolean; archived:boolean; renewalConsent:boolean; obligation:string; paid:boolean; refunded:boolean
}
type QuoteTerms = {
  subscription?: CycleTerms
  deliverables?: Milestone[]
  agreement: string; replaces: number | null; kind: 'initial' | 'amend' | 'pause' | 'terminate' | 'renew'
  catalog: number; policy: number; customer: string; sellerSigner: string; buyerSigner: string
  scope: string; obligation: string; capacity: string; delivery: number; expires: number; lines: QuoteLine[]
}
type Signer = { subject: string; publicKey: string; signature: string; start: number; until: number }
type QuoteRecord = {
  revision: number; actor: string; at: number; terms: QuoteTerms; currency: string; amounts: Prices[]; total: number
  elevated: boolean; basis: number | null; run: string; payload: string
}
type SalesBook = {
  catalogs: RateCard[]; quotes: QuoteRecord[]; work: Record<string,number>
  orders: { revision: number; quote: number; actor: string; at: number; seller: Signer; buyer: Signer
    affectedTickets: string[]; affectedRuns: string[] }[]
}
export type SalesAction =
  | ({ kind: 'publish' } & Pick<RateCard,'source'|'currency'|'rates'>)
  | { kind: 'propose'; terms: QuoteTerms }
  | { kind: 'execute'; quote: number; seller: string; buyer: string }
  | { kind: 'assign'; order: number; workflow: number }
  | { kind: 'deliver'; order: number; step: DeliveryStep }
  | { kind: 'subscription'; order: number; step: ServiceStep }

export function salesAction(form: FormData): SalesAction {
  const fail = (): never => { throw new BlueprintError('offer_conflict', 422) }
  const read = (key: string, i=0) => String(form.getAll(key)[i] ?? '').trim() || fail()
  function integer(key: string, i=0) {
    const raw = read(key,i)
    if(!/^\d+$/.test(raw) || !Number.isSafeInteger(Number(raw))) fail()
    return Number(raw)
  }
  function instant(key: string, i=0) {
    const at = Date.parse(read(key,i)+'Z')/1000
    if(!Number.isSafeInteger(at) || at < 0) fail()
    return at
  }
  const kind = read('kind')
  if(kind==='execute') return {kind, quote:integer('quote'), seller:read('seller'), buyer:read('buyer')}
  if(kind==='subscription') {
    const order=integer('order'), step=read('step')
    if(step==='usage') return {kind,order,step:{kind:step,event:read('event'),occurred:instant('occurred'),units:integer('units'),evidence:read('evidence')}}
    if(step==='seal') return {kind,order,step:{kind:step}}
    if(step==='cancel'||step==='dispute'||step==='resolve') return {kind,order,step:{kind:step,evidence:read('evidence')}}
    if(step==='archive') return {kind,order,step:{kind:step,export:read('export'),retention:read('retention')}}
    return fail()
  }
  if(kind==='deliver') {
    const order=integer('order')
    const step=read('step')
    if(step==='handover') return {kind,order,step:{kind:step,serviceOwner:read('serviceOwner'),documentation:read('documentation')}}
    const item=read('item')
    if(step==='reserve') {
      const start=instant('start'), end=instant('end')
      if(start>=end) return fail()
      return {kind,order,step:{kind:step,item,resource:read('resource'),calendar:read('calendar'),start,end}}
    }
    if(step==='start') return {kind,order,step:{kind:step,item,workflow:integer('workflow')}}
    if(step==='inspect') return {kind,order,step:{kind:step,item,evidence:read('evidence')}}
    if(step==='respond') {
      const choice=read('choice')
      if(choice!=='accept' && choice!=='reject') return fail()
      return {kind,order,step:{kind:step,item,accepted:choice==='accept',signature:read('signature')}}
    }
    return fail()
  }
  if(kind==='assign') return {kind, order:integer('order'), workflow:integer('workflow')}
  const rows = form.getAll('sku')
  if(kind==='publish') return {kind, source:read('source'), currency:read('currency'), rates:rows.map((_,i)=>({
    sku:read('sku',i), unit:read('unit',i), price:integer('price',i), floor:integer('floor',i),
    taxBps:integer('taxBps',i), discountLimitBps:integer('discountLimitBps',i),
  }))}
  if(kind!=='propose') return fail()
  const type = read('type')
  if(type!=='initial' && type!=='amend' && type!=='pause' && type!=='renew' && type!=='terminate') return fail()
  if(form.has('subscription') && form.has('milestones')) return fail()
  const lines = rows.map((_,i): QuoteLine=>{
    const mode=read('mode',i)
    if(mode!=='metered' && mode!=='once' && mode!=='recurring') return fail()
    return {sku:read('sku',i), mode, quantity:integer('quantity',i), periods:integer('periods',i), discountBps:integer('discountBps',i)}
  })
  return {kind,terms:{
    kind:type, agreement:read('agreement'), replaces:form.get('replaces') ? integer('replaces') : null,
    catalog:integer('catalog'), policy:integer('policy'), customer:read('customer'), sellerSigner:read('sellerSigner'),
    buyerSigner:read('buyerSigner'), scope:read('scope'), obligation:read('obligation'), capacity:read('capacity'),
    delivery:instant('delivery'), expires:instant('expires'), lines,
    ...(form.has('subscription') ? {subscription:{
      start:instant('cycleStart'), trialDays:integer('trialDays'), graceDays:integer('graceDays'),
      autoRenew:form.has('autoRenew'), meterSku:String(form.get('meterSku') ?? '').trim() || null, retentionDays:integer('retentionDays'),
    }} : {}),
    ...(form.has('milestones') ? { deliverables: rows.map((_,i)=>({
      milestone:read('milestone',i), item:read('item',i), standard:read('standard',i),
      prerequisite:String(form.getAll('prerequisite')[i] ?? '').trim() || null, due:instant('due',i),
    })) } : {}),
  }}
}

type Contact = {channel:string; reference:string; text:string}
type DutyCalendar = {open:number; close:number; first:number; solve:number; holidays:string[]; duty:string[]}
type SupportRound = {
  revision:number; opened:number; firstDue:number; solveDue:number; first:number|null; waiting:number|null
  contacts:{revision:number; contact:Contact; at:number; actor:string; reply:boolean; wait:boolean}[]
  runs:string[]; remedies:{cause:string; payload:string; ticket:string; contactRevision:number}[]
  escalations:{first:boolean; at:number; due:number; owner:string}[]
  confirmation:{at:number}|null; proposal:string|null; related:number|null; claim:number|null
  lesson:{trial:string; owner:string; reviewer:string; assessment:number; ticket:string}|null
}
type SupportView = {
  cases:{order:number; incident:string; owner:string; priority:string; calendar:DutyCalendar; rounds:SupportRound[]}[]
  knowledge:string[]
  refunds:{payment:number; round:number; approved:boolean; confirmed:boolean; posted:boolean; reversed:boolean; synthetic:boolean; paid:boolean}[]
}
export type CustomerThread = {incident:string; resolved:boolean; messages:{channel:string; text:string; at:number; reply:boolean}[]}
type SupportAction =
  | {kind:'open'; priority:string; calendar:DutyCalendar; contact:Contact}
  | {kind:'receive'|'reopen'; contact:Contact}
  | {kind:'reply'; contact:Contact; wait:boolean}
  | {kind:'investigate'; workflow:number}
  | {kind:'repair'; cause:string}
  | {kind:'confirm'; signature:string}
  | {kind:'refund'; payment:number}
  | {kind:'learn'; trial:string}

export function supportAction(form: FormData): SupportAction {
  const value = (key:string) => String(form.get(key) ?? '').trim()
  const list = (key:string) => value(key).split(/[\s,]+/).filter(Boolean)
  const minute = (key:string) => {
    const [h,m] = value(key).split(':').map(Number)
    if(!Number.isInteger(h) || !Number.isInteger(m) || h>23 || m>59 || h<0 || m<0) throw new BlueprintError('support_conflict',409)
    return h * 60 + m
  }
  const contact = { channel:value('channel'), reference:value('reference'), text:String(form.get('text') ?? '') }
  const kind = value('kind')
  switch(kind) {
    case 'open':
      return {kind, contact, priority:value('priority'), calendar:{
        open:minute('open'), close:value('close')==='00:00'?1440:minute('close'),
        first:Number(value('first')), solve:Number(value('solve')), holidays:list('holidays'), duty:list('duty'),
      }}
    case 'reply': return {kind,contact,wait:form.has('wait')}
    case 'receive': case 'reopen': return {kind,contact}
    case 'investigate': return {kind,workflow:Number(value('workflow'))}
    case 'repair': return {kind,cause:value('cause')}
    case 'confirm': return {kind,signature:value('signature')}
    case 'refund': return {kind,payment:Number(value('payment'))}
    case 'learn': return {kind,trial:value('trial')}
    default: throw new BlueprintError('support_conflict',409)
  }
}

type ReleaseMark = {revision:number; actor:string; at:number}
type HealthSample = {mark:ReleaseMark; order:number; event:string; requests:number; failures:number}
type BuildPlan = {
  baseline:{event:string;requests:number;failures:number}
  order:number; feedback:number; workflow:number; sku:string; hypothesis:string; risk:string
  candidate:string; cohort:number[]; minimum:number; maxErrorBps:number
}
export type AvailableBuild = {
  order:number; prior:number|null; renewed:boolean; sku:string|null; entitled:boolean; release:number|null; candidate:string|null
}
export type Rollout = {
  opened:ReleaseMark; plan:BuildPlan; run:string; dispatch:string
  phase:'proposed'|'canary'|'adopted'|'stopped'|'rolledBack'
  check:{mark:ReleaseMark; report:FlowRun['reports'][number]; test:string}|null
  observations:HealthSample[]; decision:ReleaseMark|null; reason:string|null
  incident:{fault:HealthSample; rollback:string|null; notices:{order:number; contact:number|null}[]
    recovery:HealthSample|null; seconds:number|null; review:ReleaseMark|null; correction:string|null}|null
}
type SoftwareStep =
  | {kind:'propose'; plan:BuildPlan}
  | {kind:'inspect'; release:number; test:string}
  | {kind:'observe'; release:number; order:number; event:string; requests:number; failures:number}
  | {kind:'decide'; release:number; adopt:boolean; reason:string}
  | {kind:'followUp'; release:number; order:number; contact:number}
  | {kind:'recover'; release:number; event:string; requests:number; failures:number}
  | {kind:'review'; release:number; correction:string}

export function softwareStep(form:FormData):SoftwareStep {
  const fail=():never=>{throw new BlueprintError('release_blocked',409)}
  const text=(key:string)=>String(form.get(key)??'').trim() || fail()
  const positive=(v:string,min=1)=>/^\d+$/.test(v) && Number.isSafeInteger(Number(v)) && Number(v)>=min ? Number(v) : fail()
  const number=(key:string,min=1)=>positive(text(key),min)
  const kind=text('kind')
  if(kind==='propose'){
    const order=number('order')
    const cohort=text('cohort').split(/[\s,]+/).map(x=>positive(x))
    const candidate=text('candidate')
    const minimum=number('minimum')
    const maxErrorBps=number('maxErrorBps',0)
    if(!cohort.includes(order)||new Set(cohort).size!==cohort.length||cohort.length>100||
      !/^[a-f0-9]{64}$/.test(candidate)||minimum>10000||maxErrorBps>=10000) return fail()
    const baseline={event:text('baseline'),requests:number('before'),failures:number('errors',0)}
    if(baseline.requests<minimum||baseline.failures>baseline.requests||baseline.requests>4294967295) return fail()
    return {kind,plan:{order,candidate,cohort,minimum,maxErrorBps,baseline,feedback:number('feedback'),workflow:number('workflow'),
      sku:text('sku'),hypothesis:text('hypothesis'),risk:text('risk')}}
  }
  const release=number('release')
  switch(kind){
    case 'inspect':return {kind,release,test:text('test')}
    case 'decide': {
      const choice=text('choice')
      if(choice!=='adopt' && choice!=='stop') return fail()
      return {kind,release,adopt:choice==='adopt',reason:text('reason')}
    }
    case 'observe': case 'recover': {
      const requests=number('requests')
      const failures=number('failures',0)
      if(failures>requests || requests>4294967295) return fail()
      const sample={release,event:text('event'),requests,failures}
      return kind==='observe'?{kind,order:number('order'),...sample}:{kind,...sample}
    }
    case 'followUp':return {kind,release,order:number('order'),contact:number('contact')}
    case 'review':return {kind,release,correction:text('correction')}
    default:return fail()
  }
}

export type Workspace = {
  software:{releases:Rollout[]; assignments:AvailableBuild[]; credits:{fault:number; order:number; voucher:number; amount:number; currency:string}[]}
  support: SupportView
  sales: SalesBook
  delivery: DeliveryBook
  subscriptions: ServiceStatus[] | null
  services: {order:number; revision:number; actor:string; at:number; step:ServiceStep; amount:number}[]
  market: MarketBook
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
  | { kind: 'editorial'; action: Record<string, unknown> }
  | { kind:'software'; step:SoftwareStep }
  | { kind: 'support'; order:number; incident:string; action:SupportAction }
  | { kind: 'sales'; action: SalesAction }
  | { kind: 'market'; action: MarketAction }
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
  async function readDesk(previous?:Pick<DeskSnapshot,'cursor'|'issuer'>) {
    if(previous && !/^[\w-]{43}$/.test(previous.cursor)) throw new BlueprintError('invalid_cursor',400)
    const data = await send<DeskSnapshot>('/desk'+(previous?'?after='+previous.cursor:''))
    if(!data.issuer || data.organizationId!==organization || data.subject!==subject || !['admin','member','viewer'].includes(data.role)
      || (previous && data.issuer!==previous.issuer)
      || (data.role!=='admin' && (data.admin || data.activities.length || data.revision!=null))
      || data.inbox.some(i=>i.review && (data.role!=='member' || i.review.responsible===subject || i.review.object!=='meeting-'+i.key))
      || (data.role==='viewer' && data.inbox.length)) throw new BlueprintError('account_changed',409)
    if(previous && (!data.cursor || data.cursor===previous.cursor)) throw new BlueprintError('desk_unconfirmed',503)
    return data
  }
  async function desk(previous?:Pick<DeskSnapshot,'cursor'|'issuer'>): Promise<DeskSnapshot> {
    const data = await readDesk(previous)
    if(!data.admin) return data
    async function scoped<T>(path:string) {
      const row = await send<T & Pick<DeskSnapshot,'issuer'|'subject'|'organizationId'>>(path,undefined,undefined,company)
      if(row.issuer!==data.issuer || row.subject!==subject || row.organizationId!==organization)
        throw new BlueprintError('account_changed',409)
      return row
    }
    try {
      if(data.panels.includes('organization')) {
        const {at,version,active} = await scoped<DeskChart>('/chart')
        if(!Number.isSafeInteger(at) || (version===null)!==(active===null)) throw new BlueprintError('chart_unconfirmed',503)
        data.chart = {at,version,active}
      }
      if(data.activities.length && data.panels.some(p=>p==='load'||p==='details'||p==='calendar')) {
        const {tickets} = await scoped<{tickets:DeskTicket[]}>('/dispatches')
        data.observations = deskObservations(data.activities,tickets)
      }
      return data
    } catch (error) {
      // A 404 can mean either a missing operation or a membership change. Never reuse the prior view.
      if(error instanceof BlueprintError && error.status===404) {
        const fresh=await readDesk()
        if(fresh.issuer!==data.issuer) throw new BlueprintError('account_changed',409)
        return fresh
      }
      throw error
    }
  }
  async function annual<T extends AnnualView>(path:string,year:number) {
    const view=await send<T>(path+'?year='+year)
    if(!view.issuer||view.organizationId!==organization||view.subject!==subject||view.year!==year)
      throw new BlueprintError('account_changed',409)
    return view
  }
  return {
    privacy:(year:number)=>annual<PrivacyView>('/privacy',year),
    commitPrivacy:(key:string,cmd:PrivacyCommand)=>send<Receipt>('/privacy',cmd,key),
    quality:(year:number)=>annual<QualityView>('/quality',year),
    commitQuality:(key:string,cmd:QualityCommand)=>send<Receipt>('/quality',cmd,key),
    incident:(year:number)=>annual<IncidentView>('/incident',year),
    commitIncident:(key:string,cmd:IncidentCommand)=>send<Receipt>('/incident',cmd,key),
    relationship:async(year:number,counterparty:string)=>{
      const query=new URLSearchParams({year:String(year),counterparty})
      const v=await send<Inheritance>('/lifecycle/relationship?'+query)
      if(!v.issuer||v.subject!==subject||v.organizationId!==organization||organization===counterparty||v.counterparty!==counterparty||v.terms?.peer!==counterparty||v.year!==year)
        throw new BlueprintError('account_changed',409)
      return v
    },
    lifecycle:(year:number)=>annual<LifecycleView>('/lifecycle',year),
    commitLifecycle:(key:string,cmd:LifecycleCommand)=>send<Receipt>('/lifecycle',cmd,key),
    consulting:(year:number)=>annual<ConsultingView>('/consulting',year),
    commitConsulting:(key:string,cmd:ConsultingCommand)=>send<Receipt>('/consulting',cmd,key),
    regulated:(year:number)=>annual<RegulatedView>('/regulated',year),
    commitRegulated:(key:string,cmd:RegulatedCommand)=>send<Receipt>('/regulated',cmd,key),
    integrity:(year:number)=>annual<IntegrityView>('/integrity',year),
    commitIntegrity:(key:string,cmd:IntegrityCommand)=>send<Receipt>('/integrity',cmd,key),
    improvement:(year:number)=>annual<ImprovementView>('/improvement',year),
    improve:(key:string,cmd:ImprovementCommand)=>send<Receipt>('/improvement',cmd,key),
    measure:(cmd:ImprovementCommand)=>send<Measure>('/improvement/preview',cmd),
    reporting:(year:number)=>annual<ReportView>('/reporting',year),
    publishReport:(key:string,cmd:ReportCommand)=>send<Receipt>('/reporting',cmd,key),
    previewReport:(cmd:ReportCommand)=>send<MonthlyReport>('/reporting/preview',cmd),
    consolidate:async(year:number,month:number,counterparty:string)=>{
      const query=new URLSearchParams({year:String(year),month:String(month),counterparty})
      const data=await send<GroupReport>('/reporting/consolidation?'+query)
      if(!data.issuer||data.subject!==subject||data.organizationId!==organization||data.counterparty!==counterparty||
         organization===counterparty||data.year!==year||data.month!==month)throw new BlueprintError('account_changed',409)
      return data
    },
    settlement:(year:number)=>annual<SettlementView>('/settlements',year),
    settle:(key:string,cmd:SettlementCommand)=>send<Receipt>('/settlements',cmd,key),
    accounting:(year:number)=>annual<AccountingView>('/accounting',year),
    journal:(key:string,cmd:JournalCommand)=>send<Receipt>('/accounting',cmd,key),
    strategy:(year:number)=>annual<StrategyView>('/strategy',year),
    previewStrategy:(cmd:PlanSubmission)=>send<PlanEvaluation>('/strategy/preview',cmd),
    freeze:(key:string,cmd:PlanSubmission)=>send<Receipt>('/strategy',cmd,key),
    load: () => send<Workspace>(''),
    editorial: async () => {
      const view = await send<EditorialView>('/editorial')
      if (!view.issuer || view.organizationId !== organization || view.subject !== subject)
        throw new BlueprintError('account_changed',409)
      return view
    },
    desk,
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
    customer: (order:number) => send<CustomerThread[]>('/support/' + order),
    software: async (order:number) => {
      const result=await send<AvailableBuild>('/software/'+order)
      if(result.order!==order) throw new BlueprintError('account_changed',409)
      return result
    },
    commit: (op: Pending) => op.body.change.kind === 'software'
      ? send<Receipt>('/software', {expectedRevision:op.body.expectedRevision,step:op.body.change.step},op.key)
      : op.body.change.kind === 'support'
      ? send<Receipt>('/support', { expectedRevision: op.body.expectedRevision, order:op.body.change.order, incident:op.body.change.incident, action:op.body.change.action },op.key)
      : op.body.change.kind === 'sales' || op.body.change.kind === 'editorial'
      ? send<Receipt>('/' + op.body.change.kind, { expectedRevision: op.body.expectedRevision, action: op.body.change.action }, op.key)
      : send<Receipt>('', op.body, op.key),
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
export const panels = ['organization','goals','board','calendar','load','decisions','forecast','details','inbox','meetings'] as const
export type Panel = typeof panels[number]
export type DeskLayout = {version:number; author:string; published:boolean; panels:Panel[]; objective:string; forecastMinor:number|null}
export type Agenda = {
  key:string; meeting:string; topic:string; author:string; at:number; escalatedAt:number|null
  assignment:{decision:string; subject:string; due:number; author:string; at:number; version:number; run:string; dispatch:string}|null
  followUp:{meeting:string; author:string; at:number; ticket:string; evidence:string}|null
}
type DeskBook = {versions:DeskLayout[]; agenda:Agenda[]}
type Activity = {entries:{step:string;activation:number}[];run:string;agendaKey:string|null;version:number;object:string;author:string;step:string;activation:number;at:number;deadline:number|null;result:boolean|null;estimateMinor:number;decisions:string[];tickets:string[];simulations:string[]}
type DeskChart = {
  at:number; version:number|null
  active:{nodes:{id:string;kind:string;label:string}[];edges:{id:string;kind:string;source:string;target:string;scope:string}[]}|null
}
export type DeskTicket = {
  key:string;run:string;step:string;attempt:number;workspaceId:string;ticket:string;revision:number
  observedAt:number;status:string;assignee:{type:string;id:string}|null;blockedBy:string[];waitingFor:string|null;dueAt:string|null
}

// The current step may already be an exit. Join against the persisted entry, never the latest frame alone.
function deskObservations(rows:Activity[], tickets:DeskTicket[]): DeskTicket[] {
  const entries=new Map(rows.flatMap(r=>r.entries.map(e=>['flow-'+r.run+'-'+e.activation,e.step] as const)))
  const matches:DeskTicket[]=[]
  for(const {key,run,step,attempt,workspaceId,ticket,revision,observedAt,status,assignee,blockedBy,waitingFor,dueAt} of tickets) {
    if(!ticket || !workspaceId || !step || !status || !Number.isSafeInteger(observedAt) || observedAt<=0 ||
       !Number.isSafeInteger(revision) || revision<1 || !Number.isSafeInteger(attempt) ||
       key!=='flow-'+run+'-'+attempt || entries.get(key)!==step) continue
    if(!Array.isArray(blockedBy) || !blockedBy.every(v=>typeof v==='string') ||
       (waitingFor!=null && typeof waitingFor!=='string') || (dueAt!=null && typeof dueAt!=='string') ||
       (assignee && (typeof assignee.type!=='string' || typeof assignee.id!=='string'))) throw new BlueprintError('dispatch_unconfirmed',503)
    matches.push({key,run,step,attempt,workspaceId,ticket,revision,observedAt,status,
      assignee:assignee?{type:assignee.type,id:assignee.id}:null,blockedBy,waitingFor,dueAt})
  }
  return matches
}
export type DeskSnapshot = {
  issuer:string; cursor:string; chart?:DeskChart; observations?:DeskTicket[]
  organizationId:string; subject:string; role:string; revision:number|null; layoutVersion:number|null; panels:Panel[]
  inbox:{key:string;meeting:string;run:string;topic:string;due:number;escalated:boolean;closed:boolean
    escalatedAt:number|null;followUpMeeting:string|null;ticket:string|null
    review:{action:string;object:string;decision:string;responsible:string;canReview:boolean}|null}[]
  activities:Activity[]; admin:DeskBook|null
}
export type DeskRequest =
  | {kind:'design'; base:number|null; panels:Panel[]; objective:string; forecastMinor:number|null}
  | {kind:'release'; draft:number}
  | {kind:'propose'; key:string; meeting:string; topic:string}
  | {kind:'resolve'; key:string; decision:string; subject:string; due:number; version:number; input:FlowInput}
  | {kind:'close'; key:string; meeting:string}
export type FlowBook = {
  desk:DeskBook
  effects:EffectIntent[]
  versions: FlowVersion[]; runs: FlowRun[]
  schedules: { version: number; flow: string; consumed: number; slots: number[]; calendar: Calendar; paused: boolean }[]
}
export type FlowAction =
  | { kind:'desk'; request:DeskRequest }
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
export type TargetGoal={key:string;parent:string|null;result:string;owner:string;baseline:number;target:number;unit:string;source:string;due:string;readings:{event:string;value:number;department:string}[]}
export type Investment={key:string;goal:string;department:string;mandatory:boolean;costMinor:number;reason:string;risk:number;baseScore:number;perUnit:number;milestone:string;stop:string}
export type AnnualPlan={year:number;mission:string;framework:string;customer:string;assumption:string;evidence:string;gap:string;currency:string;demand:number;capitalMinor:number;riskLimit:number;goals:TargetGoal[];projects:Investment[]}
export type PlanSubmission={expectedRevision:number;edition:number;base:number|null;plan:AnnualPlan}
export type PlanEvaluation={
  allocations:{key:string;score:number;selected:boolean;reason:string;allocatedMinor:number}[]
  totals:{goal:string;observed:number|null;events:number;duplicateReports:number;projects:string[]}[]
  remainingMinor:number;blocked:string[];affectedDepartments:string[]
}
export type PlanEdition={version:number;baseline:number;parent:number|null;edition:number;author:string;at:number;authority:DutyGrant[];plan:AnnualPlan;evaluation:PlanEvaluation}
export type StrategyView=AnnualView&{versions:PlanEdition[]}

export type ChargeKind='supplier'|'expense'|'payroll'|'incentive'
export type ChargeCodes={payable:string;supplier:string;reimbursement:string;wages:string;incentive:string;incentivePolicy:string;payrollPolicy:string}
export type JournalSettings={charges?:ChargeCodes;currency:string;basis:string;jurisdiction:string|null;centers:string[];taxBps:number;cash:string;receivable:string;liability:string;revenue:string;tax:string;loss:string}
type JournalStamp={revision:number;edition:number;subject:string;at:number;chain:DutyGrant[]}
export type JournalEvent=
 | {kind:'charge';field:string;currency:string;gross:number;category:ChargeKind;beneficiary:string;account:string;document:string;contract:string}
 | {kind:'payout';charge:number;amount:number}
 | {kind:'sale';field:string;currency:string;gross:number;discount:number;numerator:number;denominator:number;periods:number;obligation:string;prepaid:boolean}
 | {kind:'deliver';sale:number}
 | {kind:'return'|'badDebt'|'collect';sale:number;amount:number}
 | {kind:'reverse';original:number}
export type JournalInput={intercompany?:{counterparty:string;reference:string};chart:number;month:number;instance:string;version:number;object:string;center:string;event:string;evidence:string;entry:JournalEvent}
export type JournalAction=
 | {kind:'configure';settings:JournalSettings}
 | {kind:'prepare';input:JournalInput}
 | {kind:'decide';voucher:number;accept:boolean;evidence:string}
 | {kind:'close';month:number;evidence:string}
export type JournalCommand={year:number;expectedRevision:number;edition:number;action:JournalAction}
export type Voucher={prepared:JournalStamp;approval:JournalStamp|null;assessment:string|null;posted:JournalStamp|null;rejected:JournalStamp|null;review:string|null;input:JournalInput;lines:{account:string;debit:number;credit:number}[]}
export type AccountingView=AnnualView&{
  journal:{year:number;charts:{stamp:JournalStamp;settings:JournalSettings}[];vouchers:Voucher[];closed:{month:number;stamp:JournalStamp;evidence:string}[]}
  deferred:{sale:number;instance:string;currency:string;net:number;tax:number;recognized:number;remaining:number;cash:number;receivable:number;badDebt:number;returned:number;periods:number;fulfilled:number}[]
  trial:{account:string;debit:number;credit:number;vouchers:number[]}[]
  debit:number;credit:number;complianceVerified:boolean;externalEvidenceVerified:boolean
}

export type BankRoute='application'|'syntheticDebit'|'syntheticBounce'|'syntheticRefund'
type StatementInput={order:number;account:string;party:string;amount:number;currency:string;reference:string;month:number}
export type SettlementAction=
 | {kind:'request';invoice:number;due:string;party:string;account:string;route:BankRoute}
 | {kind:'approve';order:number;party:string;account:string;evidence:string}
 | {kind:'send';order:number;party:string;account:string;month:number}
 | {kind:'probe';order:number}
 | {kind:'import';line:StatementInput}
 | {kind:'apply';reference:string}
export type SettlementCommand={year:number;expectedRevision:number;edition:number;action:SettlementAction}
type PayOrder={
 maker:JournalStamp;invoice:number;party:string;account:string;currency:string;inbound:boolean;route:BankRoute;due:string;amount:number
 reviewRequired:boolean;review:{stamp:JournalStamp;evidence:string}|null
 approval:{stamp:JournalStamp;evidence:string}|null;sent:JournalStamp|null;checked:JournalStamp|null
}
export type SettlementView=AnnualView&{
 asOf:string;paymentsEnabled:boolean;unmatched:string[];differences:{reference:string;status:string}[]
 book:{year:number;orders:PayOrder[];statements:{imported:JournalStamp;line:{data:StatementInput;kind:string;original:string|null};voucher:number|null}[]}
 aging:{order:number;open:number;state:string;days:number;collection:boolean;expectedIn:number;expectedOut:number}[]
}

export type CashFlow={day:number;incoming:number;outgoing:number}
export type CashScenario={name:string;source:string;flows:CashFlow[]}
export type Closure={cutoff:string;accruals:string;depreciation:string;deferrals:string;exchange:string;reconciliation:string;taxRule:string|null;unresolved:string[]}
export type ReportCommand={year:number;month:number;edition:number;expectedRevision:number;checklist:Closure;scenarios:CashScenario[]}
export type Financials={cash:number;receivable:number;deferred:number;tax:number;payable:number;revenue:number;expense:number;openingCash:number;movement:number;assets:number;liabilities:number;equity:number}
export type MonthlyReport={
 year:number;month:number;currency:string;through:string;stamp:JournalStamp;closeRevision:number|null;actual:Financials;checklist:Closure
 trace:{voucher:number;month:number;chart:number;account:string;category:string;debit:number;credit:number}[]
 stress:{assumption:CashScenario;firstGap:string|null;availableDays:number;shortfall:number;endingCash:number}[]
 jurisdiction:string|null;taxRuleKnown:boolean;filingReceipt:string|null;blocked:string[]
}
export type ReportView=AnnualView&{reports:MonthlyReport[]}
export type GroupReport={issuer:string;subject:string;organizationId:string;counterparty:string;year:number;month:number;currency:string;firstVersion:number;secondVersion:number;matches:number;eliminated:number;eliminatedIncome:number;combined:Financials}

export type Learning='adopt'|'continue'|'withdraw'|'reopen'
export type SampleWindow={start:number;end:number;evidence:string;events:{event:string;at:number;revenue:number;refund:number}[]}
export type MeasureRule={cadence:'weekly'|'monthly'|'quarterly';delaySeconds:number;minimum:number;refundBps:number}
export type Measure={verdict:'pending'|'onTarget'|'correction'|'reopen'|'pass';sample:SampleWindow;duplicates:number;revenue:number;refund:number;mature:boolean;known:boolean;met:boolean;within:boolean;stable:boolean}
export type TrialOrder={key:string;meeting:string;cause:string;hypothesis:string;strategy:string;due:number;version:number}
export type ImprovementAction=
 | {kind:'launch';plan:number;goal:string;rule:MeasureRule;before:SampleWindow;order:TrialOrder}
 | {kind:'revise';previous:string;order:TrialOrder}
 | {kind:'study';key:string;meeting:string;lesson:string;decision:Learning;after:SampleWindow}
export type ImprovementCommand={year:number;expectedRevision:number;edition:number;action:ImprovementAction}
type RevenueGoal={plan:number;goal:string;result:string;owner:string;source:string;unit:string;target:number}
type TrialOutcome={stamp:JournalStamp;meeting:string;lesson:string;decision:Learning;after:Measure;ticket:string;executedAt:number}
type Experiment={stamp:JournalStamp;order:TrialOrder;run:string;dispatch:string;outcome:TrialOutcome|null}
export type ImprovementCase={year:number;target:RevenueGoal;rule:MeasureRule;baseline:Measure;rounds:Experiment[]}
type TrialStatus={key:string;escalatedAt:number|null;ready:boolean;report:{key:string;ticket:string;state:string;evidence:string}|null;executedAt:number|null;failed:boolean}
export type ImprovementView=AnnualView&{canOpen:boolean;canReview:boolean;targets:RevenueGoal[];cases:ImprovementCase[];jobs:TrialStatus[]}

export type ConcernKind='report'|'conflict'|'gift'|'thirdParty'
export type Treatment='avoid'|'reduce'|'transfer'|'accept'
type ObligationInput={key:string;region:string;business:string;source:string;from:number;until:number;position:string;control:string;evidence:string;cycle:number;impact:number;likelihood:number}
type RiskNote={stamp:JournalStamp;evidence:string}
type AuditResult={record:RiskNote;passed:boolean}
export type ControlRisk={
 obligation:ObligationInput;registered:JournalStamp
 assessments:{record:RiskNote;applicable:boolean|null;appetite:number}[]
 decisions:{record:RiskNote;treatment:Treatment;residual:number;until:number}[]
 executions:RiskNote[]
 audits:{population:number[];selected:number;result:AuditResult;repairs:RiskNote[];retests:AuditResult[]}[]
 closures:RiskNote[]
}
export type IntegrityView=AnnualView&{
 roles:('handle'|'approve'|'review')[];intake:ConcernKind[]
 risks:{risk:ControlRisk;state:string}[]
 inbox:{submission:RiskNote;handler:string;category:ConcernKind;finding:{record:RiskNote;risk:string}|null}[]
}
export type IntegrityAction=
 | {kind:'register';obligation:ObligationInput}
 | {kind:'assess';key:string;applicable:boolean|null;appetite:number;evidence:string}
 | {kind:'respond';key:string;treatment:Treatment;residual:number;until:number;evidence:string}
 | {kind:'execute'|'repair'|'close';key:string;evidence:string}
 | {kind:'sample';key:string;selected:number;passed:boolean;evidence:string}
 | {kind:'retest';key:string;passed:boolean;evidence:string}
 | {kind:'submit';category:ConcernKind;handler:string;evidence:string}
 | {kind:'resolve';submission:number;category:ConcernKind;key:string;evidence:string}
export type IntegrityCommand={year:number;edition:number;expectedRevision:number;action:IntegrityAction}

export function integrityAction(f:FormData):IntegrityAction {
 const value=(key:string)=>String(f.get(key)??'').trim()
 const time=(key:string)=>Date.parse(value(key)+'Z')/1000
 const key=value('key'),evidence=value('evidence'),kind=value('kind')
 switch(kind){
  case 'register':return {kind,obligation:{key,evidence,region:value('region'),business:value('business'),source:value('source'),position:value('position'),control:value('control'),from:time('from'),until:time('until'),cycle:Number(value('cycle')),impact:Number(value('impact')),likelihood:Number(value('likelihood'))}}
  case 'submit':return {kind,handler:value('handler'),category:value('category') as ConcernKind,evidence}
  case 'resolve':return {kind,key,category:value('category') as ConcernKind,submission:Number(value('submission')),evidence}
  case 'assess':return {kind,key,evidence,applicable:value('applicable')==='unknown'?null:value('applicable')==='yes',appetite:Number(value('appetite'))}
  case 'respond':return {kind,key,evidence,treatment:value('treatment') as Treatment,residual:Number(value('residual')),until:time('until')}
  case 'sample':return {kind,key,evidence,selected:Number(value('selected')),passed:value('passed')==='yes'}
  case 'retest':return {kind,key,evidence,passed:value('passed')==='yes'}
  case 'repair':case 'execute':case 'close':return {kind,key,evidence}
  default:throw new BlueprintError('risk_pending',422)
 }
}

type DataInput={field:string;purpose:string;basis:string;region:string;classification:string;locations:string[];until:number;retainUntil:number}
type UseLicense={instrument:string;author:string;region:string;purpose:string;expires:number}
export type CopyImage={id:number;generation:number;organizationId:string;issuer:string;subject:string;year:number;value:string}
export type DataAccess={id:number;generation:number;terms:DataInput;held:boolean;withdrawn:boolean;cleared:boolean;externalPending:boolean;license:UseLicense|null;image:CopyImage|null}
export type PrivacyView=AnnualView&{roles:string[];items:DataAccess[];history:{revision:number;edition:number;at:number;actor:string;item:number;action:string;reference:string|null}[]}
export type PrivacyAction=
 | {kind:'collect';terms:DataInput;value:string}
 | {kind:'correct';id:number;value:string}
 | {kind:'withdraw';id:number}
 | {kind:'hold';id:number;freeze:boolean;reference:string}
 | {kind:'license';id:number;permit:UseLicense}
 | {kind:'checkUse';id:number;region:string;purpose:string}
 | {kind:'restore';image:CopyImage}
 | {kind:'sweep'}
export type PrivacyCommand={year:number;edition:number;expectedRevision:number;action:PrivacyAction}
export function privacyAction(f:FormData,id:number):PrivacyAction{
 const text=(k:string)=>String(f.get(k)??'').trim()
 const dt=(k:string)=>text(k)?Date.parse(text(k)+'Z')/1000:0
 const kind=text('kind'),purpose=text('purpose'),region=text('region')
 switch(kind){
 case 'collect':return {kind,value:text('value'),terms:{field:text('field'),purpose,region,basis:text('basis'),classification:text('classification'),locations:['original',...f.getAll('locations').map(String)],until:dt('until'),retainUntil:dt('retainUntil')}}
 case 'correct':return {kind,id,value:text('value')}
 case 'hold':case 'release':return {kind:'hold',id,freeze:kind==='hold',reference:text('reference')}
 case 'withdraw':return {kind,id}
 case 'checkUse':return {kind,id,purpose,region}
 case 'license':return {kind,id,permit:{purpose,region,instrument:text('instrument'),author:text('author'),expires:dt('expires')}}
 case 'sweep':return {kind}
 default:throw new BlueprintError('privacy_pending',422)
 }
}

type QualityTarget={workspace:string;agent:string;baseline:number;candidate:number}
type TestPlan={target:QualityTarget;risk:string;minAccuracy:number;maxMs:number;budget:number}
type Reading={id:number;output:number|null;ms:number;cost:number|null}
type Pair={baseline:Reading;candidate:Reading}
type Stats={class:string;count:number;correct:number;critical:number;refused:number;totalMs:number;cost:number|null}
export type QualityRun={id:number;plan:TestPlan;pin:{revision:number;candidateDigest:string;baselineDigest:string};revision:string;frozen:number;evaluated:number|null;stop:string|null;confirmed:number|null;rollback:number|null;owner:string;reviewer:string|null;
 samples:{id:number;class:string;operand:number;expected:number|null}[];rows:Pair[];before:Stats[];after:Stats[];
 charges:{task:string;parent:string|null;reserved:number;actual:number|null}[]}
export type QualityView=AnnualView&{runs:QualityRun[];roles:string[]}
export type QualityCommand={year:number;edition:number;expectedRevision:number;action:
 |{kind:'freeze';plan:TestPlan}|{kind:'evaluate';id:number;rows:Pair[]}|{kind:'confirmRestore';id:number}
 |{kind:'reserve';id:number;task:string;parent:string|null;amount:number}
 |{kind:'measure';id:number;task:string;actual:number|null}}
export function qualityInput(f:FormData,id:number):QualityCommand['action']{
 const v=(s:string)=>String(f.get(s)??'').trim()
 const n=(s:string)=>Number(v(s))
 switch(v('kind')){
 case 'freeze':return {kind:'freeze',plan:{target:{workspace:v('workspace'),agent:v('agent'),baseline:n('baseline'),candidate:n('candidate')},risk:v('risk'),minAccuracy:n('minAccuracy'),maxMs:n('maxMs'),budget:n('budget')}}
 case 'reserve':return {kind:'reserve',id,task:v('task'),parent:v('parent')||null,amount:n('amount')}
 case 'measure':return {kind:'measure',id,task:v('task'),actual:v('actual')?n('actual'):null}
 case 'evaluate':{
  const rows=JSON.parse(v('rows'))
  if(!Array.isArray(rows)||rows.length!==32||rows.some((r,i)=>r?.baseline?.id!==i+1||r?.candidate?.id!==i+1||[r.baseline,r.candidate].some(m=>!('output' in m&&'cost' in m))))throw Error('quality_pending')
  return {kind:'evaluate',id,rows}
 }
 default:throw Error('quality_pending')
 }
}

type Damage='outage'|'misdirection'|'misuse'
type IncidentPlan={task:string;due:number;owner:string;factors:string}
type IncidentRow={key:string;impact:Damage;level:number;customers:string[];started:number;due:number;commander:string;offer:string|null;escalated:boolean;notice:string|null;healthy:boolean;closed:boolean;followUp:IncidentPlan|null;lines:{key:string;owner:string;resolved:boolean;reference:string|null}[];timeline:{at:number;who:string;action:string;note:string;onTime:boolean|null}[]}
type IncidentView=AnnualView&{roles:string[];cases:IncidentRow[]}
export type IncidentCommand={year:number;edition:number;expectedRevision:number;action:{key:string}&(
 |{kind:'signal';impact:Damage;level:number;customers:string[];effects:string[];evidence:string}
 |{kind:'offer';successor:string}|{kind:'take'|'reconcile'}|{kind:'escalate';evidence:string}
 |{kind:'authorize';notice:string}|{kind:'health';healthy:boolean;evidence:string}
 |{kind:'reviewCase';followUp:IncidentPlan}|{kind:'rehearse';passed:boolean;evidence:string})}
export function incidentInput(f:FormData,key:string,owner:string):IncidentCommand['action']{
 const v=(k:string)=>String(f.get(k)??'').trim()
 const kind=v('kind'),evidence=v('evidence')
 switch(kind){
 case 'signal':return {kind,key:v('key'),impact:v('impact') as Damage,level:Number(v('level')),customers:v('customers').split(/[,， ]+/),effects:v('effects').split(/[,， ]+/),evidence}
 case 'offer':return {kind,key,successor:v('successor')}
 case 'take':case 'reconcile':return {kind,key}
 case 'escalate':return {kind,key,evidence}
 case 'authorize':return {kind,key,notice:v('notice')}
 case 'health':return {kind,key,healthy:v('result')==='yes',evidence}
 case 'reviewCase':return {kind,key,followUp:{task:v('task'),owner,factors:v('factors'),due:new Date(v('due')).getTime()/1000}}
 case 'rehearse':return {kind,key,passed:v('result')==='yes',evidence}
 default:throw Error('incident_pending')
 }
}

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
export type EditionStamp = { revision:number; actor:string; at:number }
export type EditorialChannel = { key:string; brand:string; language:string; audience:string; connector:string; offsetMinutes:number; from:number; until:number }
export type Manual = {
  principles:string; columns:string[]; skills:string[]; competitors:string[]; sources:string[]
  independent:boolean; channels:EditorialChannel[]; windows:number[]; minimum:number
}
export type Roster = {
  channel:string; account:string|null; owner:string; writer:string|null; checker:string|null; editor:string|null
  publisher:string|null; start:number; due:number; reason:string; next:string
}
export type EditorialCopy = {replaces:number|null;brief:number;channel:string;column:string;body:string;link:string|null;asset:string|null;start:number;end:number}
export function copyChanges(previous:EditorialCopy,current:EditorialCopy){
  return (['body','link','asset','channel','column','start','end'] as const).filter(k=>previous[k]!==current[k])
}
export type PostScope = {draft:number;account:string;channel:string;operation:string;parent:string|null;target:number|null;start:number;end:number;reason:string}
export function postStatus(post:{stamp:EditionStamp;response:string},confirmed:number[]){
 return confirmed.includes(post.stamp.revision)?'confirmed':post.response==='reject'?'rejected':'unknown'
}
export type PairResult = {pair:number;excluded:string[];higher:number|null;reads:number[]}
export function audienceCount(input:FormData,key:string){
  const s=String(input.get(key)??'').trim()
  if(!s)return null
  if(!/^\d+$/.test(s)||Number(s)>4294967295)throw new BlueprintError('invalid_sample',422)
  return Number(s)
}
export type EditorialBook = {
  samples:{stamp:EditionStamp;timing:string;sample:{post:number;window:number;metric:string;organic:number|null;paid:number|null;hits:number|null;abnormal:string|null}}[]
  pairs:{stamp:EditionStamp;guide:number;plan:{first:number;second:number;hypothesis:string;metric:string;exclusions:string}}[]
  touches:{stamp:EditionStamp;touch:{post:number;event:string;kind:string;previous:number|null;choice:string;reason:string;finding:number|null}}[]
  lessons:{stamp:EditionStamp;result:PairResult;course:string;reason:string;guide:number}[]
  permits:{stamp:EditionStamp;scope:PostScope;reservation:number;executor:string}[]
  revocations:{stamp:EditionStamp;permit:number;reason:string}[]
  sandbox:{stamp:EditionStamp;permit:number;scope:PostScope;reference:string|null;response:string;body:string;link:string|null;asset:string|null}[]
  lookups:{stamp:EditionStamp;post:number;reference:string}[]
  drafts:{stamp:EditionStamp;shift:number;account:string|null;copy:EditorialCopy;supported:boolean}[]
  reviews:{stamp:EditionStamp;draft:number;facts:boolean;verdict:string;reason:string}[]
  calendar:{stamp:EditionStamp;draft:number;slot:string}[]
  notes:{stamp:EditionStamp;account:string|null;draft:number|null;text:string}[]
  findings:{stamp:EditionStamp;guide:number;entry:{source:string;locator:string;original:string;parent:string|null;account:string;class:string;theme:string;quote:string|null;inference:string;interaction:string|null;from:number;until:number;published:number|null;truncated:boolean;available:boolean};complete:boolean;duplicate:boolean;peers:number[]}[]
  checks:{stamp:EditionStamp;finding:number;basis:string}[]
  briefs:{stamp:EditionStamp;parent:string;pitch:{finding:number;purpose:string;audience:string;goal:string;risk:string}}[]
  guides:{stamp:EditionStamp; manual:Manual}[]
  shifts:{stamp:EditionStamp; guide:number; roster:Roster}[]
}
export type EditorialView = {
  issuer:string; subject:string; organizationId:string; revision:number
  ready:string[]; portable:Manual|null; book:EditorialBook
  counts:{originals:number;accounts:number;expressions:number;interactions:number}
  queue:number[]
  confirmed:number[]
  observations:{post:number;window:number;due:number;until:number;timing:string}[]
  comparisons:PairResult[]
}
export function starterManual(zh:boolean,solo:boolean):Manual {
  const channels=[
    {key:'daily',brand:'Studio',language:'zh',audience:zh?'订户':'Subscribers',connector:'sandbox',offsetMinutes:480,from:0,until:1440},
    {key:'letter',brand:'Bridge',language:'en',audience:zh?'同行':'Peers',connector:'sandbox',offsetMinutes:-300,from:540,until:1080},
  ]
  return {principles:zh?'追到原文，标明推断。':'Cite original sources and label inferences.',
    columns:solo?['Brief']:['Brief','Feature'],skills:['editing'],sources:['press'],competitors:['peer'],
    independent:!solo,channels:solo?channels.slice(0,1):channels,windows:[3600,86400],minimum:100}
}

type RegionalRule={region:string;qualification:string;source:string;flowVersion:number;escalateAt:number;retentionSeconds:number;renewalSeconds:number}
type Professional={number:string;subject:string;publicKey:string;source:string;qualification:string;region:string;from:number;until:number}
type RegulatedRequest={reference:string;region:string;version:number;number:string;level:number;consentUntil:number;consent:boolean;material:string}
type ServiceEvent={operation:string;at:number;revision:number;actor:string;evidence:string}
type ServiceReceipt={revision:number;signer:string;at:number;message:string;signature:string}
type ServiceCase=Omit<RegulatedRequest,'consent'|'material'>&{material:string|null;at:number;edition:number;owner:string;keepUntil:number;renewAt:number;events:ServiceEvent[];receipt:ServiceReceipt|null}
type RegulatedView=AnnualView&{roles:string[];templates:{version:number;registrar:string;at:number;rule:RegionalRule}[];licenses:{version:number;registrar:string;at:number;professional:Professional;revoked:ServiceEvent|null}[];cases:{case:ServiceCase;active:boolean;renewalDue:boolean;challenge:string|null}[]}
export type RegulatedCommand={year:number;expectedRevision:number;edition:number;action:
 |{kind:'publish';rule:RegionalRule}
 |{kind:'qualify';professional:Professional}
 |{kind:'open';request:RegulatedRequest}
 |{kind:'revoke';number:string;evidence:string}
 |{kind:'sign';reference:string;signature:string}
 |{kind:'follow';reference:string;step:string;evidence:string}}
export function regulatedInput(f:FormData,kind:string,reference:string):RegulatedCommand['action']{
 const get=(k:string)=>String(f.get(k)??'').trim()
 const sec=(k:string)=>Math.floor(Date.parse(get(k))/1000)
 const region=get('region'),qualification=get('qualification'),source=get('source'),evidence=get('evidence')
 switch(kind){
 case 'publish':return {kind,rule:{region,qualification,source,flowVersion:Number(get('flowVersion')),escalateAt:Number(get('escalateAt')),retentionSeconds:Number(get('retentionSeconds')),renewalSeconds:Number(get('renewalSeconds'))}}
 case 'qualify':return {kind,professional:{number:get('number'),qualification,region,subject:get('subject'),publicKey:get('publicKey'),source,from:sec('from'),until:sec('until')}}
 case 'open':return {kind,request:{reference:get('reference'),region,version:Number(get('version')),number:get('number'),level:Number(get('level')),consentUntil:sec('consentUntil'),consent:get('consent')==='yes',material:get('material')}}
 case 'revoke':return {kind,number:reference,evidence}
 case 'sign':return {kind,reference,signature:get('signature')}
 default:return {kind:'follow',step:kind,reference,evidence}
 }
}

type ConsultingProject={
  advisor:string;partner:string;customer:string;order:number;plan:string;rate:number|null;instance:string;currency:string
  approved:number;ceiling:number;nda:string|null;exception:string;keepUntil:number;disposed:boolean
  notes:{fact:string;attachment:string;conversation:string;author:string;at:number}[]
  transfers:{from:string;to:string;handover:string|null;at:number}[]
  hours:{reference:string;sku:string;start:number;end:number;extra:boolean;minor:number;approvedBy:string|null;overtimeApproval:string|null}[]
  proof:{invoice:number;receivable:number;minor:number;method:string;at:number}|null
}
type ConsultingView=AnnualView&{projects:ConsultingProject[];methods:string[];roles:string[]}
export type ConsultingCommand={
  year:number;edition:number;expectedRevision:number;order:number
  action:
  |{kind:'open';instance:string;advisor:string;nda:string;plan:string;exception:string;keepUntil:number}
  |{kind:'transfer';advisor:string;handover:string}
  |{kind:'note';fact:string;attachment:string;conversation:string}
  |{kind:'log';reference:string;sku:string;start:number;end:number;extra:boolean}
  |{kind:'approveTime';reference:string;overtimeApproval:string|null}
  |{kind:'close';method:string}
  |{kind:'dispose'}
}
export function consultingInput(f:FormData,kind:ConsultingCommand['action']['kind'],reference=''):ConsultingCommand['action']{
  const s=(k:string)=>String(f.get(k)??'').trim()
  const stamp=(k:string)=>Math.floor(Date.parse(s(k))/1000)
  switch(kind){
    case 'open':return {kind,instance:s('instance'),advisor:s('advisor'),nda:s('nda'),plan:s('plan'),exception:s('exception'),keepUntil:stamp('keepUntil')}
    case 'transfer':return {kind,advisor:s('advisor'),handover:s('handover')}
    case 'note':return {kind,fact:s('fact'),attachment:s('attachment'),conversation:s('conversation')}
    case 'log':return {kind,reference:s('reference'),sku:s('sku'),start:stamp('start'),end:stamp('end'),extra:f.has('extra')}
    case 'approveTime':return {kind,reference,overtimeApproval:s('overtimeApproval')||null}
    case 'close':return {kind,method:s('method')}
    case 'dispose':return {kind}
  }
}
