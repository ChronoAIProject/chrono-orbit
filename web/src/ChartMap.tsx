import { useId, useLayoutEffect, useRef, useState } from 'react'
import { chartLevels } from './chart'
import type { Chart, StructureChange } from './chart'

export function ChartMap({ chart, t, selected, select, changes }: {
  changes?: StructureChange[]
  chart: Chart; t: Record<string, string>; selected?: string; select?: (id: string) => void
}) {
  const marker = useId()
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
  const cell = Math.max(116, Math.min(168, Math.floor((available || columns * 168) / columns)))
  const width = columns * cell
  const points = new Map(levels.flatMap((row, i) => row.map((key, j) =>
    [key, { x: (j + .5) * width / row.length, y: 48 + i * 132 }] as const)))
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
    <div className="org-scroll" ref={viewport} tabIndex={0} aria-label={t.chartSelection}>
      <div className="org-stage" style={{ width, height: levels.length * 132 - 36 }}>
        <svg aria-hidden="true" width={width} height="100%">
          <defs><marker id={marker} markerWidth="7" markerHeight="7" refX="6" refY="3" orient="auto">
            <path d="M0 0 L6 3 L0 6" fill="none" stroke="currentColor" />
          </marker></defs>
          {chart.edges.map(e => {
            const a = points.get(e.source), b = points.get(e.target)
            if (!a || !b) return null
            // Separate incoming arrows and keep long edges outside intervening rows.
            const end = b.x + (ports.get(e.id) ?? 0)
            const middle = a.y + 66
            const side = a.x < width/2 ? 6 : width-6
            const path = b.y === a.y + 132
              ? `M${a.x} ${a.y+34} V${middle} H${end} V${b.y-38}`
              : b.y > a.y
                ? `M${a.x} ${a.y+34} V${a.y+52} H${side} V${b.y-52} H${end} V${b.y-38}`
                : `M${a.x+22} ${a.y-34} V${a.y-43} H${side} V${b.y-46} H${end} V${b.y-38}`
            return <path d={path} data-changed={changed.has(e.id) || undefined} key={e.id} markerEnd={'url(#' + marker + ')'} fill="none" stroke="currentColor"
              strokeWidth={id && (e.source === id || e.target === id) ? 2.3 : 1.6}
              opacity={id && e.source !== id && e.target !== id ? .18 : 1}>
              <title>{[nodes.get(e.source)?.label, ' → ', nodes.get(e.target)?.label, ' · ', e.label ?? e.kind].join('')}</title>
            </path>
          })}
        </svg>
        {chart.nodes.map(n => {
          const point = points.get(n.id)!
          return <button key={n.id} data-changed={marked.has(n.id) || undefined} type="button" aria-pressed={n.id === id} title={n.label + ' · ' + n.id}
            style={{left: point.x, top: point.y, width: cell - 28}} onClick={() => {setChoice(n.id); select?.(n.id)}}>
            <strong>{n.label}</strong><small>{n.kind}</small>
          </button>
        })}
      </div>
    </div>
    {nodes.has(id) && <div className="org-connections" aria-live="polite">
      <strong>{nodes.get(id)?.label}</strong> · <code>{id}</code>
      {connections.map(e => <div key={e.id}>{nodes.get(e.source)?.label} → {nodes.get(e.target)?.label}
        {' · '}{e.label ?? e.kind} · {e.scope}</div>)}
    </div>}
  </section>
}
