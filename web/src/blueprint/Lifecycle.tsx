import {useEffect,useRef,useState} from 'react'
import type {FormEvent} from 'react'
import {blueprintClient,lifecycleInput,lifecycleMotion} from './client'
import type {LifecycleCommand,Inheritance} from './client'
import {BlueprintError} from './client'
import type {AnnualView,Receipt} from './client'
type Copy=Record<string,string>
type YearProps={subject:string;org:string;hosted:boolean;t:Copy}
type Client=ReturnType<typeof blueprintClient>
type Write<C>={key:string;command:C}
function useAnnual<V extends AnnualView,C>(props:YearProps,read:(c:Client,y:number)=>Promise<V>,write:(c:Client,k:string,b:C)=>Promise<Receipt>){
 const {subject,org,hosted,t}=props
 const [view,show]=useState<V>()
 const [pending,remember]=useState<Write<C>>()
 const [busy,lock]=useState(false)
 const [message,tell]=useState('')
 const active=useRef<AbortController|undefined>(undefined)
 async function load(year:number,op?:Write<C>){
   active.current?.abort()
   const a=new AbortController()
   active.current=a
   const client=blueprintClient(subject,org,a.signal,fetch,hosted)
   lock(true);tell('')
   let saved=false
   try{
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
 return {view,disabled,toolbar,commit:(cmd:C)=>{if(view&&!disabled)void load(view.year,{command:cmd,key:crypto.randomUUID()})}}
}

const stamp=(s:number)=>new Date(1000*s).toLocaleString()
const categories=['orders','refunds','taxes','receivables','debts','access','assets','retention']
const mappings=['group','split','merge','withdraw']

function Relationship({subject,org,hosted,t,year,issuer}:YearProps&{year:number;issuer:string}){
 const request=useRef<AbortController|undefined>(undefined)
 const [link,show]=useState<Inheritance>()
 const [message,tell]=useState('')
 useEffect(()=>()=>request.current?.abort(),[])
 function reset(){request.current?.abort();show(undefined);tell('')}
 async function check(e:FormEvent<HTMLFormElement>){
  e.preventDefault()
  reset()
  const active=new AbortController()
  request.current=active
  const peer=String(new FormData(e.currentTarget).get('peer')).trim()
  try{
   const result=await blueprintClient(subject,org,active.signal,fetch,hosted).relationship(year,peer)
   if(result.issuer!==issuer)throw Error('account_changed')
   if(!active.signal.aborted)show(result)
  }catch{if(!active.signal.aborted)tell(t.lcpending)}
 }
 return <form onSubmit={check} autoComplete="off">
   <label>{t.lcpeer}<input name="peer" required onChange={reset}/></label>
   <button>{t.lccheck}</button>
   {message&&<p role="alert">{message}</p>}
   {link&&<p>{t['lc'+link.directive]} · #{link.firstMotion} + #{link.secondMotion} · {link.terms.source} → {link.terms.destination} · {link.terms.permit} · {stamp(link.terms.until)}</p>}
 </form>
}

export function Lifecycle(props:YearProps){
 const {t,subject}=props
 const {view:v,toolbar,disabled,commit}=useAnnual(props,(c,y)=>c.lifecycle(y),(c,k,b:LifecycleCommand)=>c.commitLifecycle(k,b))
 const [directive,choose]=useState('')
 const [sample,preview]=useState('')
 useEffect(()=>{choose('');preview('')},[v])
 const can=(r:string)=>v?.roles.includes(r)
 function save(e:FormEvent<HTMLFormElement>){
   e.preventDefault()
   if(v&&!disabled)commit({year:v.year,edition:v.edition,expectedRevision:v.revision,action:lifecycleInput(new FormData(e.currentTarget))})
 }
 const field=(s:string,type='text')=><label>{t['lc'+s]}<input required type={type} min={type==='number'?0:undefined} name={s}/></label>
 const modes=v?.mode==='active'?['pause','windDown',...mappings]:v?.mode==='paused'?['resume','windDown','withdraw']:['archive','withdraw']
 const winding=v?.mode==='windingDown'&&v.history.some(r=>r.directive==='windDown')
 const options=(keys:string[])=>keys.map(s=><option key={s} value={s}>{t['lc'+s]}</option>)
 return <main className="shell blueprint bp-plan bp-desk">
   <div className="bp-title"><h1>{t.lifecycle}</h1><a href="?">{t.companies}</a></div>
   {toolbar}<p>{t.lcnote}</p>
   {v&&<div className="bp-grid" key={v.year+'-'+v.revision}>
    <fieldset disabled={disabled} className="wf-work">
     <h2>{t['lc'+v.mode]}</h2>
     {v.blockers.map((r,i)=><p key={i}>{t['lc'+r.category]} · {t['lc'+r.reason]??r.reason}</p>)}
     {!disabled&&can('handle')&&v.mode==='active'&&<Relationship {...props} year={v.year} issuer={v.issuer}/>}
     {can('approve')&&v.mode!=='archived'&&(v.mode!=='windingDown'||winding)&&<form autoComplete="off" onSubmit={save}
       onChange={e=>preview(lifecycleMotion(v.year,v.revision,new FormData(e.currentTarget)))}>
       <input type="hidden" name="kind" value="decide"/>
       <select name="directive" required aria-label={t.lcdecide} value={directive} onChange={e=>choose(e.target.value)}>
        <option value="">—</option>{options(modes)}
       </select>
       {mappings.includes(directive)&&<div className="bp-fields">
        {field('peer')}{field('source')}{field('destination')}{field('permit')}{field('until','datetime-local')}
       </div>}
       {directive&&<><p>{t.lcdecision}</p><code>{sample}</code>{field('motion','number')}<button>{t.lcdecide}</button></>}
     </form>}
     {can('handle')&&winding&&<form autoComplete="off" onSubmit={save}>
       <input type="hidden" name="kind" value="file"/>
       <select name="category" aria-label={t.lcfile}>{options(categories)}</select>
       <div className="bp-fields">{field('key')}{field('source')}{field('owner')}{field('amount','number')}{field('since','datetime-local')}{field('due','datetime-local')}</div>
       <button>{t.lcfile}</button>
     </form>}
    </fieldset>
    <aside>
    {v.history.map(r=><article key={r.revision}>
     <h2>{t['lc'+r.directive]} · #{r.motion}</h2>
     <p>{stamp(r.at)} · {r.actor} · v{r.edition}</p>
     {r.terms&&<p>{r.terms.peer} · {r.terms.source} → {r.terms.destination} · {r.terms.permit} · {stamp(r.terms.until)}</p>}
    </article>)}
    {v.inventory.map(r=><article key={r.key}>
     <h2>{t['lc'+r.category]} · {r.key} · {r.amount}</h2>
     <p>{r.source} · {r.owner}</p>
     <p>{stamp(r.since)} → {stamp(r.due)} · {t.lcdays} {Math.floor(((r.reviewed??Date.now()/1000)-r.since)/86400)}</p>
     <p>{r.reviewer? r.reviewer+' · '+r.evidence:t.lcpending} {r.retained&&t.lcretained}</p>
     {winding&&!r.reviewer&&r.owner!==subject&&r.filing!==subject&&can('review')&&<form autoComplete="off" onSubmit={save}>
       <input type="hidden" name="key" value={r.key}/><input type="hidden" name="kind" value="verify"/>
       {field('evidence')}
       {r.category==='retention'&&<label><input type="checkbox" name="retained" value="yes" required/>{t.lcretained}</label>}
       <button disabled={disabled}>{t.lcverify}</button>
     </form>}
    </article>)}
    </aside>
   </div>}
 </main>
}
