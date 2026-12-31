import assert from 'node:assert/strict'
import test from 'node:test'
import { budgetEntry, budgetRequest } from './budget.ts'
import type { Entry } from './budget.ts'

const company = {
  issuer: 'https://issuer.example', organizationId: 'one', subject: 'manager',
  company: { name: 'Desk', revision: 1 }, role: 'admin' as const,
}
const entry: Entry = { period: 202701, key: 'invoice', command: { kind: 'settle', amount: 45, reservation: 'brief' } }
const receipt = { subject: company.subject, revision: 1, entry }

test('the ledger never rounds a fractional or unsafe minor-unit amount', () => {
  const data = new FormData()
  data.set('key', 'invoice')
  data.set('reservation', 'brief')
  for (const value of ['', '-1', '2.5', '1e3', '9007199254740992']) {
    data.set('amount', value)
    assert.throws(() => budgetEntry(data, entry.period, 'settle'), /invalid_budget/)
  }
  data.set('amount', '45')
  assert.deepEqual(budgetEntry(data, entry.period, 'settle'), entry)
})

test('post once under the selected identity, then read the matching month', async () => {
  const calls: string[] = []
  const book = { revision: 1, receipts: [receipt] }
  const result = await budgetRequest(company, entry.period, new AbortController().signal, entry, async (url, init) => {
    calls.push(String(url))
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'), company.subject)
    if (init?.method === 'POST') {
      assert.deepEqual(JSON.parse(String(init.body)), { issuer: company.issuer, subject: company.subject, entry })
      return Response.json(receipt)
    }
    return Response.json(book)
  })
  assert.deepEqual(calls, ['/api/v1/companies/one/budget', '/api/v1/companies/one/budget?period=202701'])
  assert.deepEqual(result, book)
})

test('no resubmission on refusal or lost response, no stale ledger after a switch', async () => {
  for (const status of [401, 403, 409, 503]) {
    let sends = 0
    await assert.rejects(budgetRequest(company, entry.period, new AbortController().signal, entry, async () => {
      sends++
      return Response.json({ error: 'not_confirmed' }, { status })
    }), /not_confirmed/)
    assert.equal(sends, 1)
  }
  const current = new AbortController()
  await assert.rejects(budgetRequest(company, entry.period, current.signal, undefined, async () => {
    current.abort()
    return Response.json({ revision: 1, receipts: [receipt] })
  }), /abort/i)
  await assert.rejects(budgetRequest(company, 202702, new AbortController().signal, undefined,
    async () => Response.json({ revision: 1, receipts: [receipt] })), /unconfirmed/)
})
