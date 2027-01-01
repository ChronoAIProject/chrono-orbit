import { useId, useLayoutEffect, useRef, useState } from 'react'
import { chartLevels } from './chart'
import type { Chart } from './chart'

export function ChartMap({ chart, t, selected, select }: {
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
  if (!levels.length) return null
  const columns = Math.max(...levels.map(row => row.length))
  const cell = Math.max(116, Math.min(168, Math.floor((available || columns * 168) / columns)))
  const width = columns * cell
  const points = new Map(levels.flatMap((row, i) => row.map((key, j) =>
    [key, { x: (j + .5) * width / row.length, y: 48 + i * 132 }] as const)))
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
            const middle = (a.y + b.y) / 2
            const path = b.y > a.y
              ? 'M' + a.x + ' ' + (a.y + 34) + ' V' + middle + ' H' + b.x + ' V' + (b.y - 38)
              : 'M' + (a.x + 32) + ' ' + (a.y - 34) + ' V' + (a.y - 44) + ' H' + (b.x + cell / 2 - 4) + ' V' + b.y + ' H' + (b.x + cell / 2 - 10)
            return <path d={path} key={e.id} markerEnd={'url(#' + marker + ')'} fill="none" stroke="currentColor"
              strokeWidth={1.6} opacity={id && e.source !== id && e.target !== id ? .28 : 1} />
          })}
        </svg>
        {chart.nodes.map(n => {
          const point = points.get(n.id)!
          return <button key={n.id} type="button" aria-pressed={n.id === id} title={n.label + ' · ' + n.id}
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
