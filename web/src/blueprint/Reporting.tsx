import {useEffect,useRef,useState} from 'react'
import {useAnnual} from './Strategy'
import {blueprintClient,BlueprintError} from './client'
import type {YearProps} from './Strategy'
import type {Financials,MonthlyReport,GroupReport,ReportCommand,ReportView} from './client'

type Copy=Record<string,string>
const string=(f:FormData,k:string)=>String(f.get(k)??'').trim()
const num=(f:FormData,k:string)=>Number(string(f,k))
const checks=['cutoff','accruals','depreciation','deferrals','exchange','reconciliation'] as const
const scenarios=['base','stress','relief'] as const
const categories=['cash','receivable','deferred','tax','payable','revenue','expense'] as const

function Statement({s,t}:{s:Financials;t:Copy}){
 return <div className="bp-job">
   <strong>{t.rp_assets} {s.assets} = {t.rp_liabilities} {s.liabilities} + {t.rp_equity} {s.equity}</strong>
   <span>{t.rp_opening} {s.openingCash} + {t.rp_movement} {s.movement} = {t.rp_cash} {s.cash}</span>
   <dl>{categories.map(k=><div key={k}><dt>{t['rp_'+k]}</dt><dd>{s[k]}</dd></div>)}</dl>
 </div>
}

function Group({org,subject,hosted,t}:YearProps){
 const [data,show]=useState<GroupReport>()
 const [error,tell]=useState('')
 const [busy,lock]=useState(false)
 const active=useRef<AbortController|undefined>(undefined)
 useEffect(()=>()=>active.current?.abort(),[])
 async function lookup(f:FormData){
   const a=new AbortController()
   active.current?.abort()
   active.current=a
   lock(true);show(undefined);tell('')
   try{
     const result=await blueprintClient(subject,org,a.signal,fetch,hosted).consolidate(num(f,'year'),num(f,'month'),string(f,'peer'))
     if(!a.signal.aborted)show(result)
   }catch(e){
     if(!a.signal.aborted)tell(e instanceof BlueprintError&&e.status===409?t.report_unconfirmed:t.rpNoGroup)
   }finally{if(!a.signal.aborted)lock(false)}
 }
 return <section>
   <h2>{t.rpGroup}</h2>
   <p>{t.rpScope}</p>
   <form onSubmit={e=>{e.preventDefault();void lookup(new FormData(e.currentTarget))}} onChange={()=>{show(undefined);tell('')}}>
     <fieldset disabled={busy} className="wf-work bp-fields">
       <label>{t.annualYear}<input type="number" required name="year" min={1000} max={9999} defaultValue={new Date().getUTCFullYear()}/></label>
       <label>{t.acMonth}<input type="number" required name="month" min={1} max={12}/></label>
       <label>{t.rpPeer}<input name="peer" pattern="[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}" required/></label>
     </fieldset>
     <button disabled={busy}>{t.rpMerge}</button>
   </form>
   {busy&&<progress/>}{error&&<p role="status">{error}</p>}
   {data&&<>
     <p>{data.year} / {data.month} · {data.currency} · v{data.firstVersion} + v{data.secondVersion}</p>
     <p>{t.rpPairs} {data.matches} · {t.rpNet} {data.eliminated} · {t.rpIncome} {data.eliminatedIncome}</p>
     <Statement s={data.combined} t={t}/>
   </>}
 </section>
}

function Report({r,t}:{r:MonthlyReport;t:Copy}){
 return <section>
   <h3>{r.through} · {r.currency} · {t.rpActual}</h3>
   {r.blocked.length>0&&<p role="alert">{t.rpBlocked} · {r.blocked.map(x=>t['rp_'+x]??t[x]??x).join(' · ')}</p>}
   <Statement t={t} s={r.actual}/>
   <details><summary>{t.rpTrace} · {r.trace.length}</summary>
     {r.trace.map((l,i)=><p key={i}>#{l.voucher} · v{l.chart} · {t.acMonth} {l.month} · {t['rp_'+l.category]} {l.account} · {l.debit?t.acDebit:t.acCredit} {l.debit||l.credit}</p>)}
   </details>
   <h3>{t.rpAssumptions}</h3>
   {r.stress.map(x=><div className="bp-job" key={x.assumption.name}>
     <strong>{x.assumption.name} · {x.assumption.source}</strong>
     {x.assumption.flows.map(f=><small key={f.day}>{t.rpDay} {f.day} · +{f.incoming} / −{f.outgoing}</small>)}
     <span>{t.rpFirst} · {x.firstGap??t.rpNoGap}</span>
     <span>{t.rpDays} {x.availableDays} · {t.rpGap} {x.shortfall} · {t.rpEnd} {x.endingCash}</span>
   </div>)}
   <h3>{t.rpTax}</h3>
   <p>{r.taxRuleKnown?r.jurisdiction+' · '+r.checklist.taxRule:t.rpNoRule} · {r.filingReceipt??t.rpNoReceipt}</p>
   <details><summary>{t.rpCheck}</summary>
     {checks.map(k=><p key={k}>{t['rp_'+k]} · {r.checklist[k]}</p>)}
     {r.checklist.unresolved.map((x,i)=><p key={i}>{x}</p>)}
   </details>
 </section>
}

function Prepare({t,v,submit,clear}:{t:Copy;v:ReportView;submit:(c:ReportCommand)=>void;clear:()=>void}){
 const [rows,set]=useState([1,1,1])
 return <form onChange={clear} onSubmit={e=>{
   e.preventDefault()
   const f=new FormData(e.currentTarget)
   submit({year:v.year,month:num(f,'month'),edition:v.edition,expectedRevision:v.revision,checklist:{
      cutoff:string(f,'cutoff'),accruals:string(f,'accruals'),depreciation:string(f,'depreciation'),deferrals:string(f,'deferrals'),
      exchange:string(f,'exchange'),reconciliation:string(f,'reconciliation'),taxRule:string(f,'rule')||null,unresolved:string(f,'unresolved').split('\n').filter(Boolean)
   },scenarios:scenarios.map((key,i)=>({name:string(f,key),source:string(f,key+'source'),flows:Array.from({length:rows[i]},(_,n)=>({
      day:num(f,key+n+'day'),incoming:num(f,key+n+'in'),outgoing:num(f,key+n+'out')
   }))}))})
 }}>
   <h2>{t.rpCheck}</h2>
   <div className="bp-fields">
     <label>{t.acMonth}<input name="month" type="number" min={1} max={12} required/></label>
     {checks.map(k=><label key={k}>{t['rp_'+k]}<input name={k} maxLength={200} required/></label>)}
     <label>{t.rpRule}<input name="rule" maxLength={200}/></label>
   </div>
   <label>{t.rpOpen}<textarea name="unresolved"/></label>
   <h2>{t.rpAssumptions}</h2>
   <p>{t.rpHorizon}</p>
   {scenarios.map((key,i)=><section key={key}>
     <div className="bp-fields">
       <label>{t.rpName}<input name={key} defaultValue={t['rp_'+key]} required/></label>
       <label>{t.rpSource}<input name={key+'source'} required/></label>
     </div>
     {Array.from({length:rows[i]},(_,n)=><div key={n} className="bp-fields">
       <label>{t.rpDay}<input name={key+n+'day'} type="number" required min={1} max={90}/></label>
       {['in','out'].map(k=><label key={k}>{t['rp_'+k]}<input name={key+n+k} required type="number" min={0} max={Number.MAX_SAFE_INTEGER}/></label>)}
     </div>)}
     <button type="button" disabled={rows[i]>=90} onClick={()=>{clear();set(rows.map((n,j)=>i===j?n+1:n))}}>{t.rpAdd}</button>
     {rows[i]>1&&<button type="button" onClick={()=>{clear();set(rows.map((n,j)=>i===j?n-1:n))}}>{t.rpRemove}</button>}
   </section>)}
   <button className="primary-button">{t.rpPreview}</button>
 </form>
}

export function Reporting(props:YearProps){
 const {t}=props
 const {view,toolbar,disabled,commit,check,clear,draft}=useAnnual(props,(c,y)=>c.reporting(y),(c,k,b:ReportCommand)=>c.publishReport(k,b),(c,b)=>c.previewReport(b))
 return <main className="shell blueprint bp-plan bp-desk">
   <div className="bp-title"><h1>{t.reporting}</h1>
     <a href={'?organization='+encodeURIComponent(props.org)+'&accounting=1'}>{t.accounting}</a><a href="?">{t.companies}</a>
   </div>
   {toolbar}<p>{t.rpNotice}</p>
   <div className="bp-grid">
     <div>
       {view&&<fieldset className="wf-work" disabled={disabled} key={view.year+'-'+view.revision}>
         <Prepare t={t} v={view} submit={check} clear={clear}/>
         {draft&&<>
           <Report t={t} r={draft.result}/>
           {!draft.result.blocked.length&&<button onClick={()=>commit(draft.input)}>{t.rpClose}</button>}
         </>}
       </fieldset>}
     </div>
     <aside>
       <Group key={view?.revision??"restricted"} {...props}/>
       {view&&<><h2>{t.rpReleased} · {view.reports.length}</h2>
         {view.reports.slice().reverse().map((r,i)=><details key={r.stamp.revision} open={i===0}>
           <summary>{r.through} · v{r.stamp.revision} · {t.rpLocked} #{r.closeRevision}</summary>
           <Report r={r} t={t}/>
         </details>)}
       </>}
     </aside>
   </div>
 </main>
}
