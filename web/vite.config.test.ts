import assert from 'node:assert/strict'
import { EventEmitter, once } from 'node:events'
import { createServer, get } from 'node:http'
import test from 'node:test'
import { apiProxy, deliveryReads } from './vite.config.ts'

test('space local delivery reads across tabs without delaying a write or retaining a disconnected reader', t => {
  t.mock.timers.enable({apis: ['setTimeout']})
  const pace = deliveryReads('700')
  const sent: string[] = []
  const visit = (key: string, method = 'GET', path = '/api/v1/companies/co/dispatches/'+key+'/delivery?view=1') => {
    const res = Object.assign(new EventEmitter(), {statusCode: 200, end() {}, setHeader() {}})
    pace({method, url:path}, res, () => sent.push(key))
    return res
  }
  visit('a')
  const cancelled = visit('b')
  visit('c','GET','/api/v1/companies/elsewhere/dispatches/c/delivery')
  visit('write','PUT')
  visit('other','GET','/api/v1/companies/co/dispatches')
  visit('lookalike','GET','/api/v1/companies/co/dispatches/d/delivery/more')
  cancelled.emit('close')
  t.mock.timers.tick(699)
  assert.deepEqual(sent, ['a','write','other','lookalike'])
  t.mock.timers.tick(1)
  assert.equal(sent.at(-1),'c')
  t.mock.timers.tick(700)
  visit('d')
  assert.deepEqual(sent.slice(4),['c','d'])
})

test('bound pending delivery reads and release cancelled slots without forwarding rejected work', t => {
  t.mock.timers.enable({apis: ['setTimeout']})
  const pace = deliveryReads('1000')
  const sent: number[] = []
  const read = (id: number) => {
    const res = Object.assign(new EventEmitter(), {statusCode:200, data:'', setHeader() {},
      end(data:string) { this.data = data }})
    pace({method:'GET', url:'/api/v1/companies/co/dispatches/'+id+'/delivery'}, res, () => sent.push(id))
    return res
  }
  const attempts = [1,2,3,4,5].map(read)
  assert.equal(attempts[4].statusCode,429)
  assert.deepEqual(JSON.parse(attempts[4].data),{error:'delivery_busy'})
  attempts[2].emit('close')
  read(6)
  for (let i = 0; i < 5; i++) t.mock.timers.tick(1000)
  assert.deepEqual(sent,[1,2,4,6])
})

test('no project setting leaves the proxy alone and invalid settings stop startup', () => {
  const handler = deliveryReads()
  let sent = 0
  for (let i = 0; i < 4; i++) handler({method:'GET', url:'/api/v1/companies/co/dispatches/a/delivery'}, {}, () => sent++)
  assert.equal(sent,4)
  for (const bad of ['0','-1','1.5','x','3001']) assert.throws(()=>deliveryReads(bad), /INTERVAL_MS/)
})

test('rotate per connection, skip a stopped replica, then use it after recovery', async t => {
  const servers = [0, 1, 2].map(i => createServer((_, res) => res.end(String(i))))
  t.after(() => servers.forEach(server => server.close()))
  const ports = await Promise.all(servers.map(async server => {
    server.listen(0, '127.0.0.1')
    await once(server, 'listening')
    return server.address().port
  }))
  const { ws, target, agent } = apiProxy(ports)
  assert.equal(ws, true)
  const read = () => new Promise((resolve, reject) => {
    get(target, { agent }, res => {
      let body = ''
      res.on('data', chunk => body += chunk)
      res.on('end', () => resolve(body))
    }).on('error', reject)
  })
  assert.deepEqual(await Promise.all([read(), read(), read()]), ['0', '1', '2'])
  servers[0].close()
  await once(servers[0], 'close')
  assert.equal(await read(), '1')
  servers[0].listen(ports[0], '127.0.0.1')
  await once(servers[0], 'listening')
  assert.deepEqual(await Promise.all([read(), read(), read()]), ['1', '2', '0'])
  await Promise.all(servers.map(server => new Promise(resolve => server.close(resolve))))
  await assert.rejects(read(), { code: 'ECONNREFUSED' })
})
