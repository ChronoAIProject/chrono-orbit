import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import type {BankRoute,SettlementAction,SettlementCommand,SettlementView} from './client'

type Copy=Record<string,string>
type Panel={v:SettlementView;t:Copy;send:(action:SettlementAction)=>void}
const text=(f:FormData,k:string)=>String(f.get(k)??'').trim()
const number=(f:FormData,k:string)=>Number(text(f,k))
const account=(f:FormData)=>({party:text(f,'party'),account:text(f,'account')})
const routes:BankRoute[]=['application','syntheticDebit','syntheticBounce','syntheticRefund']

function Party({t}:{t:Copy}){
 return <>
   <label>{t.bankParty}<input name="party" autoComplete="off" required/></label>
   <label>{t.ac_account}<input name="account" autoComplete="off" required/></label>
 </>
}

function Month({t}:{t:Copy}){
 return <label>{t.acMonth}<input type="number" name="month" min={1} max={12} required/></label>
}

function Orders({v,t,send}:Panel){
 return <>
   <h2>{t.bankAging} · {v.asOf}</h2>
   {v.book.orders.length===0&&<p>{t.bankStart}</p>}
   {v.book.orders.map(p=>{
     const order=p.maker.revision
     const row=v.aging.find(x=>x.order===order)!
     const approval=!p.approval||(p.reviewRequired&&!p.review)
     return <article className="bp-job" key={order}>
       <strong>#{order} · {p.party} · {p.inbound?t.ac_receivable:t.bank_payable} {p.currency} {p.amount}</strong>
       <span>{t.bankInvoice} #{p.invoice} · {p.account} · {t['bank_'+p.route]}</span>
       <span>{t['bank_'+row.state]} · {t.bankOpen} {row.open} · {p.due} · {t.bankOverdue} {row.days}</span>
       <span>{t.bankForecast} · +{row.expectedIn} / −{row.expectedOut}</span>
       {row.collection&&<strong>{t.bankCollect} · #{order} · {p.maker.subject}</strong>}
       <details><summary>{t.bankHistory}</summary><pre>{JSON.stringify(p,null,2)}</pre></details>
       {!p.inbound&&!p.sent&&(approval||p.route!=='application')&&<form onSubmit={e=>{
         e.preventDefault()
         const f=new FormData(e.currentTarget)
         if(approval)send({kind:'approve',order,...account(f),evidence:text(f,'evidence')})
         else send({kind:'send',order,...account(f),month:number(f,'month')})
       }}>
         <div className="bp-fields"><Party t={t}/>
           {approval?<label>{t.acReview}<input name="evidence" required/></label>:<Month t={t}/>}
         </div>
         <button>{approval?(p.approval?t.bankReview:t.bankApprove):t.bankSend}</button>
       </form>}
       {p.sent&&!p.checked&&<button onClick={()=>send({kind:'probe',order})}>{t.bankProbe}</button>}
     </article>
   })}
 </>
}

function Statements({v,t,send}:Panel){
 return <>
   <h2>{t.bankDiff} · {v.differences.length}</h2>
   <p>{t.bankBasis}</p>
   {v.book.statements.slice().reverse().map(({line,imported,voucher})=>{
     const d=line.data
     const state=v.differences.find(x=>x.reference===d.reference)?.status??'posted'
     return <article className="bp-job" key={d.reference}>
       <strong>{d.reference} · {t['bank_'+line.kind]} · {d.currency} {d.amount}</strong>
       <span>#{d.order} · {d.party} / {d.account} · {t.acMonth} {d.month}</span>
       <span>{t['bank_'+state]} {voucher&&' · '+t.bankVoucher+' #'+voucher}</span>
       {line.original&&<span>{t.bankOrigin} · {line.original}</span>}
       <details><summary>{t.bankTrace}</summary><pre>{JSON.stringify({line,imported},null,2)}</pre></details>
       {(state==='ready'||state==='rejected')&&<button onClick={()=>send({kind:'apply',reference:d.reference})}>{t.bankApply}</button>}
     </article>
   })}
 </>
}

export function Settlement(props:YearProps){
 const {t}=props
 const {view,toolbar,disabled,commit}=useAnnual(props,(c,y)=>c.settlement(y),(c,k,b:SettlementCommand)=>c.settle(k,b))
 const send=(action:SettlementAction)=>view&&commit({year:view.year,edition:view.edition,expectedRevision:view.revision,action})
 return <main className="shell blueprint bp-plan bp-desk">
   <div className="bp-title"><h1>{t.settlement}</h1>
     <a href={'?organization='+encodeURIComponent(props.org)+'&accounting=1'}>{t.accounting}</a><a href="?">{t.companies}</a>
   </div>
   {toolbar}<p>{t.bankNotice}</p>
   {view&&<fieldset key={view.year+'-'+view.revision} disabled={disabled} className="wf-work bp-grid">
     <div>
       <Orders t={t} v={view} send={send}/>
       <h2>{t.bankRequest}</h2>
       <form onSubmit={e=>{
         e.preventDefault()
         const f=new FormData(e.currentTarget)
         send({kind:'request',invoice:number(f,'invoice'),due:text(f,'due'),route:text(f,'route') as BankRoute,...account(f)})
       }}>
         <div className="bp-fields">
           <label>{t.bankInvoice}<input type="number" name="invoice" min={1} max={Number.MAX_SAFE_INTEGER} required/></label>
           <label>{t.bankDue}<input name="due" type="date" required/></label>
           <Party t={t}/>
         </div>
         <label>{t.bankRoute}<select name="route">{routes.map(x=><option value={x} key={x}>{t['bank_'+x]}</option>)}</select></label>
         <button>{t.bankRequest}</button>
       </form>
     </div>
     <aside>
       <Statements t={t} v={view} send={send}/>
       <h2>{t.bankImport}</h2>
       <form onSubmit={e=>{
         e.preventDefault()
         const f=new FormData(e.currentTarget)
         send({kind:'import',line:{order:number(f,'order'),reference:text(f,'reference'),currency:text(f,'currency'),amount:number(f,'amount'),month:number(f,'month'),...account(f)}})
       }}>
         <div className="bp-fields">
           <label>{t.bankRef}<input required name="reference"/></label>
           <label>{t.bankOrder}<input name="order" type="number" min={0} max={Number.MAX_SAFE_INTEGER} required/></label>
           <Party t={t}/>
           <label>{t.acCurrency}<input name="currency" pattern="[A-Z]{3}" required/></label>
           <label>{t.ac_amount}<input name="amount" type="number" min={1} max={Number.MAX_SAFE_INTEGER} required/></label>
           <Month t={t}/>
         </div>
         <button>{t.bankImport}</button>
       </form>
     </aside>
   </fieldset>}
 </main>
}
