import { useRef, useState } from 'react'
import { ArrowRight } from 'lucide-react'
import { workFlows, workInputs, workRequest } from './client'
import type { Change, Version, Workspace } from './client'

type Props = {
  data: Workspace; subject: string; published?: Version; companyHref: string
  t: Record<string, string>; locked: boolean; write: (cmd: Change) => void
  navigate: (page: 'workflow' | 'records' | 'model') => void
}

export function WorkPanel({ data, subject, published, companyHref, t, locked, write, navigate }: Props) {
  const [selection, select] = useState('')
  const [workflow, setWorkflow] = useState('')
  const [output, setOutput] = useState('')
  const [invalid, setInvalid] = useState(false)
  const source = useRef<HTMLSelectElement>(null)
  const { runs, versions } = data.workflows
  const inputs = published ? workInputs(published, data.instances, runs, subject) : []
  const flows = workFlows(versions)
  const outputs = published?.definition.objects.filter(o => o.fields.length && o.fields.every(
    f => f.fieldType.kind !== 'reference' && f.fieldType.kind !== 'attachment')) ?? []
  const choice = (id: string, view: string) => id + '/' + view
  const input = inputs.find(s => choice(s.id, s.view) === selection)
  const flow = flows.find(v => v.revision === Number(workflow))
  const task = flow?.graph.nodes.find(n => n.key === flow.graph.entry)?.action
  const target = outputs.find(o => o.key === output)
  const history = runs.filter(r => r.author === subject && r.work).reverse()
  const missing = !published?.definition.views.length || !outputs.length ? 'model' : !inputs.length ? 'records' : !flows.length ? 'workflow' : null

  return <div className="bp-grid bp-work">
    <section>
      <h2>{t.workCreate}</h2>
      {missing ? <>
        <p>{t['workNeed_' + missing]}</p>
        <button disabled={locked} onClick={() => navigate(missing)}>{t[missing]} <ArrowRight size={16} /></button>
      </> : <form onChange={() => setInvalid(false)} onSubmit={event => {
        event.preventDefault()
        if (locked || !input || !flow || !target) return
        const cmd = workRequest(input, flow.revision, target.key, new FormData(event.currentTarget))
        if (cmd) write(cmd)
        else setInvalid(true)
      }}>
        <fieldset className="wf-work" disabled={locked}>
          <label>{t.workInput} · v{published?.revision}
            <select ref={source} id="work-input" required value={selection} onChange={e => select(e.target.value)}>
              <option value="">—</option>
              {inputs.map(s => <option key={choice(s.id, s.view)} value={choice(s.id, s.view)}>
                {s.artifact ? t.workArtifact : t.workRecord} · {s.object} / {s.view} · {s.id}
              </option>)}
            </select>
          </label>
          {input && <fieldset key={selection} className="wf-work bp-work-fields">
            <legend>{t.workFields}</legend>
            {input.fields.map(f => <label className="bp-check" key={f.key}>
              <input type="checkbox" name="field" value={f.key} />
              <span>{f.label} <code>{f.key}</code></span>
            </label>)}
            {input.artifact && <p>{t.workOptional}</p>}
          </fieldset>}
          <div className="bp-fields">
            <label>{t.workflow}
              <select required value={workflow} onChange={e => setWorkflow(e.target.value)}>
                <option value="">—</option>
                {flows.map(v => <option key={v.revision} value={v.revision}>{v.graph.key} · v{v.revision}</option>)}
              </select>
            </label>
            <label>{t.workOutput}
              <select required value={output} onChange={e => setOutput(e.target.value)}>
                <option value="">—</option>
                {outputs.map(o => <option key={o.key} value={o.key}>{o.label} · {o.key}</option>)}
              </select>
            </label>
          </div>
          {task && flow && <dl>
            <div><dt>{t.flow_role}</dt><dd>{String(task.role)}</dd></div>
            <div><dt>{t.flow_goal}</dt><dd>{String(task.goal)}</dd></div>
            <div><dt>{t.flow_acceptance}</dt><dd>{String(task.acceptance)}</dd></div>
            <div><dt>{t.workLimit}</dt><dd>{flow.graph.limits.budgetMinor}</dd></div>
          </dl>}
          {target && <p>{target.fields.map(f => f.label + (f.required ? ' *' : '')).join(' · ')}</p>}
          <div className="bp-fields">
            <label>{t.workSkill}<input required name="skill" /></label>
            <label>{t.workSkillVersion}<input required name="skillVersion" /></label>
          </div>
          <label>{t.workKey}<input required name="key" autoComplete="off" /></label>
          <p>{t.workScope}</p>
          {invalid && <p role="alert">{t.workInvalid}</p>}
          <button disabled={!flow || !input || !target} className="primary-button">{t.workCreate}</button>
        </fieldset>
      </form>}
    </section>
    <aside>
      <h2>{t.workHistory}</h2>
      <p>{t.workNext}</p>
      <a href={companyHref}>{t.workQueue} <ArrowRight size={16} /></a>
      {!history.length && <p>{t.workEmpty}</p>}
      {history.map(r => {
        const {request, artifact} = r.work!
        const next = artifact && inputs.filter(s => s.artifact && s.id === artifact.id)
        return <details key={r.id}>
          <summary><strong>{request.key}</strong> · {artifact ? t.workArtifact : r.result === null ? t.workPending : t.workStopped}</summary>
          <p>{r.flow} · v{r.version} · {request.skill} / {request.skillVersion}</p>
          <code>{r.id}</code>
          <dl>
            <div><dt>{t.workInput}</dt><dd>{request.source} · {request.view} · v{request.version}</dd></div>
            <div><dt>{t.workFields}</dt><dd>{request.fields.join(', ')}</dd></div>
            <div><dt>{t.workOutput}</dt><dd>{request.output}</dd></div>
            {artifact && <>
              <div><dt>{t.workArtifact}</dt><dd>{artifact.id}</dd></div>
              <div><dt>{t.workCited}</dt><dd>{artifact.source.fields.join(', ')}</dd></div>
              <div><dt>{t.workReviewed}</dt><dd>{artifact.holder} → {artifact.reviewer}</dd></div>
              <div><dt>{t.workProof}</dt><dd>{artifact.run} · {artifact.fence} · {artifact.approval}</dd></div>
            </>}
          </dl>
          {next?.map(s => <button type="button" disabled={locked} key={s.view} onClick={() => {
            select(choice(s.id,s.view))
            setInvalid(false)
            source.current?.focus()
          }}>{t.workContinue} · {s.view}</button>)}
        </details>
      })}
    </aside>
  </div>
}
