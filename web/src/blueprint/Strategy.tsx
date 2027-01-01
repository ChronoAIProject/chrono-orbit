import {useEffect,useRef,useState} from 'react'
import {BlueprintError,blueprintClient} from './client'
import type {AnnualPlan,PlanEvaluation,PlanSubmission,StrategyView,AnnualView,Receipt} from './client'

type Copy=Record<string,string>
export type YearProps={subject:string;org:string;hosted:boolean;t:Copy}
type Client=ReturnType<typeof blueprintClient>
type Write<C>={key:string;command:C}
export function useAnnual<V extends AnnualView,C,P>(props:YearProps,read:(c:Client,y:number)=>Promise<V>,write:(c:Client,k:string,b:C)=>Promise<Receipt>,preview?:(c:Client,b:C)=>Promise<P>){
 const {subject,org,hosted,t}=props
 const [view,show]=useState<V>()
 const [pending,remember]=useState<Write<C>>()
 const [busy,lock]=useState(false)
 const [message,tell]=useState('')
 const [draft,stage]=useState<{input:C;result:P}>()
 const active=useRef<AbortController|undefined>(undefined)
 async function load(year:number,op?:Write<C>,check?:C){
   active.current?.abort()
   const a=new AbortController()
   active.current=a
   const client=blueprintClient(subject,org,a.signal,fetch,hosted)
   lock(true);tell('');stage(undefined)
   let saved=false
   try{
     if(check&&preview){
       const result=await preview(client,check)
       if(!a.signal.aborted)stage({input:check,result})
       return
     }
     if(op){
       const receipt=await write(client,op.key,op.command)
       if(a.signal.aborted)return
       saved=true;remember(undefined);tell(t.committed+' #'+receipt.revision)
     }
     const next=await read(client,year)
     if(!a.signal.aborted)show(next)
   }catch(error){
     if(a.signal.aborted)return
     const x=error instanceof BlueprintError?error:null
     if(!view||saved||!x||[401,403,404,503].includes(x.status)||x.message==='account_changed'||view.year!==year)show(undefined)
     remember(op&&!saved&&(!x||x.status>=500)?op:undefined)
     const detail=x?.problems.length?x.problems.map(p=>p.path+' '+(t[p.code]??p.code)).join(' · '):
       x?.status===403?t.annualDenied:t[x?.message??'network']??x?.message??t.network
     tell((saved?t.committed+' · ':'')+detail)
   }finally{if(!a.signal.aborted)lock(false)}
 }
 const year=useRef(new Date().getUTCFullYear())
 useEffect(()=>{void load(year.current);return()=>active.current?.abort()},[subject,org,hosted])
 const disabled=busy||!!pending
 const toolbar=<>
   <form className="bp-toolbar" onSubmit={e=>{e.preventDefault();year.current=Number(new FormData(e.currentTarget).get('year'));void load(year.current)}}>
     <label>{t.annualYear} <input name="year" type="number" required min="1000" max="9999" defaultValue={year.current} disabled={disabled}/></label>
     <button disabled={disabled}>{t.reload}</button>
     <a href={'?organization='+encodeURIComponent(org)+'&governance=1'}>{t.governance}</a>
   </form>
   <p>{org} · {subject} {view&&' · '+view.year+' · Orbit #'+view.revision+' · '+t.governance+' v'+view.edition}</p>
   {busy&&<progress/>}{message&&<p role="status">{message}</p>}
   {pending&&<div className="bp-job">{t.unresolved} <code>{pending.key}</code>
     <button disabled={busy} onClick={()=>void load(year.current,pending)}>{t.retry}</button></div>}
 </>
 return {view,disabled,toolbar,draft,clear:()=>stage(undefined),
   check:(cmd:C)=>{if(view&&!disabled)void load(view.year,undefined,cmd)},
   commit:(cmd:C)=>{if(view&&!disabled)void load(view.year,{command:cmd,key:crypto.randomUUID()})}}
}

function example(v:StrategyView,t:Copy):AnnualPlan{
 const goal={key:'delivery',parent:null,result:t.stOnTime,owner:v.subject,baseline:50,target:80,unit:t.stOrders,source:t.stCarrier,due:v.year+'-12-31',readings:[]}
 const project=(key:string,department:string,mandatory:boolean,baseScore:number,perUnit:number)=>({
   key,department,mandatory,goal:'delivery',baseScore,perUnit,costMinor:1000,risk:1,reason:t['st_'+key],milestone:t.stPilot,stop:t.stStopExample})
 return {year:v.year,mission:t.stOnTime,framework:'OKR',customer:t.stOrders,assumption:t.stSample,gap:t.stCapacity,evidence:'',currency:'USD',demand:10,capitalMinor:2000,riskLimit:2,
   goals:[goal],projects:[project('safety','risk',true,0,0),project('grow','sales',false,5,4),project('repair','ops',false,20,0)]}
}

function Evaluation({t,plan,result}:{t:Copy;plan:AnnualPlan;result:PlanEvaluation}){
 return <>
   <p>{t.stRemaining} · {result.remainingMinor} {plan.currency} · {t.stDemand} {plan.demand}</p>
   {result.blocked.length>0&&<p role="alert" className="bp-problems">{t.plan_blocked} · {result.blocked.join(', ')}</p>}
   {result.allocations.map(a=>{
     const p=plan.projects.find(x=>x.key===a.key)!
     return <article key={a.key} className="bp-job">
       <strong>{a.key} · {p.department} · {a.allocatedMinor} / {p.costMinor}</strong>
       <span>{a.selected?t.stSelected:t.stSkip} · {t['st_'+a.reason]} · {t.stScore} {a.score}</span>
       <small>{p.reason} · {p.milestone} · {t.stStop} {p.stop}</small>
     </article>
   })}
   <p>{t.stAffected} · {result.affectedDepartments.join(', ')||'—'}</p>
   {result.totals.map(row=>{
     const g=plan.goals.find(x=>x.key===row.goal)!
     return <blockquote key={row.goal}>
       <strong>{g.parent&&g.parent+' → '}{g.key} · {g.result}</strong>
       <p>{g.baseline} → {g.target} {g.unit} · {g.due} · {g.owner}</p>
       <p>{g.source} · {row.observed??t.unknown} · {row.events} {t.stEvents} · {row.duplicateReports} {t.stDuplicates}</p>
       <span>{row.projects.join(' · ')}</span>
     </blockquote>
   })}
 </>
}

function Editor({v,t,check,clear}:{v:StrategyView;t:Copy;check:(c:PlanSubmission)=>void;clear:()=>void}){
 const latest=v.versions.at(-1)
 const [p,set]=useState(()=>latest?.plan??example(v,t))
 const update=(changes:Partial<AnnualPlan>)=>{clear();set({...p,...changes})}
 const field=(k:string,value:string|number,onChange:(value:string)=>void,type=typeof value==='number'?'number':'text')=>
   <label key={k}>{t['st'+k[0].toUpperCase()+k.slice(1)]}<input required name={k} type={type} value={value} onChange={e=>onChange(e.target.value)}/></label>
 return <form onSubmit={e=>{e.preventDefault();check({plan:p,expectedRevision:v.revision,edition:v.edition,base:latest?.version??null})}}>
   <h2>{latest?t.stForecast:t.stSample}</h2>
   <div className="bp-fields">
     {(['mission','framework','customer','assumption','gap','evidence','currency'] as const).map(k=>field(k,p[k],s=>update({[k]:s})))}
     {(['capitalMinor','demand','riskLimit'] as const).map(k=>field(k,p[k],s=>update({[k]:Number(s)})))}
   </div>
   <h2>{t.stGoals}</h2>
   {p.goals.map((g,i)=>{
     const change=(patch:Partial<typeof g>)=>update({goals:p.goals.map((v,j)=>j===i?{...g,...patch}:v)})
     return <section key={i}>
       <div className="bp-fields">
         {(['key','result','unit','owner','source','due'] as const).map(k=>field(k,g[k],s=>change({[k]:s}),k==='due'?'date':'text'))}
         <label>{t.stParent}<select value={g.parent??''} onChange={e=>change({parent:e.target.value||null})}>
           <option value="">—</option>{p.goals.filter(x=>x!==g).map((x,j)=><option key={j}>{x.key}</option>)}
         </select></label>
         {(['baseline','target'] as const).map(k=>field(k,g[k],s=>change({[k]:Number(s)})))}
       </div>
       {g.readings.map((r,j)=><div className="bp-fields" key={j}>
         {(['event','value','department'] as const).map(k=>field(k,r[k],s=>change({readings:g.readings.map((a,n)=>n===j?{...a,[k]:k==='value'?Number(s):s}:a)})))}
         <button type="button" onClick={()=>change({readings:g.readings.filter(x=>x!==r)})}>{t.remove}</button>
       </div>)}
       <button type="button" onClick={()=>change({readings:[...g.readings,{event:'',value:0,department:''}]})}>{t.stAddEvent}</button>
       <button type="button" disabled={p.goals.length===1} onClick={()=>update({goals:p.goals.filter(x=>x!==g)})}>{t.remove} · {g.key}</button>
     </section>
   })}
   <button type="button" onClick={()=>update({goals:[...p.goals,{...p.goals[0],key:'',result:'',parent:p.goals[0].key,readings:[]}]})}>{t.stAddGoal}</button>
   <h2>{t.stProjects}</h2><p>{t.stRule}</p>
   {p.projects.map((item,i)=>{
     const change=(patch:Partial<typeof item>)=>update({projects:p.projects.map((v,j)=>j===i?{...v,...patch}:v)})
     return <section className="bp-fields" key={i}>
       {(['key','department','reason','milestone','stop'] as const).map(k=>field(k,item[k],s=>change({[k]:s})))}
       <label>{t.stGoals}<select required value={item.goal} onChange={e=>change({goal:e.target.value})}>
         <option value="">—</option>{p.goals.map((x,j)=><option key={j}>{x.key}</option>)}</select></label>
       {(['costMinor','baseScore','perUnit','risk'] as const).map(k=>field(k,item[k],s=>change({[k]:Number(s)})))}
       <label className="bp-check"><input type="checkbox" checked={item.mandatory} onChange={e=>change({mandatory:e.target.checked})}/>{t.st_mandatory}</label>
       <button type="button" disabled={p.projects.length===1} onClick={()=>update({projects:p.projects.filter(x=>x!==item)})}>{t.remove} · {item.key}</button>
     </section>
   })}
   <button type="button" onClick={()=>update({projects:[...p.projects,{...p.projects[0],key:'',mandatory:false,reason:''}]})}>{t.stAddProject}</button>
   <button className="primary-button">{t.stPreview}</button>
 </form>
}

export function Strategy(props:YearProps){
 const {t}=props
 const {view,disabled,toolbar,draft,clear,check,commit}=useAnnual(props,(c,y)=>c.strategy(y),(c,k,b:PlanSubmission)=>c.freeze(k,b),(c,b)=>c.previewStrategy(b))
 return <main className="shell blueprint bp-plan">
   <div className="bp-title"><h1>{t.strategy}</h1><a href="?">{t.companies}</a></div>
   {toolbar}<p>{t.stNotice}</p>
   {view&&<fieldset className="wf-work bp-grid" key={view.year+'-'+view.revision} disabled={disabled}>
     <Editor v={view} t={t} check={check} clear={clear}/>
     <aside>
       {draft&&<section>
         <h2>{t.stPreview}</h2>
         <Evaluation t={t} plan={draft.input.plan} result={draft.result}/>
         <button className="primary-button" disabled={!!draft.result.blocked.length} onClick={()=>commit(draft.input)}>{t.stFreeze}</button>
       </section>}
       <h2>{t.stVersions} · {view.versions.length}</h2>
       {view.versions.slice().reverse().map((v,i)=><details key={v.version} open={i===0}>
         <summary>v{v.version} · {t.stBaseline} v{v.baseline} · {v.parent?'← v'+v.parent:t.stFirst}</summary>
         <p>{v.plan.mission} · {v.plan.assumption} · {v.plan.evidence}</p>
         <Evaluation t={t} plan={v.plan} result={v.evaluation}/>
         <details><summary>{t.stArchive}</summary><pre>{JSON.stringify(v,null,2)}</pre></details>
       </details>)}
     </aside>
   </fieldset>}
 </main>
}
