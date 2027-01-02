import { instant, matrixRows, unsignedCount, type Field, type StudioView, type studioRecords } from './client.ts'

type Records = ReturnType<typeof studioRecords>
type Values = Record<string,unknown>
type Filter = Map<string,string[]>
type Fraction = {n:bigint; d:bigint}
type Reason = 'cell'|'plan'|'receipt'|'time'|'identity'|'start'|'match'|'days'|'maturing'|'window'|
  'tie'|'unit'|'scope'|'disqualified'|'value'|'zero'
type Evidence={target?:number; at?:number; id?:string; reason?:Reason; score?:string}
type Line = {group:string; name:string; selected:string[]; reason?:Reason; evidence:Evidence[]; gap?:string}

// Only two distinct, fully visible ordinary projections can participate. The
// observation view supplies raw fields, never the output of another calculation.
function settings(view:StudioView,records:Records) {
  const m=view.matrix!
  const raw=m.pairs as Values
  const allowed=['source','link','identity','start','sample','value','denominator','unit','unitValue',
    'stratum','category','match','from','until','minuteOfDay','states','planStates','where','excludeAny',
    'ageMinutes','toleranceMinutes','startToleranceMinutes','daysApart','offsetMinutes','minPairs',
    'liftBps','alphaBps','digits']
  if (m.levels.length!==2 || !raw || typeof raw!=='object' || Array.isArray(raw) ||
    Object.keys(raw).some(k=>!allowed.includes(k))) throw Error()
  const sources=[...records.keys()].filter(v=>v.key===raw.source)
  const source=sources[0]
  if (sources.length!==1 || source.version!==view.version || source.object.key===view.object.key ||
      source.openUi==='' || source.matrix?.pairs!==undefined) throw Error()
  for(const v of [source,view]) {
    const rows=records.get(v)
    if (!rows || rows.size!==v.rows.length || v.rows.length>10000 ||
      v.rows.some(r=>!r.values || r.origin || rows.get(r.id)?.instance.version!==v.version)) throw Error()
  }
  function column(v:StudioView,key:unknown,kind:Field['fieldType']['kind']) {
    const fields=v.columns.filter(f=>f.key===key)
    if (fields.length!==1 || fields[0].fieldType.kind!==kind) throw Error()
    return fields[0]
  }
  function subset(keys:unknown,known:string[]) {
    if (!Array.isArray(keys) || !keys.length || keys.length>32 || new Set(keys).size!==keys.length ||
        keys.some(k=>typeof k!=='string' || !known.includes(k))) throw Error()
    return keys as string[]
  }
  function choice(v:StudioView,key:unknown) {
    const type=column(v,key,'choice').fieldType
    if(type.kind!=='choice') throw Error()
    return type.options
  }
  function filters(input:unknown) {
    if (!input || typeof input!=='object' || Array.isArray(input)) throw Error()
    const result:Filter=new Map()
    for (const [key,list] of Object.entries(input)) result.set(key,subset(list,choice(source,key)))
    return result
  }
  const where=filters(raw.where),exclude=filters(raw.excludeAny)
  for (const [k,list] of exclude) if (list.some(v=>where.get(k)?.includes(v))) throw Error()
  function bounded(value:unknown,min:number,max:number) {
    if (typeof value!=='number' || !Number.isInteger(value) || value<min || value>max) throw Error()
    return value
  }
  const link=column(source,raw.link,'reference')
  if (link.fieldType.kind!=='reference' || link.fieldType.object!==view.object.key) throw Error()
  const match=subset(raw.match,view.columns.filter(f=>f.fieldType.kind==='text').map(f=>f.key))
  const roles=[m.group.key,m.row.key,m.column.key,m.at.key,m.observed?.key,m.note?.key,
    raw.from,raw.until,raw.stratum,...match].filter(k=>k!==undefined)
  const inputs=[raw.link,raw.identity,raw.start,raw.sample,raw.value,raw.denominator,raw.unit,raw.category,
    ...new Set([...where.keys(),...exclude.keys()])].filter(k=>k!==undefined)
  if (new Set(roles).size!==roles.length || new Set(inputs).size!==inputs.length) throw Error()
  const strata=choice(view,raw.stratum)
  if (!strata.every(v=>choice(source,raw.category).includes(v))) throw Error()
  const minutes=raw.minuteOfDay
  if (minutes!==undefined && (!Array.isArray(minutes) || minutes.length!==2 || minutes[0]===minutes[1])) throw Error()
  const age=bounded(raw.ageMinutes,1,525600)
  return {source,link:link.key,match,strata,where,exclude,age,
    identity:column(source,raw.identity,'text').key,start:column(source,raw.start,'dateTime').key,
    sample:column(source,raw.sample,'dateTime').key,value:column(source,raw.value,'text'),
    denominator:raw.denominator===undefined?undefined:column(source,raw.denominator,'text'),
    unit:column(source,raw.unit,'choice'),unitValue:subset([raw.unitValue],choice(source,raw.unit))[0],
    stratum:column(view,raw.stratum,'choice'),category:column(source,raw.category,'choice').key,
    from:column(view,raw.from,'dateTime').key,until:column(view,raw.until,'dateTime').key,
    minutes:minutes?.map(n=>bounded(n,0,1439)),states:subset(raw.states,source.object.states.map(s=>s.key)),
    planStates:subset(raw.planStates,view.object.states.map(s=>s.key)),
    tolerance:bounded(raw.toleranceMinutes,0,age),startTolerance:bounded(raw.startToleranceMinutes,0,720),
    days:bounded(raw.daysApart,0,3660),offset:bounded(raw.offsetMinutes,-840,840),
    min:bounded(raw.minPairs,1,1000),lift:bounded(raw.liftBps,1,10000),
    alpha:bounded(raw.alphaBps,1,9999),digits:bounded(raw.digits,0,6)}
}
type Spec = ReturnType<typeof settings>

function decimal({n,d}:Fraction,digits:number,scale=1n) {
  const rounded=((n<0n?-n:n)*scale*10n**BigInt(digits)+d/2n)/d
  const text=String(rounded).padStart(digits+1,'0')
  return (n<0n && rounded?'-':'')+(digits?text.slice(0,-digits)+'.'+text.slice(-digits):text)
}
function median(items:Fraction[]):Fraction {
  const sorted=items.sort((a,b)=>Number(a.n*b.d-b.n*a.d))
  const a=sorted[(items.length-1)>>1],b=sorted[items.length>>1]
  return {n:a.n*b.d+b.n*a.d,d:2n*a.d*b.d}
}
function relative(a:Fraction,b:Fraction):Fraction {
  const left=a.n*b.d,right=b.n*a.d
  return {n:left-right,d:(left>right?left:right)||1n}
}
// Count both tails of the exact binomial distribution. Exclude ties before
// choosing the denominator. A display string is never used for a decision.
function signTest(left:number,right:number):Fraction|null {
  const n=left+right
  if (!n || n>1000) return null
  let term=1n,sum=1n
  for (let i=1;i<=Math.min(left,right);i++) {
    term=term*BigInt(n+1-i)/BigInt(i)
    sum+=term
  }
  const d=2n**BigInt(n)
  return {n:sum*2n>d?d:sum*2n,d}
}
type Batch={group:string; stratum:string; scores:Fraction[][]; gaps:Fraction[]}
function summarize(s:Spec,{group,stratum,scores,gaps}:Batch) {
  const wins=[gaps.filter(g=>g.n>0n).length,gaps.filter(g=>g.n<0n).length]
  const ties=gaps.length-wins[0]-wins[1],needed=Math.max(0,s.min-wins[0]-wins[1])
  const p=signTest(wins[0],wins[1]),gap=median(gaps)
  const lead=wins[0]>wins[1]?0:1
  const enough=(lead===0?gap.n:-gap.n)*10000n>=BigInt(s.lift)*gap.d
  const candidate=!needed && enough && p && p.n*10000n<=BigInt(s.alpha)*p.d ? lead : null
  return {group,stratum,wins,ties,needed,median:[0,1].map(i=>decimal(median(scores.map(row=>row[i])),s.digits)),
    gap:decimal(gap,2,100n),p:p?decimal(p,5):null,candidate,
    decision:needed?'insufficient':candidate===null?'inconclusive':'replicate'}
}

function text(value:unknown) {
  return typeof value==='string' && value.trim() ? value : undefined
}
type Sample={id:string; state:string; values:Values; at:number|null}
function matches(values:Values,filter:Filter,any:boolean) {
  for (const [key,options] of filter) {
    const value=values[key]
    if ((typeof value==='string' && options.includes(value))===any) return any
  }
  return !any
}

export function pairedResults(view:StudioView,records:Records,now:number) {
  if (!view.matrix || !Number.isSafeInteger(now)) return null
  let s:Spec
  try { s=settings(view,records) } catch { return null }
  const grid=matrixRows(view.matrix,view.rows.map(r=>({id:r.id,state:r.state,values:r.values!})))
  if (!grid || grid.unmatched) return null
  const plans=new Map(view.rows.map(r=>[r.id,r.values!]))
  const byPlan=new Map<string,Sample[]>(),owners=new Map<string,string>()
  const blocked=new Map<string,string>(),shared=new Set<string>()
  const sourceRecords=records.get(s.source)!
  for (const row of s.source.rows) {
    const values=row.values!,id=text(values[s.identity]),plan=text(values[s.link])
    const at=instant(values[s.sample])
    if (at!==null && at>now) continue
    if (id && matches(values,s.exclude,true)) blocked.set(id,row.id)
    if (!plan) continue
    if (id) {
      if (owners.has(id) && owners.get(id)!==plan) shared.add(id)
      owners.set(id,plan)
    }
    if (!sourceRecords.get(row.id)?.outgoing.some(t=>t.view===view && t.id===plan)) return null
    const group=byPlan.get(plan)??[]
    group.push({id:row.id,state:row.state,values,at})
    byPlan.set(plan,group)
  }
  const minute=60000, day=1440*minute
  const batches=new Map<string,Batch>()
  type Cell=NonNullable<typeof grid>['lines'][number]['cells'][number]
  type Score={value:Fraction; localDay:number; plan:Values; stratum:string}
  function measure(cell:Cell,index:number,e:Evidence):Reason|Score {
      if (!cell) return 'cell'
      if (!s.planStates.includes(cell.state)) return 'plan'
      const plan=plans.get(cell.id)!,stratum=text(plan[s.stratum.key])
      if (!stratum || !s.strata.includes(stratum) || s.match.some(k=>!text(plan[k]))) return 'match'
      const samples=byPlan.get(cell.id)
      if (!samples?.length) return 'receipt'
      const identity=text(samples[0].values[s.identity])
      if (!identity || shared.has(identity) || samples.some(o=>o.values[s.identity]!==identity)) return 'identity'
      if (blocked.has(identity)) { e.id=blocked.get(identity); return 'disqualified' }
      const start=instant(samples[0].values[s.start]),due=instant(cell.at)!
      const from=instant(plan[s.from]),until=instant(plan[s.until])
      if (start===null || from===null || until===null ||
          samples.some(o=>o.at===null || o.at<start || instant(o.values[s.start])!==start)) return 'time'
      const local=start+s.offset*minute,localDay=Math.floor(local/day)
      if (start<from || start>until || Math.abs(start-due)>s.startTolerance*minute ||
          s.minutes && ((due+s.offset*minute)%day+day)%day!==s.minutes[index]*minute) return 'start'
      const target=start+s.age*minute
      e.target=target
      let distance=Infinity,best:Sample|undefined
      for (const sample of samples) {
        const delta=Math.abs(sample.at!-target)
        if (delta<distance) { best=sample; distance=delta }
        else if (delta===distance) best=undefined
      }
      if (best) { e.at=best.at!; e.id=best.id }
      if (now<target+s.tolerance*minute) return 'maturing'
      if (distance>s.tolerance*minute) return 'window'
      if (!best) return 'tie'
      const v=best.values
      if (v[s.category]!==stratum) return 'match'
      if (!s.states.includes(best.state) || !matches(v,s.where,false)) return 'scope'
      if (v[s.unit.key]!==s.unitValue) return 'unit'
      const a=v[s.value.key],b=s.denominator?v[s.denominator.key]:'1'
      if (!unsignedCount(a) || !unsignedCount(b)) return 'value'
      if (b==='0') return 'zero'
      const value={n:BigInt(a),d:BigInt(b)}
      e.score=decimal(value,s.digits)
      return {value,localDay,plan,stratum}
  }
  function score(line:Line,cells:Cell[]):Reason|undefined {
    const [a,b]=cells.map((cell,i)=>{
      const e:Evidence={}
      line.evidence.push(e)
      const item=measure(cell,i,e)
      if (typeof item==='string') e.reason=item
      return item
    })
    if (typeof a==='string') return a
    if (typeof b==='string') return b
    if (a.stratum!==b.stratum || s.match.some(k=>a.plan[k]!==b.plan[k])) return 'match'
    if (Math.abs(a.localDay-b.localDay)!==s.days) return 'days'
    const scores=[a.value,b.value]
    const gap=relative(a.value,b.value),key=JSON.stringify([line.group,a.stratum])
    const batch:Batch=batches.get(key)??{group:line.group,stratum:a.stratum,scores:[],gaps:[]}
    batch.scores.push(scores)
    batch.gaps.push(gap)
    batches.set(key,batch)
    line.gap=decimal(gap,2,100n)
    line.selected=line.evidence.map(e=>e.id!)
  }
  const lines=grid.lines.map(({group,name,cells})=>{
    const line:Line={group,name,selected:[],evidence:[]}
    line.reason=score(line,cells)
    return line
  })
  return {spec:s,lines,groups:[...batches.values()].map(batch=>summarize(s,batch))}
}
