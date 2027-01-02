import { instant, inScope, unsignedCount, type Reading, type WindowSpec } from './client.ts'

type Point = {row:Reading; at:number; valid:boolean}
type Event = Point & {key:string; action:string; targets:string[]}
type Comparison = {
  target:string; deadline:number; closed:boolean; before?:string; after?:string
  phase:'observed'|'waiting'|'missed'|'baseline'|'ambiguous'|'partial'
  delta:(string|null)[]; overlap:string[]; otherCount?:number
}

function text(v:unknown) {
  return typeof v==='string' && v.trim() ? v : undefined
}

// Return the first point after a time, or at that time if inclusive.
function bound(points:Point[],at:number,inclusive=false) {
  let lo=0,hi=points.length
  while (lo<hi) {
    const i=(lo+hi)>>1
    if (points[i].at>at || inclusive && points[i].at===at) hi=i
    else lo=i+1
  }
  return lo
}

export function eventWindows(s:WindowSpec,rows:Reading[],now:number) {
  if (!Number.isSafeInteger(now) || rows.length>10000 || new Set(rows.map(r=>r.id)).size!==rows.length) return null
  const anchors:Point[]=[],updates:Point[]=[],events:Event[]=[]
  const samples=new Map<string,Point[]>(),related=new Map<string,Event[]>()
  const identities=new Set<string>(),duplicates=new Set<string>(),unknownTimes=new Set<string>()
  let unclear=false
  const minute=60000
  for(const row of rows) {
    const v=row.values,kind=v[s.kind.key]
    if (v[s.batch.key]!==s.batchValue || ![s.origin,s.sync,s.event,s.sample].some(k=>k===kind)) continue
    const at=instant(v[kind===s.sample || kind===s.sync?s.read.key:s.at.key])
    const key=text(v[s.by.key])
    if (at===null) {
      if (kind===s.sample && key) unknownTimes.add(key)
      else if (kind===s.origin) anchors.push({row,at:0,valid:false})
      else unclear=true
      continue
    }
    if (at>now) continue
    const valid=s.states.includes(row.state) && inScope(row,s.where)
    const point={row,at,valid}
    if (kind===s.origin) anchors.push(point)
    if (kind===s.sync) updates.push(point)
    if (kind===s.sample && key) {
      const list=samples.get(key)??[]
      list.push(point)
      samples.set(key,list)
    }
    if (kind!==s.event) continue
    const action=text(v[s.action.key])
    if (!key) { unclear=true; continue }
    if (identities.has(key)) duplicates.add(key)
    identities.add(key)
    const targets=[...new Set(s.targets.map(f=>text(v[f.key])).filter(t=>t!==undefined))]
    const e={...point,key,action:action??'',targets,valid:valid && !!action &&
      s.action.fieldType.kind==='choice' && s.action.fieldType.options.includes(action)}
    events.push(e)
    for(const id of targets) {
      const list=related.get(id)??[]
      list.push(e)
      related.set(id,list)
    }
  }
  const chronological=(a:Point,b:Point)=>a.at-b.at
  for (const list of samples.values()) list.sort(chronological)
  events.sort(chronological)
  updates.sort(chronological)
  for (const list of related.values()) list.sort(chronological)
  const anchor=anchors.length===1 && anchors[0].valid?anchors[0]:undefined
  const latest=updates.at(-1)
  const sync=latest && updates.at(-2)?.at!==latest.at?latest:undefined

  function compare(event:Event,target:string):Comparison {
    const deadline=event.at+s.afterMinutes*minute,closed=now>=deadline
    const result:Comparison={target,deadline,closed,phase:'ambiguous',delta:[],overlap:[]}
    if (unknownTimes.has(target)) return result
    const points=samples.get(target)??[]
    // The event instant itself belongs to neither side. A later ineligible
    // reading cannot be replaced with an older, more convenient one.
    const i=bound(points,event.at,true)-1,j=bound(points,deadline)-1
    const left=i>=0 && points[i].at>=event.at-s.beforeMinutes*minute ? points[i] : undefined
    const right=j>=0 && points[j].at>event.at ? points[j] : undefined
    if (left && left.at===points[i-1]?.at || right && right.at===points[j-1]?.at) return result
    result.before=left?.row.id
    result.after=right?.row.id
    const usable=(p:Point)=>p.valid && p.row.values[s.unit.key]===s.unitValue
    if (left && !usable(left) || right && !usable(right)) result.phase='partial'
    else if (!left) result.phase='baseline'
    else if (!right) result.phase=closed?'missed':'waiting'
    else {
      result.phase='observed'
      result.delta=s.metrics.map(f=>{
        const a=left.row.values[f.key],b=right.row.values[f.key]
        return unsignedCount(a) && unsignedCount(b) ? String(BigInt(b)-BigInt(a)) : null
      })
      const others=related.get(target)!
      const start=bound(others,left.at),end=bound(others,right.at)
      result.otherCount=end-start-1
      result.overlap=others.slice(start,Math.min(end,start+33)).filter(o=>o!==event).map(o=>o.row.id).slice(0,32)
    }
    return result
  }
  const actions=events.map(e=>({
    id:e.row.id,at:e.at,action:e.action,primary:text(e.row.values[s.targets[0].key]),valid:e.valid && !duplicates.has(e.key),
    comparisons:e.valid && !duplicates.has(e.key)?e.targets.map(id=>compare(e,id)):[]
  }))
  function period(label:string,start:number|undefined,minutes:number) {
    const end=start===undefined?undefined:start+minutes*minute
    const inside=start===undefined || end===undefined?[]:actions.slice(bound(events,start,true),bound(events,end,true)).reverse()
    const phase=start===undefined || end===undefined?'anchor':now<start?'upcoming':
      unclear || inside.some(e=>!e.valid || s.intersection?.includes(e.action) && !e.primary) || latest && (!sync || !sync.valid)?'partial':
      !sync || sync.at<start?'unread':sync.at<end?'open':'complete'
    const valid=inside.filter(e=>e.valid)
    const count=valid.length>0 || phase==='complete'?valid.length:null
    const counts=new Map<string,number>()
    for(const e of valid) counts.set(e.action,(counts.get(e.action)??0)+1)
    const sets=s.intersection?.map(k=>new Set(valid.filter(e=>e.primary && e.action===k).map(e=>e.primary)))
    const shared=sets && [...sets[0]].filter(id=>sets[1].has(id)).length
    return {label,start,end,phase,count,counts,actions:inside,shared:shared===0 && phase!=='complete'?null:shared}
  }
  const windows=s.ranges.flatMap(r=>{
    const start=r.start??anchor?.at
    const total=period(r.label,start,r.minutes*r.count)
    return r.count===1?[total]:[total,...Array.from({length:r.count},(_,i)=>
      period(r.label+' · '+(i+1),start===undefined?undefined:start+r.minutes*minute*i,r.minutes))]
  })
  return {windows,anchor:anchor?.row.id,sync:sync?.row.id,readAt:sync?.at}
}
