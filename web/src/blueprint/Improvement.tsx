import {useState} from 'react'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import type {ImprovementAction, ImprovementCase, ImprovementCommand, ImprovementView, Learning, Measure, MeasureRule, SampleWindow, TrialOrder} from './client'

type Copy=YearProps['t']
type Work={kind:'launch'}|{kind:'study'|'revise';item:ImprovementCase}
type Props={v:ImprovementView;t:Copy}
const date=(sec:number)=>new Date(sec*1000).toISOString().replace('T',' ').replace('.000Z',' UTC')
const text=(f:FormData,k:string)=>String(f.get(k)??'').trim()
const instant=(f:FormData,k:string)=>Date.parse(text(f,k)+'Z')/1000
const latest=(item:ImprovementCase)=>item.rounds[item.rounds.length-1]
const cadence=['weekly','monthly','quarterly'] as const

function Readings({m,t}:{m:Measure;t:Copy}){
  return <article className="bp-job">
    <strong>{t['im_'+m.verdict]}</strong>
    <span>{t.imSales} {m.revenue} · {t.imRate} {m.refund} / {m.revenue}</span>
    <span>{m.sample.events.length} {t.stEvents} · {m.duplicates} {t.stDuplicates}</span>
    {m.known?<span>{m.met?t.imMet:t.imMissed} · {m.within?t.imWithin:t.imOver}{!m.stable&&' · '+t.imWorse}</span>
      :<span role="alert">{m.mature?t.imInsufficient:t.imDelayWait}</span>}
    <small>{date(m.sample.start)} → {date(m.sample.end)}</small>
    <details><summary>{m.sample.evidence}</summary>
      {m.sample.events.map(e=><p key={e.event}>{e.event} · {date(e.at)} · {t.imSales} {e.revenue} · {t.imRefund} {e.refund}</p>)}
    </details>
  </article>
}

function History({v,t}:{v:ImprovementView;t:Copy}){
  return <aside>
    <h2>{t.imHistory} · {v.cases.length}</h2>
    {v.cases.slice().reverse().map(item=><section key={item.rounds[0].stamp.revision}>
      <h3>{item.target.result} · v{item.target.plan}</h3>
      <p>{t.imTarget} {item.target.target} {item.target.unit} · {item.target.source} · {t['im_'+item.rule.cadence]}</p>
      <p>{t.imLimit} {item.rule.refundBps} · {t.imDelay} {item.rule.delaySeconds} · {t.imMinimum} {item.rule.minimum}</p>
      <strong>{t.imBaseline}</strong>
      <Readings m={item.baseline} t={t}/>
      {item.rounds.map(({order,stamp,dispatch,run,outcome},i)=>{
        const job=v.jobs.find(j=>j.key===order.key)
        return <section key={order.key}>
          <h3>{t.imRound} {i+1} · {order.meeting} · #{stamp.revision}</h3>
          <p>{t.imOwner} {item.target.owner} · {t.imDue} {date(order.due)}</p>
          <dl>{(['cause','hypothesis','strategy'] as const).map(k=>
            <div key={k}><dt>{t['im_'+k]}</dt><dd>{order[k]}</dd></div>)}</dl>
          {job?.escalatedAt!=null&&<p role="alert">{t.imEscalated} {date(job.escalatedAt)}</p>}
          <details open={!outcome}>
            <summary>{job?.report?.ticket??(job?.ready?t.imReady:t.imUnchecked)}</summary>
            <p>{t.imFlow} v{order.version} · correct · meeting-{order.key} · 0</p>
            <p>{t.ctlRun} <code>{run}</code> · {dispatch}</p>
            <p>{t.imOpened} {stamp.subject} · {date(stamp.at)}</p>
            {job?.report&&<p>Guild · {job.report.state} · {job.report.evidence}</p>}
            {job?.executedAt!=null?<p>{t.imDone} {date(job.executedAt)}</p>:!outcome&&<p>{job?.failed?t.imFailed:t.imProof}</p>}
          </details>
          {outcome&&<>
            <Readings m={outcome.after} t={t}/>
            <p>{outcome.meeting} · {outcome.lesson}</p>
            <strong>{t['imAct_'+outcome.decision]} · {date(outcome.stamp.at)}</strong>
            <p>{outcome.stamp.subject} · #{outcome.stamp.revision}</p>
          </>}
        </section>
      })}
    </section>)}
  </aside>
}

function windowInput(f:FormData,count:number):SampleWindow{
  return {start:instant(f,'start'),end:instant(f,'end'),evidence:text(f,'evidence'),
    events:Array.from({length:count},(_,i)=>({event:text(f,'event'+i),at:instant(f,'at'+i),
      revenue:Number(f.get('revenue'+i)),refund:Number(f.get('refund'+i))}))}
}
function orderInput(f:FormData):TrialOrder{
  return {key:text(f,'key'),meeting:text(f,'meeting'),cause:text(f,'cause'),hypothesis:text(f,'hypothesis'),
    strategy:text(f,'strategy'),version:Number(f.get('version')),due:instant(f,'due')}
}
function Samples({count,resize,t}:{count:number;resize:(n:number)=>void;t:Copy}){
  return <section>
    <h3>{t.imWindow}</h3>
    <p>{t.imDedup}</p>
    <div className="bp-fields">
      <label>{t.imStart}<input type="datetime-local" step="1" name="start" required/></label>
      <label>{t.imEnd}<input type="datetime-local" step="1" name="end" required/></label>
    </div>
    <label>{t.imEvidence}<input name="evidence" required/></label>
    {Array.from({length:count},(_,i)=><div key={i} className="bp-fields">
      <label>{t.acEvent} {i+1}<input name={'event'+i} required/></label>
      <label>{t.imAt}<input name={'at'+i} type="datetime-local" step="1" required/></label>
      <label>{t.imSales}<input name={'revenue'+i} type="number" required min={1} max={Number.MAX_SAFE_INTEGER}/></label>
      <label>{t.imRefund}<input name={'refund'+i} type="number" required min={0} max={Number.MAX_SAFE_INTEGER}/></label>
    </div>)}
    <div className="bp-toolbar">
      <button type="button" onClick={()=>resize(count+1)}>{t.imAdd}</button>
      <button type="button" disabled={!count} onClick={()=>resize(count-1)}>{t.imRemove}</button>
    </div>
  </section>
}

function Editor({v,t,work,submit,clear}:{work:Work;submit:(a:ImprovementAction)=>void;clear:()=>void}&Props){
  const [count,setCount]=useState(1)
  const [goal,setGoal]=useState(v.targets[0]?.goal)
  const target=work.kind==='launch'?v.targets.find(x=>x.goal===goal):work.item.target
  if(!target)return <p>{t.imNoTarget}</p>
  return <form onChange={clear} onSubmit={e=>{
    e.preventDefault()
    const f=new FormData(e.currentTarget)
    if(work.kind==='study'){
      submit({kind:'study',key:latest(work.item).order.key,meeting:text(f,'meeting'),lesson:text(f,'lesson'),
        after:windowInput(f,count),decision:'reopen'})
    }else if(work.kind==='revise'){
      submit({kind:'revise',previous:latest(work.item).order.key,order:orderInput(f)})
    }else{
      const rule:MeasureRule={cadence:text(f,'cadence') as MeasureRule['cadence'],minimum:Number(f.get('minimum')),
        delaySeconds:Number(f.get('delay')),refundBps:Number(f.get('limit'))}
      submit({kind:'launch',goal:target.goal,plan:target.plan,rule,before:windowInput(f,count),order:orderInput(f)})
    }
  }}>
    {work.kind==='launch'&&<label>{t.imGoal}<select name="goal" value={goal} onChange={e=>setGoal(e.target.value)}>
      {v.targets.map(g=><option key={g.goal} value={g.goal}>{g.result} · v{g.plan} · {g.goal}</option>)}
    </select></label>}
    <p>{t.imTarget} {target.target} {target.unit} · {target.source} · {t.imOwner} {target.owner}</p>
    {work.kind==='launch'&&<div className="bp-fields">
      <label>{t.imCadence}<select name="cadence">{cadence.map(c=><option key={c} value={c}>{t['im_'+c]}</option>)}</select></label>
      <label>{t.imMinimum}<input type="number" min={1} name="minimum" required/></label>
      <label>{t.imLimit}<input type="number" min={0} max={10000} name="limit" required/></label>
      <label>{t.imDelay}<input type="number" min={0} name="delay" required/></label>
    </div>}
    {work.kind==='study'&&<p>{t.imComparable} {work.item.baseline.sample.end-work.item.baseline.sample.start} s</p>}
    {work.kind!=='revise'&&<Samples count={count} resize={n=>{clear();setCount(n)}} t={t}/>}
    <label>{t.deskMeeting}<input name="meeting" required/></label>
    {work.kind==='study'?<label>{t.imLesson}<textarea name="lesson" required/></label>:<>
      <p>{t.imRoute}</p>
      <div className="bp-fields">
        <label>{t.deskAgendaKey}<input name="key" required maxLength={48} pattern="[a-z][a-z0-9_]*"/></label>
        <label>{t.imFlow}<input type="number" min={1} name="version" required/></label>
        <label>{t.imDue} (UTC)<input type="datetime-local" step="1" name="due" required/></label>
      </div>
      {['cause','hypothesis','strategy'].map(k=><label key={k}>{t['im_'+k]}<textarea name={k} required/></label>)}
    </>}
    <button>{t.imPreview}</button>
  </form>
}

function Workbench({v,t,check,commit,clear,draft}:Props&{
  check:(c:ImprovementCommand)=>void;commit:(c:ImprovementCommand)=>void;clear:()=>void;
  draft?:{input:ImprovementCommand;result:Measure}
}){
  const options:Work[]=v.canOpen?[{kind:'launch'}]:[]
  for(const item of v.cases){
    const r=latest(item)
    const job=v.jobs.find(j=>j.key===r.order.key)
    if(v.canReview&&!r.outcome&&job?.executedAt!=null)options.push({kind:'study',item})
    if(v.canOpen&&(job?.failed||r.outcome?.decision==='reopen'||r.outcome?.decision==='continue'))options.push({kind:'revise',item})
  }
  const [index,choose]=useState(0)
  const work=options[index]
  if(!work)return <p>{t.imReadOnly}</p>
  const action=draft?.input.action
  const decision=(value:Learning)=>{
    if(draft&&action?.kind==='study')commit({...draft.input,action:{...action,decision:value}})
  }
  return <>
    <nav className="bp-toolbar" aria-label={t.imActions}>{options.map((x,i)=><button key={i} aria-pressed={index===i}
      onClick={()=>{clear();choose(i)}}>{t['im_'+x.kind]} {x.kind!=='launch'&&latest(x.item).order.key}</button>)}</nav>
    <Editor key={index} v={v} t={t} work={work} clear={clear}
      submit={a=>check({year:v.year,edition:v.edition,expectedRevision:v.revision,action:a})}/>
    {draft&&<section aria-live="polite">
      <Readings m={draft.result} t={t}/>
      <div className="bp-toolbar">
        {(action?.kind==='revise'||action?.kind==='launch'&&draft.result.verdict==='correction')&&
          <button className="primary-button" onClick={()=>commit(draft.input)}>{t.imAssign}</button>}
        {action?.kind==='study'&&draft.result.verdict==='reopen'&&<button onClick={()=>decision('reopen')}>{t.imAct_reopen}</button>}
        {action?.kind==='study'&&draft.result.verdict==='pass'&&(['adopt','withdraw','continue'] as const).map(d=>
          <button key={d} onClick={()=>decision(d)}>{t['imAct_'+d]}</button>)}
      </div>
    </section>}
  </>
}

export function Improvement(props:YearProps){
  const {t}=props
  const {view,toolbar,disabled,commit,check,clear,draft}=useAnnual(props,(c,y)=>c.improvement(y),
    (c,k,b:ImprovementCommand)=>c.improve(k,b),(c,b)=>c.measure(b))
  return <main className="shell blueprint bp-plan bp-desk">
    <div className="bp-title"><h1>{t.improvement}</h1>
      {['strategy','controls','desk'].map(k=><a key={k} href={'?organization='+encodeURIComponent(props.org)+'&'+k+'=1'}>{t[k]}</a>)}
      <a href="?">{t.companies}</a>
    </div>
    {toolbar}<p>{t.imNotice}</p>
    {view&&<div className="bp-grid">
      <fieldset className="wf-work" key={view.year+'-'+view.revision} disabled={disabled}>
        <Workbench v={view} t={t} check={check} commit={commit} clear={clear} draft={draft}/>
      </fieldset>
      <History v={view} t={t}/>
    </div>}
  </main>
}
