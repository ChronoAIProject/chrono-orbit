import test from 'node:test'
import assert from 'node:assert/strict'
import { bindingReceipt, companyOpening, listCompanies, pendingBinding, pendingKey, readCompany, readCompanyService } from './companies.ts'
import { languageLocation, resolveRoute } from './locale.ts'

const issuer = 'https://id.example'
const subject = '1fc763a7-fb00-4856-80e5-6cc0701b98f3'
const a = '1094cd5a-824b-4bd2-a412-7dec27837752'
const b = '687d98de-1795-4d59-a009-3250863ebedb'
const requestId = 'd695b67f-c254-4141-b6f9-b44b1845af29'
const company = { name: 'Northwind', revision: 1 }
const signal = new AbortController().signal
const data = { issuer, subject, company, role: 'admin', organizationId: a }
const op = { issuer, subject, organizationId: a, requestId, name: company.name }

test('a late tab response is discarded even when fetch ignores cancellation', async () => {
  const old = new AbortController()
  const pending = Promise.withResolvers<Response>()
  const opened = readCompany(subject, a, old.signal, async () => pending.promise)
  old.abort()
  const next = await readCompany(subject, b, signal, async (url, init) => {
    assert.equal(url, '/api/v1/companies/' + b)
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'), subject)
    assert.equal(init?.cache, 'no-store')
    return Response.json({ ...data, organizationId: b })
  })
  pending.resolve(Response.json(data))
  await assert.rejects(opened, { name: 'AbortError' })
  assert.equal(next.organizationId, b)
  await assert.rejects(readCompany(subject, b, signal, async () => Response.json(data)), /invalid_company/)
  await assert.rejects(readCompany(subject, 'a-slug', signal, async () => assert.fail()), /not_found/)
})

test('directory requires the current subject and valid organization evidence', async () => {
  const valid = { issuer, subject, openings: [], organizations: [{ ...data, organizationName: 'Team' }] }
  assert.deepEqual(await listCompanies(subject, signal, async () => Response.json(valid)), valid)
  await assert.rejects(listCompanies('other', signal, async () => Response.json(valid)), /invalid_directory/)
  await assert.rejects(listCompanies(subject, signal, async () =>
    Response.json({ ...valid, organizations: [{ ...data, organizationId: 'slug' }] })), /invalid_directory/)
  for (const status of [401, 403, 409, 503]) {
    let calls = 0
    await assert.rejects(listCompanies(subject, signal, async () => {
      calls++
      return Response.json({ error: 'denied' }, { status })
    }), { status })
    assert.equal(calls, 1)
  }
})

test('one lost response keeps its account, issuer, organization and request across refresh', async () => {
  const key = pendingKey(issuer, subject, a)
  assert.notEqual(key, pendingKey(issuer, subject, b))
  assert.notEqual(key, pendingKey(issuer, 'other', a))
  assert.notEqual(key, pendingKey('https://second.example', subject, a))
  const stored = JSON.stringify({ name: company.name, requestId })
  assert.deepEqual(pendingBinding(stored, issuer, subject, a), op)
  const path = '/api/v1/companies/' + a + '/bindings/' + requestId
  let calls = 0
  await assert.rejects(bindingReceipt(op, true, signal, async (url, init) => {
    calls++
    assert.equal(url, path)
    assert.equal(init?.method, 'PUT')
    assert.deepEqual(JSON.parse(String(init?.body)), { issuer, subject, name: company.name })
    throw new TypeError('lost')
  }), /lost/)
  assert.equal(calls, 1)
  const receipt = { issuer, organizationId: a, requestId, company }
  assert.deepEqual(await bindingReceipt(op, false, signal, async (url, init) => {
    assert.equal(url, path)
    assert.equal(init?.method, 'GET')
    assert.equal(init?.body, undefined)
    return Response.json(receipt)
  }), receipt)
  for (const changed of [{ organizationId: b }, { issuer: 'other' }, { requestId: b }, { company: { ...company, name: 'Other' } }]) {
    await assert.rejects(bindingReceipt(op, false, signal, async () => Response.json({ ...receipt, ...changed })), /binding_unconfirmed/)
  }
})

test('the explicit company survives language changes without a window-global default', () => {
  const url = new URL('https://app.test/zh/companies/' + a + '?bind=1')
  assert.equal(resolveRoute(url, null).page, 'companies')
  assert.equal(languageLocation(url, 'en'), '/en/companies/' + a + '?bind=1')
})

test('opening a draft, confirming it and recovering use the original account and request', async () => {
  const input = { issuer, subject, requestId, name: company.name }
  const path = '/api/v1/company-openings/' + requestId
  const draft = { ...input, state: 'draft', organizationId: null }
  const pending = { ...draft, state: 'pending' }
  const created = { ...draft, state: 'created', organizationId: a }
  assert.deepEqual(await companyOpening(input, 'draft', signal, async (url, init) => {
    assert.equal(url, path)
    assert.equal(init?.method, 'PUT')
    assert.deepEqual(JSON.parse(String(init?.body)), { issuer, subject, name: input.name })
    return Response.json(draft)
  }), draft)
  let sent = 0
  await assert.rejects(companyOpening(input, 'confirm', signal, async (url, init) => {
    sent++
    assert.equal(url, path + '/confirmation')
    assert.equal(init?.method, 'PUT')
    throw new Error('response lost')
  }), /response lost/)
  for (const receipt of [pending, created]) {
    assert.deepEqual(await companyOpening(input, 'check', signal, async (url, init) => {
      assert.equal(url, path)
      assert.equal(init?.method, 'GET')
      assert.equal(init?.body, undefined)
      return Response.json(receipt)
    }), receipt)
  }
  assert.equal(sent, 1)
  for (const other of [{ requestId: b }, { subject: b }, { issuer: 'other' }, { state: 'created' },
    { name: 'Other' }, { organizationId: a }, { state: 'unknown' }]) {
    await assert.rejects(companyOpening(input, 'check', signal, async () => Response.json({ ...pending, ...other })), /opening_unconfirmed/)
  }
  await assert.rejects(listCompanies(subject, signal, async () =>
    Response.json({ issuer, subject, organizations: [], openings: [{ ...pending, subject: b }] })), /invalid_directory/)
})

test('service receipts require the selected organization and exact service even with matching slugs', async () => {
  const selected = { ...data, role: 'admin' as const }
  const valid = { issuer, subject, organizationId: a, serviceId: requestId, slug: 'same' }
  assert.deepEqual(await readCompanyService(selected, requestId, signal, async (url, init) => {
    assert.equal(url, '/api/v1/companies/' + a + '/services/' + requestId)
    assert.equal(init?.method, 'GET')
    assert.equal(init?.cache, 'no-store')
    return Response.json(valid)
  }), valid)
  await assert.rejects(readCompanyService(selected, 'same', signal, async () => assert.fail()), /invalid_service/)
  for (const changed of [{ issuer: 'other' }, { organizationId: b }, { subject: b }, { serviceId: b }]) {
    await assert.rejects(readCompanyService(selected, requestId, signal, async () =>
      Response.json({ ...valid, ...changed })), /invalid_service_receipt/)
  }
  let calls = 0
  await assert.rejects(readCompanyService(selected, requestId, signal, async () => {
    calls++
    return Response.json({ error: 'not_found' }, { status: 404 })
  }), { status: 404 })
  assert.equal(calls, 1)
})
