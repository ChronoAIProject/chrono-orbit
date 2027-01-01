import { useEffect, useState } from 'react'
import { ArrowDown, ArrowUp, RefreshCw } from 'lucide-react'
import { blueprintClient, BlueprintError, panels } from './client'
import type { Agenda, DeskRequest, DeskSnapshot, DeskTicket, FlowBook, Panel } from './client'

type Copy = Record<string,string>
const date = (v:number) => new Date(v*1000).toLocaleString()
const formValue = (data:FormData,name:string)=>String(data.get(name) ?? '').trim()
const path = (org:string) => '?organization='+encodeURIComponent(org)
const meetingLink = (key:string) => '#agenda-'+key

function Meeting({a,t,link=false}:{a:Agenda;t:Copy;link?:boolean}) {
  const job=a.assignment
  const done=a.followUp
  return <div id={'agenda-'+a.key}>
    <h3>{a.meeting} · {a.topic}</h3>
    <p>{a.author} · {date(a.at)} · {a.key}</p>
    {job && <>
      <p>{job.decision} · {job.subject} · {date(job.due)}</p>
      <p>{t.deskDispatch} <code>{job.dispatch}</code> · {link?<a href={'#activity-'+job.run}>{job.run}</a>:job.run}</p>
    </>}
    {a.escalatedAt && <p>{t.flow_escalated} · {date(a.escalatedAt)}</p>}
    {done && <p id={'follow-'+a.key}>{t.deskClosed} · {done.meeting} · {date(done.at)} · {done.author} · {link && job
      ? <a href={'#activity-'+job.run}>{done.ticket}</a>:done.ticket} · {done.evidence}</p>}
  </div>
}

function InboxItem({item,t,org}:{item:DeskSnapshot['inbox'][number];t:Copy;org:string}) {
  const review=item.review
  return <article className="bp-job" id={'note-'+item.key}>
    <strong>{item.meeting} · {item.topic}</strong>
    {review && <>
      <p>{t.deskDecision} · {review.decision}</p>
      <p>{t.deskSubject} · {review.responsible}</p>
      {review.canReview && <a href={path(org)+'&controls=1#case-'+review.action+'-'+review.object}>
        {t.ctlRole_review} · {review.object}
      </a>}
    </>}
    <p>{t.deadline} · {date(item.due)}</p>
    {item.escalatedAt && <p>{t.flow_escalated} · {date(item.escalatedAt)}</p>}
    <p><a href={'#run-'+item.run}>{t.desk_details} · {item.run}</a></p>
    <div id={'run-'+item.run}>
      {item.ticket && <p>{t.deskLinked} · {item.ticket}</p>}
      <p>{item.closed?t.deskClosed:t.awaiting} · {item.followUpMeeting && item.followUpMeeting+' · '}
        <a href={'#note-'+item.key}>{item.meeting} · {item.key}</a>
      </p>
    </div>
  </article>
}

function Ticket({row,t}:{row:DeskTicket;t:Copy}) {
  return <div className="bp-job" id={'ticket-'+row.key}>
    <strong>{row.ticket} · {row.status} · v{row.revision}</strong>
    <p>{t.deskGuild} · {date(row.observedAt)}</p>
    <p>{row.workspaceId} · {row.step} #{row.attempt}</p>
    <dl>
      <div><dt>{t.deskAssignee}</dt><dd>{row.assignee?row.assignee.type+' · '+row.assignee.id:t.unknown}</dd></div>
      <div><dt>{t.deskBlocked}</dt><dd>{row.blockedBy.join(', ')||t.none}</dd></div>
      <div><dt>{t.deskWaiting}</dt><dd>{row.waitingFor??t.unknown}</dd></div>
      <div><dt>{t.deskGuildDue}</dt><dd>{row.dueAt??t.unknown}</dd></div>
    </dl>
  </div>
}

function Content({name,t,data}:{name:Panel;t:Copy;data:DeskSnapshot}) {
  const layout=data.admin?.versions.find(v=>v.version===data.layoutVersion)
  const rows=data.activities
  const agenda=data.admin?.agenda ?? []
  const observed=data.observations??[]
  const reference=(row:DeskTicket)=>data.panels.includes('details')?<a href={'#ticket-'+row.key}>{row.ticket}</a>:row.ticket
  if(name==='inbox') return data.inbox.length ? data.inbox.map(i=>
    <InboxItem key={i.key} item={i} org={data.organizationId} t={t}/>) : t.none
  if (!data.admin) return t.deskLimited
  switch(name){
    case 'organization': {
      if(!data.chart) return t.deskChartUnknown
      const {active,at,version}=data.chart
      if(!active) return t.deskNoChart
      const labels=new Map(active.nodes.map(n=>[n.id,n.label]))
      return <>
        <p>Orbit · {t.deskActivated} v{version} · {date(at)}</p>
        {active.nodes.map(node=><div key={node.id}>
          <strong>{node.label}</strong> · {node.kind} · {node.id}
          {active.edges.filter(e=>e.source===node.id).map(e=><p key={e.id}>
            {e.kind} → {labels.get(e.target)??e.target} · {e.scope}
          </p>)}
        </div>)}
      </>
    }
    case 'goals': return layout?.objective ?? t.unknown
    case 'forecast': return <p>{t.deskEstimateSource} · {layout?.forecastMinor ?? t.unknown}</p>
    case 'meetings': return agenda.length ? agenda.map(a=>{
      const job=rows.find(r=>r.agendaKey===a.key && a.assignment?.run===r.run)
      return <section key={a.key}>
        <Meeting a={a} t={t} link={!!job}/>
        {job && !data.panels.includes('details') && <div className="bp-job" id={'activity-'+job.run}>
          <strong>{job.object} · v{job.version} · {job.step}</strong>
          <p>{job.result==null?t.awaiting:job.result?t.completed:t.rejected}</p>
          <a href={meetingLink(a.key)}>{a.meeting} · {a.topic}</a>
          {a.followUp && <a href={'#follow-'+a.key}>{a.followUp.meeting} · {a.followUp.ticket}</a>}
        </div>}
      </section>
    }) : t.none
    case 'calendar': return <>
      {!rows.some(r=>r.deadline!=null)&&!agenda.some(a=>a.assignment&&!a.followUp)&&!observed.some(o=>o.dueAt)&&t.none}
      {observed.filter(o=>o.dueAt).map(o=><p key={o.key}>{t.deskGuildDue} · {o.dueAt} · {reference(o)} · {date(o.observedAt)}</p>)}
      {agenda.filter(a=>a.assignment&&!a.followUp).map(a=><p key={a.key}>{date(a.assignment!.due)} · {a.topic}</p>)}
      {rows.filter(r=>r.deadline!=null).map(r=><p key={r.run}>{date(r.deadline!)} · {r.object} · {r.step}</p>)}
    </>
    case 'load': {
      const counts=new Map<string,number>()
      for(const a of agenda) if(a.assignment&&!a.followUp)counts.set(a.assignment.subject,(counts.get(a.assignment.subject)??0)+1)
      const parties=new Map<string,DeskTicket[]>()
      for(const item of observed) {
        const party=item.assignee?item.assignee.type+' · '+item.assignee.id:t.unknown
        const list=parties.get(party)??[]
        list.push(item)
        parties.set(party,list)
      }
      return <>
        <p>{t.deskLoadScope}</p>{counts.size?Array.from(counts,([id,n])=><p key={id}>{id} · {n}</p>):t.none}
        <p>{t.deskOpenTickets}</p>{parties.size?Array.from(parties,([party,tickets])=><div key={party}>
          <strong>{party}</strong>
          {tickets.map(o=><p key={o.key}>{reference(o)} · {o.status} · {date(o.observedAt)}</p>)}
        </div>):t.deskUnverified}
      </>
    }
    case 'decisions': return !rows.some(r=>r.decisions.length)?t.none:rows.flatMap(r=>r.decisions.map((v,i)=><p key={r.run+i}>{r.object} · {t['flow_'+v] ?? v}</p>))
    case 'board': return rows.length ? rows.map(r=><p key={r.run}>
      {data.panels.includes('details')||(r.agendaKey&&data.panels.includes('meetings'))
        ? <a href={'#activity-'+r.run}>{r.object}</a>:r.object} · {r.step} · {r.result==null?t.awaiting:r.result?t.completed:t.rejected}
    </p>) : t.none
    case 'details': return !rows.length?t.none:rows.map(r=>{
      const tickets=observed.filter(o=>o.run===r.run)
      const item=agenda.find(a=>a.key===r.agendaKey && a.assignment?.run===r.run)
      return <section key={r.run} id={'activity-'+r.run}>
        <h3>{r.object} · v{r.version}</h3>
        <p>Orbit · {date(r.at)} · {r.author} · {r.run} · {r.step} #{r.activation}</p>
        {item && <>
          <p><a href={meetingLink(item.key)}>{item.meeting} · {item.topic}</a>
            {item.followUp && <> → <a href={'#follow-'+item.key}>{item.followUp.meeting} · {item.followUp.ticket}</a></>}
          </p>
          {!data.panels.includes('meetings') && <Meeting a={item} t={t} link/>}
        </>}
        <p>{t.deskEstimated} {r.estimateMinor} · {t.deskActual} {t.unknown}</p>
        {r.tickets.length>0 && <p>{t.deskLinked} · {r.tickets.join(', ')}</p>}
        {tickets.length?tickets.map(o=><Ticket key={o.key} row={o} t={t}/>):<p>{t.deskUnverified}</p>}
        {r.simulations.length>0 && <p>{t.deskSimulated} · {r.simulations.join(', ')}</p>}
      </section>
    })
  }
}

export function Desk({subject,org,hosted,t}:{subject:string;org:string;hosted:boolean;t:Copy}) {
  const [data,setData]=useState<DeskSnapshot>()
  const [status,setStatus]=useState('loading')
  const [version,setVersion]=useState<number|null>()
  const [refresh,reload]=useState(0)
  useEffect(()=>{
    let current:AbortController|undefined
    const stop=()=>{current?.abort();setData(undefined);setStatus('deskDisconnected')}
    const load=async()=>{
      current?.abort()
      if(document.hidden||!navigator.onLine){stop();return}
      const controller=new AbortController()
      current=controller
      setStatus('loading')
      setData(undefined)
      const client=blueprintClient(subject,org,controller.signal,fetch,hosted)
      try {
        let view=await client.desk()
        while(!controller.signal.aborted){
          setVersion(view.layoutVersion)
          setData(view)
          setStatus('')
          // One blocking request per changed projection. Never retry a timeout or denial.
          const previous={issuer:view.issuer,cursor:view.cursor}
          try {
            view=await client.desk(previous)
          } catch(error) {
            if(controller.signal.aborted)return
            if(!(error instanceof BlueprintError && error.status===503 && error.message==='change_stream_required'))throw error
            setData(undefined)
            const latest=await client.desk()
            if(controller.signal.aborted)return
            if(latest.issuer!==previous.issuer)throw new BlueprintError('account_changed',409)
            setData(latest)
            setVersion(latest.layoutVersion)
            setStatus('deskManual')
            return
          }
        }
      }catch(error){
        if(controller.signal.aborted)return
        setData(undefined)
        if(error instanceof BlueprintError && [401,403,404,409].includes(error.status)){
          setVersion(undefined);setStatus('deskDenied')
        } else setStatus('deskDisconnected')
      }
    }
    window.addEventListener('offline',stop)
    window.addEventListener('online',load)
    document.addEventListener('visibilitychange',load)
    load()
    return ()=>{
      current?.abort()
      window.removeEventListener('offline',stop)
      window.removeEventListener('online',load)
      document.removeEventListener('visibilitychange',load)
    }
  },[org,subject,hosted,refresh])
  return <main className="shell blueprint">
    <div className="bp-title"><h1>{t.desk}</h1>
      <button onClick={()=>reload(n=>n+1)}><RefreshCw size={14}/>{t.reload}</button>
    </div>
    <div className="bp-toolbar">{org} {version!=null && <b>{t.deskLayout} v{version}</b>}
      {data?.revision!=null && <span>Orbit #{data.revision}</span>}
      {data?.admin && <a href={path(org)}>{t.title}</a>}
    </div>
    {status && <p role="status">{t[status]}</p>}
    {data && <>
      <p>{status!=='deskManual' && t.deskSnapshot+' · '}{data.role}</p>
      {!data.admin && <p>{data.role==='member'?t.deskScope:t.deskLimited}</p>}
      <div className="bp-grid bp-desk">{data.panels.filter(name=>data.admin||(data.role==='member'&&name==='inbox')).map(name=><section key={name}>
        <h2>{t['desk_'+name]}</h2><Content name={name} t={t} data={data}/>
      </section>)}</div>
    </>}
  </main>
}

type EditorProps = {book:FlowBook;org:string;t:Copy;locked:boolean;submit:(r:DeskRequest)=>void}
function Assign({book,t,submit,a}:{a:Agenda}&Pick<EditorProps,'book'|'t'|'submit'>) {
  const graphs=book.versions.filter(v=>v.published&&v.graph.triggers.includes('manual')
    && !book.versions.some(newer=>newer.published&&newer.graph.key===v.graph.key&&newer.revision>v.revision))
  const [selected,choose]=useState(0)
  const v=graphs.find(g=>g.revision===selected)??graphs[0]
  if(a.followUp)return null
  if(a.assignment)return <form onSubmit={e=>{
    e.preventDefault()
    submit({kind:'close',key:a.key,meeting:formValue(new FormData(e.currentTarget),'meeting')})
  }}>
    <label>{t.deskFollow}<input name="meeting" required/></label>
    <button>{t.deskClose}</button>
  </form>
  if(!v)return <p>{t.dispatch_required}</p>
  return <form onSubmit={e=>{
    e.preventDefault()
    const data=new FormData(e.currentTarget)
    const values=Object.fromEntries(v.graph.fields.map(k=>[k,formValue(data,'field-'+k)]))
    submit({kind:'resolve',key:a.key,decision:formValue(data,'decision'),subject:formValue(data,'subject'),
      due:Math.floor(new Date(formValue(data,'due')).getTime()/1000),version:v.revision,input:{values,amountMinor:Number(data.get('amount'))}})
  }}>
    <p>{t.deskResolveHelp}</p>
    <label>{t.deskDecision}<input name="decision" required/></label>
    <label>{t.deskSubject}<input required name="subject"/></label>
    <label>{t.deadline}<input type="datetime-local" name="due" required/></label>
    <label>{t.workflow}<select value={v.revision} onChange={e=>choose(Number(e.target.value))}>
      {graphs.map(g=><option key={g.revision} value={g.revision}>{g.graph.key} · v{g.revision}</option>)}
    </select></label>
    <label>{t.flow_amountMinor}<input type="number" min={0} required name="amount"/></label>
    {v.graph.fields.map(k=><label key={k}>{k}<input required name={'field-'+k}/></label>)}
    <button>{t.deskResolve}</button>
  </form>
}

export function DeskEditor({book,t,locked,submit,org}:EditorProps) {
  const head=book.desk.versions.at(-1)
  const [list,order]=useState<Panel[]>(head?.panels??[...panels])
  const move=(i:number,offset:number)=>{
    const items=list.slice()
    items.splice(i+offset,0,...items.splice(i,1))
    order(items)
  }
  return <fieldset className="wf-work" disabled={locked}>
    <a href={path(org)+'&desk=1'}>{t.deskOpen}</a>
    <div className="bp-grid">
      <div>
        <h2>{t.deskLayout} {head && 'v'+head.version}</h2>
        {list.map((name,i)=><div className="bp-toolbar" key={name}>
          <b>{i+1} · {t['desk_'+name]}</b>
          <button aria-label={t.earlier} disabled={!i} onClick={()=>move(i,-1)}><ArrowUp size={14}/></button>
          <button aria-label={t.later} disabled={i===list.length-1} onClick={()=>move(i,1)}><ArrowDown size={14}/></button>
          <button onClick={()=>order(list.filter(v=>v!==name))}>{t.remove}</button>
        </div>)}
        {panels.filter(p=>!list.includes(p)).map(p=><button key={p} onClick={()=>order([...list,p])}>+ {t['desk_'+p]}</button>)}
        <form onSubmit={e=>{
          e.preventDefault()
          const data=new FormData(e.currentTarget)
          const forecast=formValue(data,'forecast')
          submit({kind:'design',base:head?.version??null,panels:list,objective:formValue(data,'objective'),forecastMinor:forecast?Number(forecast):null})
        }}>
          <label>{t.desk_goals}<input defaultValue={head?.objective} name="objective" required/></label>
          <label>{t.deskEstimateSource}<input defaultValue={head?.forecastMinor??''} type="number" min={0} name="forecast"/></label>
          <button disabled={!list.length}>{t.save}</button>
        </form>
        {head&&!head.published && <button onClick={()=>submit({kind:'release',draft:head.version})}>{t.publish} · v{head.version}</button>}
      </div>
      <aside>
        <h2>{t.desk_meetings}</h2>
        <form onSubmit={e=>{
          e.preventDefault()
          const data=new FormData(e.currentTarget)
          submit({kind:'propose',key:formValue(data,'key'),meeting:formValue(data,'meeting'),topic:formValue(data,'topic')})
        }}>
          <label>{t.deskMeeting}<input name="meeting" required/></label>
          <label>{t.deskAgendaKey}<input name="key" required pattern="[a-z][a-z0-9_]{0,47}"/></label>
          <label>{t.deskTopic}<input name="topic" required/></label>
          <button>{t.deskPropose}</button>
        </form>
        {book.desk.agenda.map(a=><section key={a.key}><Meeting t={t} a={a}/><Assign a={a} t={t} book={book} submit={submit}/></section>)}
      </aside>
    </div>
  </fieldset>
}
