export const metrics = ['quality', 'time', 'customer', 'safety', 'cost'] as const
type Counts = Record<typeof metrics[number], number>
type Flag = boolean | null
type WorkSample = {
  work: string; at: number; rework: Flag; onTime: Flag; accepted: Flag; safe: Flag; costMinor: number | null; evidence: string | null
}
type Terms = { position: string; start: number; end: number; minimum: number; baselineMinor: number; weights: Counts }
export type ReviewOrder =
  | { kind: 'publish'; terms: Terms }
  | { kind: 'assess'; period: string; appointment: string; samples: WorkSample[]; conflict: boolean }
  | { kind: 'appeal'; result: string; reason: string }
  | { kind: 'reconsider'; result: string; samples: WorkSample[]; conflict: boolean; reason: string }
  | { kind: 'develop'; result: string; points: number; plan: string }
  | { kind: 'retest'; result: string; before: string; after: string }
  | { kind: 'nominate'; result: string; trial: string; track: string }
  | { kind: 'appoint'; nomination: string; share: number; costMinor: number }
type Evaluation = Counts & {
  id: string; author: string; period: string; appointment: string; prior: string | null; count: number
  points: number | null; reasons: string[]
}
export type PerformanceBook = {
  results: Evaluation[]
  incentives: { id: string; result: string; plan: string; points: number }[]
  training: { id: string; result: string; before: number; after: number }[]
}

function invalid(): never { throw new Error('invalid_sample') }
function flag(v: string): Flag {
  if (v === '?' || v === '') return null
  if (v !== '0' && v !== '1') return invalid()
  return v === '1'
}

export function readSamples(text: string): WorkSample[] {
  return text.split(/\r?\n/).filter(line => line.trim()).map(line => {
    const cols = line.split('|').map(v => v.trim())
    const [work, utc, rework, time, customer, safe, cost, evidence] = cols
    if (cols.length !== 8 || !work || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/.test(utc)) return invalid()
    const instant = new Date(utc)
    if (!Number.isFinite(instant.valueOf()) || instant.toISOString().replace('.000Z', 'Z') !== utc) return invalid()
    const costMinor = !cost || cost === '?' ? null : Number(cost)
    if (costMinor !== null && (!/^\d+$/.test(cost) || !Number.isSafeInteger(costMinor))) return invalid()
    return { work, at: instant.valueOf() / 1000, rework: flag(rework), onTime: flag(time), accepted: flag(customer),
      safe: flag(safe), costMinor, evidence: evidence === '?' || !evidence ? null : evidence }
  })
}

export function sampleText(samples: WorkSample[]): string {
  const instant = (at: number) => {
    const date = new Date(at * 1000)
    return Number.isFinite(date.valueOf()) ? date.toISOString().replace('.000Z', 'Z') : 'invalid UTC (' + at + ')'
  }
  const bit = (v: Flag) => v === null ? '?' : Number(v)
  return samples.map(s => [
    s.work, instant(s.at), bit(s.rework), bit(s.onTime),
    bit(s.accepted), bit(s.safe), s.costMinor ?? '?', s.evidence ?? '?',
  ].join(' | ')).join('\n')
}
