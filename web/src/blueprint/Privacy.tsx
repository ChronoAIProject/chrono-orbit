import {useState} from 'react'
import type {ReactNode} from 'react'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import {privacyAction} from './client'
import type {PrivacyCommand,CopyImage} from './client'

function download(image:CopyImage){
 const link=document.createElement('a')
 link.href=URL.createObjectURL(new Blob([JSON.stringify(image)],{type:'application/json'}))
 link.download='orbit-'+image.year+'-'+image.id+'.json'
 link.click()
 URL.revokeObjectURL(link.href)
}
const time=(n:number)=>new Date(n*1000).toISOString().slice(0,19).replace('T',' ')
export function Privacy(props:YearProps){
 const {t}=props
 const [failure,tell]=useState('')
 const {view:v,toolbar,disabled,commit}=useAnnual(props,(c,y)=>c.privacy(y),(c,k,b:PrivacyCommand)=>c.commitPrivacy(k,b))
 const can=(r:string)=>v?.roles.includes(r)
 const field=(k:string,datetime=false)=><label key={k}>{t['pv'+k]}<input required={k!=='retainUntil'} name={k} type={datetime?'datetime-local':'text'} maxLength={200}/></label>
 const submit=(action:PrivacyCommand['action'])=>{
   if(v&&!disabled)commit({year:v.year,edition:v.edition,expectedRevision:v.revision,action})
 }
 const form=(kind:string,id:number,body?:ReactNode)=><form autoComplete="off" onSubmit={e=>{
   e.preventDefault()
   submit(privacyAction(new FormData(e.currentTarget),id))
 }}>
   <input name="kind" type="hidden" value={kind}/>
   <div className="bp-fields">{body}</div>
   <button>{t['pv'+kind]}</button>
 </form>
 return <main className="shell blueprint bp-plan bp-desk">
   <div className="bp-title"><h1>{t.privacy}</h1><a href="?">{t.companies}</a></div>
   {toolbar}<p>{t.pvnotice}</p>
   {v&&<div className="bp-grid" key={v.year+'-'+v.revision}>
    <fieldset disabled={disabled} className="wf-work">
     {can('handle')&&<>
      <h2>{t.pvcollect}</h2>
      {form('collect',0,<>
       {['field','value','purpose','basis','region'].map(k=>field(k))}
       <label>{t.pvclassification}<select name="classification" required defaultValue="restricted">
        {['internal','personal','restricted'].map(k=><option value={k} key={k}>{t['pv'+k]}</option>)}
       </select></label>
       {field('until',true)}{field('retainUntil',true)}
       <fieldset><legend>{t.pvlocations}</legend>
         {['template','context','log','knowledge','attachment','external'].map(k=><label key={k}><input type="checkbox" name="locations" value={k}/>{t['pv'+k]}</label>)}
       </fieldset>
      </>)}
      <label>{t.pvrestore}
       <input type="file" accept="application/json" onChange={async e=>{
        const file=e.currentTarget.files?.[0]
        if(!file)return
        tell('')
        try{
          const image=JSON.parse(await file.text()) as CopyImage
          if(image.issuer!==v.issuer||image.organizationId!==v.organizationId||image.year!==v.year||image.subject!==v.subject)throw Error()
          submit({kind:'restore',image})
        }catch{tell(t.pverror)}
       }}/>
      </label>
      {failure&&<p role="alert">{failure}</p>}
     </>}
     {can('review')&&form('sweep',0)}
     <h2>{t.pvhistory}</h2>
     {v.history.slice().reverse().map(h=><p key={h.revision+'-'+h.item}>#{h.revision} · {t['pv'+h.action]} · #{h.item} · {time(h.at)} {h.reference}</p>)}
    </fieldset>
    <aside><h2>{t.pvterms} · {v.items.length}</h2>
     {v.items.map(({id,terms:a,held,withdrawn,cleared,externalPending,license,image})=>
       <article key={id} className="bp-job">
         <strong>#{id} · {a.field} · {t['pv'+a.classification]}</strong>
         <p>{a.purpose} · {a.basis} · {a.region} · {a.locations.map(k=>t['pv'+k]).join(' / ')}</p>
         <p>{t.pvuntil} {time(a.until)} {a.retainUntil>0&&' · '+t.pvretainUntil+' '+time(a.retainUntil)}</p>
         <strong>{cleared?t.pvcleared:held?t.pvheld:withdrawn?t.pvwithdrawn:t.pvactive}</strong>
         {externalPending&&<p>{t.pvpending}</p>}
         {license&&<p>{license.instrument} · {license.author} · {time(license.expires)}</p>}
         <fieldset disabled={disabled}>
           {image&&<><p>{image.value}</p><button onClick={()=>download(image)}>{t.pvexport}</button>
             {form('correct',id,field('value'))}
             {form('checkUse',id,<>{field('region')}{field('purpose')}</>)}</>}
           {can('handle')&&!withdrawn&&form('withdraw',id)}
           {can('review')&&!cleared&&form(held?'release':'hold',id,field('reference'))}
           {can('approve')&&!held&&!withdrawn&&form('license',id,<>{['instrument','author','region','purpose'].map(k=>field(k))}{field('expires',true)}</>)}
         </fieldset>
       </article>)}
    </aside>
   </div>}
 </main>
}
