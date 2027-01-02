import type { DecisionRecord, DecisionRow, DecisionTable, FlowSignal, Seat, Verdict } from './client'

type Copy = Record<string,string>
const fresh = (): Seat => ({ role:'',principal:'' })
const replace = <T,>(items:T[], at:number, value:T) => items.map((v,i) => i===at ? value : v)
const omit = <T,>(items:T[], at:number) => items.filter((_,i) => i!==at)

function Seats({ t, rule, save }:{ t:Copy; rule:Extract<Verdict,{kind:'review'}>; save:(v:Verdict)=>void }) {
  const { seats } = rule
  const configure = (next:typeof rule) => save({ ...next, quorum:next.serial || next.veto ? next.seats.length : next.quorum })
  const update = (next:Seat[]) => configure({ ...rule,seats:next })
  return <>
    <div className="bp-fields">
      {(['serial','veto'] as const).map(k=><label key={k} className="bp-check">
        <input type="checkbox" checked={rule[k]} onChange={e=>configure({...rule,[k]:e.target.checked})}/>{t[k]}
      </label>)}
      <label>{t.requiredVotes}<input type="number" min={1} max={seats.length} disabled={rule.serial || rule.veto} value={rule.quorum}
        onChange={e=>save({...rule,quorum:Number(e.target.value)})}/></label>
    </div>
    {seats.map((s,i)=>{
      const patch = (v:Partial<Seat>) => update(replace(seats,i,{...s,...v}))
      const d=s.delegate
      return <div key={i} className="bp-fields">
        <label>{i+1} · {t.flow_role}<input value={s.role} onChange={e=>patch({role:e.target.value})}/></label>
        <label>{t.flow_subject}<input value={s.principal} onChange={e=>patch({principal:e.target.value})}/></label>
        <label>{t.delegatePerson}<input value={d?.subject ?? ''} onChange={e=>patch({delegate:e.target.value ? {start:0,until:0,...d,subject:e.target.value}:null})}/></label>
        {d && (['start','until'] as const).map(k=><label key={k}>{t['delegate_'+k]}<input type="number" min={0} value={d[k]}
          onChange={e=>patch({delegate:{...d,[k]:Number(e.target.value)}})}/></label>)}
        <button disabled={seats.length===1} onClick={()=>update(omit(seats,i))}>{t.remove}</button>
      </div>
    })}
    <button onClick={()=>update([...seats,fresh()])}>{t.addSeat}</button>
  </>
}

export function DecisionEditor({ t, table, save }:{ t:Copy; table:DecisionTable; save:(v:DecisionTable)=>void }) {
  const { rows }=table
  return <section>
    <p>{t.decisionGuide}</p>
    <p>{t.effectHelp}</p>
    <div className="bp-fields">
      <label>{t.targetAction}<input value={table.action} onChange={e=>save({...table,action:e.target.value})}/></label>
      <label>{t.effect_local}<select value={table.simulation??'unavailable'} onChange={e=>save({...table,simulation:e.target.value as DecisionTable['simulation']})}>
        {['unavailable','local','localCorrection'].map(s=><option key={s} value={s}>{s==='unavailable'?t.simulationOff:t['effect_'+s]}</option>)}
      </select></label>
      {(['seconds','validUntil'] as const).map(k=><label key={k}>{t['flow_'+k]}<input type="number" min={1} value={table[k]}
        onChange={e=>save({...table,[k]:Number(e.target.value)})}/></label>)}
    </div>
    {rows.map((row,i)=>{
      const patch=(v:Partial<DecisionRow>)=>save({...table,rows:replace(rows,i,{...row,...v})})
      const {conditions,verdict}=row
      return <section key={i}>
        <div className="bp-fields">
          <label>{t.flow_key}<input value={row.key} onChange={e=>patch({key:e.target.value})}/></label>
          {(['priority','minimum','ceiling'] as const).map(k=><label key={k}>{t[k]}<input type="number" min={0} value={row[k] ?? ''}
            onChange={e=>patch({[k]:k==='ceiling' && !e.target.value ? null:Number(e.target.value)})}/></label>)}
          <label>{t.verdict}<select value={verdict.kind} onChange={e=>patch({verdict:e.target.value==='review'
            ? {kind:'review',serial:false,veto:false,quorum:1,seats:[fresh()]} : {kind:e.target.value as 'permit'|'deny'|'escalate'|'evidence'}})}>
            {['deny','permit','evidence','escalate','review'].map(k=><option key={k} value={k}>{t['flow_'+k]}</option>)}
          </select></label>
        </div>
        {conditions.map(({field,test},j)=>{
          const apply=(next:typeof conditions[number])=>patch({conditions:replace(conditions,j,next)})
          return <div key={j} className="bp-fields">
            <label>{t.fact}<input value={field} onChange={e=>apply({field:e.target.value,test})}/></label>
            <label>{t.factTest}<select value={test.kind} onChange={e=>apply({field,test:e.target.value==='equal'?{kind:'equal',value:''}:{kind:e.target.value as 'missing'|'null'}})}>
              {['equal','null','missing'].map(k=><option key={k} value={k}>{t['fact_'+k]}</option>)}
            </select></label>
            {test.kind==='equal' && <label>{t.fact_equal}<input value={test.value} onChange={e=>apply({field,test:{...test,value:e.target.value}})}/></label>}
            <button onClick={()=>patch({conditions:omit(conditions,j)})}>{t.remove}</button>
          </div>
        })}
        <button onClick={()=>patch({conditions:[...conditions,{field:'',test:{kind:'missing'}}]})}>{t.addFact}</button>
        {verdict.kind==='review' && <Seats t={t} rule={verdict} save={v=>patch({verdict:v})}/>}
        <button disabled={rows.length===1} onClick={()=>save({...table,rows:omit(rows,i)})}>{t.removeRule}</button>
      </section>
    })}
    <button onClick={()=>save({...table,rows:[...rows,{key:'rule_'+(rows.length+1),priority:0,minimum:0,conditions:[],verdict:{kind:'deny'}}]})}>{t.addRule}</button>
  </section>
}

export function DecisionHistory({ t, record, table, send, revoke }:{
  t:Copy; record:DecisionRecord; table?:DecisionTable; send:(s:FlowSignal,author:string)=>void; revoke?:(activation:number)=>void
}) {
  const {binding:b,status,answers}=record
  const v=table?.rows.find(r=>r.key===record.selected)?.verdict
  return <section>
    <b>{t.flow_decision} · {t['flow_'+record.reason] ?? record.reason}</b>
    <p>{t.hits} {record.hits.join(' · ') || '—'} → {record.selected ?? '—'}</p>
    <p>v{b.version} · {b.step} · {b.subject} · {b.object} · {b.action} · {b.amountMinor}</p>
    <p>{t.deadline} {new Date(b.deadline*1000).toLocaleString()} · <code style={{overflowWrap:'anywhere'}}>{b.digest}</code></p>
    {answers.map(a=><p key={a.seat}>{a.seat+1} · {a.subject} · {a.approved?t.yesVote:t.noVote} · {new Date(a.at*1000).toLocaleString()}</p>)}
    {status==='waiting' && v?.kind==='review' && v.seats.map((s,seat)=>answers.some(a=>a.seat===seat)?null:
      <div className="bp-toolbar" key={seat}>
        <b>{s.role} · {s.principal} {s.delegate && '→ '+s.delegate.subject}</b>
        {(revoke || !s.delegate ? [s.principal]:[s.principal,s.delegate.subject]).map(person=>
          [true,false].map(approved=><button key={person+approved} disabled={v.serial && seat!==answers.length}
            onClick={()=>send({kind:'decide',reply:{binding:b,seat,approved}},person)}>
            {!revoke && person+' · '}{approved?t.yesVote:t.noVote}</button>))}
      </div>)}
    {record.revokedBy && <p>{t.flow_revoked} · {record.revokedBy}</p>}
    {revoke && ['waiting','allowed'].includes(status) && <button onClick={()=>revoke(b.activation)}>{t.revokeDecision}</button>}
  </section>
}
