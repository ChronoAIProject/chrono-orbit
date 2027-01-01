import type {ReactNode} from 'react'
import {useAnnual} from './Strategy'
import type {YearProps} from './Strategy'
import {regulatedInput} from './client'
import type {RegulatedCommand} from './client'

const stamp=(seconds:number)=>new Date(seconds*1000).toLocaleString()
export function Regulated(props:YearProps){
 const {subject,t}=props
 const {view:v,disabled,commit,toolbar}=useAnnual(props,(c,y)=>c.regulated(y),(c,k,b:RegulatedCommand)=>c.commitRegulated(k,b))
 const can=(role:string)=>v?.roles.includes(role)
 const field=(s:string,type='text',max?:number)=><label>{t['rg'+s]}
   <input name={s} required type={type} min={type==='number'?1:undefined} max={max} spellCheck={false}/>
 </label>
 const form=(kind:string,ref:string,children?:ReactNode)=><form autoComplete="off" onSubmit={e=>{
   e.preventDefault()
   if(!disabled&&v)commit({year:v.year,edition:v.edition,expectedRevision:v.revision,action:regulatedInput(new FormData(e.currentTarget),kind,ref)})
  }}>
   <div className="bp-fields">{children??field('evidence')}</div>
   <button disabled={disabled}>{t['rg'+kind]}</button>
 </form>
 const current=v?.templates.filter((x,i,all)=>!all.slice(i+1).some(y=>x.rule.region===y.rule.region))
 return <main className="shell blueprint bp-plan bp-desk">
   <div className="bp-title"><h1>{t.regulated}</h1><a href="?">{t.companies}</a></div>
   {toolbar}
   <p>{t.rgnote}</p>
   {v&&<div key={v.year+'-'+v.revision} className="bp-grid">
    <fieldset className="wf-work" disabled={disabled}>
     {can('review')&&<>
      <details><summary>{t.rgpublish}</summary><p>{t.rgsetup}</p>
       {form('publish','',<>
        {field('region')}{field('qualification')}{field('source')}
        {field('flowVersion','number')}{field('escalateAt','number',5)}
        {field('retentionSeconds','number',315360000)}{field('renewalSeconds','number',31536000)}
       </>)}
      </details>
      <details><summary>{t.rgqualify}</summary>
       {form('qualify','',<>
        {field('region')}{field('qualification')}{field('number')}{field('subject')}
        {field('source')}{field('publicKey')}{field('from','datetime-local')}{field('until','datetime-local')}
       </>)}
      </details>
     </>}
     {v.templates.map(({rule:r,version,registrar})=><article key={version}>
       <h2>{r.region} · v{version} · {r.qualification}</h2>
       <p>{r.source} · {registrar}</p>
       <p>{t.rgflowVersion} {r.flowVersion} · {t.rgescalateAt} {r.escalateAt}</p>
       <p>{t.rgretentionSeconds} {r.retentionSeconds} · {t.rgrenewalSeconds} {r.renewalSeconds}</p>
       {can('handle')&&current?.some(x=>x.version===version)&&<details><summary>{t.rgopen}</summary>
         {form('open','',<>
          <input type="hidden" name="region" value={r.region}/><input type="hidden" name="version" value={version}/>
          {field('reference')}{field('number')}{field('level','number',5)}{field('material')}{field('consentUntil','datetime-local')}
          <label><input type="checkbox" required value="yes" name="consent"/>{t.rgconsent}</label>
         </>)}
       </details>}
     </article>)}
     {v.licenses.map(({professional:p,revoked,version})=><details key={version}>
       <summary>{p.number} · {p.region} · {p.qualification} {revoked&&t.rgrecalled}</summary>
       <p>{p.subject} · {p.source} · {stamp(p.from)} → {stamp(p.until)}</p><code>{p.publicKey}</code>
       {revoked?<p>{stamp(revoked.at)} · {revoked.evidence}</p>:can('review')&&p.subject!==subject&&form('revoke',p.number)}
     </details>)}
    </fieldset>
    <aside>
     {v.cases.map(({case:c,active,challenge,renewalDue})=>{
       const ref=c.reference,owner=can('handle')&&c.owner===subject
       const reviewed=can('review')&&c.owner!==subject&&c.receipt?.signer!==subject
       const has=(s:string)=>c.events.some(x=>x.operation===s)
       const follow=(action:string)=><details><summary>{t['rg'+action]}</summary>{form(action,ref)}</details>
       return <article key={ref} className="bp-job">
         <h2>{c.region} · v{c.version} · {c.receipt?t.rgsigned:t.rgpending}</h2>
         <p>{ref} · {c.owner}</p>
         <p>{c.number} · {t.rglevel} {c.level} · {t.rgconsentUntil} {stamp(c.consentUntil)}</p>
         {c.material&&<p>{t.rgmaterial} · {c.material}</p>}
         {!active&&<strong>{t.rgstopped}</strong>}
         <p>{t.rgkeep} {stamp(c.keepUntil)}</p>
         {c.receipt&&<details><summary>{t.rgsigned} #{c.receipt.revision}</summary>
           <p>{c.receipt.signer} · {stamp(c.receipt.at)}</p>
           <textarea aria-label={t.rgsigned} value={c.receipt.message} readOnly/><code>{c.receipt.signature}</code>
         </details>}
         {challenge&&<><label>{t.rgchallenge}<textarea rows={5} readOnly value={challenge}/></label>
           {form('sign',ref,field('signature'))}</>}
         {active&&owner&&!c.receipt&&<p>{t.rgnext}</p>}
         {active&&c.receipt&&<p>{t.rgrenew} {stamp(c.renewAt)} {renewalDue&&<strong>{t.rgdue}</strong>}</p>}
         <ol>{c.events.map(e=><li key={e.revision}>{t['rg'+e.operation]} · {e.evidence} · {stamp(e.at)} · {e.actor}</li>)}</ol>
         {active&&reviewed&&!c.receipt&&!has('escalate')&&follow('escalate')}
         {active&&owner&&c.receipt&&!has('complain')&&follow('complain')}
         {active&&owner&&has('complain')&&!has('appeal')&&follow('appeal')}
         {active&&reviewed&&has('appeal')&&!has('correct')&&follow('correct')}
         {reviewed&&renewalDue&&follow('remind')}
         {owner&&active&&follow('withdraw')}
         {owner&&!has('exit')&&follow('exit')}
         {reviewed&&!active&&!has('dispose')&&follow('dispose')}
       </article>
     })}
    </aside>
   </div>}
 </main>
}
