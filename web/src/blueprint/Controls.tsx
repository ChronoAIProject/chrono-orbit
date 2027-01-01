import { useEffect, useRef, useState } from 'react'
import { BlueprintError, blueprintClient } from './client'
import type { ControlAction, ControlCommand, ControlView, DutyNeed, StopTarget } from './client'

type Copy = Record<string,string>
type Operation = {key:string; command:ControlCommand}
type Send = (action:ControlAction, need?:DutyNeed)=>void
type Panel = {view:ControlView;t:Copy;send:Send}
const read=(f:FormData,k:string)=>String(f.get(k)??'').trim()
const date=(n:number)=>new Date(n*1000).toLocaleString()
const amount=(t:Copy)=><label>{t.ctlAmount}<input type="number" name="amount" min="0" required max={Number.MAX_SAFE_INTEGER}/></label>
const reason=(t:Copy)=><label>{t.ctlReason}<input name="reason" required maxLength={200}/></label>

function Matrix({view,t,send}:Panel) {
  const [invalid,mark]=useState(false)
  const [selected,pick]=useState(view.rules[0]?.action)
  return <section>
    <h2>{t.ctlMatrix} v{view.edition}</h2>
    <nav className="bp-toolbar" aria-label={t.ctlAction}>{view.rules.map(r=>
      <button key={r.action} aria-pressed={selected===r.action} onClick={()=>pick(r.action)}>{r.action}</button>)}</nav>
    <p>{t.ctlLive}</p>
    {view.rules.filter(r=>r.action===selected).map(rule=><article key={rule.action}>
      <h3>{rule.action} · {rule.obligation === 'internal' ? t.ctlType_internal : t.ctlExternal + ' · ' + rule.obligation}</h3>
      <p>{t.ctlTerms} · {rule.perItem} / {rule.total}</p>
      <p>{[rule.separate&&t.ctlSeparate,rule.review&&t.ctlRole_review,rule.reversible&&t.ctlReversible,rule.lowImpact&&t.ctlLow].filter(Boolean).join(' · ')}</p>
      {rule.grants.map(g=><details key={g.key}>
        <summary>{t['ctlRole_'+g.role]} · {g.key} · {g.subject}</summary>
        <p>{date(g.from)} → {date(g.until)} · ≤ {g.amountMinor}</p>
        {g.via&&<p>{t.ctlVia} · {g.via}</p>}
        <p>{g.objects.join(' · ')}</p><pre>{JSON.stringify(g.need,null,2)}</pre>
      </details>)}
      {rule.grants.filter(g=>view.next.some(v=>v.action===rule.action&&v.object===null&&v.grant===g.key)).map(g=>
        <form key={g.key} onSubmit={e=>{
          e.preventDefault()
          const f=new FormData(e.currentTarget)
          const objects=read(f,'objects').split(/\r?\n/).map(s=>s.trim()).filter(Boolean)
          const run=read(f,'run')||null
          const emergency=Number(read(f,'exception'))||null
          if(!objects.length||objects.length>100||((run||emergency)&&objects.length!==1)){mark(true);return}
          mark(false)
          const entries=objects.map(object=>({object,amountMinor:Number(read(f,'amount')),run,emergency}))
          send({kind:'process',action:rule.action,grant:g.key,entries},g.need)
        }}>
          <label>{g.key} · {t.ctlCase}<textarea name="objects" required/></label>
          <small>{t.ctlBatch}</small>
          {amount(t)}
          <label>{t.ctlRun}<input name="run"/></label>
          <label>{t.ctlEmergencyId}<input type="number" min="1" name="exception"/></label>
          <button>{t.ctlSubmit}</button>
        </form>)}
    </article>)}
    {invalid&&<p role="alert">{t.ctlBatch}</p>}
  </section>
}

function Cases({view,t,send}:Panel){
  return <section>
    <h2>{t.ctlCases} · {view.book.cases.length}</h2>
    {view.book.cases.slice().reverse().map(c=>{
      const role=c.stage==='awaitApproval'?'approve':c.stage==='awaitReview'?'review':null
      const candidates=view.rules.find(r=>r.action===c.action)?.grants.filter(g=>
        view.next.some(v=>v.action===c.action&&v.object===c.item.object&&v.grant===g.key))
      return <details id={'case-'+c.action+'-'+c.item.object} key={JSON.stringify([c.action,c.item.object])} open={!!role}>
        <summary>{c.action} · {c.item.object} · {c.item.amountMinor} · {t['ctlStatus_'+c.stage]}</summary>
        {c.steps.map(s=><div key={s.revision}>
          <p>#{s.revision} · v{s.edition} · {date(s.at)} · {s.actor}</p>
          <p>{s.chain.map(g=>g.key).join(' ← ')}</p>
          <details><summary>{t.ctlEvidence}</summary><pre>{JSON.stringify(s,null,2)}</pre></details>
        </div>)}
        {candidates?.map(g=><button key={g.key} onClick={()=>send({kind:'process',action:c.action,grant:g.key,entries:[c.item]},g.need)}>
          {t['ctlRole_'+g.role]} · {g.key}
        </button>)}
      </details>
    })}
  </section>
}

function ResponsePanel({view,t,send}:Panel) {
  const [scope,choose]=useState<StopTarget['kind']>('company')
  const open=view.exposures.filter(x=>x.unresolved).map(x=>x.key)
  return <section>
    {view.officer&&<>
      <h2>{t.ctlStop}</h2>
      <form onSubmit={e=>{
        e.preventDefault()
        const f=new FormData(e.currentTarget)
        const target:StopTarget=scope==='flow'?{kind:scope,flow:read(f,'key')}:scope==='employee'?{kind:scope,agent:read(f,'key')}:{kind:scope}
        send({kind:'stop',target,reason:read(f,'reason')})
      }}>
        <label>{t.ctlScope}<select value={scope} onChange={e=>choose(e.target.value as StopTarget['kind'])}>
          <option value="company">{t.ctlCompany}</option><option value="employee">{t.ctlEmployee}</option><option value="flow">{t.ctlFlow}</option>
        </select></label>
        {scope!=='company'&&<label key={scope}>{scope==='flow'?t.ctlFlow:t.ctlEmployee}<input name="key" required/></label>}
        {scope==='employee'&&<p>{t.ctlStopWarning}</p>}
        {reason(t)}
        <button>{t.ctlStop}</button>
      </form>
      <h3>{t.ctlPending} · {open.length}</h3>
      <p>{t.ctlInventory}</p>
      {view.exposures.map(x=><p key={x.key}>{x.key} · {x.status} · {x.unresolved?t.ctlPending:t.ctlChecked} {x.references.join(' · ')}</p>)}
      {view.book.stops.slice().reverse().map(s=><article key={s.id}>
        <h3>#{s.id} · {date(s.at)} · {s.reason}</h3>
        <p>{s.actor} · {s.target.kind==='company'?t.ctlCompany:s.target.kind==='flow'?s.target.flow:s.target.agent}</p>
        {s.recovery?<pre>{JSON.stringify(s.recovery,null,2)}</pre>:<form onSubmit={e=>{
          e.preventDefault()
          send({kind:'resume',stop:s.id,disposition:read(new FormData(e.currentTarget),'disposition'),open})
        }}>
          <label>{t.ctlRisk}<input required name="disposition" maxLength={200}/></label>
          <button>{t.ctlResume}</button>
        </form>}
      </article>)}
      <h2>{t.ctlEmergency}</h2>
      <p>{t.ctlExceptionHint}</p>
      <form onSubmit={e=>{
        e.preventDefault()
        const f=new FormData(e.currentTarget)
        send({kind:'emergency',action:read(f,'action'),subject:read(f,'subject'),object:read(f,'object'),reason:read(f,'reason'),
          amountMinor:Number(read(f,'amount')),until:Math.floor(Date.parse(read(f,'until'))/1000)})
      }}>
        <label>{t.ctlAction}<select name="action" required><option value="">{t.ctlAction}</option>{view.rules.filter(r=>r.emergencyMax>0&&r.lowImpact&&r.reversible&&!r.review&&!r.separate&&r.obligation==='internal').map(r=><option key={r.action} value={r.action}>{r.action} · ≤ {r.emergencyMax}</option>)}</select></label>
        <label>{t.ctlActor}<input required name="subject"/></label>
        <label>{t.ctlCase}<input required name="object"/></label>
        {reason(t)}{amount(t)}
        <label>{t.ctlTiming}<input required name="until" type="datetime-local"/></label>
        <button>{t.ctlEmergency}</button>
      </form>
    </>}
    {view.book.emergencies.map(x=><details key={x.id}>
      <summary>#{x.id} · {x.object} · ≤ {x.amountMinor} · {t.ctlTiming} {date(x.until)}</summary>
      <pre>{JSON.stringify(x,null,2)}</pre>
    </details>)}
  </section>
}

export function Controls({subject,org,hosted,t}:{subject:string;org:string;hosted:boolean;t:Copy}){
  const [view,show]=useState<ControlView>()
  const [status,message]=useState('')
  const [pending,remember]=useState<Operation>()
  const [busy,lock]=useState(false)
  const active=useRef<AbortController|undefined>(undefined)
  const [selector,select]=useState<DutyNeed>()
  async function load(op?:Operation,need:DutyNeed|null=selector??null) {
    active.current?.abort()
    const controller=new AbortController()
    active.current=controller
    const client=blueprintClient(subject,org,controller.signal,fetch,hosted)
    let saved=false
    lock(true)
    message('')
    try{
      if(op){
        const receipt=await client.control(op.key,op.command)
        if(controller.signal.aborted)return
        saved=true
        remember(undefined)
        message(t.committed+' #'+receipt.revision)
      }
      const next=await client.controls(need??undefined)
      if(!controller.signal.aborted){show(next);select(need??undefined)}
    }catch(e){
      if(controller.signal.aborted)return
      const failure=e instanceof BlueprintError?e:null
      if(!op||saved||!failure||[401,403,404,503].includes(failure.status)||failure.message==='account_changed')show(undefined)
      remember(op&&!saved&&(!failure||failure.status>=500)?op:undefined)
      const error=failure?.status===403?t.ctlDenial:failure?.problems.length?
        failure.problems.map(p=>p.path+' '+p.code).join(' · '):t[failure?.message??'network']??failure?.message??t.network
      message((saved?t.committed+' · ':'')+error)
    }finally{if(!controller.signal.aborted)lock(false)}
  }
  useEffect(()=>{void load();return ()=>active.current?.abort()},[subject,org,hosted])
  useEffect(()=>{
    if(view && location.hash.startsWith('#case-')){
      document.getElementById(location.hash.slice(1))?.scrollIntoView({block:'center'})
    }
  },[view])
  const send:Send=(action,need={scope:'controls'})=>{
    if(view&&!pending&&!busy)void load({key:crypto.randomUUID(),command:{action,need,expectedRevision:view.revision,edition:view.edition}})
  }
  return <main className="shell blueprint bp-plan">
    <div className="bp-title"><h1>{t.controls}</h1><a href="?">{t.companies}</a>
      <a href={'?organization='+encodeURIComponent(org)+'&governance=1'}>{t.governance}</a>
    </div>
    <p>{org} · {subject} {view&&' · Orbit #'+view.revision}</p>
    <button disabled={busy||!!pending} onClick={()=>void load(undefined,null)}>{t.reload}</button>
    {view?.selectors.map(s=><button key={JSON.stringify(s)} disabled={busy||!!pending} onClick={()=>void load(undefined,s)}>
      {t.ctlVerify} · {s.scope} · {s.position??s.node} · v{s.version}
    </button>)}
    {status&&<p role="status">{status}</p>}
    {pending&&<div className="bp-job">{t.unresolved} <code>{pending.key}</code>
      <button disabled={busy} onClick={()=>void load(pending)}>{t.retry}</button></div>}
    {busy&&<progress/>}
    {view&&<fieldset key={view.revision} className="bp-grid wf-work" disabled={busy||!!pending}>
      <div>
        <Matrix key={JSON.stringify(selector)} view={view} t={t} send={send}/>
        {(view.officer||view.book.emergencies.length>0)&&<ResponsePanel view={view} t={t} send={send}/>}
      </div>
      <Cases view={view} t={t} send={send}/>
    </fieldset>}
  </main>
}
