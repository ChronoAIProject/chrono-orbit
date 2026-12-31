import { useState } from 'react'
import { ArrowDown, Play, Sparkles } from 'lucide-react'
import { assumptionSource, changedPaths, planRequest } from './client'
import type { Change, Outline, PlanRequest, Version } from './client'

type Copy = Record<string, string>
type Props = {
  t: Copy; version?: Version; versions: Version[]; locked: boolean
  write: (change: Change) => void; rehearse: () => void
}

const fields = ['product', 'customers', 'jurisdiction', 'timezone', 'resources', 'reserved',
  'currency', 'budgetMinor', 'minMinor', 'maxMinor', 'reviewer', 'requestedPermissions', 'allowedPermissions'] as const

export function Planner({ t, version, versions, locked, write, rehearse }: Props) {
  const plan = version?.plan
  const goal = plan?.request.goal
  const [mode, setMode] = useState<PlanRequest['mode']>(plan ? 'dialogue' : version ? 'template' : 'blank')
  const previous = versions.find(v => v.revision === version?.parent)
  const original = versions.find(v => v.plan?.requestId === plan?.requestId && v.source === 'codex')
  const differences = plan && previous?.plan ? changedPaths(previous.plan.outline, plan.outline) : []
  return <div className="bp-grid bp-plan">
    <form onSubmit={event => {
      event.preventDefault()
      write({ kind: 'requestPlan', request: planRequest(new FormData(event.currentTarget), version) })
    }}>
      <h2>{t.goal}</h2>
      <label>{t.source}
        <select name="mode" value={mode} onChange={e => setMode(e.target.value as PlanRequest['mode'])}>
          <option value="blank">{t.blank}</option>
          {version && <option value="template">{t.template} · v{version.revision}</option>}
          {plan && <option value="dialogue">{t.dialogue} · v{version?.revision}</option>}
        </select>
      </label>
      {mode === 'dialogue' && <label>{t.instruction}<textarea required name="instruction" rows={3}
        placeholder={t.reviseExample} /></label>}
      <label>{t.mission}<textarea name="mission" required defaultValue={goal?.mission} placeholder={t.missionExample} /></label>
      <p>{t.goalHelp}</p>
      <div className="bp-fields">{fields.map(key => {
        const value = goal?.[key]
        const amount = key.endsWith('Minor')
        return <label key={key}>{t[key]}
          <input name={key} required={['product', 'customers', 'jurisdiction', 'timezone', 'currency', 'budgetMinor'].includes(key)}
            type={amount ? 'number' : 'text'} min={amount ? 0 : undefined} max={amount ? Number.MAX_SAFE_INTEGER : undefined}
            pattern={key === 'currency' ? '[A-Z]{3}' : undefined}
            defaultValue={Array.isArray(value) ? value.join(', ') : value ?? ''} />
        </label>
      })}</div>
      <label className="bp-check"><input name="qualification" type="checkbox" defaultChecked={goal?.qualification} />{t.qualification}</label>
      <label className="bp-check"><input name="synthetic" type="checkbox" required />{t.attest}</label>
      <button className="primary-button" disabled={locked}><Sparkles size={16} />{t.requestPlan}</button>
    </form>
    <aside>
      {version && plan && goal ? <>
        <h2>{t.proposal} · v{version.revision}</h2>
        <p>{t[plan.request.mode]} {plan.request.base && ' · v' + plan.request.base} · {t.author} {version.author}</p>
        {plan.request.instruction && <blockquote>{plan.request.instruction}</blockquote>}
        <h3>{t.charter}</h3><p>{plan.outline.charter}</p>
        <div className="bp-team">
          <b>{plan.outline.team}</b>
          <span>{plan.outline.reviewer}</span><ArrowDown size={15} aria-hidden="true" />
          <span>{plan.outline.operator}</span>
        </div>
        <dl>{(['skills', 'services', 'metric', 'sample'] as const).map(key => <div key={key}>
          <dt>{t[key]}</dt><dd>{[plan.outline[key]].flat().join(' · ')}</dd>
        </div>)}
          <div><dt>{t.costRange}</dt><dd>{goal.currency} {goal.minMinor == null ? t.unknown : goal.minMinor + ' – ' + goal.maxMinor}</dd></div>
        </dl>
        <h3>{t.steps}</h3>
        <ol>{plan.outline.steps.map(step => <li key={step}>{step}</li>)}</ol>
        <p>{t.costHelp}</p>
        <button disabled={locked} onClick={rehearse}><Play size={15} />{t.run}</button>
        <section>
          <h3>{t.assumptions}</h3>
          <ul>{plan.outline.assumptions.map(text => {
            const source = assumptionSource(versions, version, text)
            return <li key={text}>{text}<p>{source.source === 'codex' ? source.plan?.model : t.manual} · v{source.revision} · {source.author}</p></li>
          })}</ul>
          <p>{t.reported} #{plan.requestId} · v{original?.revision} · {plan.generator}<br />
            {plan.model} · {t.turns} {plan.usage.turns} · {t.tools} {plan.usage.tools} · {t.tokens} {plan.usage.inputTokens} / {plan.usage.outputTokens}</p>
        </section>
        {previous?.plan && <details><summary>{t.changedFrom} v{previous.revision} ({differences.length})</summary>
          {differences.map(path => <div key={path}><code>{path}</code></div>)}
          <pre>{JSON.stringify(previous.plan.outline, null, 2)}</pre>
        </details>}
        <details><summary>{t.revise}</summary>
          <form onSubmit={event => {
            event.preventDefault()
            const form = new FormData(event.currentTarget)
            const outline = { ...plan.outline }
            for (const key of Object.keys(outline) as (keyof Outline)[]) {
              const value = String(form.get(key)).trim()
              Object.assign(outline, { [key]: Array.isArray(outline[key]) ? value.split('\n').map(line => line.trim()) : value })
            }
            write({ kind: 'revisePlan', base: version.revision, outline })
          }}>
            {(Object.keys(plan.outline) as (keyof Outline)[]).map(key => {
              const value = plan.outline[key]
              return <label key={key}>{t[key === 'reviewer' ? 'reviewRole' : key]}
                <textarea name={key} required rows={Array.isArray(value) ? Math.max(3, value.length) : 2}
                  defaultValue={Array.isArray(value) ? value.join('\n') : value} /></label>
            })}
            <button disabled={locked}>{t.save}</button>
          </form>
        </details>
      </> : <><h2>{t.how}</h2><p>{t.handOff}</p></>}
    </aside>
  </div>
}
