import { useEffect, useRef, useState } from 'react'
import { ArrowRight, Building2, ChevronDown, CircleOff, ClipboardCheck, Clock3, FilePenLine, History, Network, Plus, ShieldCheck, Users } from 'lucide-react'
import { blueprintClient, BlueprintError } from './blueprint/client'
import { localDate, organizationChart, unix } from './chart'
import { dispatches } from './dispatch'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { appointmentRef, mandateFields, mandateHistory, mandateRef, mandates, mandateTargets, mandateWorkspaces, recoverMandate, representation, writeMandate } from './mandates'
import type { Edit, Limit, Mandate, MandateReceipt, MandateRef, Representation } from './mandates'

type Copy = Record<string,string>
type Props = { company: CompanyDetail; t: Copy; reload: () => void }
type Targets = ReturnType<typeof mandateTargets>
const date = (n: number) => new Date(n * 1000).toLocaleString()
const value = (form: FormData, key: string) => String(form.get(key) ?? '').trim()
const fieldNames = (t: Copy, limit: Limit) => mandateFields.filter(k => limit[k]).map(k => t['m_'+k]).join(' · ')
const limits = (data: FormData): Limit => ({
  goal: data.has('goal'), role: data.has('role'), acceptance: data.has('acceptance'), until: unix(value(data,'until')),
})

function Bounds({t, previous}: {t: Copy; previous?: Limit}) {
  return <>
    <fieldset className="mandate-bounds">
      <legend>{t.mFields}</legend>
      {mandateFields.map(k => <label key={k}>
        <input name={k} type="checkbox" defaultChecked={previous?.[k]} disabled={previous && !previous[k]} />{t['m_'+k]}
      </label>)}
    </fieldset>
    <div className="employee-pair">
      {!previous && <label>{t.mFrom}<input type="datetime-local" name="from" step="1" /></label>}
      <label>{t.keyEnd}<input name="until" type="datetime-local" required step="1"
        max={previous && localDate(previous.until)} defaultValue={previous && localDate(previous.until)} /></label>
    </div>
  </>
}

function NewMandate({ t, targets, spaces, name, busy, submit }: {
  t: Copy; targets: Targets; spaces: string[]; name: string; busy: boolean; submit: (op: Edit) => void
}) {
  const [index,setIndex] = useState(0)
  const [contact,setContact] = useState('')
  const ref = appointmentRef(contact)
  const selected = targets[index]
  if (!selected) return <p role="status">{t.mNoFlow}</p>
  return <form className="employee-fields" onSubmit={event => {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    const id = crypto.randomUUID()
    const { workflow, version, step } = selected
    submit({ mandateId: id, requestId: id, expectedRevision: 0, change: {
      kind: 'grant', limit: limits(form), grant: {
        workflow, version, step, action: value(form, 'action') === 'publish' ? 'publish' : 'draft',
        from: unix(value(form,'from')), workspaceId: value(form,'workspace'),
        delegate: {
          organizationId: value(form,'org'), subject: value(form,'subject'), workspaceId: value(form,'employeeWorkspace'),
          appointmentId: value(form,'appointment'), scope: value(form,'scope'), agentId: value(form,'agent'),
        },
      },
    } })
  }}>
    <div className="mandate-line mandate-route">
      <div><Building2 size={19}/><span>{t.mOwner}</span><strong>{name}</strong></div>
      <ArrowRight aria-hidden="true" size={18}/>
      <div><Users size={19}/><span>{t.mDepartment}</span><strong>{selected.department ?? selected.role}</strong></div>
      <ArrowRight aria-hidden="true" size={18}/>
      <div><Network size={19}/><span>{selected.published ? t.mPublished : t.mDraft} v{selected.version}</span>
        <strong>{selected.label}{selected.multiStep && ' / '+selected.step}</strong></div>
    </div>
    <div className="employee-pair">
      <label>{t.mStep}<select value={index} onChange={e => setIndex(Number(e.target.value))}>
        {targets.map((n,i) => <option key={i} value={i}>
          {n.label}{n.multiStep && ' / '+n.step} · {n.department ?? n.role} · {n.published ? t.mPublished : t.mDraft} v{n.version}
        </option>)}
      </select></label>
      <label>{t.mAction}<select name="action" key={index} required defaultValue="">
        <option value="" disabled>{t.mPick}</option>
        <option value="draft">{t.m_draft}</option>
        {!selected.published && <option value="publish">{t.m_publish}</option>}
      </select></label>
    </div>
    <label>{t.mTargetWorkspace}
      <input name="workspace" list="mandate-workspaces" defaultValue={spaces.length === 1 ? spaces[0] : ''}
        required spellCheck={false} placeholder={t.mWorkspaceHint}/>
      {spaces.length > 0 && <small>{t.mEarlier}</small>}
    </label>
    <datalist id="mandate-workspaces">{spaces.map(id=><option key={id} value={id}/>)}</datalist>
    <h3>{t.mDelegate}</h3>
    <p>{t.mHow}</p>
    <div className="employee-pair">
      <label>{t.mPaste}<input type="text" autoComplete="off" spellCheck={false}
        value={contact} maxLength={2048} placeholder={t.mOptional}
        onChange={e=>setContact(e.target.value.trim())}/></label>
      <label>{t.mSubject}<input name="subject" autoComplete="off" spellCheck={false} required/></label>
    </div>
    {contact && !ref && <p role="alert">{t.mBadRef}</p>}
    <div className="employee-pair" key={ref ? contact : ''}>
      {([['org',t.mOrganization,ref?.organizationId],['employeeWorkspace',t.mWorkspace,ref?.workspaceId],
        ['agent',t.keyAgent,ref?.agentId],['appointment',t.mAppointment,ref?.appointmentId],['scope',t.mScope,ref?.scope]]).map(([name,label,val]) =>
        <label key={name}>{label}<input name={name} defaultValue={val} readOnly={!!ref} autoComplete="off" spellCheck={false} required /></label>)}
    </div>
    <Bounds t={t} />
    <p>{t.mNoEffect}</p>
    <button className="primary-button" disabled={busy || (!!contact && !ref)}>{t.mCreate}</button>
  </form>
}

function Terms({ item, company, target, at, t }: { item: Mandate; company: CompanyDetail; target?: string; at: number; t: Copy }) {
  const { grant:g, limit } = item
  const d = g.delegate
  const state = item.revoked ? t.mRevoked : at >= limit.until ? t.mExpired : at < g.from ? t.mFuture : t.mWithin
  return <>
    <div className="mandate-line">
      <div><Building2 size={19}/><span>{t.mOwner}</span><strong>{target ?? company.company.name}</strong></div>
      <ArrowRight aria-hidden="true" size={18}/>
      <div><Users size={19}/><span>{target ? company.company.name : t.mDelegate}</span><strong>{d.scope}</strong>
        <code>{d.agentId}</code></div>
      <ArrowRight aria-hidden="true" size={18}/>
      <div><Network size={19}/><span>{t['m_'+g.action]}</span><strong>{g.workflow} / {g.step} · v{g.version}</strong></div>
    </div>
    <div className="mandate-term"><span><FilePenLine size={15}/>{fieldNames(t,limit)}</span>
      <span><Clock3 size={15}/>{state} · {date(limit.until)}</span></div>
    <p>{t.mId} <code>{item.mandateId}</code> · v{item.revision}</p>
    <details><summary>{t.mIdentity}</summary>
      <dl>{[[t.mOwner,target ?? company.organizationId],[t.mTargetWorkspace,g.workspaceId],
        [t.mOrganization,d.organizationId],[t.mWorkspace,d.workspaceId],[t.mSubject,d.subject],
        [t.mAppointment,d.appointmentId],[t.mStarts,g.from ? date(g.from) : t.mImmediate]].map(([key,val]) =>
          <div key={key}><dt>{key}</dt><dd><code>{val}</code></dd></div>)}</dl>
    </details>
  </>
}

function Timeline({ rows,t }: { rows: MandateReceipt[]; t: Copy }) {
  return <ol className="mandate-events">{rows.map(r => <li key={r.requestId}>
    <strong>v{r.revision} · {t['m_'+r.change.kind]}</strong> <time>{date(r.recordedAt)}</time>
    {r.change.kind !== 'revoke' && <span>{fieldNames(t,r.change.limit)} · {date(r.change.limit.until)}</span>}
    <small>{t['m_'+r.channel]} · {t.mAuthor} <code>{r.subject}</code></small><small>{t.keyRequest} <code>{r.requestId}</code></small>
  </li>)}</ol>
}

type View = 'out' | 'new' | 'in'
export function MandatePanel({ company,t,reload }: Props) {
  const [open,setOpen] = useState(false)
  return <details className="employee-keys mandates" onToggle={e => {
    if (e.currentTarget === e.target) setOpen(e.currentTarget.open)
  }}>
    <summary><ShieldCheck size={19}/>{t.mTitle}<ChevronDown size={18}/></summary>
    {open && <Desk key={JSON.stringify([company.issuer,company.organizationId,company.subject,company.role])} company={company} t={t} reload={reload}/>}
  </details>
}

function Desk({ company,t,reload }: Props) {
  const owner = company.role === 'admin'
  const storage = JSON.stringify(['orbit-mandate',company.issuer,company.subject,company.organizationId])
  const [view,setView] = useState<View>(owner ? 'out' : 'in')
  const [items,setItems] = useState<Mandate[]>()
  const [next,setNext] = useState<string|null>()
  const [at,setAt] = useState(0)
  const [targets,setTargets] = useState<Targets>()
  const [spaces,setSpaces] = useState<string[]>([])
  const [received,setReceived] = useState<Representation>()
  const [edit,setEdit] = useState<{id:string;kind:'narrow'|'revoke'}>()
  const [history,setHistory] = useState<MandateReceipt[]>()
  const [pending,setPending] = useState<Edit | MandateRef | undefined>(() => {
    if (!owner) return
    try {
      return mandateRef(JSON.parse(sessionStorage.getItem(storage) ?? 'null'))
    } catch { /* A write will require working storage. */ }
  })
  const [busy,setBusy] = useState(false)
  const [notice,setNotice] = useState('')
  const [confirmed,setConfirmed] = useState<MandateReceipt>()
  const current = useRef<AbortController | null>(null)

  async function run(work: (signal: AbortSignal) => Promise<void>) {
    if (current.current) return
    const c = new AbortController()
    current.current = c
    setBusy(true)
    setNotice('')
    setConfirmed(undefined)
    try {
      await work(c.signal)
    } catch (error) {
      if (c.signal.aborted) return
      if (error instanceof CompanyError || error instanceof BlueprintError) {
        if ([401,403].includes(error.status) || error.message === 'account_changed') {
          setItems(undefined); setReceived(undefined); setTargets(undefined); setHistory(undefined)
          reload(); return
        }
        if (error.status === 404) { setNotice('mMissing'); return }
        if (error.status === 409) { setNotice('mConflict'); return }
        if (error.status === 400) { setNotice('mInvalid'); return }
      }
      setNotice('mUnavailable')
    } finally {
      if (current.current === c) { current.current=null; setBusy(false) }
    }
  }

  async function list(signal: AbortSignal, after?: string) {
    const page = await mandates(company,signal,after)
    if (signal.aborted) return
    setItems(prior => after && prior ? [...prior,...page.items] : page.items)
    setAt(page.at)
    setNext(page.next)
  }

  useEffect(() => {
    if (owner) void run(list)
    return () => { current.current?.abort(); current.current=null }
  }, [owner])

  function changeView(tab: View) {
    setView(tab); setNotice(''); setEdit(undefined); setHistory(undefined); setReceived(undefined); setConfirmed(undefined)
    if (tab === 'out') { setItems(undefined); void run(list) }
    if (tab === 'new') {
      setTargets(undefined)
      void run(async signal => {
        const [space,chart,queue] = await Promise.all([
          blueprintClient(company.subject, company.organizationId, signal, fetch, false).load(),
          organizationChart(company,signal),
          dispatches(company,signal).catch(error=>{
            if (error instanceof CompanyError && (error.status < 500 || error.message==='account_changed')) throw error
            return undefined
          }),
        ])
        signal.throwIfAborted()
        setSpaces(mandateWorkspaces(company,chart,queue))
        setTargets(mandateTargets(space,chart.active?.nodes))
      })
    }
  }

  function forgetReference() {
    try { sessionStorage.removeItem(storage) }
    catch { setNotice('mStorage'); return }
    setPending(undefined)
  }

  function submit(op: Edit | MandateRef, recover = false) {
    void run(async signal => {
      const send = !recover && 'change' in op
      if (send) {
        const ref = mandateRef(op)
        if (!ref) { setNotice('mInvalid'); return }
        try { sessionStorage.setItem(storage,JSON.stringify(ref)) }
        catch { setNotice('mStorage'); return }
        setPending(op)
      }
      let result
      try {
        result = send ? await writeMandate(company,op,signal) : await recoverMandate(company,op,signal)
      } catch (error) {
        if (send && error instanceof CompanyError && [400,409,413,422].includes(error.status)) forgetReference()
        throw error
      }
      forgetReference()
      setConfirmed(result.receipt); setEdit(undefined); setView('out'); setItems(undefined)
      setHistory(result.history)
      await list(signal)
    })
  }

  const locked = busy || !!pending
  return <section aria-busy={busy}>
    <div className="company-actions mandate-views">
      {owner && <button className="company-link" disabled={locked} aria-pressed={view==='out'} onClick={() => changeView('out')}>{t.mOut}</button>}
      <button className="company-link" disabled={locked} aria-pressed={view==='in'} onClick={() => changeView('in')}>{t.mIn}</button>
      {owner && <button className="company-link mandate-new" aria-pressed={view==='new'} disabled={locked} onClick={() => changeView('new')}><Plus size={16}/>{t.mNew}</button>}
    </div>
    {busy && <p role="status">{t.working}</p>}
    {notice && <p role="alert">{t[notice]}</p>}
    {pending && !busy && <div className="company-notice">
      <p>{t.mUncertain} <code>{pending.mandateId}</code> · <code>{pending.requestId}</code></p>
      <button className="company-link" onClick={() => submit(pending,true)}>{t.check}</button>
      {'change' in pending && <button className="company-link" onClick={() => submit(pending)}>{t.repeat}</button>}
      {notice && <button className="company-link" onClick={forgetReference}>{t.mForget}</button>}
    </div>}
    {confirmed && <p role="status"><ClipboardCheck size={16}/> {t.mSaved} <code>{confirmed.mandateId}</code> · v{confirmed.revision}</p>}
    {view==='in' && <>
      <p>{t.mOrganization} <code>{company.organizationId}</code><br/>{t.mSubject} <code>{company.subject}</code></p>
      <form className="employee-fields" onChange={() => setReceived(undefined)} onSubmit={e => {
        e.preventDefault()
        const data = new FormData(e.currentTarget)
        setReceived(undefined)
        void run(async signal => setReceived(await representation(company,value(data,'target'),value(data,'id'),signal)))
      }}>
        <div className="employee-pair">
          <label>{t.mOwnerId}<input name="target" required spellCheck={false} readOnly={busy} /></label>
          <label>{t.mId}<input name="id" required spellCheck={false} readOnly={busy} /></label>
        </div>
        <button className="primary-button" disabled={locked}>{t.mCheck}</button>
      </form>
      {received && <article><Terms item={received.mandate} target={received.target} company={company} t={t} at={received.at}/>
        {received.publicationScope && <p className="mandate-term">
          {received.publicationScope === 'withinScope'
            ? <span><ClipboardCheck size={16}/>{t.mScopeMatch}</span>
            : <span><CircleOff size={16}/>{t.mScopeBlocked}</span>}
        </p>}
        <p>{t.mChecked} {date(received.at)} · {t.mNeed}</p>
      </article>}
    </>}
    {view==='new' && targets && <NewMandate t={t} busy={locked} targets={targets} name={company.company.name} spaces={spaces} submit={submit}/>}
    {view==='out' && <>
      {items && <p>{items.length ? t.mNoEffect : t.mEmpty}</p>}
      {confirmed && history?.[0]?.mandateId===confirmed.mandateId && <Timeline rows={history} t={t}/>}
      {items?.map(item => {
        const id = item.mandateId
        const editing = edit?.id===id ? edit.kind : undefined
        return <article key={id}>
          <Terms item={item} company={company} at={at} t={t}/>
          <div className="company-actions">
            <button className="company-link" disabled={locked} onClick={() => {
              setEdit(undefined); setHistory(undefined)
              void run(async signal => setHistory(await mandateHistory(company,id,signal)))
            }}><History size={16}/>{t.mHistory}</button>
            {!item.revoked && item.limit.until>at && <>
              <button className="company-link" disabled={locked} onClick={() => setEdit({id,kind:'narrow'})}>{t.m_narrow}</button>
              <button className="company-link employee-revoke" disabled={locked} onClick={() => setEdit({id,kind:'revoke'})}><CircleOff size={15}/>{t.m_revoke}</button>
            </>}
          </div>
          {!confirmed && history?.[0]?.mandateId===id && <Timeline rows={history} t={t}/>}
          {editing && <form key={editing} className="employee-fields" onSubmit={e => {
            e.preventDefault()
            submit({ mandateId:id, expectedRevision:item.revision, requestId:crypto.randomUUID(),
              change:editing==='narrow' ? {kind:'narrow',limit:limits(new FormData(e.currentTarget))} : {kind:'revoke'} })
          }}>
            {editing==='narrow' ? <Bounds t={t} previous={item.limit}/> : <p>{t.mConfirmRevoke}</p>}
            <div className="company-actions">
              <button className="primary-button" disabled={locked}>{editing==='narrow' ? t.mSaveLimits : t.mRevokeNow}</button>
              <button type="button" className="company-link" disabled={locked} onClick={() => setEdit(undefined)}>{t.mCancel}</button>
            </div>
          </form>}
        </article>
      })}
      {items && next && <button className="company-link" disabled={locked} onClick={() => void run(signal => list(signal,next))}>{t.mMore}</button>}
    </>}
  </section>
}
