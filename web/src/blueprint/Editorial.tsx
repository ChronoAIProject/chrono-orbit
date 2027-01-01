import { useEffect, useState } from 'react'
import { starterManual, copyChanges, postStatus, audienceCount } from './client'
import type { blueprintClient, Change, EditorialView, Manual } from './client'

type Props={api:ReturnType<typeof blueprintClient>; revision:number; zh:boolean; locked:boolean; write:(change:Change)=>void; report:(error:unknown)=>void}
type Copy=(cn:string,en:string)=>string
type Act=(action:Record<string,unknown>)=>void
type Section={v:EditorialView; t:Copy; act:Act}

function statusLabel(t:Copy,key:string){
 const labels:Record<string,[string,string]>={
   approve:['批准','Approved'],return:['退回','Returned'],revoke:['撤批','Revoked'],hold:['暂缓','On hold'],
   tentative:['草案','Tentative'],column:['固定栏目','Regular column'],experiment:['试验空位','Experiment hold'],confirmed:['确认排期','Confirmed'],
   reply:['回复','Reply'],feature:['公开选题','Public pitch'],product:['产品改进','Product improvement'],
   quote:['引用','Quote'],followup:['二次互动','Follow-up'],watch:['继续观察','Monitor'],answer:['安排回答','Plan reply'],decline:['不处理','Decline'],
   continue:['继续','Continue'],stop:['停止','Stop'],revise:['改版','Revise'],
 }
 return labels[key]?t(...labels[key]):key
}
function text(f:FormData,k:string){return String(f.get(k)??'').trim()}
function optional(f:FormData,k:string){return text(f,k)||null}
function number(f:FormData,k:string){return Number(text(f,k))}
function utc(at:number){return new Date(at*1000).toISOString().slice(0,16)}
function instant(f:FormData,k:string){return Date.parse(text(f,k)+'Z')/1000}
function field(k:string,caption:string,value:string|number='',required=true,type='text'){
  return <label key={k}>{caption}<input name={k} type={type} required={required} defaultValue={value}/></label>
}
function submit(run:(f:FormData)=>void){
  return (event:React.FormEvent<HTMLFormElement>)=>{event.preventDefault();run(new FormData(event.currentTarget))}
}

export function Editorial({api,revision,zh,locked,write,report}:Props){
  const [view,set]=useState<EditorialView>()
  const [failed,fail]=useState(false)
  const t:Copy=(cn,en)=>zh?cn:en
  useEffect(()=>{
    let live=true
    api.editorial().then(v=>{if(live){fail(false);set(v)}}).catch(e=>{if(live){fail(true);report(e)}})
    return ()=>{live=false}
  },[api])
  if(failed||view&&view.revision!==revision)return <p role="alert">{t('请重新加载公司记录。','Reload the company records.')}</p>
  if(!view)return <progress aria-label={t('正在加载值班表','Loading shifts')}/>
  const act:Act=action=>write({kind:'editorial',action})
  const props={v:view,t,act}
  return <fieldset className="bp-news" disabled={locked}>
    <legend>{t('编辑部值班','Newsroom shift')} · r{revision}</legend>
    <p>{t('仅限合成演练。审批与渠道授权分开，本站不会对外发布。','Synthetic rehearsal only. Review and channel authority are separate. Nothing is sent externally.')}</p>
    <div className="bp-grid"><div>
      {!view.portable&&<section><h3>{t('第一次排班','First shift')}</h3><p>{t('先启用一份手册，再指定账号与岗位。核实来源后可登记简报，确认两项审核后才能排期。','Activate a guide, then assign accounts and seats. Verify a source to create a brief. Confirm a slot after both reviews.')}</p></section>}
      {view.portable && <RosterPanel {...props}/>}
    </div><aside>
      <GuidePanel {...props} zh={zh}/>
    </aside></div>
    {view.portable && <Research {...props}/>}
    {view.portable && <Writing {...props}/>}
    {view.portable && <Outbox {...props}/>}
    {view.portable && <Learning {...props}/>}
  </fieldset>
}

function GuidePanel({v,t,act,zh}:Section&{zh:boolean}){
  const [manual,edit]=useState(v.portable??starterManual(zh,false))
  const [error,invalid]=useState(false)
  const [epoch,reset]=useState(0)
  function addChannel(){
    let index=manual.channels.length
    while(manual.channels.some(c=>c.key==='channel_'+index))index++
    edit({...manual,channels:[...manual.channels,{...starterManual(zh,true).channels[0],key:'channel_'+index}]})
  }
  function choose(m:Manual){edit(m);reset(epoch+1);invalid(false)}
  const list=(f:FormData,key:string)=>text(f,key).split(/[,，]/).map(s=>s.trim()).filter(Boolean)
  return <section>
    <h3>{t('编辑手册','Editorial handbook')}</h3>
    <div className="bp-toolbar">
      <button type="button" onClick={()=>choose(starterManual(zh,false))}>{t('双品牌','Two brands')}</button>
      <button type="button" onClick={()=>choose(starterManual(zh,true))}>{t('单人','Solo')}</button>
      {v.portable && <a download="manual.json" href={'data:application/json;charset=utf-8,'+encodeURIComponent(JSON.stringify(v.portable,null,2))}>{t('导出当前手册','Export current guide')}</a>}
    </div>
    <form key={epoch} onSubmit={submit(f=>act({kind:'install',manual:{
      ...manual,principles:text(f,'principles'),independent:f.has('independent'),
      columns:list(f,'columns'),competitors:list(f,'competitors'),skills:list(f,'skills'),sources:list(f,'sources'),
      windows:[number(f,'early'),number(f,'late')],minimum:number(f,'minimum'),
      channels:manual.channels.map((_,i)=>({key:text(f,'key'+i),brand:text(f,'brand'+i),language:text(f,'language'+i),
        audience:text(f,'audience'+i),connector:text(f,'connector'+i),offsetMinutes:number(f,'offset'+i),from:number(f,'from'+i),until:number(f,'until'+i)}))
    }}))}>
      {field('principles',t('编辑原则','Editorial principles'),manual.principles)}
      {field('columns',t('栏目，逗号分隔','Columns, comma separated'),manual.columns.join(', '))}
      {field('sources',t('核验来源','Allowed sources'),manual.sources.join(', '))}
      {field('skills',t('技能','Skills'),manual.skills.join(', '),false)}
      {field('competitors',t('竞品','Peers'),manual.competitors.join(', '),false)}
      <label className="bp-check"><input type="checkbox" name="independent" defaultChecked={manual.independent}/>{t('作者、核验者、编辑三人分开','Separate author, checker and editor')}</label>
      {field('early',t('第一观察截止秒数','First observation ends after (s)'),manual.windows[0],true,'number')}
      {field('late',t('第二观察截止秒数','Second observation ends after (s)'),manual.windows[1],true,'number')}
      {field('minimum',t('最低样本','Minimum sample'),manual.minimum,true,'number')}
      {manual.channels.map((c,i)=><details key={c.key} open={i===0}>
        <summary>{c.brand} · {c.key}</summary>
        {field('key'+i,t('渠道标识','Channel ID'),c.key)}
        {field('brand'+i,t('品牌','Brand'),c.brand)}
        {field('language'+i,t('语言','Language'),c.language)}
        {field('audience'+i,t('受众','Audience'),c.audience)}
        {field('connector'+i,t('连接器（仅 sandbox）','Connector (sandbox only)'),c.connector)}
        {field('offset'+i,t('UTC 偏移分钟','UTC offset in minutes'),c.offsetMinutes,true,'number')}
        {field('from'+i,t('当地起始分钟','Local start minute'),c.from,true,'number')}
        {field('until'+i,t('当地结束分钟','Local end minute'),c.until,true,'number')}
        <button type="button" onClick={()=>edit({...manual,channels:manual.channels.filter((_,n)=>n!==i)})}>{t('移除渠道','Remove channel')}</button>
      </details>)}
      <button type="button" onClick={addChannel}>{t('新增渠道','Add channel')}</button>
      <p>{t('启用新版本后须重新排班，旧班表留档。','A new guide requires new shifts. Old shifts stay on record.')}</p>
      <button className="primary-button">{t('启用手册','Activate guide')}</button>
    </form>
    <details><summary>{t('导入与历史','Import and history')}</summary>
      <form onSubmit={submit(f=>{try{act({kind:'install',manual:JSON.parse(text(f,'import'))})}catch{invalid(true)}})}>
        <label>{t('仅粘贴导出的手册','Paste an exported guide only')}<textarea name="import" required/></label>
        {error&&<p role="alert">{t('格式无效','Invalid JSON')}</p>}
        <button>{t('导入并启用','Import and activate')}</button>
      </form>
      {v.book.guides.map(g=><details key={g.stamp.revision}><summary>v{g.stamp.revision} · {g.manual.principles}</summary><pre>{JSON.stringify(g.manual,null,2)}</pre></details>)}
    </details>
  </section>
}

function RosterPanel({v,t,act}:Section){
 const guide=v.book.guides.at(-1)!
 return <section><h3>{t('今日交接','Shift handover')} · v{guide.stamp.revision}</h3>
 {guide.manual.channels.map(c=>{
   const shifts=v.book.shifts.filter(s=>s.guide===guide.stamp.revision&&s.roster.channel===c.key)
   const current=shifts.at(-1), r=current?.roster, now=Math.floor(Date.now()/1000)
   return <section key={c.key}>
     <h4>{c.brand} · {c.key} · {c.language}</h4>
     <p>{v.ready.includes(c.key)?r?.editor===r?.publisher?t('可审稿。模拟执行人与授权编辑须为两人。','Review ready. Simulation requires a separate publisher and authorizing editor.'):t('可模拟，仍需逐稿审批和授权','Ready to simulate after approval and authorization'):t('仅草拟。核对连接器、账号、岗位与时间。','Draft only. Check connector, account, seats and times.')}</p>
     {r&&<p>r{current?.stamp.revision} · {r.owner} · {r.reason} → {r.next} · {utc(r.due)} UTC</p>}
     <details open={!r}><summary>{t('排班与交接','Assign or hand over')}</summary>
       <form onSubmit={submit(f=>act({kind:'handover',roster:{channel:c.key,account:optional(f,'account'),owner:text(f,'owner'),
         writer:optional(f,'writer'),checker:optional(f,'checker'),editor:optional(f,'editor'),publisher:optional(f,'publisher'),
         start:instant(f,'start'),due:instant(f,'due'),reason:text(f,'reason'),next:text(f,'next')}}))}>
         {field('account',t('合成账号标识','Synthetic account ID'),r?.account??'',false)}
         {field('owner',t('当班负责人','Shift owner'),r?.owner??v.subject)}
         <small>{t('填公司管理员的主体标识，空缺仅可草拟。','Use administrator subject IDs. Vacancies allow drafts only.')}</small>
         {(['writer','checker','editor','publisher'] as const).map((k,i)=>field(k,t(['作者','事实核验','编辑','渠道执行'][i],['Writer','Fact checker','Editor','Publisher'][i]),r?.[k]??(guide.manual.independent?'':v.subject),false))}
         {field('start',t('开始 UTC','Start UTC'),utc(now),true,'datetime-local')}
         {field('due',t('截止 UTC','Due UTC'),utc(now+28800),true,'datetime-local')}
         {field('reason',t('触发依据','Reason'),r?.reason)}
         {field('next',t('下一动作','Next action'),r?.next)}
         <button>{t('确认交班','Confirm handover')}</button>
       </form>
       {shifts.map(s=><p key={s.stamp.revision}>r{s.stamp.revision} · {s.roster.owner} · {s.roster.reason} → {s.roster.next} · {utc(s.roster.due)} UTC</p>)}
     </details>
   </section>
 })}
 </section>
}

function choice(name:string,caption:string,options:string[],labels=options,value?:string){
 return <label>{caption}<select name={name} defaultValue={value} required>{options.map((x,i)=><option key={x} value={x}>{labels[i]}</option>)}</select></label>
}
function tick(name:string,caption:string){
 return <label className="bp-check"><input type="checkbox" name={name}/>{caption}</label>
}
function Research({v,t,act}:Section){
 const now=Date.now()/1000, {findings,checks,briefs}=v.book, n=v.counts
 return <details><summary>{t('研究与选题','Research and pitches')} · {findings.length}</summary>
  <p>{t('独立原文','Originals')} {n.originals} · {t('账号','Accounts')} {n.accounts} · {t('表述','Expressions')} {n.expressions} · {t('互动','Interactions')} {n.interactions}</p>
  <div className="bp-grid"><section>
  {findings.map(({stamp,entry:e,guide,complete,duplicate,peers})=>{
    const id=stamp.revision, check=checks.find(c=>c.finding===id)
    const work=briefs.filter(b=>b.pitch.finding===id)
    const choices=['reply','feature','product'].filter(x=>!work.some(b=>b.pitch.purpose===x))
    return <article key={id}><h4>#{id} · {e.theme} · {e.account} / {e.class}</h4>
     <p>{e.source} · {e.original} → {e.parent} → {e.locator} · {t('采集','Collected')} {utc(stamp.at)} UTC</p>
     <blockquote>{e.quote??t('缺原文','Missing quotation')}</blockquote>
     <p>{t('团队推断','Team inference')} · {e.inference}</p>
     <p>{utc(e.from)} – {utc(e.until)} UTC · {e.published===null?t('缺日期','Undated'):utc(e.published)} · {e.interaction}</p>
     <p>{!e.available&&t('来源不可用 ','Unavailable ')}{e.truncated&&t('样本截断 ','Truncated ')}{duplicate&&t('重复互动 ','Duplicate interaction ')}
     {complete?t('同窗同类可比记录','Comparable earlier records')+' · '+(peers.join(', ')||'—'):t('证据不足','Insufficient evidence')}</p>
     {work.map(b=><p key={b.stamp.revision}>#{b.stamp.revision} · {statusLabel(t,b.pitch.purpose)} · {b.pitch.audience} → {b.pitch.goal} · {t('风险','Risk')} {b.pitch.risk}</p>)}
     {check?<p>{t('已核验','Checked')} · {check.stamp.actor} · {check.basis}</p>:<p>{t('待验证池','Pending verification')}</p>}
     {guide===v.book.guides.at(-1)?.stamp.revision&&complete&&e.original===e.locator&&(!check?
      <form onSubmit={submit(f=>act({kind:'verifySource',finding:id,basis:text(f,'basis'),asset:optional(f,'asset')}))}>
       {field('asset',t('许可素材编号，留空即无许可','Licensed asset ID, blank if none'),'',false)}
       {field('basis',t('原文核查依据','Verification evidence'))}<button>{t('核实来源','Verify source')}</button>
      </form>:choices.length>0&&<form onSubmit={submit(f=>act({kind:'pitch',pitch:{finding:id,purpose:text(f,'purpose'),audience:text(f,'audience'),goal:text(f,'goal'),risk:text(f,'risk')}}))}>
       {choice('purpose',t('用途','Purpose'),choices,choices.map(k=>k==='reply'?t('直接回复','Direct reply'):k==='feature'?t('公开选题','Public pitch'):t('产品改进','Product improvement')))}
       {field('audience',t('受众','Audience'))}{field('goal',t('预期行为','Intended behavior'))}{field('risk',t('风险','Risk'))}
       <button>{t('登记事项','Create brief')}</button>
      </form>)}
    </article>
  })}
  </section><form onSubmit={submit(f=>act({kind:'observe',entry:{
    source:text(f,'source'),locator:text(f,'locator'),original:text(f,'original'),parent:optional(f,'parent'),
    account:text(f,'account'),class:text(f,'class'),theme:text(f,'theme'),quote:optional(f,'quote'),inference:text(f,'inference'),
    interaction:optional(f,'interaction'),from:instant(f,'from'),until:instant(f,'until'),published:text(f,'published')?instant(f,'published'):null,
    truncated:f.has('truncated'),available:f.has('available')}}))}>
   {choice('source',t('授权来源','Permitted source'),v.portable!.sources)}
   {field('locator',t('本帖位置','Post locator'))}{field('original',t('原帖位置，首发填本帖','Original locator, same for original'))}
   {field('parent',t('父帖','Parent'),'',false)}{field('account',t('账号','Account'))}{field('class',t('账号类别','Account class'))}
   {field('theme',t('主题','Theme'))}{field('quote',t('原话','Verbatim quote'),'',false)}{field('inference',t('推断','Inference'))}
   {field('interaction',t('互动编号','Interaction ID'),'',false)}
   {field('from',t('样本起点 UTC','From UTC'),utc(now-86400),true,'datetime-local')}
   {field('until',t('样本终点 UTC','Until UTC'),utc(now),true,'datetime-local')}
   {field('published',t('发布时间 UTC','Published UTC'),'',false,'datetime-local')}
   {tick('truncated',t('样本截断','Truncated sample'))}{tick('available',t('可读取原文','Source available'))}
   <button>{t('采集观察','Record observation')}</button>
  </form></div>
 </details>
}

function Writing({v,t,act}:Section){
 const b=v.book, now=Date.now()/1000, g=v.portable!
 const briefs=b.briefs.filter(x=>x.pitch.purpose!=='product'&&b.findings.some(f=>f.stamp.revision===x.pitch.finding&&f.guide===b.guides.at(-1)?.stamp.revision))
 const channels=g.channels.map(c=>c.key)
 function editor(previous?:typeof b.drafts[number]){
   const c=previous?.copy
   return <form onSubmit={submit(f=>act({kind:'draft',copy:{
     brief:c?.brief??number(f,'brief'),replaces:previous?.stamp.revision??null,column:text(f,'column'),
     channel:text(f,'channel'),body:text(f,'body'),link:optional(f,'link'),asset:optional(f,'asset'),
     start:instant(f,'start'),end:instant(f,'end')}}))}>
     {!c&&choice('brief',t('选题简报','Brief'),briefs.map(x=>String(x.stamp.revision)),briefs.map(x=>'#'+x.stamp.revision+' · '+x.pitch.goal))}
     {choice('channel',t('当班渠道','Channel on duty'),channels,channels,c?.channel)}
     {choice('column',t('栏目','Column'),g.columns,g.columns,c?.column)}
     <label>{t('正文，链接另填','Body, links go below')}<textarea name="body" defaultValue={c?.body} required/></label>
     {field('link',t('引用原址 HTTPS','Original HTTPS URL'),c?.link??'',false,'url')}
     {field('asset',t('许可素材编号','Licensed asset ID'),c?.asset??'',false)}
     {field('start',t('候选起点 UTC','Start UTC'),utc(c?.start??now+300),true,'datetime-local')}
     {field('end',t('结束 UTC','End UTC'),utc(c?.end??now+3900),true,'datetime-local')}
     <button>{c?t('修订并重新送审','Revise and request reviews'):t('保存初稿','Save draft')}</button>
   </form>
 }
 return <details><summary>{t('写作、核验与排程','Copy, reviews and schedule')} · {t('待发布','In queue')} {v.queue.length}</summary>
   {briefs.length?<details><summary>{t('从简报起草','Write from a brief')}</summary>{editor()}</details>:<p>{t('先核实来源并建立简报。','Verify a source and create a brief first.')}</p>}
   {b.drafts.slice().reverse().map(d=>{
     const id=d.stamp.revision,c=d.copy, old=b.drafts.find(o=>o.stamp.revision===c.replaces)
     const latest=!b.drafts.some(x=>x.copy.replaces===id)
     const sameShift=b.shifts.filter(x=>x.guide===b.guides.at(-1)?.stamp.revision&&x.roster.channel===c.channel).at(-1)?.stamp.revision===d.shift
     return <article key={id}>
       <h4>#{id} · {c.column} · {d.account??'—'} · {c.channel} · {t('简报','Brief')} #{c.brief} · {d.stamp.actor}</h4>
       <p>{utc(c.start)} – {utc(c.end)} UTC · {v.queue.includes(id)?t('已确认待发布','Confirmed in queue'):t('不在发布队列','Outside queue')}</p>
       <blockquote>{c.body}</blockquote><p>{c.link} {c.asset}</p>
       {!d.supported&&<p role="alert">{t('核对原文数字、链接和素材许可。','Check numbers, original link and asset rights.')}</p>}
       {old&&<details><summary>{t('与上版对比','Compare with')} #{old.stamp.revision}</summary>
        {copyChanges(old.copy,c).map(k=><p key={k}>{k} · <del>{old.copy[k]??'—'}</del> → <ins>{c[k]??'—'}</ins></p>)}
        {old.account!==d.account&&<p>{old.account} → {d.account}</p>}
       </details>}
       {b.reviews.filter(r=>r.draft===id).map(r=><p key={r.stamp.revision}>r{r.stamp.revision} · {r.facts?t('事实','Facts'):t('表达','Style')} · {r.stamp.actor} · {statusLabel(t,r.verdict)} · {r.reason}</p>)}
       {b.calendar.filter(r=>r.draft===id).map(r=><p key={r.stamp.revision}>r{r.stamp.revision} · {statusLabel(t,r.slot)} · {r.stamp.actor}</p>)}
       {b.notes.filter(n=>n.draft===id||n.account!==null&&n.account===d.account).map(n=><p key={n.stamp.revision}>{n.account?t('账号策略','Account policy'):t('本版批注','This version')} · {n.stamp.actor} · {n.text}</p>)}
       {latest&&<details><summary>{t('修订与批注','Revise and comment')}</summary>
         <form onSubmit={submit(f=>act({kind:'note',text:text(f,'note'),...(f.has('policy')?{account:d.account}:{draft:id})}))}>
          {field('note',t('本稿意见','Draft note'))}{d.account&&tick('policy',t('仅作账号策略','Apply only to account'))}<button>{t('记下意见','Add note')}</button>
         </form>{editor(d)}
       </details>}
       {latest&&sameShift&&<div className="bp-grid">
         <form onSubmit={submit(f=>act({kind:'review',draft:id,facts:text(f,'lane')==='facts',verdict:text(f,'verdict'),reason:text(f,'reason')}))}>
          {choice('lane',t('审核','Review'),['facts','style'],[t('事实','Facts'),t('表达','Style')])}
          {choice('verdict',t('结果','Decision'),['hold','return','revoke','approve'],[t('暂缓','Hold'),t('退回','Return'),t('撤批','Revoke'),t('批准','Approve')])}
          {field('reason',t('核验依据','Review basis'))}<button>{t('登记审核','Record decision')}</button>
         </form>
         <form onSubmit={submit(f=>act({kind:'schedule',draft:id,slot:text(f,'slot')}))}>
          {choice('slot',t('排期类型','Slot type'),['tentative','column','experiment','confirmed'],[t('草案，释放占位','Tentative, release slot'),t('固定栏目','Regular column'),t('试验空位','Experiment hold'),t('确认排期','Confirmed')])}
          <button>{t('更新排程','Update schedule')}</button>
         </form>
       </div>}
     </article>
   })}
 </details>
}

function Outbox({v,t,act}:Section){
 const b=v.book
 const actions=['original','reply','quote','correct','withdraw']
 const labels=[t('原创','Original'),t('回复','Reply'),t('引用','Quote'),t('更正','Correct'),t('撤回','Withdraw')]
 const label=(op:string)=>labels[actions.indexOf(op)]??op
 const request=(draft:number,op:string,target:number|null=null)=>{
    const d=b.drafts.find(x=>x.stamp.revision===draft)!
    const brief=b.briefs.find(x=>x.stamp.revision===d.copy.brief)!
    const prior=b.sandbox.find(x=>x.stamp.revision===target)
    const parent=prior?.reference??(op==='original'?null:brief.parent)
    const shift=b.shifts.find(x=>x.stamp.revision===d.shift)!
    const time=op==='withdraw'?{start:shift.roster.start,end:shift.roster.due}:d.copy
    return <details key={op}><summary>{label(op)} · #{draft} · {d.account} · {parent}</summary>
      <blockquote>{d.copy.body}</blockquote>
      <p>{d.copy.channel} · {d.copy.link} · {d.copy.asset} · {utc(time.start)} – {utc(time.end)} UTC</p>
      <form onSubmit={submit(f=>act({kind:'authorizePost',scope:{draft,channel:d.copy.channel,account:d.account,operation:op,parent,target,
        start:time.start,end:time.end,reason:text(f,'reason')}}))}>
       {field('reason',t('授权依据与影响范围','Authority and impact'))}
       <button>{t('单次授权，仅限模拟','Authorize once for simulation')}</button>
      </form>
    </details>
 }
 return <details><summary>{t('模拟渠道与查证','Simulated channel and lookup')} · {t('已确认','Confirmed')} {v.confirmed.length}</summary>
   <p>{t('每次授权仅限所列版本、账号、渠道、目标和时段。执行人须与授权人不同。','Each permit covers one version, account, channel, target and window. The executor must be different from the authorizer.')}</p>
   <div className="bp-grid"><section>
   <h4>{t('等待授权','Awaiting authorization')}</h4>
   {v.queue.map(id=>{
    const d=b.drafts.find(x=>x.stamp.revision===id)!
    const brief=b.briefs.find(x=>x.stamp.revision===d.copy.brief)!
    const prior=b.sandbox.find(x=>x.scope.draft===d.copy.replaces&&v.confirmed.includes(x.stamp.revision))
    return <article key={id}>{brief.pitch.purpose==='reply'?request(id,'reply'):[request(id,'original'),request(id,'quote')]}
      {prior&&request(id,'correct',prior.stamp.revision)}</article>
   })}
   </section><section>
   <h4>{t('执行与撤权','Execute or revoke')}</h4>
   {b.permits.map(p=>{
     const id=p.stamp.revision, s=p.scope, rev=b.revocations.find(x=>x.permit===id)
     return <article key={id}><p>#{id} · {label(s.operation)} · {s.channel}/{s.account} · {t('稿件','Draft')} #{s.draft} · {s.parent} · {p.stamp.actor} → {p.executor}</p>
       <p>{s.reason} · {utc(s.start)} – {utc(s.end)} UTC</p>
       {rev?<p>{t('已撤权','Revoked')} · {rev.reason}</p>:!b.sandbox.some(x=>x.permit===id)&&<>
        {v.subject===p.stamp.actor&&<form onSubmit={submit(f=>act({kind:'revokePost',permit:id,reason:text(f,'why')}))}>
          {field('why',t('撤销理由','Reason'))}<button>{t('撤销授权','Revoke permit')}</button>
        </form>}
        {v.subject===p.executor&&<form onSubmit={submit(f=>act({kind:'simulatePost',permit:id,response:text(f,'response')}))}>
          {choice('response',t('模拟结果','Simulate'),['accept','loseResponse','reject'],[t('接收','Accept'),t('已收但回包丢失','Lose response after acceptance'),t('拒绝','Reject')])}
          <button>{t('执行这一次模拟','Run this simulation')}</button>
        </form>}
       </>}
     </article>
   })}
   </section></div>
   <h4>{t('模拟记录，未对外发布','Simulation log, no external publication')}</h4>
   {b.sandbox.map(p=>{
     const id=p.stamp.revision,state=postStatus(p,v.confirmed)
     return <article key={id}>
       <p>#{id} · {label(p.scope.operation)} · {p.scope.account} · {p.scope.parent} · {t('授权','Permit')} #{p.permit}</p>
       <blockquote>{p.body}</blockquote><p>{p.link} {p.asset}</p>
       {state==='confirmed'?<p>{t('模拟已确认','Simulation confirmed')} · {p.reference}</p>:state==='rejected'?<p>{t('模拟已拒绝','Simulation rejected')}</p>:
         <p>{t('结果未知，禁止重发','Unknown, do not resend')} {p.stamp.actor===v.subject&&<button type="button" onClick={()=>act({kind:'lookupPost',post:id})}>{t('查回本次结果','Look up this attempt')}</button>}</p>}
       {state==='confirmed'&&p.scope.operation!=='withdraw'&&!b.sandbox.some(x=>x.scope.target===id&&x.response!=='reject')&&request(p.scope.draft,'withdraw',id)}
     </article>
   })}
 </details>
}

function Learning({v,t,act}:Section){
 const [bad,showError]=useState(false)
 const b=v.book, drafts=v.queue.map(String)
 const content=v.confirmed.filter(id=>b.sandbox.some(x=>x.stamp.revision===id&&x.scope.operation!=='withdraw'))
 const when=(key:string)=>({early:t('提前','Early'),timely:t('已准时采集','On time'),late:t('迟到','Late'),pending:t('待采集','Pending'),duplicate:t('重复','Duplicate'),missing:t('漏采','Missed')}[key]??key)
 const reasons:Record<string,string>={
   not_confirmed:t('尚未确认','Unconfirmed'),changed_or_unknown:t('更正、撤回或状态未知','Changed or unconfirmed'),
   missing:t('漏采','Missed'),pending:t('待采','Pending'),unknown:t('计数未知','Unknown count'),
   metric_changed:t('口径变化','Metric changed'),promotion_or_anomaly:t('推广或异常','Promotion or anomaly'),
   insufficient_or_invalid:t('样本不足或数值无效','Insufficient or invalid sample')}
 const describe=(x:string)=>{const a=x.split(':');const reason=a.pop()!;return a.join(' / ')+' · '+(reasons[reason]??reason)}
 const count=(n:number|null)=>n??t('未知','Unknown')
 return <details><summary>{t('观察、互动与复盘','Observations, interactions and learning')} · {b.samples.length}</summary>
  <p>{t('只比较发布时间。两个观察窗均需达到样本下限。数据来自人工记录的模拟渠道，差异不代表因果。','Compare posting times only. Both windows must meet the sample threshold. Simulated observations are manually recorded. Differences do not prove causation.')}</p>
  <div className="bp-grid"><section>
   <h4>{t('预登记配对试验','Preregister a pair')}</h4>
   {drafts.length<2?<p>{t('先确认两份只有时段不同的未来排期。','Confirm two future slots that differ only in time.')}</p>:
    <form onSubmit={submit(f=>act({kind:'pair',plan:{first:number(f,'first'),second:number(f,'second'),metric:text(f,'metric'),hypothesis:text(f,'hypothesis'),exclusions:text(f,'exclusions')}}))}>
      {choice('first',t('对照稿号','Control draft'),drafts)}{choice('second',t('晚发稿号','Later draft'),drafts,drafts,drafts[1])}
      {field('hypothesis',t('假设','Hypothesis'))}{field('metric',t('主指标，按自然触达计算比例','Primary metric per organic reach'))}
      {field('exclusions',t('排除条件，采集时须标注','Exclusions to flag at collection'))}
      <button>{t('固定配对条件','Register pair')}</button>
    </form>}
   {v.comparisons.map(r=>{
     const p=b.pairs.find(x=>x.stamp.revision===r.pair)!,plan=p.plan,lesson=b.lessons.find(l=>l.result.pair===r.pair)
     return <article key={r.pair}>
      <h4>#{r.pair} · {plan.hypothesis} · #{plan.first} / #{plan.second}</h4>
      <p>v{p.guide} · {plan.metric} · {plan.exclusions} · {t('读数','Readings')} {r.reads.join(', ')}</p>
      {r.excluded.length?<p>{t('暂不判断','Inconclusive')} · {r.excluded.map(describe).join(' · ')}</p>:
        <p>{r.higher?t('较高观察比例','Higher observed rate')+' #'+r.higher:t('观察比例相同','Equal observed rates')}</p>}
      {lesson?<p>{statusLabel(t,lesson.course)} · {lesson.reason} · v{lesson.guide} → r{lesson.stamp.revision}</p>:!r.excluded.length&&
       <form onSubmit={submit(f=>act({kind:'learn',pair:r.pair,course:text(f,'course'),reason:text(f,'reason'),principles:optional(f,'principles')}))}>
         {choice('course',t('提案','Proposal'),['continue','stop','revise'],[t('继续','Continue'),t('停止','Stop'),t('改版','Revise')])}
         {field('reason',t('结论与局限','Conclusion and limits'))}{field('principles',t('仅改版时填新原则，将启用新手册并需重新排班','Only for revision. New principles activate a guide and require new shifts.'),'',false)}
         <button>{t('记录复盘决定','Record decision')}</button>
       </form>}
     </article>
   })}
  </section><section>
    <h4>{t('渠道观察，时间均为 UTC','Observation times in UTC')}</h4>
    {bad&&<p role="alert">{t('计数应为非负整数或留空。','Enter a non-negative whole count or leave blank.')}</p>}
    {v.observations.map(o=><details key={o.post+'-'+o.window}>
       <summary>#{o.post} · +{o.window}s · {when(o.timing)}</summary>
       <p>{new Date(o.due*1000).toISOString()} – {new Date(o.until*1000).toISOString()}</p>
       {b.samples.filter(r=>r.sample.post===o.post&&r.sample.window===o.window).map(({sample:s,timing,stamp})=>
          <p key={stamp.revision}>r{stamp.revision} · {when(timing)} · {s.metric} {count(s.hits)} / {count(s.organic)} · {t('付费','Paid')} {count(s.paid)} · {s.abnormal}</p>)}
       <form onSubmit={submit(f=>{
         try{act({kind:'snapshot',sample:{post:o.post,window:o.window,metric:text(f,'metric'),organic:audienceCount(f,'organic'),
           hits:audienceCount(f,'hits'),paid:audienceCount(f,'paid'),abnormal:optional(f,'abnormal')}})}
         catch{showError(true)}
       })}>
         {field('metric',t('指标名称','Metric'))}
         {field('organic',t('自然触达，未知留空','Organic reach, blank if unknown'),'',false,'number')}
         {field('hits',t('自然触达中达标数','Organic conversions'),'',false,'number')}
         {field('paid',t('付费触达','Paid reach'),'',false,'number')}
         {field('abnormal',t('异常或排除因素','Anomaly or exclusion'),'',false)}
         <button>{t('按当前时间记录','Capture now')}</button>
       </form>
    </details>)}
  </section></div>
  <details><summary>{t('社区处置记录','Community responses')}</summary>
    {b.touches.map(({touch:x,stamp})=><p key={stamp.revision}>#{stamp.revision} · {x.event} · {statusLabel(t,x.kind)} → {statusLabel(t,x.choice)} · {x.reason} · {t('前次','Prior')} {x.previous??'—'} · {t('来源','Source')} {x.finding??'—'}</p>)}
    {content.length>0&&<form onSubmit={submit(f=>act({kind:'respond',touch:{post:number(f,'post'),event:text(f,'event'),kind:text(f,'kind'),previous:number(f,'previous')||null,choice:text(f,'choice'),reason:text(f,'reason'),finding:number(f,'finding')||null}}))}>
      {choice('post',t('模拟记录号','Simulation ID'),content.map(String))}
      {field('event',t('渠道唯一互动编号','Unique channel event ID'))}
      {choice('kind',t('关系','Interaction'),['reply','quote','followup'],[t('回复','Reply'),t('引用','Quote'),t('二次互动','Follow-up')])}
      {field('previous',t('仅二次互动填前次记录号','Previous record for follow-up only'),'',false,'number')}
      {field('finding',t('研究来源编号','Research record ID'),'',false,'number')}
      {choice('choice',t('安排','Action'),['watch','answer','decline'],[t('继续观察','Monitor'),t('安排回答','Plan a reply'),t('不处理','Decline')])}
      {field('reason',t('理由','Rationale'))}<button>{t('记录，不发送','Record without sending')}</button>
    </form>}
  </details>
 </details>
}
