import assert from 'node:assert/strict'
import test from 'node:test'
import { budgetAccessLost, budgetDifferences, budgetEvidence, budgetEntry, budgetOutcome, budgetRequest, EntryRejected, pendingBudget } from './budget.ts'
import { CompanyError } from './companies.ts'
import type { Book, Command, Entry } from './budget.ts'

const company = {
  issuer: 'https://issuer.example', organizationId: 'one', subject: 'manager',
  company: { name: 'Desk', revision: 1 }, role: 'admin' as const,
}
const entry: Entry = { period: 202701, key: 'invoice', command: { kind: 'settle', amount: 45, reservation: 'brief' } }
const receipt = { subject: company.subject, revision: 1, entry }

test('lost conflict, remount and empty readback never authorize a different entry', async () => {
  const values = new Map<string, string>()
  const storage = {
    getItem: (k: string) => values.get(k) ?? null, removeItem: (k: string) => values.delete(k),
    setItem: (k: string, v: string) => { values.set(k, v) },
  }
  const op: Entry = { key: 'K', period: 202701, command: { kind: 'reserve', amount: 20,
    scope: { department: 'R', project: 'P', employee: 'E', root: 'T' } } }
  const old = { ...op, command: { ...op.command, amount: 10 } }
  const pending = () => pendingBudget(company, op.period, storage)
  pending().begin(op)
  await assert.rejects(budgetRequest(company, op.period, new AbortController().signal, op, async () => {
    assert.deepEqual(pending().read(), op)
    throw new Error('lost response')
  }), /lost response/)
  for (const other of [{ issuer: 'other' }, { organizationId: 'other' }, { subject: 'other' }]) {
    assert.equal(pendingBudget({ ...company, ...other }, op.period, storage).read(), null)
  }
  assert.equal(pendingBudget(company, 202702, storage).read(), null)
  assert.equal(budgetOutcome({ receipts: [], revision: 0 }, company.subject, pending().read()!), 'missing')
  for (const changed of [old, { ...op, key: 'B' }, { ...op, command: { ...op.command, scope: { ...op.command.scope, root: 'U' } } }]) {
    assert.throws(() => pending().begin(changed), /unconfirmed/)
  }
  pending().begin(op)
  for (const [returned, author, expected] of [[old, company.subject, 'budget_conflict'],
    [op, 'other', 'budget_conflict'], [op, company.subject, 'confirmed']] as const) {
    const book = await budgetRequest(company, op.period, new AbortController().signal, undefined,
      async () => Response.json({ receipts: [{ revision: 1, subject: author, entry: returned }], revision: 1 }))
    assert.equal(budgetOutcome(book, company.subject, pending().read()!), expected)
  }
  pending().finish(old)
  assert.deepEqual(pending().read(), op)
  pending().finish(op)
  assert.equal(pending().read(), null)
})

test('revoke the displayed book for account changes, retain a pending write after failed readback', async () => {
  for (const status of [401, 403, 404, 409]) {
    await assert.rejects(budgetRequest(company, entry.period, new AbortController().signal, entry, async (_, init) =>
      init?.method === 'POST' ? Response.json(receipt) : Response.json({ error: 'account_changed' }, { status })),
      (e: unknown) => budgetAccessLost(e) && !(e instanceof EntryRejected))
  }
  assert.equal(budgetAccessLost(new CompanyError(409, 'budget_limit')), false)
  assert.equal(budgetAccessLost(new CompanyError(503, 'organization_unavailable')), true)
  assert.equal(budgetAccessLost(new CompanyError(503, 'budget_unconfirmed')), false)
  await assert.rejects(budgetRequest(company, entry.period, new AbortController().signal, entry, async () =>
    Response.json({ error: 'budget_conflict' }, { status: 409 })), EntryRejected)
})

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

test('both the write and readback must match all fields, independent of JSON key order', async () => {
  const different = { ...receipt, entry: { ...entry, command: { ...entry.command, amount: 44 } } }
  for (const at of ['POST', 'GET']) {
    await assert.rejects(budgetRequest(company, entry.period, new AbortController().signal, entry, async (_, init) =>
      Response.json(init?.method === 'POST' ? at === 'POST' ? different : receipt :
        { revision: 1, receipts: [at === 'GET' ? different : receipt] })), /unconfirmed/)
  }
  const reordered = { ...receipt, entry: { ...entry, command: { amount: 45, reservation: 'brief', kind: 'settle' } } }
  await budgetRequest(company, entry.period, new AbortController().signal, entry, async (_, init) =>
    Response.json(init?.method === 'POST' ? reordered : { revision: 1, receipts: [reordered] }))
})

test('a workflow guard can change independently of the monetary revision', async () => {
  const signal = new AbortController().signal
  const reservation = { ...receipt, entry:{...entry,key:'brief',command:{kind:'reserve',amount:70,scope:{root:'r'}}} }
  for (const protectedEffects of [['brief'], []]) {
    const book = await budgetRequest(company, 202701, signal, undefined,
      async () => Response.json({revision:1,receipts:[reservation],protectedEffects}))
    assert.deepEqual(book.protectedEffects, protectedEffects)
  }
  await assert.rejects(budgetRequest(company, 202701, signal, entry,
    async () => Response.json({error:'budget_effect_pending'},{status:409})),
  (error:unknown) => error instanceof EntryRejected && error.message === 'budget_effect_pending')
})

test('a billed quote retains the original minor units and revised gross difference', () => {
  const form = new FormData()
  for (const [k, v] of Object.entries({ key:'bill', reservation:'r', amount:'122', currency:'USD',
    original:'81', period:'202702', numerator:'3', denominator:'2', source:'bank' })) form.set(k, v)
  const bill = budgetEntry(form, 202701, 'settle')
  const rate = { original:81, currency:'USD', numerator:3, denominator:2, period:202702, source:'bank' }
  assert.deepEqual(bill.command, { kind:'settle', reservation:'r', amount:122, rate })
  const book: Book = { revision:0, receipts:[] }
  function add(key: string, command: Command, costDelta = 0) {
    book.receipts.push({ entry:{ key, command, period:202701 }, revision:++book.revision,
      subject:company.subject, scope:null, holdDelta:0, costDelta, balance:{ held:0, spent:0, available:0 } })
  }
  add('offer', { kind:'quote', backend:'local', amount:60, reservation:'r' })
  add('meter', { kind:'usage', backend:'after', unit:'unknown', quantity:8, reservation:'r' })
  assert.equal(budgetDifferences(book).get('r'), null)
  add('bill', bill.command, 122)
  assert.equal(budgetDifferences(book).get('r'), 62)
  form.set('key','revised')
  form.set('invoice','bill')
  form.set('previous','bill')
  form.set('numerator','4')
  const correction = budgetEntry(form, 202701, 'revalue')
  assert.deepEqual(correction.command, { kind:'revalue', invoice:'bill', previous:'bill', rate:{ ...rate, numerator:4 } })
  add('revised', correction.command, 40)
  add('credit', { kind:'refund', invoice:'bill', amount:90 }, -90)
  assert.equal(budgetDifferences(book).get('r'),102)
  assert.equal(budgetOutcome(book,company.subject,correction),'confirmed')
  form.set('denominator','0')
  assert.throws(() => budgetEntry(form,202701,'revalue'),/invalid_budget/)
})

test('a literal meter unit cannot be mistaken for a source name', () => {
  const sample = { kind: 'usage', quantity: 2, reservation: 'child' } as const
  assert.deepEqual(budgetEvidence({ ...sample, unit: 'token', backend: 'before' }),
    [['reservation','child'], ['quantity',2], ['unit','token'], ['backend','before']])
  assert.deepEqual(budgetEvidence({ ...sample, unit: 'token · before' }),
    [['reservation','child'], ['quantity',2], ['unit','token · before'], ['backend',null]])
  assert.deepEqual(budgetEvidence({ kind: 'quote', reservation:'child', amount:0, backend:'before' }),
    [['reservation','child'], ['quoted',0], ['backend','before']])
})
