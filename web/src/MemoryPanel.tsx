import { useEffect, useRef, useState } from 'react'
import type { FormEvent } from 'react'
import { localDate, unix } from './chart'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import type { Appointment, StaffingView } from './staffing'
import { getMemory, readMemoryRevision, scopes, updateMemory } from './memory'
import type { Entry, Fact, MemoryChange, MemoryCommand, MemoryTarget, MemoryView, Receipt, Scope } from './memory'

type Labels = Record<string, string>
type Props = {
  company: CompanyDetail; view: StaffingView; appointments: Appointment[]; t: Labels; reload: () => void
}
const date = (at: number) => new Date(at * 1000).toLocaleString()
function form(submit: (v: (name: string) => string) => void) {
  return (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    const data = new FormData(e.currentTarget)
    submit(name => String(data.get(name) ?? '').trim())
  }
}

export function MemoryPanel({ company, view, appointments, t, reload }: Props) {
  const [opened, setOpened] = useState(false)
  const [profile, setProfile] = useState('')
  const [project, setProject] = useState('')
  const now = Date.now() / 1000
  const active = appointments.filter(a => a.until === null && a.onboardedAt !== null && a.validUntil > now &&
    !view.duty.departed.includes(a.agentId) && !view.duty.suspended.includes(a.agentId))
  const [selected, setSelected] = useState(() => active[0]?.id ?? '')
  const a = active.find(a => a.id === selected)
  const target = a && { ...company, workspaceId: view.workspaceId, agentId: a.agentId,
    access: { appointment: a.id, profileVersion: Number(profile), project: project.trim() || null, customer: null } }
  return <details className="memory-details duty-details" onToggle={e => {
    if (e.target === e.currentTarget) setOpened(e.currentTarget.open)
  }}>
    <summary>{t.memTitle}</summary>
    <p>{t.memIntro}</p>
    {!active.length ? <p>{t.memNone}</p> : <section className="staff-summary perf-panel">
      <div className="chart-entry">
        <label>{t.memAppointment}<select name="memoryAppointment" value={a?.id ?? ''} onChange={e => {
          setSelected(e.target.value); setProfile(''); setProject('')
        }}>
          {!a && <option value="" disabled>—</option>}
          {active.map(v => <option value={v.id} key={v.id}>{v.agentId} · {date(v.from)}</option>)}
        </select></label>
        <label>{t.memProfile}<input type="number" name="profileVersion" min={1} required value={profile}
          onChange={e => setProfile(e.target.value)} /></label>
        <label>{t.memProject}<input name="project" value={project} autoComplete="off" onChange={e => setProject(e.target.value)} /></label>
      </div>
      {a && <p className="memory-identity"><code>{a.agentId}</code> · {date(a.from)}</p>}
      {opened && target && <Workspace key={JSON.stringify([company.subject, target.access.appointment, profile, project])} target={target} reload={reload} t={t} />}
    </section>}
  </details>
}

function Workspace({ target, reload, t }: { target: MemoryTarget; reload: () => void; t: Labels }) {
  const [revision, setRevision] = useState<number>()
  const [view, setView] = useState<MemoryView>()
  const [receipt, setReceipt] = useState<Receipt>()
  const [pending, setPending] = useState<MemoryCommand>()
  const [notice, setNotice] = useState('')
  const [busy, setBusy] = useState(false)
  const [pack, setPack] = useState('')
  const ref = useRef<AbortController | null>(null)
  const panel = useRef<HTMLDivElement>(null)
  const project = target.access.project
  useEffect(() => {
    const container = panel.current?.closest('.staffing-panel')
    function clear() {
      if (!document.hidden && container?.hasAttribute('open')) return
      ref.current?.abort()
      setBusy(false)
      setView(undefined)
      setRevision(undefined)
      setReceipt(undefined)
    }
    document.addEventListener('visibilitychange', clear)
    container?.addEventListener('toggle', clear)
    return () => {
      ref.current?.abort()
      document.removeEventListener('visibilitychange', clear)
      container?.removeEventListener('toggle', clear)
    }
  }, [])
  useEffect(() => {
    if (!view) return
    // Never retain an open context beyond the earliest known expiry.
    const timer = window.setTimeout(() => {
      setView(undefined)
      setRevision(undefined)
      setNotice(t.memExpired)
    }, Math.min(2147483647, Math.max(0, view.validUntil * 1000 - Date.now())))
    return () => clearTimeout(timer)
  }, [view, t])

  async function run(input?: MemoryCommand, query?: { term: string; pack: string | null }) {
    if (ref.current && !ref.current.signal.aborted) return
    const controller = new AbortController()
    const { signal } = controller
    ref.current = controller
    setBusy(true)
    setNotice('')
    setView(undefined)
    setReceipt(undefined)
    setRevision(undefined)
    if (input) setPending(input)
    try {
      if (input) {
        const result = await updateMemory(target, signal, input)
        if (signal.aborted) return
        setPending(undefined)
        setRevision(result.revision)
        setReceipt(result)
        if (result.operation === 'export') setPack(result.requestId)
      } else if (query) {
        const result = await getMemory(target, signal, query.term, query.pack)
        if (signal.aborted) return
        setView(result)
        setRevision(result.revision)
      } else {
        const rev = await readMemoryRevision(target, signal)
        if (!signal.aborted) setRevision(rev)
      }
    } catch (error) {
      if (signal.aborted) return
      if (error instanceof CompanyError && error.status < 500) setPending(undefined)
      if (error instanceof CompanyError && (error.status === 401 || error.message === 'account_changed')) return reload()
      setNotice(error instanceof CompanyError && t[error.message] ? t[error.message] : t.memory_unconfirmed)
    } finally {
      if (ref.current === controller) {
        setBusy(false)
        ref.current = null
      }
    }
  }
  const save = (change: MemoryChange) => {
    if (revision === undefined || busy || pending) return
    void run({ requestId: crypto.randomUUID(), expectedRevision: revision, change })
  }
  return <div ref={panel} className="memory-work" aria-busy={busy}>
    {notice && <p role="alert">{notice}</p>}
    {pending && !busy && <button type="button" className="company-link" onClick={() => void run(pending)}>{t.repeat} · {pending.requestId}</button>}
    <fieldset className="employee-fields memory-fields" disabled={!target.access.profileVersion || busy || !!pending}>
      <form className="chart-entry" autoComplete="off" onSubmit={form(v => void run(undefined, { term: v('term'), pack: null }))}>
        <label>{t.memTerm}<input name="term" onChange={() => setView(undefined)} /></label>
        <button className="company-link memory-search">{t.memSearch}</button>
        <button type="button" className="company-link" onClick={() => void run()}>{t.memRead}</button>
      </form>
      {revision !== undefined && <p role="status">{t.memRevision} #{revision}
        {receipt && <> · {receipt.operation === 'export' ? t.memPackage : t.memSaved} <code>{receipt.requestId}</code></>}</p>}
      {revision !== undefined && project && <details>
        <summary>{t.memGrant}</summary><p>{t.memRights}</p>
        <form className="chart-entry" onSubmit={form(v => save({ kind: 'grant', evidence: v('evidence'), until: unix(v('until')) }))}>
          <label>{t.memProof}<input name="evidence" required /></label>
          <label>{t.memUntil}<input type="datetime-local" name="until" required /></label>
          <button className="company-link">{t.memGrant}</button>
        </form>
        <button className="company-link employee-revoke" onClick={() => save({ kind: 'revoke' })}>{t.memRevoke}</button>
      </details>}
      {revision !== undefined && <Editor t={t} project={!!project} save={save} />}
      <p>{t.memGap}</p>
      <form className="chart-entry" autoComplete="off" onSubmit={form(v => void run(undefined, { term: '', pack: v('package') }))}>
        <label>{t.memPackage}<input name="package" required value={pack}
          onChange={e => { setView(undefined); setPack(e.target.value) }} /></label>
        <button className="company-link">{t.memImport}</button>
        {revision !== undefined && <button type="button" className="company-link" onClick={() => save({ kind: 'export' })}>{t.memExport}</button>}
      </form>
      {view && <section className="memory-results">
        {view.excluded > 0 && <p>{t.memSkipped} {view.excluded}</p>}
        {!view.facts.length && <p>{t.memEmpty}</p>}
        {view.facts.map(f => <article key={f.id}>
          <strong>{t['mem_' + f.scope]} · #{f.version}</strong>
          <p>{f.entry.text}</p>
          <p>{t.memSource} · {f.entry.source} · {t.memProgress} · {f.entry.progress}</p>
          <p>{t.memUntil} {date(f.entry.until)} · <code>{f.id}</code></p>
          <Editor fact={f} t={t} project={!!project} save={save} />
        </article>)}
        <details><summary>{t.memAudit} · {view.audit.length}</summary>
          {view.audit.map(v => <p key={v.requestId}>#{v.revision} · {date(v.at)} · {t['mem_' + v.operation]} ·
            <code>{v.fact ?? v.requestId}</code> · {t.memProfile} {v.profileVersion} · <code>{v.subject}</code></p>)}
        </details>
      </section>}
    </fieldset>
  </div>
}

function Editor({ fact, project, t, save }: { fact?: Fact; project: boolean; t: Labels; save: (change: MemoryChange) => void }) {
  const [scope, setScope] = useState<Scope>(fact?.scope ?? (project ? 'project' : 'personal'))
  const label = fact ? t.memCorrect : t.memRecord
  return <details className="memory-edit">
    <summary>{label}</summary><p>{t.memFormHint}</p>
    <form className="chart-entry" autoComplete="off" onSubmit={form(v => {
      const entry: Entry = { text: v('text'), source: v('source'), progress: v('progress'),
        until: unix(v('until')), transfer: scope !== 'personal' && !!v('transfer') }
      save(fact ? { kind: 'correct', id: fact.id, version: fact.version, entry } : { kind: 'record', scope, entry })
    })}>
      {!fact && <label>{t.memScope}<select name="scope" value={scope} onChange={e => setScope(e.target.value as Scope)}>
        {scopes.filter(s => project || s !== 'project').map(s => <option key={s} value={s}>{t['mem_' + s]}</option>)}
      </select></label>}
      {(['text', 'source', 'progress'] as const).map(name =>
        <label key={name}>{{ text: t.memText, source: t.memSource, progress: t.memProgress }[name]}
          <input required name={name} defaultValue={fact?.entry[name]} /></label>)}
      <label>{t.memUntil}<input type="datetime-local" step="1" name="until" required defaultValue={localDate(fact?.entry.until ?? null)} /></label>
      {scope !== 'personal' && <label className="perf-conflict">
        <input name="transfer" type="checkbox" defaultChecked={fact?.entry.transfer} />{t.memTransfer}
      </label>}
      <button className="company-link">{label}</button>
    </form>
    {fact && <button className="company-link employee-revoke" type="button"
      onClick={() => save({ kind: 'withdraw', id: fact.id, version: fact.version })}>{t.memWithdraw}</button>}
  </details>
}
