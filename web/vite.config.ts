import { readFile } from 'node:fs/promises'
import { relative } from 'node:path'
import { Agent } from 'node:http'
import { connect } from 'node:net'
import { fileURLToPath } from 'node:url'
import { defineConfig, type Connect } from 'vite'
import react from '@vitejs/plugin-react'
import { compileGuide, guideEdition } from './src/guideMarkdown.ts'

const root = (path: string) => fileURLToPath(new URL(path, import.meta.url))
const repo = process.env.SOURCE_REPOSITORY || 'ChronoAIProject/chrono-app-template'
const sourceUrl = 'https://github.com/' + repo

// Vite shares the Agent between HTTP and WS. Never retry after handing it a socket.
export function apiProxy(ports: number[]) {
  const agent = new Agent({ keepAlive: false })
  let next = 0
  agent.createConnection = (_, done) => {
    const first = next
    next = (next + 1) % ports.length
    function dial(offset: number) {
      const socket = connect(ports[(first + offset) % ports.length], '127.0.0.1')
      function failed(error: Error) {
        if (offset + 1 === ports.length) done!(error, socket)
        else dial(offset + 1)
      }
      socket.once('error', failed)
      socket.once('connect', () => {
        socket.off('error', failed)
        done!(null, socket)
      })
    }
    dial(0)
    return undefined
  }
  return { target: `http://127.0.0.1:${ports[0]}`, ws: true, agent }
}

const ports = (process.env.APP_DEV_API_PORTS ?? process.env.PORT ?? '3001').split(',').map(Number)

// All tabs and replicas in the local cluster share one identity service.
// Schedule admission only. The original request still goes through live authorization.
export function deliveryReads(setting?: string): Connect.NextHandleFunction {
  if (setting === undefined) return (_req, _res, next) => next()
  const interval = Number(setting)
  const maxWait = 3000
  if (!Number.isSafeInteger(interval) || interval < 1 || interval > maxWait)
    throw new Error('APP_DEV_DELIVERY_INTERVAL_MS must be an integer from 1 to 3000')
  const pending = new Set<() => void>()
  let cooling = false
  function release() {
    const first = pending.values().next().value
    if (first) first()
    else cooling = false
  }
  return (req, res, next) => {
    if (req.method !== 'GET' ||
        !/^\/api\/v1\/companies\/[^/?]+\/dispatches\/[^/?]+\/delivery(?:\?|$)/.test(req.url ?? '')) {
      return next()
    }
    if (res.destroyed) return
    const cancel = () => pending.delete(send)
    const send = () => {
      res.off('close', cancel)
      pending.delete(send)
      cooling = true
      setTimeout(release, interval)
      next()
    }
    if (!cooling) return send()
    if ((pending.size + 1) * interval > maxWait) {
      res.statusCode = 429
      res.setHeader('Cache-Control', 'no-store')
      res.setHeader('Content-Type', 'application/json')
      res.end(JSON.stringify({error: 'delivery_busy'}))
      return
    }
    res.once('close', cancel)
    pending.add(send)
  }
}

export default defineConfig({
  define: { 'import.meta.env.VITE_SOURCE_URL': JSON.stringify(sourceUrl) },
  plugins: [react(), {
    name: 'local-delivery-reads',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use(deliveryReads(process.env.APP_DEV_DELIVERY_INTERVAL_MS))
    },
  }, {
    name: 'repository-developer-guides',
    enforce: 'pre',
    async load(id) {
      const [path, query] = id.split('?')
      if (query !== 'guide') return
      const file = relative(root('../docs/'), path)
      if (!guideEdition(file)) return
      this.addWatchFile(path)
      const html = compileGuide(await readFile(path, 'utf8'), file, sourceUrl)
      return 'export default ' + JSON.stringify(html)
    },
  }],
  server: {
    fs: { allow: [root('./'), root('../locales.json'), root('../docs/')] },
    proxy: { '/api': apiProxy(ports) },
  },
})
