import { checkSkill, readManifest } from './skills.ts'
import { employeeBackend, capabilities } from './backends.ts'
import { getMemory, readMemoryRevision, updateMemory } from './memory.ts'
import { handover, inventory, scheduleSummary } from './duty.ts'
import zhCompanies from './messages/zh/companies.json' with { type: 'json' }
import enCompanies from './messages/en/companies.json' with { type: 'json' }
import { staffing, staffingRoute, readChecks, parsePairs, trialSamples } from './staffing.ts'
import { department, assignments, departmentRoster } from './departments.ts'
import { dispatches, readDelivery, submissionCost, submissionTokens } from './dispatch.ts'
import { changeKey, employeeKey, keyRequest, parseAccess, pendingEmployeeKey } from './employeeKeys.ts'
import { profileChange, profileHistory, profileReceipt } from './employeeProfile.ts'
import { prepareLaunch, launch } from './launch.ts'
import { chartLevels, organizationChart, localDate, unix } from './chart.ts'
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

test('dispatch uses a scoped read after every write and never copies status fields into a command', async () => {
  const op = { key: 'flow-1-1', chartVersion: 10, workspaceId: 'wsp_01j00000000000000000000000', action: 'reconcile' as const }
  const ticket = { ...op, ticket: 'work', status: 'completed', runs: ['run'], movements: ['backlog'] }
  const queue = { ...data, pending: [], tickets: [ticket] }
  const methods: string[] = []
  const request: typeof fetch = async (url, init) => {
    methods.push(String(init?.method))
    assert.equal(url, '/api/v1/companies/' + a + '/dispatches')
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'), subject)
    if (init?.method === 'GET') return Response.json(queue)
    assert.deepEqual(JSON.parse(String(init?.body)), { ...op, issuer, subject })
    return Response.json(ticket)
  }
  assert.deepEqual(await dispatches(data, signal, ticket, request), queue)
  assert.deepEqual(methods, ['PUT', 'GET'])
  for (const wrong of [{ subject: b }, { issuer: 'other' }, { organizationId: b }, { tickets: [] }, { tickets: [{ ...ticket, chartVersion: 9 }] }]) {
    await assert.rejects(dispatches(data, signal, op, async (_, init) =>
      Response.json(init?.method === 'GET' ? { ...queue, ...wrong } : ticket)), /dispatch_unconfirmed/)
  }
  await assert.rejects(dispatches(data, signal, op, async () => { throw Error('lost') }), /lost/)
  assert.deepEqual(await dispatches(data, signal, undefined, request), queue)
  assert.deepEqual(methods, ['PUT', 'GET', 'GET'])
})

test('a chart publication is scoped to the company, one revision and the requested instant', async () => {
  const at = 1800000000
  assert.equal(unix(localDate(at)), at)
  const controller = new AbortController()
  const snapshot = { issuer, subject, organizationId: a, revision: 2, version: 2, at, active: {}, schedule: [] }
  const edit = { requestId, expectedRevision: 1, change: { kind: 'publish', draft: 1, effectiveAt: at } }
  let sent = 0
  const result = await organizationChart(data, controller.signal, at, edit, async (path, init) => {
    assert.equal(init.headers['X-Orbit-Subject'], subject)
    const base = '/api/v1/companies/' + a + '/chart'
    if (init.method === 'PUT') {
      assert.equal(path, base)
      assert.deepEqual(JSON.parse(init.body), { ...edit, issuer, subject })
      sent++
      return Response.json({ requestId, revision: 2 })
    }
    assert.equal(path, base + '?at=' + at)
    return Response.json(snapshot)
  })
  assert.equal(sent, 1)
  assert.deepEqual(result, snapshot)
  for (const mismatch of [{ organizationId: b }, { subject: b }, { at: at + 1 }]) {
    await assert.rejects(organizationChart(data, controller.signal, at, undefined,
      async () => Response.json({ ...snapshot, ...mismatch })), /chart_unconfirmed/)
  }
  await assert.rejects(organizationChart(data, controller.signal, at, edit, async () =>
    Response.json({ error: 'chart_cycle', path: '/edges/2' }, { status: 422 })),
  { status: 422, path: '/edges/2', message: 'chart_cycle' })
})
const op = { issuer, subject, organizationId: a, requestId, name: company.name }

test('employee profile previews do not commit, foreign and conflicting receipts never confirm', async () => {
  const person = { ...data, role: 'admin' as const, workspaceId: 'wsp_01j00000000000000000000000', agentId: 'agt_01j00000000000000000000001' }
  const rendered = { mission: 'Read', values: 'Respect', boundaries: 'Private', output: 'text', language: 'zh', position: 'author', task: 'Draft' }
  const change = { kind: 'publish' as const, profile: rendered, topic: 'A', limit: 200 }
  const edit = { issuer, subject, requestId, expectedRevision: 0, change }
  const row = { edit, revision: 1, version: 1, digest: '1'.repeat(64), rendered }
  const book = { ...person, revision: 1, receipts: [row] }
  const calls: string[] = []
  const request: typeof fetch = async (url, init) => {
    calls.push(String(init?.method))
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'), subject)
    assert.equal(url, '/api/v1/companies/' + a + '/workspaces/' + person.workspaceId + '/agents/' + person.agentId +
      '/profile' + (init?.method === 'POST' ? '/preview' : ''))
    return Response.json(init?.method === 'GET' ? book : init?.method === 'POST' ? rendered : row)
  }
  assert.deepEqual(await profileChange(person, edit, false, signal, request), rendered)
  assert.deepEqual(await profileChange(person, edit, true, signal, request), rendered)
  const history = await profileHistory(person, signal, request)
  assert.deepEqual(profileReceipt(history, edit), row)
  const reordered = { limit: 200, topic: 'A', profile: Object.fromEntries(Object.entries(rendered).reverse()) as typeof rendered, kind: 'publish' as const }
  assert.deepEqual(profileReceipt(history, { ...edit, change: reordered }), row)
  assert.throws(() => profileReceipt(history, { ...edit, change: { ...change, profile: { ...rendered, position: 'other' } } }), /conflict/)
  assert.throws(() => profileReceipt(history, { ...edit, change: { ...change, topic: 'B' } }), /conflict/)
  await assert.rejects(profileChange({ ...person, subject: b }, edit, true, signal, request), /account_changed/)
  await assert.rejects(profileHistory({ ...person, issuer: 'other' }, signal, request), /unconfirmed/)
  await assert.rejects(profileHistory(person, signal, async () => Response.json({ ...book, agentId: 'another' })), /unconfirmed/)
  assert.deepEqual(calls, ['POST', 'PUT', 'GET', 'GET'])
})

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

const employee = { ...data, workspaceId: 'wsp_01j00000000000000000000000', agentId: 'agt_01j00000000000000000000001' }
const keyPath = '/api/v1/companies/' + a + '/workspaces/' + employee.workspaceId + '/agents/' + employee.agentId + '/key'
const access = [{ serviceId: b, endpointIds: [a] }]
const grant = { keyId: b, access, validUntil: 1999999999, maxCostMinor: 500 }
const update = { issuer, subject, requestId, expectedRevision: 0, change: { kind: 'assign', grant } }
const keyReceipt = { revision: 1, keyId: b, update }
const live = { ...employee, revision: 1, state: 'verified', removalConfirmed: false, receipt: keyReceipt }

test('only canonical employee, key and service references reach the company client', async () => {
  assert.deepEqual(parseAccess(b + ' ' + a + '\n' + a + ' ' + b + ' ' + requestId), [...access, { serviceId: a, endpointIds: [b, requestId] }])
  for (const value of ['', b, b + ' ' + a + ' ' + a, b + ' all', b + ' ' + a + '\n' + b + ' ' + requestId]) {
    assert.throws(() => parseAccess(value), /invalid_employee_key/)
  }
  for (const changed of [{ keyId: 'not-a-reference' }, { access: [] }, { maxCostMinor: -1 }, { validUntil: 0 }]) {
    assert.throws(() => keyRequest(employee, requestId, 0, { kind: 'assign', grant: { ...grant, ...changed } }), /invalid_employee_key/)
  }
  let outbound = 0
  await assert.rejects(employeeKey({ ...employee, agentId: '../other' }, signal, undefined,
    async () => { outbound++; return Response.json(live) }), /invalid_employee_key/)
  assert.equal(outbound, 0)
})

test('employee key updates retain the original non-secret request and recover by exact receipt', async () => {
  const input = keyRequest(employee, requestId, 0, update.change)
  const pending = pendingEmployeeKey(employee)
  for (const next of [{ subject: b }, { organizationId: b }, { workspaceId: employee.workspaceId.replace(/0$/, '1') },
    { agentId: employee.agentId.replace(/1$/, '2') }]) {
    assert.notEqual(pendingEmployeeKey({ ...employee, ...next }), pending)
  }
  let calls = 0
  await assert.rejects(changeKey(employee, input, signal, async (url, init) => {
    calls++
    assert.equal(url, keyPath)
    assert.equal(init.method, 'PUT')
    assert.deepEqual(JSON.parse(init.body), update)
    throw new TypeError('lost')
  }), /lost/)
  assert.equal(calls, 1)
  assert.deepEqual(await changeKey(employee, input, signal, async () => Response.json(keyReceipt)), keyReceipt)
  for (const changed of [{ revision: 5 }, { keyId: a }, { update: { ...update, requestId: a } }]) {
    await assert.rejects(changeKey(employee, input, signal, async () => Response.json({ ...keyReceipt, ...changed })), /unconfirmed/)
  }
})

test('Guild lookup, sync and action checks reject cross-tenant or stale evidence', async () => {
  for (const changed of [{ subject: b }, { organizationId: b }, { workspaceId: b }, { agentId: b }, { state: 'unknown' },
    { revision: 2 }, { receipt: null }, { state: 'revoked' }]) {
    await assert.rejects(employeeKey(employee, signal, undefined, async () => Response.json({ ...live, ...changed })), /unconfirmed/)
  }
  const check = { revision: 1, serviceId: b, endpointId: a, costMinor: 4 }
  for (const [input, suffix, method] of [[undefined, '', 'GET'], [{ revision: 1 }, '/guild', 'PUT'], [check, '/check', 'POST']]) {
    assert.deepEqual(await employeeKey(employee, signal, input, async (url, init) => {
      assert.equal(url, keyPath + suffix)
      assert.equal(init.method, method)
      if (input) assert.deepEqual(JSON.parse(init.body), { issuer, subject, ...input })
      return Response.json(live)
    }), live)
  }
  await assert.rejects(employeeKey(employee, signal, check, async () => Response.json({ ...live, state: 'unused' })), /unconfirmed/)
  const controller = new AbortController()
  await assert.rejects(employeeKey(employee, controller.signal, undefined, async () => {
    controller.abort()
    return Response.json(live)
  }), { name: 'AbortError' })
})

const launchInput = { issuer, subject, requestId, period: 202701, budgetRevision: 3, blueprintVersion: 2 }
const frozen = { organizationId: a, input: launchInput, workspaceName: 'Northwind', externalId: 'orbit-' + a + '-' + requestId,
  keyPrefix: 'ORBD695B67', workspaceId: null, sent: false, revision: 1, state: 'draft', firstTask: null,
  steps: [{ stage: 'frozen', state: 'draft', at: 1780000000 }], instances: [],
  plan: { namespace: 'fixed', resources: [{ key: 'review', label: 'Review', initial: 'waiting', transitions: ['run'] }],
    currency: 'USD', companyLimit: 9000, available: 7000 } }

test('launch preparation takes the published version and live budget, no creation with missing inputs', async () => {
  const input = await prepareLaunch(data, 202701, requestId, signal, async (path, init) => {
    assert.equal(init.method, 'GET')
    if (path.endsWith('/blueprint')) return Response.json({ published: 2 })
    assert(path.endsWith('/budget?period=202701'))
    return Response.json({ revision: 3 })
  })
  assert.deepEqual(input, launchInput)
  await assert.rejects(prepareLaunch(data, 202701, requestId, signal, async () => Response.json({ published: null, revision: 0 })), /missing_plan/)
  await assert.rejects(prepareLaunch(data, 202713, requestId, signal), /invalid_plan/)
})

test('launch reads the same fixed plan after a lost confirmation without sending another create', async () => {
  let writes = 0
  const path = '/api/v1/companies/' + a + '/launch'
  await assert.rejects(launch(data, signal, 'confirm', launchInput, async (url, init) => {
    assert.equal(url, path + '/confirm')
    assert.equal(init.method, 'PUT')
    assert.deepEqual(JSON.parse(init.body), launchInput)
    writes++
    throw new TypeError('lost')
  }), /lost/)
  const pending = { ...frozen, sent: true, state: 'pendingVerification', steps: [{ stage: 'workspaceIntent', state: 'pendingVerification', at: 1780000000 }] }
  assert.deepEqual(await launch(data, signal, 'read', undefined, async (url, init) => {
    assert.equal(url, path)
    assert.equal(init.method, 'GET')
    return Response.json(pending)
  }), pending)
  assert.equal(writes, 1)
  for (const change of [{ organizationId: b }, { input: { ...launchInput, period: 202702 } },
    { state: 'ready' }, { state: 'unsupported' }, { externalId: 'wrong' }]) {
    await assert.rejects(launch(data, signal, 'draft', launchInput, async () => Response.json({ ...frozen, ...change })), /launch_unconfirmed/)
  }
  await assert.rejects(launch({ ...data, subject: b }, signal, 'cancel', launchInput), /account_changed/)
})

test('team chart separates roster membership from intake eligibility and general collaboration', () => {
  const context = {issuer:'issuer',subject:'reader',organizationId:'org',version:7}
  const chart = {...context,active:{nodes:[{id:'unit',label:'Lab'}],edges:[
    {source:'check',target:'unit',kind:'approve'},{source:'plan',target:'unit',kind:'write'},
    {source:'other',target:'unit',kind:'support'}]}}
  const ticket = {departmentId:'dept',workspaceId:'workspace',chartVersion:7}
  const leader = {id:'agt_1',type:'agent'}
  const members = [{id:'agt_2',type:'agent'}]
  const record = {...context,...ticket,mappedVersion:7,node:'unit',state:'matched',ready:true,differences:[],
    name:'Lab',leader,members,routing:'open',mapping:{leaderRelation:'approve',memberRelation:'write',routing:'open',
      parties:[{node:'check',id:'agt_1'},{node:'plan',id:'agt_2'}]}}
  const read = (changes={}) => departmentRoster(chart as any,ticket,'unit',{...record,...changes} as any)
  const expected = new Map([['check','approve'],['plan','write']])
  assert.deepEqual(read(),expected)
  assert.deepEqual(read({members:[leader,...members]}),expected)
  assert.deepEqual(read({state:'diverged',ready:false,differences:['eligibility']}),expected)
  for (const patch of [{subject:'other'},{state:'pending'},{differences:['chart']},{members:[]},{members:[...members,...members]},
    {state:'diverged',ready:false,differences:['eligibility','revision']},{mappedVersion:6},{routing:'leader'}]) assert.equal(read(patch),null)
})

test('a department update fixes the publication, roster, actor and Guild revision', async () => {
  const workspace = employee.workspaceId
  const mapping = { leaderRelation: 'lead', memberRelation: 'staff', routing: 'open',
    parties: [{ node: 'lead-role', id: employee.agentId }] }
  const command = { requestId, expectedRevision: 1, version: 4, mapping }
  const result = { issuer, subject, organizationId: a, workspaceId: workspace,
    node: '甲/一组', revision: 2, version: 4, mappedVersion: 4, state: 'matched', requestId,
    mapping, departmentId: 'dep_01j00000000000000000000000', differences: [], members: [], ready: false, work: [] }
  const read = await department(data, workspace, result.node, signal, command, async (path, init) => {
    assert.equal(path, '/api/v1/companies/' + a + '/workspaces/' + workspace + '/departments/' + encodeURIComponent(result.node))
    assert.equal(init.method, 'PUT')
    assert.deepEqual(JSON.parse(init.body), { ...command, issuer, subject })
    return Response.json(result)
  })
  assert.deepEqual(read, result)
  for (const mismatch of [{ subject: b }, { organizationId: b }, { workspaceId: b }, { node: 'other' },
    { state: 'unknown' }, { requestId: b }, { revision: -1 }, { ready: true, differences: ['members'] }]) {
    await assert.rejects(department(data, workspace, result.node, signal, command, async () =>
      Response.json({ ...result, ...mismatch })), /department_unconfirmed/)
  }
  await assert.rejects(department(data, workspace, '..', signal), /invalid_department/)
  const pair = { source: 'lead-role', target: result.node, kind: 'lead' }
  const edges = [pair, { ...pair, source: 'unrelated', kind: 'help' }, { ...pair, target: 'other' }]
  assert.deepEqual(assignments(edges, result.node, 'lead', 'staff'), ['lead-role'])
})

test('staff decisions use a fixed workspace, request, revision and exact scope', async () => {
  const ws = employee.workspaceId
  const cmd = { requestId, expectedRevision: 0, change: { kind: 'resize', position: 'review', seats: 2 } } as const
  const snapshot = { issuer, subject, organizationId: a, workspaceId: ws, revision: 1, appointments: [],
    positions: [], trials: [], duty: { zone: null, cases: [], slots: [], suspended: [], departed: [] },
    history: [{ input: {...cmd, issuer, subject}, receipt: { requestId, revision: 1 } }] }
  const root = '/api/v1/companies/' + a + '/workspaces/' + ws + '/staffing'
  let writes = 0
  const result = await staffing(data, ws, signal, cmd, async (url, init) => {
    assert.equal(url, root)
    if (init.method === 'PUT') {
      assert.deepEqual(JSON.parse(init.body), { ...cmd, issuer, subject })
      writes++
      return Response.json(snapshot.history[0].receipt)
    }
    return Response.json(snapshot)
  })
  assert.equal(writes, 1)
  assert.deepEqual(result, snapshot)
  for (const bad of [{ workspaceId: b }, { organizationId: b }, { subject: b }, { duty: null }, { positions: [{job:{}}] }, { history: [] }]) {
    await assert.rejects(staffing(data, ws, signal, cmd, async (_, init) =>
      Response.json(init.method === 'PUT' ? snapshot.history[0].receipt : { ...snapshot, ...bad })), /staffing_unconfirmed/)
  }
  const select = { position: 'role+one', scope: 'edit&read' }
  const route = { ...snapshot, ...select, handler: null, agents: [employee.agentId], state: 'ready' }
  await staffingRoute(data, ws, signal, select, async url => {
    assert.equal(url, root + '/route?position=role%2Bone&scope=edit%26read')
    return Response.json(route)
  })
  await assert.rejects(staffingRoute(data, ws, signal, select, async () => Response.json({ ...route, scope: 'other' })), /staffing_unconfirmed/)
  const waiting = { ...route, agents: [], state: 'waiting' }
  await assert.rejects(staffingRoute(data, ws, signal, select, async () => Response.json(waiting)), /staffing_unconfirmed/)
  await staffingRoute(data, ws, signal, select, async () => Response.json({ ...waiting, handler: 'organizationAdmin' }))
  const questions = new FormData()
  questions.append('prompt','Find the source')
  questions.append('expected','A')
  questions.append('prompt','Which revision?')
  assert.throws(() => readChecks(questions), /invalid_staffing/)
  questions.append('expected',' v2 ')
  assert.deepEqual(readChecks(questions), [{prompt:'Find the source',expected:'A'}, {prompt:'Which revision?',expected:'v2'}])
  assert.equal(trialSamples([{left:19,right:23}]),false)
  assert.deepEqual(parsePairs('review@1'), [['review', '1']])
  assert.throws(() => parsePairs('review@'))
})

test('handover checks never accept a different case, stale roster or missing external results', async () => {
  const ask = 'ask_01j00000000000000000000001'
  const schedule = { id: 'trg_01j00000000000000000000001', revision: 4, role: 'reviewer' }
  const exit = { id: requestId, agentId: employee.agentId, appointment: null }
  const transfer = { ...exit, appointment: b }
  const v = { issuer, subject, organizationId: a, workspaceId: employee.workspaceId, revision: 6,
    scheduleSlots: [requestId], guildSchedules: [schedule],
    case: requestId, agentId: employee.agentId, state: 'pending', unresolved: ['openAsks', 'schedule', 'externalVerification'], openAsks: [ask],
    guildRevision: 4, activeRuns: 1, guildDisabled: false, guildKeys: 1, localKeyClosed: false, openWork: [], runs: [], waiting: 8 }
  const view = await handover(data, employee.workspaceId, exit, 6, signal, async (url, init) => {
    assert.equal(init.method, 'GET')
    assert.equal(url, '/api/v1/companies/' + a + '/workspaces/' + employee.workspaceId + '/staffing/handover?case=' + requestId)
    return Response.json(v)
  })
  assert.deepEqual(view, v)
  const read = (row, body) => handover(data, employee.workspaceId, row, 6, signal, async () => Response.json(body))
  const missing = { ...v, guildSchedules: null, unresolved: ['openAsks', 'externalVerification', 'scheduleUnknown'] }
  const partial = await read(exit, missing)
  assert.deepEqual(partial, missing)
  const skipped = { ...v, guildSchedules: null, unresolved: ['externalVerification'] }
  const term = await read(transfer, skipped)
  const empty = await read(exit, { ...v, guildSchedules: [], unresolved: ['openAsks', 'externalVerification'] })
  for (const t of [zhCompanies, enCompanies]) {
    assert.ok(t.duty_scheduleUnknown)
    assert.equal(scheduleSummary(partial, t), t.duty_scheduleUnknown)
    assert.equal(scheduleSummary(term, t), null)
    assert.equal(scheduleSummary(empty, t), t.dutyScheduleTargets + ' · 0')
    assert.equal(scheduleSummary(view, t), t.dutyScheduleTargets + ' · 1')
  }
  await assert.rejects(read(transfer, v), /staffing_unconfirmed/)
  await assert.rejects(read(transfer, missing), /staffing_unconfirmed/)
  await assert.rejects(read(exit, skipped), /staffing_unconfirmed/)
  for (const mismatch of [{ case: b }, { agentId: b }, { revision: 7 }, { workspaceId: b }, { organizationId: b },
    { guildSchedules: [] }, { unresolved: ['scheduleUnknown'] }, { unresolved: ['externalVerification'] },
    { guildSchedules: null }, { guildSchedules: undefined }, { guildSchedules: [null] },
    { guildSchedules: [{ ...schedule, id: ask }] }, { guildSchedules: [{ ...schedule, role: 'leader' }] },
    { guildSchedules: [{ ...schedule, revision: 0 }] }, { guildSchedules: [schedule, schedule] },
    { scheduleSlots: [ask] }, { scheduleSlots: undefined },
    { openAsks: undefined }, { openAsks: null }, { openAsks: [ask, ask] }, { openAsks: ['missing'] },
    { openAsks: [null] }, { runs: [ask] }, { openWork: [{}] },
    { subject: b }, { state: 'cleared' }, { guildRevision: 0 }, { activeRuns: -1 }, { unresolved: null }]) {
    await assert.rejects(read(exit, { ...v, ...mismatch }), /staffing_unconfirmed/)
  }
  assert.deepEqual(inventory('asset one\nwork ID 2'), [{ category: 'asset', reference: 'one' }, { category: 'work', reference: 'ID 2' }])
  assert.throws(() => inventory('asset'))
  assert.throws(() => inventory('unknown name'))
})

test('trial answers stay ordered and cannot carry self-awarded scores or old arithmetic exercises',()=>{
  const row = {prompt:'Read',expected:'A'}
  assert.ok(trialSamples([row,row]))
  for (const input of [[],[null],[{...row,score:100}],[{left:1,right:2}],[{...row,expected:''}],Array(33).fill(row)])
    assert.equal(trialSamples(input),false)
  const form = new FormData()
  form.append('prompt','First')
  form.append('prompt','Again')
  form.append('expected','Same')
  form.append('expected','Same')
  assert.deepEqual(readChecks(form).map(x=>x.expected),['Same','Same'])
  form.append('expected','Extra')
  assert.throws(()=>readChecks(form),/invalid_staffing/)
})

test('only a scoped and independently approved submission history can be displayed', async () => {
  const ticket = { workspaceId: 'workspace', key: 'flow-abc-1', chartVersion: 3, ticket: 'ticket', approval: 'review2',
    resultDigest: 'digest', status: 'completed', runs: ['a','b'], movements: [], departmentId: 'shared', revision: 8, receipt: null }
  const item = { run: 'a', holder: 'worker', reviewer: 'contact', fence: 1, review: 'review1', verdict: 'request_changes', summary: 'Draft' }
  const submissions = [item, { ...item, run: 'b', review: 'review2', verdict: 'approve', fence: 2, summary: 'Final' }]
  const report = { ...data, ...ticket, submissions, runsOfUnknownCost: 3 }
  const read = (changes = {}) => readDelivery(data, ticket, signal, async (url, init) => {
    assert.equal(url, '/api/v1/companies/' + a + '/dispatches/flow-abc-1/delivery')
    assert.equal(init?.method, 'GET')
    assert.equal(init?.cache, 'no-store')
    return Response.json({ ...report, ...changes })
  })
  assert.deepEqual(await read(), report)
  for (const changes of [{ organizationId: b }, { subject: b }, { key: 'other' }, { workspaceId: 'another' },
    { resultDigest: '' }, { approval: 'review1' }, { submissions: [] }, { submissions: submissions.toReversed() },
    { submissions: [{ ...item, reviewer: 'worker' }, submissions[1]] }]) {
    await assert.rejects(read(changes), /dispatch_unconfirmed/)
  }
})

test('memory sends no search text in URLs and rejects stale or mismatched employee contexts', async () => {
  const access = { appointment: requestId, profileVersion: 1, project: null, customer: null }
  const target = { ...employee, access }
  const root = '/api/v1/companies/' + a + '/workspaces/' + employee.workspaceId + '/agents/' + employee.agentId + '/memory'
  const result = { ...target, revision: 3, validUntil: 253402300799, facts: [], excluded: 0, audit: [], privateSession: 'unavailable' }
  assert.equal(await readMemoryRevision(target, signal, async (url, init) => {
    assert.equal(url, root)
    assert.equal(init.method, 'GET')
    return Response.json(result)
  }), 3)
  assert.deepEqual(await getMemory(target, signal, 'receipt', null, async (url, init) => {
    assert.equal(url, root + '/context')
    assert.equal(init.method, 'POST')
    assert.equal(init.cache, 'no-store')
    assert.deepEqual(JSON.parse(init.body), { subject, issuer, access, term: 'receipt', package: null })
    return Response.json(result)
  }), result)
  for (const mismatch of [{ subject: b }, { workspaceId: b }, { agentId: b }, { issuer: 'other' }, { organizationId: b },
    { validUntil: 0 }, { privateSession: 'ok' }, { access: { ...access, project: b } }, { access: { ...access, customer: b } },
    { access: { ...access, appointment: b } }, { access: { ...access, profileVersion: 2 } }, { facts: [{ id: b }] }]) {
    await assert.rejects(getMemory(target, signal, '', null, async () => Response.json({ ...result, ...mismatch })), /memory_unconfirmed/)
  }
  await assert.rejects(getMemory({ ...target, access: { ...access, customer: b } }, signal, '', null), /invalid_memory/)
  await assert.rejects(getMemory(target, signal, 'text', b), /invalid_memory/)
  const aborted = new AbortController()
  await assert.rejects(getMemory(target, aborted.signal, '', null, async () => {
    aborted.abort()
    return Response.json(result)
  }), { name: 'AbortError' })
})

test('memory export recovers only an exact receipt and surfaces concurrent revisions', async () => {
  const access = { appointment: b, profileVersion: 1, project: null, customer: null }
  const target = { ...employee, access }
  const input = { expectedRevision: 3, requestId, change: { kind: 'export' } }
  const receipt = { requestId, subject, at: 1800000000, revision: 4, operation: 'export', profileVersion: 1, fact: null }
  const saved = await updateMemory(target, signal, input, async (_, init) => {
    assert.equal(init.method, 'PUT')
    assert.deepEqual(JSON.parse(init.body), { issuer, subject, access, ...input })
    return Response.json(receipt)
  })
  assert.deepEqual(saved, receipt)
  for (const mismatch of [{ revision: 5 }, { requestId: b }, { subject: b }, { operation: 'grant' }, { profileVersion: 2 }]) {
    await assert.rejects(updateMemory(target, signal, input, async () => Response.json({ ...receipt, ...mismatch })), /memory_unconfirmed/)
  }
  await assert.rejects(updateMemory(target, signal, input, async () =>
    Response.json({ error: 'memory_conflict' }, { status: 409 })), /memory_conflict/)
})

test('an old channel receipt is never accepted as independently verified work', async () => {
  const row = {workspaceId:employee.workspaceId,key:'flow-1',chartVersion:1,run:'flow',observedAt:1,
    ticket:'ticket',approval:'review',resultDigest:'digest',status:'completed',runs:['a'],movements:[],
    departmentId:'team',revision:1,receipt:null}
  const old = {...data,...row,externalConfirmed:true,simulatedCount:1,receipt:{revision:1,version:1,instance:'old'}}
  await assert.rejects(readDelivery(data,row,signal,async (path,init)=>{
    assert.equal(init?.method,'GET')
    assert.equal(path,'/api/v1/companies/'+a+'/dispatches/flow-1/delivery')
    return Response.json(old)
  }),/dispatch_unconfirmed/)
})

test('unreported usage and observed zero are distinct in each locale',()=>{
  for(const t of [zhCompanies,enCompanies]) {
    assert.ok(t.dispatchUnknownCost && t.dispatchUnconfirmedTokens)
    for (const spendMicros of [null, -1, 1.5, Number.MAX_SAFE_INTEGER+1])
      assert.equal(submissionCost({spendSource:'holder',spendMicros},t),t.dispatchUnknownCost)
    assert.equal(submissionCost({spendSource:'unknown',spendMicros:0},t),t.dispatchUnknownCost)
    assert.equal(submissionCost({spendSource:'reporter',spendMicros:0},t),'reporter · 0')
    assert.equal(submissionTokens({inputTokens:0,outputTokens:0},t),t.dispatchUnconfirmedTokens+' · 0 / 0')
    assert.equal(submissionTokens({inputTokens:10,outputTokens:null},t),'10 / —')
  }
})

test('backend registration stays scoped and an unconfirmed move does not render as success', async () => {
  const runtimeId='rtm_01j00000000000000000000002'
  const runId='run_01j00000000000000000000003'
  const witnessId='agt_01j00000000000000000000004'
  const request = { expectedRevision:0, requestId, change:{kind:'register',protocol:'guildNative',runId,runtimeId,witnessId,profileVersion:1,required:[]} }
  const command = { ...request, issuer, subject }
  const source = { agentId:employee.agentId,runtimeId:'rtm_01j00000000000000000000001',externalId:'lasting',revision:1,access:'owner' }
  const registration = { command, source, state:'ready',work:[],scopes:['work_perform','agents_manage'],blockers:[],
    capabilities:Object.fromEntries(capabilities.map(k=>[k,'unknown'])), evidenceWorkId:'wrk_01j00000000000000000000000' }
  const unavailable = Object.fromEntries(['managed','self','nyxBot','cma','heca'].map(k =>
    [k, { blocker:'protocol', requirements:[], contractRevision:null }]))
  const result = { ...employee,revision:1,registration,checks:[],moves:[],registrations:[command],pending:null, unavailable }
  const current=await employeeBackend(employee,signal,request,async(url,init)=>{
    assert.equal(url,'/api/v1/companies/'+a+'/workspaces/'+employee.workspaceId+'/agents/'+employee.agentId+'/backend')
    assert.deepEqual(JSON.parse(init.body),command)
    return Response.json(result)
  })
  assert.deepEqual(current,result)
  const move={requestId:b,expectedRevision:1,change:{kind:'move',registration:requestId,sourceRevision:1}}
  await assert.rejects(employeeBackend(employee,signal,move,async()=>Response.json(result)),/backend_unconfirmed/)
  const pending={...result,revision:2,pending:{...move,issuer,subject}}
  assert.deepEqual(await employeeBackend(employee,signal,move,async()=>Response.json(pending)),pending)
  const change={kind:'verifyWork',movement:b,workId:'wrk_01j00000000000000000000025'}
  const query={requestId:a,expectedRevision:3,change}
  const moved={command:pending.pending,before:registration,after:{...source,revision:2,runtimeId},work:[],observedAt:1800000000}
  const check={command:{...query,subject,issuer},moveSequence:'0000000000000000018',claimSequence:'0000000000000000019',
    submissionSequence:'0000000000000000020',agentRevision:2,workRevision:3,status:'completed',runId,fence:2,
    progress:null,checkedFields:1,inputTokens:10,outputTokens:2,spendSource:'unknown',spendMicros:null,observedAt:1800000001}
  const arrival={...check,fence:1}
  const ticket={id:change.workId,revision:3,status:'completed',fence:1,history:[arrival.claimSequence,arrival.submissionSequence],arrival}
  const observedMove={...moved,work:[ticket]}
  const seen={...result,registration:null,revision:4,moves:[observedMove],checks:[check]}
  await assert.rejects(employeeBackend(employee,signal,query,async()=>Response.json({...seen,moves:[{...observedMove,work:[{...ticket,fence:2}]}]})),/backend_unconfirmed/)
  assert.deepEqual(await employeeBackend(employee,signal,query,async(_,init)=>{
    assert.equal(init.method,'PUT')
    assert.deepEqual(JSON.parse(init.body),check.command)
    return Response.json(seen)
  }),seen)
  const waiting={...check,status:'waiting',submissionSequence:null,checkedFields:null,interruptionSequence:'0000000000000000020'}
  const returned={...check,status:'queued',interruptionSequence:'0000000000000000021'}
  for(const observation of [waiting,returned]){
    const paused={...seen,moves:[moved],checks:[observation]}
    assert.deepEqual(await employeeBackend(employee,signal,query,async()=>Response.json(paused)),paused)
    const arrival={...observation,fence:1}
    await assert.rejects(employeeBackend(employee,signal,query,async()=>Response.json({...seen,
      moves:[{...observedMove,work:[{...ticket,status:observation.status,arrival}]}]})),/backend_unconfirmed/)
  }
  for(const observation of [
    {...waiting,interruptionSequence:check.claimSequence},{...waiting,submissionSequence:check.submissionSequence},
    {...returned,interruptionSequence:check.submissionSequence},{...returned,submissionSequence:null},
    {...returned,interruptionSequence:undefined},{...check,interruptionSequence:returned.interruptionSequence},
  ]){
    await assert.rejects(employeeBackend(employee,signal,query,async()=>Response.json({...seen,checks:[observation]})),/backend_unconfirmed/)
  }
  for(const patch of [{claimSequence:check.moveSequence},{submissionSequence:null},{fence:0},{progress:105},
    {command:{...check.command,change:{...change,movement:requestId}}},{status:'working'},{spendMicros:0}]){
    await assert.rejects(employeeBackend(employee,signal,query,async()=>Response.json({...seen,checks:[{...check,...patch}]})),/backend_unconfirmed/)
  }
  await assert.rejects(employeeBackend(employee,signal,{...query,change:{...change,workId:'wrk_01j00000000000000000000026'}},async()=>Response.json(seen)),/backend_unconfirmed/)
  for(const mismatch of [{agentId:a},{subject:b},{organizationId:b},{workspaceId:b},{registration:{...registration,capabilities:{}}},
    {unavailable:{}},{unavailable:{...unavailable,cma:{blocker:'workspaceShare',requirements:[],contractRevision:'resp_session'}}},
    {registration:{...registration,command:{...command,change:{...command.change,protocol:'nyxBot'}}}}]){
    await assert.rejects(employeeBackend(employee,signal,undefined,async()=>Response.json({...result,...mismatch})),/backend_unconfirmed/)
  }
})

test('offline Ornn comparison binds bytes, exact pins and unresolved permissions to one employee', async () => {
  const pin = { guid:b, name:'check-sum', version:'1.0', isDeprecated:false, dependsOn:[],
    skillHash:'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad',
    integrity:'sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=' }
  const services = [{ serviceId:a, endpointId:b }]
  const manifest = readManifest(JSON.stringify({ items:[], packages:[pin], requiredServices:services }))
  const files = [new File(['abc'], 'other-name.zip')]
  const blockers = ['catalog','license','withdrawal','compatibility','permission','trial']
  for (const bad of [{version:'@latest'}, {version:'01.1'}, {packageBase64:'leak'}, {skillHash:'abc'}]) {
    assert.throws(() => readManifest(JSON.stringify({ ...manifest, packages:[{...pin,...bad}] })), /invalid_skill_check/)
  }
  await assert.rejects(checkSkill(employee,1,manifest,[],signal), /invalid_skill_check/)
  await assert.rejects(checkSkill(employee,1,manifest,[{size:2**21}],signal), /skill_too_large/)
  const mock = (changes = {}) => async (url, init) => {
    assert.equal(url, '/api/v1/companies/'+a+'/workspaces/'+employee.workspaceId+'/agents/'+employee.agentId+'/skills/check')
    assert.equal(init.method,'POST')
    const body = JSON.parse(init.body)
    assert.deepEqual(body,{...manifest,issuer,subject,profileVersion:1,requestId:body.requestId,packages:[{...pin,packageBase64:'YWJj'}]})
    return Response.json({...employee,requestId:body.requestId,profileVersion:1,packages:[pin],requiredServices:services,activated:false,blockers,...changes})
  }
  const result = await checkSkill(employee,1,manifest,files,signal,mock())
  assert.equal(result.activated,false)
  for (const change of [{requestId:'?'},{organizationId:b},{agentId:b},{profileVersion:2},{packages:[{...pin,version:'1.1'}]},
    {activated:true},{blockers:[]},{requiredServices:[]}]) {
    await assert.rejects(checkSkill(employee,1,manifest,files,signal,mock(change)),/skill_unconfirmed/)
  }
  await assert.rejects(checkSkill(employee,1,manifest,files,signal,async () =>
    Response.json({error:'skill_integrity'},{status:422})),/skill_integrity/)
})

test('retrying the original staffing command after response loss retains every identity and scope',async()=>{
  const { workspaceId } = employee
  const cmd={requestId,expectedRevision:6,change:{kind:'trial',position:'role',agentId:employee.agentId,
    validUntil:1999999999,evidence:'result',answers:['001','002','0']}} as const
  const input={...cmd,issuer,subject}
  const receipt={requestId,revision:7,at:1798761600}
  const observed={...data,workspaceId,revision:7,history:[{input,receipt}],
    duty:{cases:[],slots:[],suspended:[],departed:[]},appointments:[],positions:[],trials:[]}
  const sent:string[]=[]
  const request:typeof fetch=async(path,init)=>{
    assert.equal(path,'/api/v1/companies/'+a+'/workspaces/'+workspaceId+'/staffing')
    if(init?.method==='GET') return Response.json(observed)
    sent.push(String(init?.body))
    assert.deepEqual(JSON.parse(sent.at(-1)!),input)
    if(sent.length===1) throw Error('lost')
    return Response.json(receipt)
  }
  await assert.rejects(staffing(data,workspaceId,signal,cmd,request),/lost/)
  assert.deepEqual(await staffing(data,workspaceId,signal,cmd,request),observed)
  assert.deepEqual(sent,[sent[0],sent[0]])
  for(const change of [{...cmd.change,answers:['002','001','0']},{...cmd.change,evidence:'elsewhere'},
    {...cmd.change,agentId:b},{...cmd.change,score:1}]) {
    const stale={...observed,history:[{input:{...input,change},receipt}]}
    await assert.rejects(staffing(data,workspaceId,signal,cmd,async(_,init)=>
      Response.json(init?.method==='PUT'?receipt:stale)),/staffing_unconfirmed/)
  }
})

test('organization map preserves identity, multiple parents, cycles and isolated employees', () => {
  const structure = { nodes: ['studio','one','two','shared','idle','x','y'].map(id => ({id})),
    edges: [['studio','one'],['studio','two'],['one','shared'],['two','shared'],['x','y'],['y','x']]
      .map(([source,target]) => ({source,target})) }
  const levels = chartLevels(structure)
  assert.deepEqual(levels, [['studio','idle'],['one','two'],['shared'],['x'],['y']])
  assert.equal(new Set(levels.flat()).size, structure.nodes.length)
  assert.deepEqual(chartLevels({nodes:[],edges:[]}), [])
})

test('staffing confirms the exact decision and receipt even after other decisions arrive', async () => {
  const { workspaceId } = employee
  const cmd = { requestId, expectedRevision: 5, change: { kind: 'resize', position: 'review', seats: 2 } } as const
  const input = { ...cmd, issuer, subject }
  const receipt = { requestId, revision: 6, at: 1798761600, score: null, guildRevision: null }
  const record = { input, receipt }
  const snapshot = { issuer, subject, organizationId: a, workspaceId, revision: 7,
    positions: [], trials: [], appointments: [], history: [record],
    duty: { zone: null, slots: [], cases: [], suspended: [], departed: [] } }
  const read = (body: object) => staffing(data, workspaceId, signal, cmd, async (_, init) =>
    Response.json(init?.method === 'PUT' ? receipt : body))
  assert.deepEqual(await read(snapshot), snapshot)
  await assert.rejects(read({ ...snapshot, revision: 5 }), /staffing_unconfirmed/)
  for (const history of [[{ receipt }], [record, record], [{ ...record, input: { ...input, subject: b } }],
    [{ ...record, input: { ...input, change: { ...cmd.change, seats: 3 } } }],
    [{ ...record, receipt: { ...receipt, score: 1 } }]]) {
    await assert.rejects(read({ ...snapshot, history }), /staffing_unconfirmed/)
  }
})

test('only exact question and expected answer pairs enable a new trial', async () => {
  const { trialSamples } = await import('./staffing.ts')
  const check = { prompt: 'Inspect', expected: 'Hold' }
  assert.equal(trialSamples([check]), true)
  assert.equal(trialSamples([{ ...check, old: true }]), false)
})

test('delivery separates every submitter from all reviewers and pins each revision to its claim', async () => {
  const row = { workspaceId: employee.workspaceId, key: 'flow-abc-1', chartVersion: 3, run: 'flow', observedAt: 70,
    ticket: 'ticket', approval: 'review2', resultDigest: 'digest', status: 'completed', runs: ['a','abandoned','b'],
    movements: [], departmentId: 'shared', revision: 8, receipt: null }
  const first = { run: 'a', holder: 'first', reviewer: 'contact', fence: 1, review: 'review1',
    verdict: 'request_changes', summary: 'Draft', feedback: 'Clarify' }
  const last = { ...first, run: 'b', holder: 'last', review: 'review2', verdict: 'approve', fence: 3, summary: 'Final' }
  const read = (submissions: object[]) => readDelivery(data, row, signal, async () =>
    Response.json({ ...data, ...row, submissions, runsOfUnknownCost: 3 }))
  assert.deepEqual((await read([first, last])).submissions, [first, last])
  for (const bad of [[first, { ...last, reviewer: first.holder }], [{ ...first, reviewer: last.holder }, last],
    [{ ...first, review: last.review }, last], [{ ...first, run: 'abandoned' }, last],
    [first, { ...last, fence: 2 }], [first, { ...last, run: 'a' }]]) {
    await assert.rejects(read(bad), /dispatch_unconfirmed/)
  }
})

import { appointmentRef, mandates, mandateHistory, mandateRef, writeMandate, recoverMandate, representation, mandateTargets, mandateWorkspaces } from './mandates.ts'
import type { Mandate, Edit } from './mandates.ts'

const managerCompany = { issuer, subject, organizationId: a }
const otherActor = 'a6666666-a666-4666-8666-666666666666'
const mandate: Mandate = {
  mandateId: requestId, revision: 1, revoked: false,
  grant: {
    workflow: 'route', step:'review', version: 10, action: 'draft', from: 100,
    workspaceId: 'wsp_01j00000000000000000000001',
    delegate: { organizationId:b, subject:otherActor, appointmentId:requestId, agentId:'agt_01j00000000000000000000002',
      workspaceId: 'wsp_01j00000000000000000000000', scope:'routing' },
  },
  limit: { role:true, goal:false, acceptance:false, until:200 },
}
const grantOp: Edit = {
  requestId, mandateId:requestId, expectedRevision:0,
  change:{ kind:'grant',grant:mandate.grant,limit:mandate.limit },
}
const originalReceipt = {
  ...managerCompany, change:grantOp.change, requestId, mandateId:requestId, recordedAt:100, revision:1, channel:'browser',
}
const grantJournal = { mandateId:requestId, revision:1, history:[originalReceipt] }
const mandateUrl = '/api/v1/companies/' + a + '/mandates/' + requestId

test('a copied appointment has no authority to select a reader or expand scope', () => {
  const {subject:reader,...fields} = mandate.grant.delegate
  assert.deepEqual(appointmentRef(JSON.stringify(fields)),fields)
  for (const bad of [{subject:reader},{action:'publish'},{scope:''},{agentId:otherActor},{organizationId:'unknown'}]) {
    assert.equal(appointmentRef(JSON.stringify({...fields,...bad})),undefined)
  }
  assert.equal(appointmentRef('bad input'),undefined)
})

test('a lost mandate reply is read back without issuing a second grant', async () => {
  const calls:string[]=[]
  const request:typeof fetch=async (url,init) => {
    assert.equal(url,mandateUrl)
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),subject)
    calls.push(init!.method!)
    if (init?.method==='PUT') {
      const body=JSON.parse(String(init.body))
      assert.deepEqual(body,{issuer,subject,change:grantOp.change,expectedRevision:0,requestId})
      throw new TypeError('lost reply')
    }
    return Response.json(grantJournal)
  }
  await assert.rejects(writeMandate(managerCompany,grantOp,signal,request), /lost reply/)
  assert.deepEqual((await recoverMandate(managerCompany,grantOp,signal,request)).receipt,originalReceipt)
  assert.deepEqual(calls,['PUT','GET'])
  await assert.rejects(recoverMandate(managerCompany,{...grantOp,change:{kind:'revoke'}},signal,request))
  await assert.rejects(recoverMandate({...managerCompany,subject:otherActor},grantOp,signal,
    async()=>Response.json(grantJournal)))
  await assert.rejects(writeMandate(managerCompany,grantOp,signal,
    async(_,init)=>Response.json(init?.method==='PUT'?originalReceipt:
      {...grantJournal,history:[{...originalReceipt, recordedAt:101}]})))
})

test('a stored mandate reference can only look up an existing request, even with a substituted command', async () => {
  const locator = mandateRef({...grantOp, change:{kind:'revoke'}})
  assert.ok(locator)
  assert.deepEqual(locator, {mandateId:requestId, requestId, expectedRevision:0})
  assert.equal(mandateRef({...locator,requestId:'../invalid'}), undefined)
  assert.equal(mandateRef({...locator,expectedRevision:1}), undefined)
  const result = await recoverMandate(managerCompany,locator,signal,async (url,init) => {
    assert.equal(url,mandateUrl)
    assert.equal(init?.method,'GET')
    return Response.json(grantJournal)
  })
  assert.deepEqual(result.receipt,originalReceipt)
})

test('mandate pages and history bind the target, row, and unique request sequence', async () => {
  const page={...managerCompany, items:[mandate], at:110,next:requestId}
  assert.deepEqual(await mandates(managerCompany,signal,undefined,async()=>Response.json(page)),page)
  for(const invalid of [{...page,subject:b},{...page,organizationId:b},{...page,next:b},{...page,items:[mandate,mandate]}]){
    await assert.rejects(mandates(managerCompany,signal,undefined,async()=>Response.json(invalid)))
  }
  for (const invalid of [{...grantJournal,revision:2},{...grantJournal,mandateId:b},
    {...grantJournal,history:[{...originalReceipt,channel:'unverified'}]},
    {...grantJournal,history:[{...originalReceipt,organizationId:b}]},
    {...grantJournal,revision:2,history:[originalReceipt,{...originalReceipt,revision:2,requestId:b,
      change:{kind:'narrow',limit:{...mandate.limit,acceptance:true}}}]},
    {...grantJournal,revision:2,history:[originalReceipt,{...originalReceipt,revision:2,change:{kind:'revoke'}}]}]) {
    await assert.rejects(mandateHistory(managerCompany,requestId,signal,async()=>Response.json(invalid)))
  }
})

test('the representative sees only a matching recipient and an unexpired mandate at the server read time', async()=>{
  const reader={issuer,subject:otherActor,organizationId:b}
  const view={...reader,target:a,at:100,mandate}
  const receive=(response:object)=>representation(reader,a,requestId,signal,async(url,init)=>{
    assert.equal(url,'/api/v1/companies/'+b+'/representations/'+a+'/'+requestId)
    assert.equal(init?.method,'GET')
    return Response.json(response)
  })
  assert.deepEqual(await receive(view),view)
  for (const invalid of [{...view,at:99},{...view,at:200},{...view,target:b},{...view,organizationId:a},
    {...view,mandate:{...mandate,revoked:true}},{...view,mandate:{...mandate,mandateId:a}},
    {...view,mandate:{...mandate,grant:{...mandate.grant,delegate:{...mandate.grant.delegate,subject}}}}]){
    await assert.rejects(receive(invalid))
  }
})

test('the grant chooser never falls back to a superseded staff step', () => {
  const flow=(key:string,revision:number,kind:'guild'|'exit')=>({
    author:subject,published:false,base:null,revision, graph:{key,entry:'start',fields:[],triggers:[],
      limits:{starts:1,depth:1,budgetMinor:0},nodes:[{key:'start',costMinor:0,action:{kind,role:'abc'}}]},
  })
  const versions=[flow('second',8,'guild'),flow('first',7,'exit'),flow('first',2,'guild')]
  assert.deepEqual(mandateTargets({published:null,versions:[],workflows:{versions,runs:[],schedules:[],effects:[]}},
    [{id:'abc',label:'Contract review'}]),
    [{workflow:'second',label:'second',version:8,step:'start',multiStep:false,published:false,role:'abc',department:'Contract review'}])
})

test('a release scope is required only for a publish mandate and cannot authorize execution', async () => {
  const reader = {issuer,subject:otherActor,organizationId:b}
  const draft = {...reader,target:a,at:100,mandate}
  const release = {...draft,mandate:{...mandate,grant:{...mandate.grant,action:'publish'}}}
  const check = (body:object)=>representation(reader,a,requestId,signal,async()=>Response.json(body))
  for (const publicationScope of ['withinScope','blocked']) {
    const response = {...release,publicationScope}
    assert.deepEqual(await check(response),response)
    await assert.rejects(check({...draft,publicationScope}))
  }
  for (const invalid of [release,{...release,publicationScope:'approved'},{...release,publicationScope:true}]) {
    await assert.rejects(check(invalid))
  }
})

test('workspace hints keep all distinct choices on this chart and drop other tenants, actors and versions', () => {
  const chart = {...managerCompany, version:9}
  const first = mandate.grant.workspaceId
  const second = mandate.grant.delegate.workspaceId
  const ticket = {workspaceId:first,chartVersion:9}
  const queue = {...managerCompany,tickets:[ticket,ticket,{workspaceId:second,chartVersion:8}]}
  assert.deepEqual(mandateWorkspaces(managerCompany,chart,queue),[first])
  queue.tickets.push({...ticket,workspaceId:second})
  assert.deepEqual(mandateWorkspaces(managerCompany,chart,queue),[first,second])
  assert.deepEqual(mandateWorkspaces(managerCompany,chart,{...queue,organizationId:b}),[])
  assert.deepEqual(mandateWorkspaces(managerCompany,{...chart,subject:otherActor},queue),[])
  assert.deepEqual(mandateWorkspaces(managerCompany,{...chart,version:null},queue),[])
})
