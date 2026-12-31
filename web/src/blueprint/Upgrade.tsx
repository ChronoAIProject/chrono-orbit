import { useState } from 'react'
import { GitBranch, Play } from 'lucide-react'
import { migrationPlan, sourceRevision } from './client'
import type { Change, Instance, TemplateAction, UpgradePlan, UpgradeReport, Workspace } from './client'

type Copy = Record<string, string>
type Props = {
  data: Workspace; t: Copy; locked: boolean; write: (change: Change) => void
  preview: (plan: UpgradePlan) => Promise<UpgradeReport | undefined>; report: (error: unknown) => void
}

function Decision({ row, data, t }: { row: Instance; data: Workspace; t: Copy }) {
  const [mode, setMode] = useState('keep')
  const targets = data.versions.at(-1)?.definition.objects.find(o => o.key === row.record.object)
  const paused = data.templates.paused.includes(row.id)
  return <section>
    <h3>{row.record.object} · v{row.version} · {row.state}</h3>
    <code>{row.id}</code>
    <label>{t.disposition}<select name={'mode-' + row.id} value={mode} onChange={e => setMode(e.target.value)}>
      <option value="keep">{t.keep}</option>
      <option value="map" disabled={paused || row.version !== data.published}>{t.map}</option>
      <option value="pause">{t.pause}</option>
    </select></label>
    {mode === 'map' && <>
      <label>{t.destination}<select required name={'state-' + row.id} defaultValue="">
        <option value="" disabled>—</option>
        {targets?.states.map(s => <option key={s.key} value={s.key}>{s.key}</option>)}
      </select></label>
      <p>{Object.keys(row.record.values).join(', ')} → {targets?.fields.map(f => f.key + (f.required ? ' *' : '')).join(', ')}</p>
      <label>{t.renameFields}<input name={'rename-' + row.id} placeholder='{"title":"heading"}' /></label>
      <label>{t.fillFields}<input name={'fill-' + row.id} placeholder='{"owner":"reviewer"}' /></label>
    </>}
  </section>
}

export function Upgrade({ data, t, locked, write, report, preview }: Props) {
  const { origins, retired, jobs, paused } = data.templates
  const [result, setResult] = useState<{ plan: UpgradePlan; view: UpgradeReport }>()
  const [definition, setDefinition] = useState('')
  const target = data.versions.at(-1)
  const base = sourceRevision(data)
  const current = jobs.at(-1)
  const job = current && (current.phase === 'staged' || current.phase === 'active') ? current : undefined
  const send = (action: TemplateAction) => write({ kind: 'template', action })
  const forward = job?.publication && data.instances.some(i => i.version === job.publication)
  return <fieldset disabled={locked} className="wf-work bp-grid">
    <div>
      {job ? <>
        <h2>{t.checkpoint} #{job.id} · {t[job.phase]}</h2>
        <p>v{job.plan.local} → v{job.publication ?? job.id} · {t.filled} {job.copies.length} / {job.before.length}</p>
        <div className="bp-toolbar">
          {job.phase === 'staged' ? <button className="primary-button" onClick={() => send({ kind: 'activate', job: job.id })}>{t.activateUpgrade}</button>
            : job.copies.length < job.before.length
            ? <button className="primary-button" onClick={() => send({ kind: 'backfill', job: job.id, offset: job.copies.length, batch: 8 })}>{t.fillBatch}</button>
            : <button className="primary-button" onClick={() => send({ kind: 'finish', job: job.id })}>{t.finishUpgrade}</button>}
          <button disabled={Boolean(forward)} onClick={() => send({ kind: 'rollback', job: job.id })}>{t.rollback}</button>
        </div>
        <p>{forward ? t.forward_repair_only : t.checkpointHelp}</p>
      </> : <>
        <h2>{t.importTemplate}</h2>
        <form onSubmit={e => {
          e.preventDefault()
          const form = new FormData(e.currentTarget)
          try { send({ kind: 'import', source: String(form.get('source')).trim(), release: String(form.get('release')).trim(), definition: JSON.parse(definition) }) }
          catch (error) { report(error) }
        }}>
          <div className="bp-fields">
            <label>{t.source}<input name="source" required /></label>
            <label>{t.release}<input name="release" required /></label>
          </div>
          <label>{t.definition}<textarea required rows={6} spellCheck={false} value={definition} onChange={e => setDefinition(e.target.value)} /></label>
          <button>{t.importTemplate}</button>
        </form>
        {target && !data.published && target.draft === null && <div className="bp-toolbar">
          <button className="primary-button" disabled={retired.some(r => r.version === target.revision)} onClick={() =>
            write({ kind: 'publish', draft: target.revision })}>{t.publish} · v{target.revision}</button>
        </div>}
        {target && base && data.published && target.draft === null && !retired.some(r => r.version === target.revision) && <>
          <h2>{t.upgradePreview}</h2>
          <p>{t.source} v{base} · {t.published} v{data.published} → {t.destination} v{target.revision}</p>
          <form onChange={() => setResult(undefined)} onSubmit={async event => {
            event.preventDefault()
            setResult(undefined)
            try {
              const plan = migrationPlan(data, new FormData(event.currentTarget))
              const view = await preview(plan)
              if (view) setResult({ plan, view })
            } catch (err) { report(err) }
          }}>
            {data.instances.map(row => <Decision key={row.id} row={row} data={data} t={t} />)}
            <button><Play size={14} />{t.upgradePreview}</button>
          </form>
          {result && <section>
            <h3>{t.affected} · {result.view.affected}</h3>
            {result.view.problems.map((p, i) => <p role="alert" key={i}>{t[p.code] ?? p.code} <code>{p.path}</code> · {[...p.instances, ...p.runs].join(', ')}</p>)}
            {result.view.changes.map((c, i) => <p key={i}>{t[c.origin] ?? c.origin} · <code>{c.path}</code></p>)}
            <details><summary>{t.definition}</summary><pre>{JSON.stringify(result.view.definition, null, 2)}</pre></details>
            <button className="primary-button" disabled={result.view.problems.length > 0} onClick={() => send({ kind: 'stage', plan: result.plan })}>{t.stageUpgrade}</button>
          </section>}
        </>}
      </>}
    </div>
    <aside className="bp-plan">
      <h2>{t.versions}</h2>
      {[...data.versions].reverse().map(v => {
        const origin = origins.find(o => o.revision === v.revision)
        const inactive = retired.some(r => r.version === v.revision)
        return <details key={v.revision}><summary>v{v.revision} · {inactive ? t.retired : t[v.source] ?? v.source}
          {v.parent && ' ← v' + v.parent} {origin && ' · ' + origin.source + ' ' + origin.release}</summary>
          <p>{v.author} · {v.definition.objects.map(o => o.label).join(', ')}</p>
          {!inactive && !job && <div className="bp-toolbar">
            <button onClick={() => send({ kind: 'fork', version: v.revision })}><GitBranch size={14} />{t.fork}</button>
            <button disabled={v.revision === data.published} onClick={() => send({ kind: 'deprecate', version: v.revision })}>{t.deprecate}</button>
          </div>}
        </details>
      })}
      <h2>{t.migrations}</h2>
      {[...jobs].reverse().map(j => <details key={j.id}><summary>#{j.id} · {t[j.phase]} · {j.author}</summary>
        <p>{t.source} v{j.plan.base} · {t.published} v{j.plan.local} → v{j.plan.target}</p>
        {j.plan.choices.map(c => <p key={c.id}>{c.id} · {t[c.disposition]} {c.state}</p>)}
        <pre>{JSON.stringify(j.plan.choices, null, 2)}</pre>
      </details>)}
      {paused.map(id => <div className="bp-toolbar" key={id}>
        <code>{id}</code><button disabled={!!job} onClick={() => send({ kind: 'resume', instance: id })}>{t.resumeOld}</button>
      </div>)}
    </aside>
  </fieldset>
}
