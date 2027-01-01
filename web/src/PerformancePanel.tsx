import { useState } from 'react'
import type { FormEvent } from 'react'
import type { StaffingView, StaffingAction } from './staffing'
import { metrics, readSamples, sampleText } from './performance'
import type { ReviewOrder } from './performance'

type Props = {
  view: StaffingView; jobId: string; t: Record<string, string>; save: (change: StaffingAction) => void
}
const when = (at: number) => new Date(at * 1000).toLocaleString()
const defaults = [40, 20, 20, 10, 10]

export function PerformancePanel({ view, jobId, save, t }: Props) {
  const [error, setError] = useState(false)
  const { performance, positions, appointments, trials, history } = view
  const orders = history.flatMap(({ input }) => input.change.kind === 'performance'
    ? [{ order: input.change.order, id: input.requestId, author: input.subject }] : [])
  const selected = positions.find(p => p.job.id === jobId)
  if (!selected) return <p>{t.perfNeedJob}</p>
  function form(make: (value: (key: string) => string) => ReviewOrder) {
    return (e: FormEvent<HTMLFormElement>) => {
      e.preventDefault()
      const data = new FormData(e.currentTarget)
      setError(false)
      try { save({ kind: 'performance', order: make(key => String(data.get(key) ?? '').trim()) }) }
      catch { setError(true) }
    }
  }
  const number = (name: string, label: string, min: number, initial?: number) =>
    <label key={name}>{label}<input name={name} type="number" min={min} required defaultValue={initial} /></label>
  const reason = <label>{t.perfExplain}<input name="reason" required /></label>
  const evidence = (initial = '') => <>
    <label>{t.perfSamples}<textarea name="samples" rows={5} defaultValue={initial}
      placeholder="work-20 | 2027-01-01T00:00:00Z | 0 | 1 | 1 | 1 | 50 | report-12" /></label>
    <p>{t.perfFormat}</p>
    <label className="perf-conflict"><input type="checkbox" name="conflict" />{t.perfConflict}</label>
  </>
  return <section className="staff-summary perf-panel">
    <h3>{selected.job.title}</h3>
    <p>{t.perfIntro}</p>
    {error && <p role="alert">{t.perfBad}</p>}
    {!selected.retired && <details className="perf-publish">
      <summary>{t.perfPublish}</summary>
      <p>{t.perfWeights}</p>
      <form onSubmit={form(v => ({ kind: 'publish', terms: {
        position: jobId, start: Date.parse(v('start')) / 1000, end: Date.parse(v('end')) / 1000,
        minimum: Number(v('minimum')), baselineMinor: Number(v('baseline')),
        weights: { quality: Number(v('quality')), time: Number(v('time')), customer: Number(v('customer')),
          safety: Number(v('safety')), cost: Number(v('cost')) },
      } }))}>
        <div className="chart-entry">
          <label>{t.dutyStart}<input required name="start" type="datetime-local" /></label>
          <label>{t.dutyEnd}<input required name="end" type="datetime-local" /></label>
          {number('minimum', t.perfMinimum, 1, 10)}{number('baseline', t.perfBaseline, 0)}
        </div>
        <div className="chart-entry">
          {metrics.map((m, i) => number(m, t['perf_' + m] + ' %', 0, defaults[i]))}
        </div>
        <button className="company-link">{t.perfPublish}</button>
      </form>
    </details>}
    {orders.map(({ order, id }) => {
      if (order.kind !== 'publish' || order.terms.position !== jobId) return null
      const { terms } = order
      const results = performance.results.filter(r => r.period === id)
      const candidates = appointments.filter(a => a.position === jobId && a.onboardedAt !== null &&
        !results.some(r => r.appointment === a.id))
      return <section className="perf-period" key={id}>
        <h3>{when(terms.start)} → {when(terms.end)}</h3>
        <p>{t.perfMinimum} {terms.minimum} · {t.perfBaseline} {terms.baselineMinor}</p>
        <p>{metrics.map(m => t['perf_' + m] + ' ' + terms.weights[m] + '%').join(' · ')}</p>
        {metrics.reduce((sum, m) => sum + terms.weights[m], 0) !== 100 &&
          <p role="alert">{t.perf_weights}</p>}
        {candidates.length > 0 && <details className="perf-assess">
          <summary>{t.perfAdd}</summary>
          <form key={view.revision} onSubmit={form(v => ({ kind: 'assess', period: id, appointment: v('appointment'),
            samples: readSamples(v('samples')), conflict: !!v('conflict') }))}>
            <label className="chart-entry">{t.dutyWho}
              <select required name="appointment">
                {candidates.map(a => <option key={a.id} value={a.id}>{a.agentId} · {when(a.from)}</option>)}
              </select>
            </label>
            {evidence()}
            <button className="company-link">{t.perfAssess}</button>
          </form>
        </details>}
        {results.map(r => {
          const result = r.id
          const a = appointments.find(v => v.id === r.appointment)
          const source = orders.find(v => v.id === result)?.order
          if (!a || !source || (source.kind !== 'assess' && source.kind !== 'reconsider')) return null
          const old = results.some(v => v.prior === result)
          const appeal = orders.find(v => v.order.kind === 'appeal' && v.order.result === result)
          const pending = !!appeal || r.points === null
          const plan = performance.incentives.find(v => v.result === result)
          const training = performance.training.find(v => v.result === result)
          const frozen = view.duty.suspended.includes(a.agentId) || view.duty.departed.includes(a.agentId)
          const own = trials.filter(v => v.agentId === a.agentId)
          const current = own.filter(v => v.position === jobId)
          const targets = own.filter(v => v.position !== jobId && !appointments.some(b => b.trial === v.id) &&
            positions.some(p => !p.retired && p.job.id === v.position && p.job.pass <= v.score))
          const raw = sampleText(source.samples)
          return <article key={result} className="perf-result">
            <strong>{r.points === null ? t.perfHeld : r.points + ' / 10000'}</strong> <code>{a.agentId}</code>
            <p>{t.perfCount} {r.count} · {metrics.map(m => t['perf_' + m] + ' ' + r[m]).join(' · ')}</p>
            {r.reasons.length > 0 && <p className="company-notice">{r.reasons.map(k => t['perf_' + k] ?? k).join(' · ')}</p>}
            <details>
              <summary>{t.perfOrder}</summary>
              <p>{t.perfAuthor} <code>{r.author}</code> · <code>{result}</code></p>
              {r.prior && <p>{t.perfPrevious} <code>{r.prior}</code></p>}
              <pre>{raw}</pre>
              {source.kind === 'reconsider' && <p>{t.perfReview} · {source.reason}</p>}
            </details>
            {appeal?.order.kind === 'appeal' && <p>{t.perfAppeal} · {appeal.order.reason} · <code>{appeal.author}</code></p>}
            {plan && <p>{t.perfPlan} · {plan.plan} · {t.perfPoints} {plan.points}</p>}
            {training && <p>{t.perfRetest} · {training.before} → {training.after}</p>}
            {old ? <p>{t.perfLatest}</p> : <>
              {!appeal && <form className="chart-entry" onSubmit={form(v => ({ kind: 'appeal', result, reason: v('reason') }))}>
                {reason}<button className="company-link">{t.perfAppeal}</button>
              </form>}
              {pending && (view.subject === r.author || view.subject === appeal?.author
                ? <p>{t.perfReviewHint}</p>
                : <form onSubmit={form(v => ({ kind: 'reconsider', result, samples: readSamples(v('samples')),
                  reason: v('reason'), conflict: !!v('conflict') }))}>
                  {evidence(raw)}{reason}<button className="company-link">{t.perfReview}</button>
                </form>)}
              {!pending && !frozen && !plan && <>
                <p>{t.perfNoPay}</p>
                <form className="chart-entry" onSubmit={form(v => ({ kind: 'develop', result, plan: v('plan'), points: Number(v('points')) }))}>
                  <label>{t.perfPlan}<input name="plan" required /></label>
                  {number('points', t.perfPoints, 0, 0)}
                  <button className="company-link">{t.perfDevelop}</button>
                </form>
              </>}
              {!pending && !frozen && plan && <>
                {!training && <>
                  <p>{t.perfTrainHint}</p>
                  {current.length >= 2 && <form className="chart-entry" onSubmit={form(v =>
                    ({ kind: 'retest', result, before: v('before'), after: v('after') }))}>
                    {['before', 'after'].map(key => <label key={key}>{key === 'before' ? t.perfBefore : t.perfAfter}
                      <select name={key} required defaultValue="">
                        <option value="" disabled>—</option>
                        {current.map(v => <option key={v.id} value={v.id}>{v.evidence} · {v.score} · {v.id}</option>)}
                      </select>
                    </label>)}
                    <button className="company-link">{t.perfRetest}</button>
                  </form>}
                </>}
                {a.until === null && (targets.length ? <form className="chart-entry" onSubmit={form(v =>
                  ({ kind: 'nominate', result, track: v('track'), trial: v('trial') }))}>
                  <label>{t.perfTrack}<select name="track">
                    <option value="succession">{t.perfSuccession}</option><option value="promotion">{t.perfPromotion}</option>
                  </select></label>
                  <label>{t.perfTarget}<select name="trial" required>
                    {targets.map(v => <option key={v.id} value={v.id}>{v.position} · {v.evidence} · {v.score}</option>)}
                  </select></label>
                  <button className="company-link">{t.perfNominate}</button>
                </form> : <p>{t.perfNoEligible}</p>)}
                {orders.map(({ order: n, id: nomination }) => {
                  if (n.kind !== 'nominate' || n.result !== result) return null
                  const target = own.find(v => v.id === n.trial)
                  return <section key={nomination}>
                    <strong>{n.track === 'promotion' ? t.perfPromotion : t.perfSuccession} · {target?.position}</strong>
                    {appointments.some(v => v.trial === n.trial) ? <p>{t.perfNewRole}</p> :
                      <form className="chart-entry" onSubmit={form(v => ({ kind: 'appoint', nomination,
                        share: Number(v('share')), costMinor: Number(v('cost')) }))}>
                        {number('share', t.staff_share, 1)}{number('cost', t.staff_cost, 0)}
                        <button className="company-link">{t.perfAppoint}</button>
                      </form>}
                    <p>{t.perfHireHint}</p>
                  </section>
                })}
              </>}
            </>}
          </article>
        })}
      </section>
    })}
  </section>
}
