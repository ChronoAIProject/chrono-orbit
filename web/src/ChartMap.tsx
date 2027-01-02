import { useId, useLayoutEffect, useRef, useState } from 'react'
import { chartLevels } from './chart'
import type { Chart, StructureChange } from './chart'
import { Network, ListTree } from 'lucide-react'

export function ChartMode({t,detailed,change}: {
  t:Record<string,string>; detailed:boolean; change:(on:boolean)=>void
}) {
  return <div className="org-mode" role="group" aria-label={t.chartMap}>
    <button type="button" aria-pressed={!detailed} onClick={()=>change(false)}><Network size={15}/>{t.chartSimple}</button>
    <button type="button" aria-pressed={detailed} onClick={()=>change(true)}><ListTree size={15}/>{t.chartDetail}</button>
  </div>
}

export function ChartMap({ chart, t, selected, select, changes, roles, roster, detailed }: {
  detailed?: boolean
  changes?: StructureChange[]; roles?: string[]; roster?: Map<string, Map<string,string>>
  chart: Chart; t: Record<string, string>; selected?: string; select?: (id: string) => void
}) {
  const marker = useId()
  const [localDetail, setLocalDetail] = useState(false)
  const showDetails = detailed ?? localDetail
  const viewport = useRef<HTMLDivElement>(null)
  const [available, resize] = useState(0)
  useLayoutEffect(() => {
    if (!viewport.current) return
    const observer = new ResizeObserver(([box]) => resize(Math.floor(box.contentRect.width)))
    observer.observe(viewport.current)
    return () => observer.disconnect()
  }, [chart.nodes.length])
  const [choice, setChoice] = useState('')
  const nodes = new Map(chart.nodes.map(n => [n.id, n]))
  const id = selected ?? choice
  useLayoutEffect(() => {
    const box = viewport.current
    const active = box?.querySelector<HTMLButtonElement>('button[aria-pressed="true"]')
    if (box && active) box.scrollLeft = active.offsetLeft - box.clientWidth/2
  },[id,available,chart])
  const levels = chartLevels(chart)
  // Place each independent root just above its earliest destination. Peers
  // connecting to a later row then share a tier without implied reporting lines.
  if (levels.length > 2) {
    const depth = new Map(levels.flatMap((row,i)=>row.map(key=>[key,i] as const)))
    const earliest = new Map<string, number>()
    for (const {source,target} of chart.edges) {
      earliest.set(source,Math.min(earliest.get(source) ?? levels.length, depth.get(target) ?? 0))
    }
    const roots = levels[0]
    levels[0] = []
    for (const key of roots) {
      const row = Math.max(0, (earliest.get(key) ?? 1) - 1)
      levels[row].push(key)
    }
  }
  if (!levels.length) return null
  const columns = Math.max(...levels.map(row => row.length))
  const duties = new Map(chart.nodes.map(n=>[n.id,[] as Chart['edges']]))
  for (const edge of chart.edges) if (nodes.has(edge.target)) duties.get(edge.source)?.push(edge)
  const primary = (key:string) => {
    const edges = duties.get(key)!
    return edges.find(e=>roster?.get(e.target)?.get(key)===e.kind)
      ?? edges.find(e=>roles?.includes(e.target))
      ?? (edges.length===1 ? edges[0] : undefined)
  }
  const cell = Math.max(144, Math.min(206, Math.floor((available || columns * 206) / columns)))
  const width = columns * cell
  let height = 0
  const points = new Map(levels.flatMap((row,i) => {
    const half = row.some(key=>primary(key)) ? (showDetails ? 64 : 46) : 34
    const y = height + half + 14
    height = y + half + 40
    return row.map((key,j)=>[key,{x:(j+.5)*width/row.length,y,half,i}] as const)
  }))
  const incoming = new Map(chart.nodes.map(n => [n.id, [] as Chart['edges']]))
  for (const edge of chart.edges) incoming.get(edge.target)?.push(edge)
  const ports = new Map<string, number>()
  for (const inputs of incoming.values()) {
    inputs.sort((u,v) => (points.get(u.source)?.x ?? 0) - (points.get(v.source)?.x ?? 0))
    inputs.forEach((edge,i) => ports.set(edge.id,(cell-48)*((i+.5)/inputs.length-.5)))
  }
  const changed = new Set(changes?.flatMap(c => c.type === 'edge' && c.after ? [c.after.id] : []))
  const marked = new Set(changes?.flatMap(c => !c.after ? [] :
    'source' in c.after ? [c.after.source] : [c.after.id]))
  const connections = chart.edges.filter(e => e.source === id || e.target === id)
  return <section className="org-map" aria-label={t.chartMap}>
    {detailed===undefined && <ChartMode t={t} detailed={localDetail} change={setLocalDetail}/>}
    <div className="org-scroll" ref={viewport} tabIndex={0} aria-label={t.chartSelection}>
      <div className="org-stage" style={{ width, height: height - 26 }}>
        <svg aria-hidden="true" width={width} height="100%">
          <defs><marker id={marker} markerWidth="7" markerHeight="7" refX="6" refY="3" orient="auto">
            <path d="M0 0 L6 3 L0 6" fill="none" stroke="currentColor" />
          </marker></defs>
          {chart.edges.map(e => {
            const a = points.get(e.source), b = points.get(e.target)
            if (!a || !b) return null
            // Separate incoming arrows and keep long edges outside intervening rows.
            const end = b.x + (ports.get(e.id) ?? 0)
            const start = a.y+a.half, stop = b.y-b.half-4
            const middle = start + 27
            const side = a.x < width/2 ? 6 : width-6
            const path = b.i === a.i+1
              ? `M${a.x} ${start} V${middle} H${end} V${stop}`
              : b.y > a.y
                ? `M${a.x} ${start} V${start+16} H${side} V${stop-12} H${end} V${stop}`
                : `M${a.x+22} ${a.y-a.half} V${a.y-a.half-12} H${side} V${stop-6} H${end} V${stop}`
            return <path d={path} data-changed={changed.has(e.id) || undefined} key={e.id} markerEnd={'url(#' + marker + ')'} fill="none" stroke="currentColor"
              strokeWidth={id && (e.source === id || e.target === id) ? 2.3 : 1.6}
              opacity={id && e.source !== id && e.target !== id ? .18 : 1}>
              <title>{[nodes.get(e.source)?.label, ' → ', nodes.get(e.target)?.label, ' · ', e.label ?? e.kind].join('')}</title>
            </path>
          })}
        </svg>
        {chart.nodes.map(n => {
          const point = points.get(n.id)!
          const duty = primary(n.id)
          const related = duty && nodes.get(duty.target)!
          const total = duties.get(n.id)!.length
          const assigned = duty && roster?.get(duty.target)?.get(n.id) === duty.kind
          const group = related && (assigned ? t.chartDepartment : related.kind) + ' · ' + related.label
          const role = duty && (duty.label || duty.kind)
          return <button key={n.id} data-changed={marked.has(n.id) || undefined} type="button" aria-pressed={n.id === id}
            title={[n.label,n.kind,group,role,duty?.scope].filter(Boolean).join(' · ')}
            style={{left: point.x, top: point.y, width: cell - 20, height:point.half*2}} onClick={() => {setChoice(n.id); select?.(n.id)}}>
            <strong>{n.label}</strong>
            {duty ? <>
              <small className="org-role">{role}{total>1 && ' +'+(total-1)}</small>
              <span className="org-group" data-assigned={assigned || undefined}>{group}</span>
              {showDetails && <span className="org-duty">{duty.scope || t.chartDutyUnknown}</span>}
            </> : <small>{n.kind}{total>1 && ' · '+t.chartEdges+' '+total}</small>}
          </button>
        })}
      </div>
    </div>
    {nodes.has(id) && <div className="org-connections" aria-live="polite">
      <strong>{nodes.get(id)?.label}</strong> · {nodes.get(id)?.kind}
      {connections.map(e => <div key={e.id}>
        <span>{nodes.get(e.source)?.label} → {nodes.get(e.target)?.label} · {e.label || e.kind}</span>
        {e.scope || t.chartDutyUnknown}
      </div>)}
      {!connections.length && <div>{t.chartDutyUnknown}</div>}
      <details><summary>{t.chartId}</summary><code>{id}</code></details>
    </div>}
  </section>
}
