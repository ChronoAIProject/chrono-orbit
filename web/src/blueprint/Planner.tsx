import { useState } from 'react'
import { Play, Sparkles } from 'lucide-react'
import { assumptionSource, changedPaths, planRequest } from './client'
import type { Change, PlanRequest, Version } from './client'

type Copy = Record<string, string>
type Props = {
  t: Copy; version?: Version; versions: Version[]; locked: boolean
  write: (change: Change) => void; rehearse: () => void
}

export function Planner({ t, version, versions, locked, write, rehearse }: Props) {
  const plan = version?.plan
  const [problem, setProblem] = useState('')
  const [fields, setFields] = useState(() => Object.entries(plan?.request.input ?? { '': '' }))
  function update(index: number, name: string, value: string) {
    setFields(fields.map((entry, i) => i === index ? [name, value] : entry))
    setProblem('')
  }
  const [mode, setMode] = useState<PlanRequest['mode']>(plan ? 'dialogue' : version ? 'template' : 'blank')
  const previous = versions.find(v => v.revision === version?.parent)
  const original = versions.find(v => v.plan?.requestId === plan?.requestId && v.source === 'codex')
  const differences = plan && previous?.plan ? changedPaths(previous.plan.outline, plan.outline) : []
  return <div className="bp-grid bp-plan">
    <form onSubmit={event => {
      event.preventDefault()
      let request: PlanRequest
      try { request = planRequest(new FormData(event.currentTarget), version) }
      catch { setProblem(t.invalid_plan_input); return }
      setProblem('')
      write({ kind: 'requestPlan', request })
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
      <p>{t.goalHelp}</p>
      {fields.map(([name, value], i) => <fieldset key={i}>
        <label>{t.planField}<input name="field" required value={name} pattern="[a-z][a-z0-9_]{0,47}"
          onChange={e => update(i, e.target.value, value)} /></label>
        <label>{t.planValue}<textarea name="value" rows={3} required value={value}
          onChange={e => update(i, name, e.target.value)} /></label>
        <button type="button" disabled={fields.length === 1}
          onClick={() => setFields(fields.filter((_, index) => index !== i))}>{t.remove}</button>
      </fieldset>)}
      <button type="button" disabled={fields.length >= 16}
        onClick={() => setFields([...fields, ['', '']])}>{t.planAdd}</button>
      {problem && <p role="alert">{problem}</p>}
      <label className="bp-check"><input name="synthetic" type="checkbox" required />{t.attest}</label>
      <button className="primary-button" disabled={locked}><Sparkles size={16} />{t.requestPlan}</button>
    </form>
    <aside>
      {version && plan ? <>
        <h2>{t.proposal} · v{version.revision}</h2>
        <p>{t[plan.request.mode]} {plan.request.base && ' · v' + plan.request.base} · {t.author} {version.author}</p>
        {plan.request.instruction && <blockquote>{plan.request.instruction}</blockquote>}
        <details><summary>{t.goal}</summary><pre>{JSON.stringify(plan.request.input, null, 2)}</pre></details>
        {plan.outline.definition.objects.map(object => <section key={object.key}>
          <h3>{object.label}</h3>
          <p>{object.fields.map(field => field.label).join(' · ')}</p>
          {object.transitions.map(step => <div key={step.key}>{step.from} → {step.to} · {step.key}</div>)}
        </section>)}
        <h3>{t.sample}</h3><pre>{JSON.stringify(plan.sample, null, 2)}</pre>
        <p>{t.costHelp}</p>
        <button disabled={locked} onClick={rehearse}><Play size={15} />{t.planPreview}</button>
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
            const field = (name: string) => String(form.get(name) ?? '')
            const assumptions = field('assumptions').split('\n').map(line => line.trim()).filter(Boolean)
            try {
              const definition = JSON.parse(field('definition'))
              const sampleJson = field('sampleJson')
              JSON.parse(sampleJson)
              setProblem('')
              write({ kind: 'revisePlan', base: version.revision, outline: { definition, sampleJson, assumptions } })
            } catch { setProblem(t.invalid_json) }
          }}>
            <label>{t.definition}<textarea className="bp-code" required name="definition"
              defaultValue={JSON.stringify(plan.outline.definition, null, 2)} /></label>
            <label>{t.scenario}<textarea required name="sampleJson" rows={8}
              defaultValue={plan.outline.sampleJson} /></label>
            <label>{t.assumptions}<textarea name="assumptions" rows={4}
              defaultValue={plan.outline.assumptions.join('\n')} /></label>
            {problem && <p role="alert">{problem}</p>}
            <button disabled={locked}>{t.save}</button>
          </form>
        </details>
      </> : <><h2>{t.how}</h2><p>{t.handOff}</p></>}
    </aside>
  </div>
}
