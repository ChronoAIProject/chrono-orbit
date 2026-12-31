import test from 'node:test'
import assert from 'node:assert/strict'
import { blueprintClient, BlueprintError, changedPaths, portable, recordInput, sampleDefinition } from './blueprint/client.ts'
import type { Pending, Version } from './blueprint/client.ts'
import { resolveRoute } from './locale.ts'

test('company and account are explicit and ambiguous writes use the original scoped receipt', async () => {
  const paths: string[] = []
  const op: Pending = { key: 'original-key', body: { expectedRevision: 3, change: { kind: 'publish', draft: 3 } } }
  const client = blueprintClient('admin', 'org/a', new AbortController().signal, async (path, init) => {
    paths.push(String(path))
    const headers = new Headers(init?.headers)
    assert.equal(headers.get('X-Orbit-Subject'), 'admin')
    assert.equal(headers.get('X-Chrono-Expected-Subject'), 'admin')
    assert.equal(init?.cache, 'no-store')
    if (init?.method === 'POST') {
      assert.equal(headers.get('Idempotency-Key'), op.key)
      assert.deepEqual(JSON.parse(String(init.body)), op.body)
      throw new Error('lost response')
    }
    return Response.json({ revision: 4, version: 4, instance: null })
  })
  await assert.rejects(client.commit(op), /lost response/)
  assert.equal((await client.reconcile(op.key)).revision, 4)
  assert.deepEqual(paths, ['/api/v1/companies/org%2Fa/blueprint', '/api/v1/companies/org%2Fa/blueprint/operations/original-key'])
  assert.equal(resolveRoute(new URL('https://example.test/zh/blueprint?organization=org-a'), null).page, 'blueprint')
})

test('local NyxID keeps the company account guard without the hosted issuer header', async () => {
  const paths: string[] = []
  const client = blueprintClient('local', 'a', new AbortController().signal, async (path, init) => {
    const headers = new Headers(init?.headers)
    assert.equal(headers.get('X-Orbit-Subject'), 'local')
    assert.equal(headers.has('X-Chrono-Expected-Subject'), false)
    paths.push(String(path))
    return Response.json({})
  }, false)
  await client.load()
  await client.commit({ key: 'request', body: { expectedRevision: 1, change: { kind: 'publish', draft: 1 } } })
  await client.reconcile('request')
  await client.preview({})
  const root = '/api/v1/companies/a/blueprint'
  assert.deepEqual(paths, [root, root, root + '/operations/request', root + '/preview'])
})

test('server rejection retains each graph pointer and the preview never uses the commit route', async () => {
  const client = blueprintClient('admin', 'org', new AbortController().signal, async (path, init) => {
    assert.equal(path, '/api/v1/companies/org/blueprint/preview')
    assert.equal(new Headers(init?.headers).has('Idempotency-Key'), false)
    return Response.json({ error: 'invalid_blueprint', problems: [{ path: '/objects', code: 'empty_graph' }] }, { status: 422 })
  })
  await assert.rejects(client.preview({}), (error: unknown) => error instanceof BlueprintError && error.problems[0].path === '/objects')
})

test('generated form keeps exact minor units, language keys and multiple typed links', () => {
  const def = sampleDefinition(false)
  const type = def.objects[0]
  type.fields.push({ key: 'name', label: 'Name', required: true, fieldType: { kind: 'localized', languages: ['en', 'zh'] } })
  const form = new FormData()
  for (const [key, value] of [['title','Brief'],['cost','100000000000000000000'],['name:zh','简报'],['name:en','Brief'],
    ['edge:cites','a'],['edge:cites','b'],['undeclared','outside']]) form.append(key, value)
  assert.deepEqual(recordInput(def, type, form), {
    object: 'brief', values: { title: 'Brief', cost: { minor: '100000000000000000000', currency: 'CNY' }, name: { en: 'Brief', zh: '简报' } },
    links: [{ edge: 'cites', target: 'a' }, { edge: 'cites', target: 'b' }],
  })
  const source: Version = { revision: 42, namespace: 'a', draft: 41, author: 'private', source: 'published', definition: def }
  assert.deepEqual(JSON.parse(portable(source)), def)
  assert.equal(portable(source).includes('private'), false)
})

test('published version comparison preserves transition order and locates changed or removed data', () => {
  const original = sampleDefinition(true)
  const next = structuredClone(original)
  assert.deepEqual(changedPaths(original, next), [])
  next.edges.pop()
  next.objects[0].fields[0].required = false
  next.objects[0].transitions.reverse()
  const paths = changedPaths(original, next)
  assert.ok(paths.includes('/objects/0/transitions/0/key'))
  assert.ok(paths.includes('/objects/0/fields/0/required'))
  assert.ok(paths.includes('/edges/1'))
  assert.deepEqual(changedPaths({ a: 2, b: 3 }, { b: 3, a: 2 }), [])
  assert.deepEqual(changedPaths({}, { 'a/b~': false }), ['/a~1b~0'])
})

test('the Axum body limit returns a definite rejection even for a non-JSON response', async () => {
  const client = blueprintClient('admin', 'org', new AbortController().signal, async () =>
    new Response('Failed to buffer the request body', { status: 413 }))
  await assert.rejects(client.commit({ key: 'oversize', body: { expectedRevision: 1, change: { kind: 'publish', draft: 1 } } }),
    (e: unknown) => e instanceof BlueprintError && e.status === 413 && e.message === 'blueprint_capacity')
})
