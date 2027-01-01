import { useEffect, useRef, useState } from 'react'
import { BlueprintError, blueprintClient, foundingTerms } from './client'
import type { Charter, GovernanceAction, GovernanceView, Motion, Proposal } from './client'

type Copy=Record<string,string>
type Send=(action:GovernanceAction)=>void
type Operation={key:string;revision:number;action:GovernanceAction}
const date=(n:number)=>new Date(n*1000).toLocaleString()
const read=(form:FormData,name:string)=>String(form.get(name)??'').trim()
const seconds=(form:FormData,name:string)=>read(form,name)?Math.floor(Date.parse(read(form,name))/1000):0
const pretty=(value:unknown)=>JSON.stringify(value,null,2)

function Terms({charter:c,t}:{charter:Charter;t:Copy}) {
  return <>
    <h3>{c.purpose}</h3>
    <p>{c.scope} · {c.jurisdiction} · {c.legalBasis}</p>
    <p>{t.govReviewer} · {c.reviewer}</p>
    <dl>{c.holdings.map(h=><div key={h.subject}><dt>{h.units} · {h.class}</dt><dd>{h.subject}</dd></div>)}</dl>
    {c.assemblies.map(b=><details key={b.key}>
      <summary>{b.key} · {t.govQuorum} {b.procedure.quorum} · {t.govThreshold} {b.procedure.numerator}/{b.procedure.denominator}</summary>
      <p>{b.convener}</p>
      <pre>{pretty(b)}</pre>
    </details>)}
    {c.controls&&<details><summary>{t.controls} · {c.controls.rules.length}</summary><pre>{pretty(c.controls)}</pre></details>}
    {c.articles.map(a=><details key={a.key}>
      <summary>{a.level} · {a.action} → {a.limit} {a.assembly}</summary>
      <p>{a.key} · {a.text}</p>
      <p>{a.source} · {a.owner}</p>
    </details>)}
  </>
}

function Convene({view,t,send}:{view:GovernanceView;t:Copy;send:Send}) {
  const original=view.book.editions.find(e=>e.version===view.active)?.charter
  const [kind,select]=useState<Proposal['kind']>('charter')
  const [draft,setDraft]=useState(original?pretty(original):'')
  const [invalid,error]=useState(false)
  const holder=(name:string,title:string)=><label>{title}
    <select name={name} required>{original?.holdings.map(h=><option key={h.subject} value={h.subject}>{h.subject} · {h.units}</option>)}</select>
  </label>
  if(view.book.editions.length!==0 && view.book.editions.at(-1)?.version!==view.active)return null
  if(original?!original.assemblies.some(b=>b.convener===view.subject):!view.creator)return null
  return <>
    <h2>{original?t.govPropose:t.govFound}</h2>
    {!original && <form onSubmit={e=>{
      e.preventDefault()
      const f=new FormData(e.currentTarget)
      const model=read(f,'model') as 'sole'|'partners'|'board'
      const people=read(f,'people').split(/\s+/)
      if(people[0]!==view.subject||people.length!==({sole:1,partners:2,board:3})[model]){
        error(true);return
      }
      error(false)
      setDraft(pretty(foundingTerms(model,people,read(f,'reviewer'))))
    }}>
      <label>{t.govFound}<select name="model">
        <option value="sole">{t.govSole} · 1</option>
        <option value="partners">{t.govPartners} · 2</option>
        <option value="board">{t.govBoard} · 3</option>
      </select></label>
      <label>{t.govOwners}<textarea required name="people" defaultValue={view.subject}/></label>
      <label>{t.govReviewer}<input required name="reviewer"/></label>
      <button>{t.govBuild}</button>
    </form>}
    {invalid && <p role="alert">{t.govInvalid}</p>}
    {(original||draft) && <form onSubmit={e=>{
      e.preventDefault()
      const f=new FormData(e.currentTarget)
      let proposal:Proposal
      switch(kind) {
        case 'charter':
          try { proposal={kind,document:JSON.parse(draft),effectiveAt:seconds(f,'effectiveAt')} }
          catch { error(true);return }
          break
        case 'mandate': proposal={kind,action:read(f,'action'),text:read(f,'text'),executor:read(f,'executor')};break
        case 'issue': proposal={kind,to:read(f,'to'),units:Number(read(f,'units'))};break
        case 'transfer': proposal={kind,from:read(f,'from'),to:read(f,'to'),units:Number(read(f,'units'))};break
      }
      error(false)
      send({kind:'convene',base:view.active,proposal,opens:seconds(f,'opens'),closes:seconds(f,'closes'),written:f.has('written')})
    }}>
      {original && <label>{t.govProposal}<select name="kind" value={kind} onChange={e=>select(e.target.value as Proposal['kind'])}>
        <option value="charter">{t.govCharter}</option><option value="issue">{t.govIssue}</option>
        <option value="transfer">{t.govTransfer}</option><option value="mandate">{t.govMandate}</option>
      </select></label>}
      {kind==='charter' && <>
        <p>{t.govRequirements}</p>
        <label>{t.govTerms}<textarea className="bp-code" required name="document" value={draft} onChange={e=>setDraft(e.target.value)}/></label>
        <label>{t.govWhen}<input type="datetime-local" name="effectiveAt"/></label>
      </>}
      {kind==='mandate' && <>
        <label>{t.govAction}<input name="action" required/></label>
        <label>{t.govText}<textarea name="text" required/></label>
        <label>{t.govExecutor}<input name="executor" required/></label>
      </>}
      {kind==='transfer' && holder('from',t.govFrom)}
      {(kind==='issue'||kind==='transfer') && <>
        {holder('to',t.govTo)}
        <label>{t.govUnits}<input type="number" min="1" max="4294967295" required name="units"/></label>
      </>}
      <label>{t.govOpens}<input type="datetime-local" name="opens"/></label>
      <label>{t.govCloses}<input required type="datetime-local" name="closes"/></label>
      <label className="bp-check"><input type="checkbox" name="written"/>{t.govWritten}</label>
      <button>{t.govPropose}</button>
    </form>}
  </>
}

function Ballot({m,t,subject,send}:{m:Motion;t:Copy;subject:string;send:Send}) {
  const motion=m.id
  const result=m.outcome
  const task=result?.task
  const stillOpen=!result&&!m.withdrawnAt
  const active=stillOpen&&m.author===subject
  const proxy=m.proxies.find(p=>p.agent===subject)
  const principal=proxy?.principal??subject
  const eligible=stillOpen&&m.electorate.some(p=>p.subject===principal)&&!m.votes.some(v=>v.principal===principal)
  const evidence=(kind:'report'|'review')=><form onSubmit={e=>{
    e.preventDefault()
    send({kind,motion,evidence:read(new FormData(e.currentTarget),'evidence')})
  }}>
    <label>{t.govEvidence}<input required name="evidence"/></label>
    <button>{kind==='report'?t.govAgentReport:t.govReview}</button>
  </form>
  return <details open={stillOpen||!!task&&!task.report}>
    <summary>{t.govProposal} #{m.id} · {m.assembly??t.govFound} · {m.withdrawnAt?t.govWithdrawn:result?result.count.passed?t.govPassed:t.rejected:t.awaiting}</summary>
    <p>{t.govRecord} {date(m.at)} · {m.author} · {m.base?'v'+m.base:t.govFound}</p>
    <p>{t.govVote} · {date(m.opens)} → {date(m.closes)} {m.written&&t.govWritten}</p>
    <p>{t.govQuorum} {m.procedure.quorum} · {t.govThreshold} {m.procedure.numerator}/{m.procedure.denominator}
      · {m.procedure.weighted?t.govUnits:t.govPeople}
      {m.procedure.vetoClass&&' · '+t.govVeto+' '+m.procedure.vetoClass}</p>
    {m.proposal.kind==='charter'?<>
      {m.proposal.effectiveAt>0 && <p>{t.govEffective} {date(m.proposal.effectiveAt)}</p>}
      <Terms charter={m.proposal.document} t={t}/>
    </>:<pre>{pretty(m.proposal)}</pre>}
    {m.review&&<p>{t.govReview} · {m.review.actor} · {m.review.evidence}</p>}
    {stillOpen&&m.proposal.kind==='charter'&&m.proposal.document.reviewer===subject&&!m.review&&evidence('review')}
    <h3>{t.govCount}</h3>
    {m.electorate.map(s=>{
      const vote=m.votes.find(v=>v.principal===s.subject)
      const agent=m.proxies.find(p=>p.principal===s.subject)
      return <p key={s.subject}>{s.subject} · {s.class} · {t.govWeight} {s.weight}
        {agent&&<><br/>{t.govDelegate} {agent.agent} · {date(agent.until)}</>}
        {vote&&<><br/><strong>{t['govVote_'+vote.choice]}</strong> · {vote.actor} · {date(vote.at)}</>}
      </p>
    })}
    {eligible && <>
      <p>{t.govPrincipal} {principal}</p>
      <div className="bp-toolbar">{(['yes','no','abstain','recuse'] as const).map(choice=>
        <button key={choice} disabled={!!proxy&&choice==='recuse'} onClick={()=>send({kind:'vote',motion,principal,choice})}>{t['govVote_'+choice]}</button>)}</div>
      {!proxy&&m.procedure.proxy&&!m.proxies.some(p=>p.principal===subject)&&<form onSubmit={e=>{
        e.preventDefault()
        const f=new FormData(e.currentTarget)
        send({kind:'delegate',motion,agent:read(f,'agent'),until:seconds(f,'until')})
      }}>
        <label>{t.govAgent}<input name="agent" required/></label>
        <label>{t.govUntil}<input name="until" required type="datetime-local"/></label>
        <button>{t.govDelegate}</button>
      </form>}
    </>}
    {active&&<div className="bp-toolbar">
      <button onClick={()=>send({kind:'conclude',motion})}>{t.govConclude}</button>
      <button onClick={()=>send({kind:'withdraw',motion})}>{t.govWithdraw}</button>
    </div>}
    {result&&<p>v{result.version} · {date(result.at)} · {t.govVote_yes} {result.count.yes}/{result.count.eligible} · {t.govVote_no} {result.count.no} · {t.govQuorum} {result.count.participants}/{m.procedure.quorum} {result.count.veto&&t.govVeto}</p>}
    {task&&<>
      <h3>{t.govTask} #{task.id}</h3>
      <p>{task.executor} · {t.govSignature}</p>
      {task.report?<p>{task.report.evidence} · {date(task.report.at)} · {task.report.actor}</p>:task.executor===subject&&evidence('report')}
    </>}
  </details>
}

export function Governance({subject,org,hosted,t}:{subject:string;org:string;hosted:boolean;t:Copy}) {
  const [view,show]=useState<GovernanceView>()
  const [status,message]=useState('')
  const [pending,remember]=useState<Operation>()
  const [busy,lock]=useState(false)
  const [asOf,setTime]=useState<number>()
  const active=useRef<AbortController|undefined>(undefined)
  async function request(at?:number,op?:Operation) {
    active.current?.abort()
    const controller=new AbortController()
    active.current=controller
    const client=blueprintClient(subject,org,controller.signal,fetch,hosted)
    let saved=false
    lock(true)
    message('')
    try{
      if(op){
        const r=await client.govern(op.key,op.revision,op.action)
        if(controller.signal.aborted)return
        remember(undefined)
        saved=true
        message(t.committed+' #'+r.revision)
      }
      const updated=await client.governance(at)
      if(controller.signal.aborted)return
      show(updated)
      setTime(at)
    }catch(error){
      if(controller.signal.aborted)return
      const failure=error instanceof BlueprintError?error:null
      if(!op||saved||failure&&([401,403,404].includes(failure.status)||failure.message==='account_changed'))show(undefined)
      if(op&&!saved&&(!failure||failure.status>=500))remember(op)
      else remember(undefined)
      const reason=failure?.status===403?t.govDenied:failure?.problems.length?
        failure.problems.map(p=>p.path+' '+(t[p.code]??p.code)).join(' · '):t[failure?.message??'network']??t.network
      message((saved?t.committed+' · ':'')+reason)
    }finally{if(!controller.signal.aborted)lock(false)}
  }
  useEffect(()=>{
    void request()
    return ()=>active.current?.abort()
  },[subject,org,hosted])
  const effective=view?.book.editions.find(e=>e.version===view.active)
  const send:Send=action=>{
    if(view&&!pending&&!busy)void request(undefined,{key:crypto.randomUUID(),revision:view.revision,action})
  }
  return <main className="shell blueprint bp-plan">
    <div className="bp-title"><h1>{t.governance}</h1><a href="?">{t.companies}</a></div>
    <p>{org} · {subject}</p>
    <form className="bp-toolbar" onSubmit={e=>{
      e.preventDefault()
      void request(seconds(new FormData(e.currentTarget),'at'))
    }}>
      <label>{t.govHistory} <input name="at" type="datetime-local" step="1" required/></label>
      <button disabled={busy||!!pending}>{t.govHistory}</button>
      <button disabled={busy||!!pending} type="button" onClick={()=>void request()}>{t.reload}</button>
    </form>
    {status&&<p role="status">{status}</p>}
    {pending&&<div className="bp-job">{t.unresolved} <code>{pending.key}</code>
      <button disabled={busy} onClick={()=>void request(undefined,pending)}>{t.retry}</button></div>}
    {busy&&<progress/>}
    {view&&<fieldset className="bp-grid wf-work" disabled={busy||!!pending||asOf!=null}>
      <section>
        <h2>{asOf!=null?date(asOf):t.govCurrent} {effective&&'v'+effective.version}</h2>
        {effective?<><p>{t.govPublished} {date(effective.publishedAt)} · {t.govEffective} {date(effective.effectiveAt)}</p>
          <Terms charter={effective.charter} t={t}/></>:<p>{t.govNoVersion}</p>}
        {asOf==null&&<Convene key={view.active??'found'} view={view} t={t} send={send}/>}
      </section>
      <section><h2>{t.govCount} · Orbit #{view.revision}</h2>
        {asOf!=null?<p>{effective?t.govProposal+' #'+effective.motion:t.none}</p>:
          view.book.motions.slice().reverse().map(m=><Ballot key={m.id} m={m} t={t} subject={subject} send={send}/>)}
      </section>
    </fieldset>}
  </main>
}
