import { useEffect, useRef, useState } from 'react'
import { CompanyError, equalFields } from './companies'
import { employeePath } from './employeeKeys'
import type { Employee } from './employeeKeys'
import { layers, profileChange, profileHistory, profileReceipt } from './employeeProfile'
import type { Edit, History, Layers } from './employeeProfile'

type Props = { employee: Employee; t: Record<string,string>; reload: () => void }
type Proposal = { edit: Edit; rendered: Layers }

export function EmployeeProfile({ employee, t, reload }: Props) {
  const { subject, issuer } = employee
  const storage = JSON.stringify(['orbit-profile', issuer, subject, employeePath(employee)])
  const [book, setBook] = useState<History>()
  const [draft, setDraft] = useState<Proposal>()
  const [pending, setPending] = useState<Edit>()
  const [notice, setNotice] = useState('')
  const [busy, setBusy] = useState(false)
  const active = useRef<AbortController | null>(null)
  const current = book?.receipts.at(-1)
  const published = current && book?.receipts[current.version - 1]?.edit.change
  const base = published?.kind === 'publish' ? published.profile : undefined
  const [mode, setMode] = useState<'publish' | 'snapshot'>('publish')

  async function perform(action: 'load' | 'preview' | 'commit', edit?: Edit) {
    if (active.current && !active.current.signal.aborted) return
    const controller = new AbortController()
    active.current = controller
    const { signal } = controller
    setBusy(true)
    setNotice('')
    setDraft(undefined)
    try {
      if (action === 'preview' && edit) {
        const rendered = await profileChange(employee, edit, false, signal)
        if (!signal.aborted) setDraft({ edit, rendered })
        return
      }
      let original: Edit | undefined
      try {
        const saved = sessionStorage.getItem(storage)
        if (saved) {
          original = JSON.parse(saved)
          if (!original || original.issuer !== issuer || original.subject !== subject || !original.requestId) throw Error()
        }
        if (action === 'commit' && edit) {
          if (saved && !equalFields(original, edit)) throw Error()
          sessionStorage.setItem(storage, JSON.stringify(edit))
          original = edit
        }
      } catch { setNotice('storage'); return }
      setPending(original)
      if (action === 'commit' && original) {
        try { await profileChange(employee, original, true, signal) }
        catch (e) {
          if (!signal.aborted && e instanceof CompanyError && [400,403,404,409,422].includes(e.status) &&
              e.message !== 'account_changed') {
            sessionStorage.removeItem(storage)
            setPending(undefined)
          }
          throw e
        }
      }
      const next = await profileHistory(employee, signal)
      if (signal.aborted) return
      setBook(next)
      if (original) {
        if (!profileReceipt(next, original)) { setNotice('profile_unconfirmed'); return }
        sessionStorage.removeItem(storage)
        setPending(undefined)
        setNotice('profileSaved')
      }
    } catch (e) {
      if (signal.aborted) return
      if (e instanceof CompanyError && (e.status === 401 || e.message === 'account_changed')) {
        setBook(undefined)
        reload()
        return
      }
      if (e instanceof CompanyError && (e.status === 403 || e.status === 404)) setBook(undefined)
      setNotice(e instanceof CompanyError && t[e.message] ? e.message : 'profile_unconfirmed')
    } finally {
      if (!signal.aborted) { active.current = null; setBusy(false) }
    }
  }
  useEffect(() => {
    void perform('load')
    return () => active.current?.abort()
  }, [storage])
  function propose(change: Edit['change']) {
    if (book && !pending) void perform('preview', {
      issuer, subject, requestId: crypto.randomUUID(), expectedRevision: book.revision, change,
    })
  }
  function showLayers(rendered: Layers, previous?: Layers) {
    return <dl>{layers.map(key => <div key={key}>
      <dt>{t['layer_' + key]} · {key === 'task' ? t.profileTask : key === 'position' ? t.profileRole : t.profilePerson}</dt>
      <dd>{previous && previous[key] !== rendered[key]
        ? <><del>{previous[key]}</del> <ins>{rendered[key]}</ins></> : rendered[key]}</dd>
    </div>)}</dl>
  }
  return <section className="employee-profile">
    <h2>{t.profileTitle}{current && ' · v' + current.version}</h2>
    <p>{t.profileIntro}</p>
    <button type="button" className="company-link" disabled={busy} onClick={() => void perform('load')}>{t.profileCheck}</button>
    <p role="status">{busy ? t.working : t[notice]} {pending && <code>{pending.requestId}</code>}</p>
    {book && pending && notice === 'profile_unconfirmed' &&
      <button className="company-link" type="button" disabled={busy} onClick={() => void perform('commit', pending)}>{t.profileRepeat}</button>}
    {book && !pending && notice !== 'storage' && <>
      {current && <div className="company-actions">
        {(['publish','snapshot'] as const).map(m => <button type="button" key={m}
          className={mode === m ? 'primary-button' : 'company-link'} disabled={busy}
          onClick={() => { setMode(m); setDraft(undefined) }}>{t['profile_' + m]}</button>)}
      </div>}
      <form key={mode + book.revision} className="employee-fields" onChange={() => setDraft(undefined)}
        onSubmit={event => {
          event.preventDefault()
          const form = new FormData(event.currentTarget)
          const text = (k: string) => String(form.get(k) ?? '').trim()
          const topic = text('topic')
          const limit = Number(text('limit'))
          if (mode === 'snapshot') propose({ kind: 'snapshot', backend: text('backend'), model: text('model'), topic, limit })
          else propose({ kind: 'publish', profile: Object.fromEntries(layers.map(k => [k, text(k)])) as Layers, topic, limit })
        }}>
        {mode === 'publish' ? <>
          <h3>{t.profilePriority}</h3>
          <div className="employee-pair">{layers.map(k => <label key={k}>{t['layer_' + k]}
            <input required disabled={busy} maxLength={1024} name={k} defaultValue={base?.[k]}
              placeholder={k === 'task' ? t.profileExample : undefined} />
          </label>)}</div>
        </> : <div className="employee-pair">{['backend','model'].map(k =>
          <label key={k}>{t['layer_' + k]}<input required disabled={busy} name={k} /></label>)}</div>}
        <div className="employee-pair">
          <label>{t.layer_topic}<input required disabled={busy} name="topic" /></label>
          <label>{t.layer_limit}<input type="number" name="limit" required disabled={busy} min="1" max="16384" defaultValue={4096} /></label>
        </div>
        <button className="primary-button" disabled={busy}>{t.profilePreview}</button>
      </form>
      {draft && <div className="company-opening">
        <h3>{t.profilePreview}</h3>
        {showLayers(draft.rendered, current && book.receipts[current.version - 1].rendered)}
        <button type="button" disabled={busy} className="primary-button" onClick={() => void perform('commit', draft.edit)}>
          {t['profile_' + draft.edit.change.kind]}{draft.edit.change.kind === 'restore' && ' v' + draft.edit.change.version}
        </button>
      </div>}
    </>}
    {book?.receipts.slice().reverse().map(row => <details key={row.revision}>
      <summary>#{row.revision} · {t['profile_' + row.edit.change.kind]} · v{row.version}</summary>
      {row.edit.change.kind === 'snapshot' && <p>{row.edit.change.backend} · {row.edit.change.model}</p>}
      {showLayers(row.rendered)}
      <p>SHA-256 <code>{row.digest}</code></p>
      {row.edit.change.kind === 'publish' && row.revision !== current?.version &&
        <button type="button" disabled={busy || !!pending} className="company-link"
          onClick={() => propose({ kind: 'restore', version: row.revision })}>{t.profile_restore} v{row.revision}</button>}
    </details>)}
  </section>
}
