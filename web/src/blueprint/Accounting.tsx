import {useState} from 'react'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import type {ChargeKind,JournalAction,JournalCommand,JournalEvent,AccountingView,Voucher} from './client'

type Copy=Record<string,string>
type FormProps={v:AccountingView;t:Copy;send:(action:JournalAction)=>void}
const text=(form:FormData,k:string)=>String(form.get(k)??'').trim()
const number=(form:FormData,k:string)=>Number(text(form,k))
const keys=['cash','receivable','liability','revenue','tax','loss'] as const
const kindNames=['sale','charge','deliver','collect','return','badDebt','reverse'] as const
function Chart({v,t,send}:FormProps){
 const current=v.journal.charts.at(-1)?.settings
 const [charges,setCharges]=useState(!!current?.charges)
 return <details open={!current}>
   <summary>{t.acChart} · {v.journal.charts.length}</summary>
   {v.journal.charts.map(c=><details key={c.stamp.revision}><summary>v{c.stamp.revision} · {c.settings.basis}</summary>
     <pre>{JSON.stringify(c,null,2)}</pre></details>)}
   <form onSubmit={e=>{
     e.preventDefault()
     const f=new FormData(e.currentTarget)
     send({kind:'configure',settings:{
       charges:charges?{payable:text(f,'payable'),supplier:text(f,'supplier'),reimbursement:text(f,'reimbursement'),wages:text(f,'wages'),incentive:text(f,'incentive'),payrollPolicy:text(f,'payrollPolicy'),incentivePolicy:text(f,'incentivePolicy')}:undefined,
       currency:text(f,'currency'),basis:text(f,'basis'),jurisdiction:text(f,'jurisdiction')||null,taxBps:number(f,'taxBps'),
       centers:text(f,'centers').split(',').map(x=>x.trim()),
       cash:text(f,'cash'),receivable:text(f,'receivable'),liability:text(f,'liability'),revenue:text(f,'revenue'),tax:text(f,'tax'),loss:text(f,'loss')}})
   }}>
     <div className="bp-fields">
       <label>{t.acCurrency}<input required name="currency" pattern="[A-Z]{3}" defaultValue={current?.currency}/></label>
       <label>{t.acBasis}<input required name="basis" defaultValue={current?.basis}/></label>
       <label>{t.acRegion}<input name="jurisdiction" defaultValue={current?.jurisdiction??''}/></label>
       <label>{t.acBps}<input type="number" name="taxBps" required min={0} max={10000} defaultValue={current?.taxBps}/></label>
       <label>{t.acCenters}<input name="centers" required defaultValue={current?.centers.join(', ')}/></label>
       {keys.map(k=><label key={k}>{t['ac_'+k]}<input name={k} required defaultValue={current?.[k]}/></label>)}
     </div>
     <label className="bp-check"><input type="checkbox" checked={charges} onChange={e=>setCharges(e.target.checked)}/>{t.bankEnableCharges}</label>
     {charges&&<div className="bp-fields">{(['payable','supplier','reimbursement','wages','incentive','payrollPolicy','incentivePolicy'] as const).map(k=>
       <label key={k}>{t['bank_'+k]}<input required name={k} defaultValue={current?.charges?.[k]}/></label>)}</div>}
     <button>{t.acSet}</button>
   </form>
 </details>
}

function Prepare({t,v,send}:FormProps){
 const [kind,select]=useState<typeof kindNames[number]>('sale')
 const chart=v.journal.charts.at(-1)!
 const choices=v.journal.vouchers.filter(x=>x.posted&&x.input.entry.kind!=='reverse'&&
   (kind==='reverse'||v.deferred.some(d=>d.sale===x.prepared.revision)))
 const amount=(k:string,initial?:number,min=1)=><label key={k}>{t['ac_'+k]}<input required name={k} type="number" min={min} max={Number.MAX_SAFE_INTEGER} defaultValue={initial}/></label>
 return <section><h2>{t.acPrepare} · v{chart.stamp.revision}</h2>
   <label>{t.acKind}<select value={kind} onChange={e=>select(e.target.value as typeof kindNames[number])}>
     {kindNames.filter(x=>x!=='charge'||chart.settings.charges).map(x=><option value={x} key={x}>{t['ac_'+x]}</option>)}</select></label>
   <form key={kind} onSubmit={e=>{
     e.preventDefault()
     const f=new FormData(e.currentTarget)
     const ref=number(f,'ref')
     const previous=choices.find(x=>x.prepared.revision===ref)?.input
     if(kind!=='sale'&&kind!=='charge'&&!previous)return
     const entry:JournalEvent=kind==='charge'?{
       kind,category:text(f,'category') as ChargeKind,account:text(f,'account'),beneficiary:text(f,'beneficiary'),document:text(f,'document'),contract:text(f,'contract'),
       field:text(f,'field'),gross:number(f,'gross'),currency:chart.settings.currency
     }:kind==='sale'?{
       kind,field:text(f,'field'),currency:text(f,'currency'),gross:number(f,'gross'),discount:number(f,'discount'),
       numerator:number(f,'numerator'),denominator:number(f,'denominator'),periods:number(f,'periods'),
       obligation:text(f,'obligation'),prepaid:f.has('prepaid')
     }:kind==='reverse'?{kind,original:ref}:kind==='deliver'?{kind,sale:ref}:{kind,sale:ref,amount:number(f,'amount')}
     send({kind:'prepare',input:{
       intercompany:text(f,'peer')||text(f,'reference')?{counterparty:text(f,'peer'),reference:text(f,'reference')}:undefined,
       event:text(f,'event'),evidence:text(f,'evidence'),month:number(f,'month'),entry,
       chart:previous?.chart??chart.stamp.revision,instance:previous?.instance??text(f,'instance'),
       version:previous?.version??number(f,'version'),object:previous?.object??text(f,'object'),center:previous?.center??text(f,'center')
     }})
   }}>
     {kind==='charge'?<>
       <label>{t.acKind}<select name="category">{['supplier','expense','payroll','incentive'].map(k=><option key={k} value={k}>{t['bank_'+k]}</option>)}</select></label>
       <div className="bp-fields">
         {['instance','object','field','beneficiary','account','document','contract'].map(k=><label key={k}>{t['ac_'+k]}<input required name={k}/></label>)}
         {amount('version')}{amount('gross')}
         <label>{t.acCenter}<select required name="center">{chart.settings.centers.map(c=><option key={c}>{c}</option>)}</select></label>
       </div>
       <p>{t.bankPolicy} · {chart.settings.charges?.payrollPolicy} · {chart.settings.charges?.incentivePolicy}</p>
     </>:kind==='sale'?<>
       <div className="bp-fields">
         {['instance','object','field','obligation'].map(k=><label key={k}>{t['ac_'+k]}<input required name={k}/></label>)}
         <label>{t.acCenter}<select required name="center">{chart.settings.centers.map(c=><option key={c}>{c}</option>)}</select></label>
         <label>{t.stCurrency}<input required name="currency" pattern="[A-Z]{3}" defaultValue={chart.settings.currency}/></label>
         {amount('version')}{amount('gross')}{amount('discount',0,0)}{amount('periods',12)}
         {amount('numerator',1)}{amount('denominator',1)}
       </div>
       <label className="bp-check"><input name="prepaid" type="checkbox"/>{t.acPrepaid}</label>
       <p>{t.acRates}</p>
     </>:<>
       <label>{t.acReference}<select required name="ref"><option value="">—</option>{choices.map(x=>
         <option key={x.prepared.revision} value={x.prepared.revision}>#{x.prepared.revision} · {x.input.event} · {x.input.instance}</option>)}</select></label>
       {kind!=='deliver'&&kind!=='reverse'&&amount('amount')}
     </>}
     {(kind==='sale'||kind==='charge')&&<details><summary>{t.rpInternal}</summary>
       <p>{t.rpInternalHint}</p>
       <label>{t.rpPeer}<input name="peer" pattern="[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"/></label>
       <label>{t.rpReference}<input name="reference"/></label>
     </details>}
     <label>{t.acMonth}<input type="number" required min="1" max="12" name="month"/></label>
     <label>{t.acEvent}<input name="event" required/></label>
     <label>{t.acEvidence}<input name="evidence" required/></label>
     <button className="primary-button">{t.acPrepare}</button>
   </form>
 </section>
}

function Entry({x,t,send}:{x:Voucher;t:Copy;send:FormProps['send']}){
 const id=x.prepared.revision
 const info=x.input
 return <article className="bp-job" id={'journal-'+id}>
   <strong>#{id} · {t['ac_'+info.entry.kind]} · {info.event} · {x.posted?t.acPosted:x.rejected?t.acRejected:x.approval?t.acExtra:t.acPending}</strong>
   <span>{t.acMonth} {info.month} · {info.center} · {t.acChart} v{info.chart}</span>
   {info.intercompany&&<span>{t.rpInternal} · {info.intercompany.counterparty} / {info.intercompany.reference}</span>}
   <span>{info.object} v{info.version} · {info.instance} · {info.evidence}</span>
   {x.lines.map((l,i)=><span key={i}>{l.account} · {l.debit?t.acDebit:t.acCredit} {l.debit||l.credit}</span>)}
   <small>{x.prepared.subject} → {x.approval?.subject} {x.posted?.subject??x.rejected?.subject} · {x.assessment} {x.review}</small>
   <details><summary>{t.acArchive}</summary><pre>{JSON.stringify(x,null,2)}</pre></details>
   {!x.posted&&!x.rejected&&<form onSubmit={e=>{
     e.preventDefault()
     const f=new FormData(e.currentTarget)
     send({kind:'decide',voucher:id,accept:text(f,'verdict')==='accept',evidence:text(f,'evidence')})
   }}>
     <label>{t.acReview}<input required name="evidence"/></label>
     <select aria-label={t.acReview} name="verdict" required defaultValue=""><option value="">—</option>
       <option value="reject">{t.acReject}</option><option value="accept">{t.acApprove}</option></select>
     <button>{t.acDecide}</button>
   </form>}
 </article>
}

function Report({v,t,send}:FormProps){
 const [focus,select]=useState<number[]>()
 const [source,filter]=useState('')
 const rows=v.journal.vouchers.filter(x=>(!focus||focus.includes(x.prepared.revision))&&(!source||x.input.instance===source))
 return <aside>
   <h2>{t.acTrial} · {v.journal.charts.at(-1)?.settings.currency}</h2>
   <div className="bp-job">
     <strong>{t.acDebit} {v.debit} · {t.acCredit} {v.credit} · Δ {v.debit-v.credit}</strong>
     {v.trial.map(row=><button key={row.account} onClick={()=>{select(row.vouchers);filter('')}}>{row.account} · {row.debit} / {row.credit} → {row.vouchers.map(n=>'#'+n).join(', ')}</button>)}
   </div>
   <h2>{t.acSchedule}</h2>
   {v.deferred.map(d=><blockquote key={d.sale}>
     <button onClick={()=>{select(undefined);filter(d.instance)}}>#{d.sale} · {d.fulfilled} / {d.periods} · {d.currency} {d.net}</button>
     <p>{t.ac_revenue} {d.recognized} · {t.ac_liability} {d.remaining} · {t.ac_cash} {d.cash}</p>
     <p>{t.ac_receivable} {d.receivable} · {t.ac_tax} {d.tax} · {t.ac_loss} {d.badDebt} · {t.ac_return} {d.returned}</p>
   </blockquote>)}
   <h2>{t.acEntries} · {rows.length}</h2>
   <label>{t.ac_instance}<select value={source} onChange={e=>{filter(e.target.value);select(undefined)}}>
     <option value="">—</option>{[...new Set(v.journal.vouchers.map(x=>x.input.instance))].map(s=><option key={s}>{s}</option>)}</select></label>
   <button onClick={()=>{filter('');select(undefined)}}>{t.acAll}</button>
   {rows.slice().reverse().map(x=><Entry key={x.prepared.revision} x={x} t={t} send={send}/>)}
 </aside>
}

export function Accounting(props:YearProps){
 const {t}=props
 const {view,toolbar,disabled,commit}=useAnnual(props,(c,y)=>c.accounting(y),(c,k,b:JournalCommand)=>c.journal(k,b))
 const send=(action:JournalAction)=>view&&commit({year:view.year,edition:view.edition,expectedRevision:view.revision,action})
 return <main className="shell blueprint bp-plan">
   <div className="bp-title"><h1>{t.accounting}</h1><a href={'?organization='+encodeURIComponent(props.org)+'&reporting=1'}>{t.reporting}</a><a href={'?organization='+encodeURIComponent(props.org)+'&settlement=1'}>{t.settlement}</a><a href="?">{t.companies}</a></div>
   {toolbar}<p>{t.acNotice}</p>
   {view&&<fieldset key={view.year+'-'+view.revision} disabled={disabled} className="wf-work bp-grid">
     <div>
       <Chart t={t} v={view} send={send}/>
       {!!view.journal.charts.length&&<>
         <Prepare t={t} v={view} send={send}/>
         <h2>{t.acClose}</h2>
         {view.journal.closed.map(x=><details key={x.month}><summary>{x.month} · {x.evidence}</summary><pre>{JSON.stringify(x,null,2)}</pre></details>)}
         <form onSubmit={e=>{
           e.preventDefault()
           const f=new FormData(e.currentTarget)
           send({kind:'close',month:number(f,'month'),evidence:text(f,'evidence')})
         }}>
           <label>{t.acClose}<input type="number" name="month" min="1" max="12" required/></label>
           <label>{t.acReview}<input name="evidence" required/></label>
           <button>{t.acClose}</button>
         </form>
       </>}
     </div>
     <Report t={t} v={view} send={send}/>
   </fieldset>}
 </main>
}
