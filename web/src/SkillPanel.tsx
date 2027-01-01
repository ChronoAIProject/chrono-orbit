import { useEffect, useRef, useState } from 'react'
import { ChevronDown, PackageCheck } from 'lucide-react'
import { CompanyError } from './companies'
import type { Employee } from './employeeKeys'
import { checkSkill, readManifest } from './skills'
import type { Comparison, Manifest } from './skills'

const example = JSON.stringify({
  items: [],
  packages: [{ name: 'check-sum', guid: '…', version: '1.0', skillHash: '…', integrity: 'sha256-…',
    isDeprecated: false, dependsOn: [] }],
  requiredServices: [],
}, null, 2)

export function SkillPanel({ employee, t, reload }: { employee: Employee; t: Record<string, string>; reload: () => void }) {
  const [manifest, setManifest] = useState<Manifest>()
  const [result, setResult] = useState<Comparison>()
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])

  async function submit(data: FormData) {
    if (active.current) return
    const controller = new AbortController()
    active.current = controller
    setResult(undefined)
    setMessage('')
    setBusy(true)
    try {
      if (!manifest) {
        setManifest(readManifest(String(data.get('manifest'))))
        return
      }
      const files = manifest.packages.map((_, i) => data.get('zip' + i) as File)
      const view = await checkSkill(employee, Number(data.get('profile')), manifest, files, controller.signal)
      if (!controller.signal.aborted) setResult(view)
    } catch (e) {
      if (controller.signal.aborted) return
      if (e instanceof CompanyError && (e.status === 401 || e.message === 'account_changed')) return reload()
      setMessage(e instanceof CompanyError && t[e.message] ? t[e.message] : t.skill_unconfirmed)
    } finally {
      active.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  return <details className="employee-key-editor skill-panel">
    <summary><PackageCheck size={17} />{t.skTitle}<ChevronDown size={18} /></summary>
    <p>{t.skIntro}</p>
    <details><summary>{t.skExample}</summary><p>{t.skGuide}</p><pre>{example}</pre></details>
    <form className="employee-fields" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      void submit(new FormData(e.currentTarget))
    }} onChange={() => { setResult(undefined); setMessage('') }}>
      <label>{t.memProfile}<input type="number" name="profile" required min="1" disabled={busy} /></label>
      <label>{t.skInput}<textarea required spellCheck={false} rows={6} name="manifest" disabled={busy}
        onChange={() => setManifest(undefined)} /></label>
      {manifest && <section className="staff-summary">
        {manifest.packages.map((p, i) => <article key={i}>
          <label>{i === manifest.items.length ? t.skRoot : t.skDep} · {p.name}@{p.version}
            <input type="file" name={'zip' + i} accept=".zip,application/zip" required disabled={busy} />
          </label>
          {p.isDeprecated && <p>{t.skDeprec}</p>}
        </article>)}
        <strong>{t.skServices}</strong>
        {manifest.requiredServices.length === 0 && <p>{t.skNoService}</p>}
        {manifest.requiredServices.map((s, i) => <p key={i}>{s.serviceId} / {s.endpointId}</p>)}
      </section>}
      <button className="primary-button" disabled={busy}>{busy ? t.working : manifest ? t.skRun : t.skRead}</button>
    </form>
    {message && <p role="alert">{message}</p>}
    {result && <section className="staff-summary" role="status">
      <h3>{t.skMatched}</h3>
      <p>{t.skRef} · <code>{result.requestId}</code></p>
      {result.packages.map(p => <article key={p.guid}>
        <strong>{p.name}@{p.version}</strong>
        <p><code>{p.guid}</code></p>
        <p>SHA-256 · <code>{p.skillHash}</code></p>
        <p><code>{p.integrity}</code></p>
      </article>)}
      <strong>{t.skMissing}</strong>
      <p>{result.blockers.map(k => t['sk_' + k] ?? k).join(' · ')}</p>
    </section>}
  </details>
}
