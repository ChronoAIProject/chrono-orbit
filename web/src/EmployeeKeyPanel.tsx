import { SkillPanel } from './SkillPanel'
import { BackendPanel } from './BackendPanel'
import type { ReactNode } from 'react'
import { useEffect, useRef, useState } from 'react'
import { ChevronDown, KeyRound, RefreshCw } from 'lucide-react'
import { CompanyError } from './companies'
import type { CompanyDetail } from './companies'
import { changeKey, employeeKey, keyRequest, parseAccess, pendingEmployeeKey } from './employeeKeys'
import type { Employee, KeyView, Update } from './employeeKeys'

type Copy = Record<string, string>
type Props = { company: CompanyDetail; t: Copy; reload: () => void; renderEmployee?: (employee: Employee) => ReactNode }

function failure(cause: unknown) {
  if (!(cause instanceof CompanyError)) return 'keyUnknown'
  if (cause.message === 'employee_key_identity_unverified') return 'key_unused'
  if (cause.status === 400) return 'keyInvalid'
  if (cause.status === 409) return 'keyConflict'
  if (cause.status === 403 || cause.status === 404) return cause.message === 'employee_key_ineligible' ? 'keyBlocked' : 'keyRole'
  return 'keyUnknown'
}

function localTime(unix: number) {
  const value = new Date(unix * 1000)
  if (!Number.isFinite(value.getTime())) return ''
  return new Date(value.getTime() - value.getTimezoneOffset() * 60000).toISOString().slice(0, 19)
}

function KeyEditor({ employee, t, reload }: { employee: Employee; t: Copy; reload: () => void }) {
  const [view, setView] = useState<KeyView>()
  const [pending, setPending] = useState<Update>()
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const [passed, setPassed] = useState(false)
  const active = useRef<AbortController | null>(null)
  const storage = pendingEmployeeKey(employee)
  const grant = view?.receipt?.update.change.kind === 'assign' ? view.receipt.update.change.grant : null
  const options = grant?.access.flatMap(row => row.endpointIds.map(endpoint => row.serviceId + ' ' + endpoint))

  async function run(action: 'read' | 'write' | 'sync' | 'check', operation?: Update, form?: FormData) {
    if (active.current) return
    const controller = new AbortController()
    const { signal } = controller
    active.current = controller
    setBusy(true)
    setPassed(false)
    setNotice('')
    try {
      let saved: Update | undefined
      try {
        const existing = sessionStorage.getItem(storage)
        if (existing) saved = JSON.parse(existing)
        if (operation) {
          if (saved && saved.requestId !== operation.requestId) throw new Error()
          sessionStorage.setItem(storage, JSON.stringify(operation))
          saved = operation
        }
        setPending(saved)
      } catch { setNotice('keyStorage'); return }
      if (action === 'write' && saved) {
        await changeKey(employee, saved, signal)
        signal.throwIfAborted()
        sessionStorage.removeItem(storage)
        setPending(undefined)
        saved = undefined
      }
      const revision = view?.revision ?? 0
      const [serviceId, endpointId] = String(form?.get('action')).split(' ')
      const query = action === 'sync' ? { revision } : action === 'check' ?
        { revision, serviceId, endpointId, costMinor: Number(form?.get('cost')) } : undefined
      const result = await employeeKey(employee, signal, query)
      signal.throwIfAborted()
      if (saved && result.receipt?.update.requestId === saved.requestId &&
          result.receipt.update.subject === employee.subject && result.receipt.update.issuer === employee.issuer) {
        sessionStorage.removeItem(storage)
        setPending(undefined)
      }
      setView(result)
      setPassed(action === 'check')
    } catch (cause) {
      if (signal.aborted) return
      if (cause instanceof CompanyError && (cause.status === 401 || cause.message === 'account_changed')) {
        reload()
        return
      }
      const code = failure(cause)
      if (action === 'write' && code !== 'keyUnknown') {
        sessionStorage.removeItem(storage)
        setPending(undefined)
      }
      setView(undefined)
      setNotice(code)
    } finally {
      if (active.current === controller) {
        active.current = null
        setBusy(false)
      }
    }
  }

  useEffect(() => {
    void run('read')
    return () => { active.current?.abort(); active.current = null }
  }, [storage])

  function assign(form: FormData) {
    if (!view || pending || busy) return
    try {
      const validUntil = Math.floor(Date.parse(String(form.get('until'))) / 1000)
      if (validUntil <= Date.now() / 1000) { setNotice('keyInvalid'); return }
      const next = keyRequest(employee, crypto.randomUUID(), view.revision, {
        kind: 'assign', grant: { keyId: String(form.get('ref')).trim(), access: parseAccess(String(form.get('access'))),
          maxCostMinor: Number(form.get('limit')), validUntil },
      })
      void run('write', next)
    } catch { setNotice('keyInvalid') }
  }

  return <div className="employee-key-editor" aria-busy={busy}>
    <div className="company-actions">
      {view && <strong role="status">{t['key_' + view.state]}</strong>}
      {view && <span>{t.keyVersion} {view.revision}</span>}
      <button className="company-link" type="button" disabled={busy} onClick={() => void run('read')}>
        <RefreshCw size={15} />{busy ? t.working : t.keyLoad}
      </button>
    </div>
    {notice && <p role="alert">{t[notice]}</p>}
    {(view?.state === 'unused' || notice === 'key_unused') && <p>{t.keyIdentityHelp}</p>}
    {pending && <div className="company-notice">
      <p>{t.keyPending}</p>
      <code>{pending.requestId}</code>
      <button className="company-link" disabled={busy} onClick={() => void run('write', pending)}>{t.repeat}</button>
    </div>}
    {view?.receipt && <>
      <p>{t.keyId} <code>{view.receipt.keyId}</code></p>
      <p>{t.keyRequest} <code>{view.receipt.update.requestId}</code></p>
      {view.removalConfirmed && <p>{t.keyRemoved}</p>}
      {!view.removalConfirmed && <div className="company-actions">
        <button type="button" className="company-link" disabled={busy || !!pending} onClick={() => void run('sync')}>
          {view.state === 'revoked' ? t.keyRemove : t.keySync}
        </button>
        {grant && <button type="button" className="company-link employee-revoke" disabled={busy || !!pending}
          onClick={() => void run('write', keyRequest(employee, crypto.randomUUID(), view.revision, { kind: 'revoke' }))}>
          {t.keyRevoke}
        </button>}
      </div>}
      {!view.removalConfirmed && <p>{t.keyWarning}</p>}
    </>}
    {view && !pending && <form className="employee-fields" key={view.revision} autoComplete="off"
      onSubmit={event => { event.preventDefault(); assign(new FormData(event.currentTarget)) }}>
      <label>{t.keyId}
        <input required name="ref" defaultValue={grant?.keyId} maxLength={36} disabled={busy} spellCheck={false}
          onBeforeInput={event => { if (/[^a-f0-9-]/.test(event.data ?? '')) event.preventDefault() }}
          onPaste={event => { if (!/^[a-f0-9-]{36}$/.test(event.clipboardData.getData('text'))) { event.preventDefault(); setNotice('keyInvalid') } }} />
      </label>
      <label>{t.keyAccess}
        <textarea required name="access" rows={3} spellCheck={false} disabled={busy} aria-describedby="access-guide"
          defaultValue={grant?.access.map(row => [row.serviceId, ...row.endpointIds].join(' ')).join('\n')} />
      </label>
      <p id="access-guide">{t.keyAccessGuide}</p>
      <div className="employee-pair">
        <label>{t.keyEnd}<input type="datetime-local" name="until" required step="1" disabled={busy}
          defaultValue={grant ? localTime(grant.validUntil) : ''} /></label>
        <label>{t.keyLimit}<input type="number" required name="limit" min="1" step="1" disabled={busy}
          defaultValue={grant?.maxCostMinor} /></label>
      </div>
      <button className="primary-button" disabled={busy}>{grant ? t.keyUpdate : t.keyRegister}</button>
    </form>}
    {view?.state === 'verified' && !pending && <form className="employee-fields" onChange={() => setPassed(false)}
      onSubmit={event => { event.preventDefault(); void run('check', undefined, new FormData(event.currentTarget)) }}>
      <fieldset className="employee-endpoints" disabled={busy}>
        <legend>{t.keyAction}</legend>
        {options?.map((pair, index) => <label key={pair}>
          <input type="radio" name="action" required value={pair} defaultChecked={index === 0} />
          <code>{pair.split(' ')[0]}<br />{pair.split(' ')[1]}</code>
        </label>)}
      </fieldset>
      <label>{t.keyCost}<input name="cost" type="number" required min="0" step="1" disabled={busy} /></label>
      <button className="primary-button" disabled={busy}>{t.keyPreflight}</button>
      {passed && <p role="status">{t.keyAllowed}</p>}
    </form>}
  </div>
}

export function EmployeeKeys({ company, t, reload, renderEmployee }: Props) {
  return <details className="employee-keys">
    <summary><KeyRound size={18} />{t.employeeKeys}<ChevronDown size={18} /></summary>
    <p>{t.keyIntro}</p>
    <EmployeeSelector company={company} t={t}>
      {employee => <>
        {renderEmployee?.(employee)}
        <SkillPanel employee={employee} t={t} reload={reload} />
        <BackendPanel employee={employee} t={t} reload={reload} />
        <KeyEditor employee={employee} t={t} reload={reload} />
      </>}
    </EmployeeSelector>
  </details>
}

export function EmployeeSelector({ company, t, children }: Pick<Props, 'company' | 't'> & { children: (employee: Employee) => ReactNode }) {
  const [employee, setEmployee] = useState<Employee>()
  const [invalid, setInvalid] = useState(false)
  function lookup(form: FormData) {
    const target = { ...company, workspaceId: String(form.get('workspace')).trim(), agentId: String(form.get('agent')).trim() }
    try { pendingEmployeeKey(target); setEmployee(target); setInvalid(false) }
    catch { setInvalid(true); setEmployee(undefined) }
  }
  return <>
    <form className="employee-fields" autoComplete="off" onChange={() => { setEmployee(undefined); setInvalid(false) }}
      onSubmit={event => { event.preventDefault(); lookup(new FormData(event.currentTarget)) }}>
      <div className="employee-pair">
        <label>{t.keyWorkspace}<input name="workspace" placeholder="wsp_…" spellCheck={false} required /></label>
        <label>{t.keyAgent}<input name="agent" placeholder="agt_…" spellCheck={false} required /></label>
      </div>
      {invalid && <p role="alert">{t.keyInvalid}</p>}
      {!employee && <button className="primary-button">{t.keyLoad}</button>}
    </form>
    {employee && employee.issuer === company.issuer && employee.organizationId === company.organizationId &&
      employee.subject === company.subject && <div key={pendingEmployeeKey(employee)}>{children(employee)}</div>}
  </>
}
