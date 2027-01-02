import assert from 'node:assert/strict'
import { EventEmitter, once } from 'node:events'
import { createServer, get } from 'node:http'
import test from 'node:test'
import { apiProxy, deliveryReads, teamDirectory } from './vite.config.ts'
import { serviceSummary, staffGroups, staffAt, staffIdentity, directoryFor } from './src/team.ts'
import { approvedWork, citesInput, deliveryViews, studioRequest, studioViews, studioRecords, viewPresentation } from './src/blueprint/client.ts'
import { department, departmentRoster, mappedRoster, rosterTarget } from './src/departments.ts'

test('display names are scoped to a publication and never change the operation',()=>{
  const object:any = {key:'item',fields:[{key:'size',fieldType:{kind:'choice',options:['m']}}],
    states:[{key:'new'}],transitions:[{key:'check'}]}
  const spec:any = {key:'items',object:'item',columns:['size']}
  const layout = 'root = Card([Badge("size")])'
  const parse = (captions:unknown)=>viewPresentation({...spec,openUi:JSON.stringify({layout,captions})},object,[])
  const result = parse({states:{new:'Received'},transitions:{check:'Inspect'},options:{size:{m:'Medium'}}})
  assert.equal(result.openUi,layout)
  assert.equal(result.captions?.transitions.get('check'),'Inspect')
  assert.equal(result.captions?.options.get('size')?.get('m'),'Medium')
  for(const invalid of [{states:{other:'Unknown'}},{transitions:{check:{to:'final'}}},{options:{size:{x:'X'}}},
    {options:{hidden:{}}},{edges:{other:'Title'}},{states:{new:'<button>'}},{action:'check'}]) {
    assert.deepEqual(parse(invalid),{openUi:''})
  }
  assert.deepEqual(object.transitions,[{key:'check'}])
})

test('current links in both directions require unique matching rows and visible reference columns',()=>{
  const field = {key:'ref',fieldType:{kind:'reference',object:'item'}}
  const object = {key:'item',fields:[field],states:[{key:'open'}],transitions:[]}
  const spec = {key:'items',object:'item',columns:['ref']}
  const edge = {key:'uses',from:'item',to:'item',maxTargets:1}
  const definition = {objects:[object],views:[spec],edges:[edge]}
  const rows = [{id:'one',state:'open',values:{ref:'two'}},{id:'two',state:'open',values:{}}]
  const data:any = {versions:[{revision:8,draft:7,definition}],published:8,workflows:{runs:[],versions:[]},
    instances:rows.map(r=>({id:r.id,state:r.state,version:8,record:{object:'item',values:r.values,links:[]}})),
    views:[{key:spec.key,rows}]}
  const read=(source=data)=>{
    const views=studioViews(source,'reader')
    const records=studioRecords(source,views).get(views[0])
    return [records?.get('one')?.outgoing[0]?.id, records?.get('two')?.incoming[0]?.id]
  }
  assert.deepEqual(read(),['two','one'])
  for(const alter of [
    (d:any)=>d.instances.push(d.instances[1]),
    (d:any)=>d.instances[1].version=3,
    (d:any)=>d.views[0].rows.push(d.views[0].rows[0]),
    (d:any)=>d.views[0].rows[0].values={ref:'one'},
    (d:any)=>d.versions[0].definition.views[0].columns=[],
    (d:any)=>d.workflows.runs.push({work:{artifact:{id:'two'}}}),
  ]) {
    const copy=structuredClone(data)
    alter(copy)
    assert.deepEqual(read(copy),[undefined,undefined])
  }
  spec.columns=[]
  data.instances[0].record.links=[{edge:'uses',target:'two'}]
  assert.deepEqual(read(),['two','one'])
  edge.to='different'
  assert.deepEqual(read(),[undefined,undefined])
})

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

test('employee details share admission with draft reads, without delaying other routes or edits', t=>{
  t.mock.timers.enable({apis:['setTimeout']})
  const pace=deliveryReads('700')
  const seen:string[]=[]
  const visit=(part:string,method='GET')=>{
    const url='/api/v1/companies/org/workspaces/work/agents/person/'+part
    const response=new EventEmitter()
    pace({method,url},response,()=>seen.push(method+' '+part))
    return response
  }
  visit('key')
  visit('profile')
  visit('key').emit('close')
  visit('key','PUT')
  visit('key/check','POST')
  visit('profile/other')
  pace({method:'GET',url:'/api/v1/companies/org/dispatches/doc/delivery'},new EventEmitter(),()=>seen.push('draft'))
  t.mock.timers.tick(699)
  assert.deepEqual(seen,['GET key','PUT key','POST key/check','GET profile/other'])
  t.mock.timers.tick(1)
  assert.equal(seen.at(-1),'GET profile')
  t.mock.timers.tick(700)
  assert.equal(seen.at(-1),'draft')
})

const org='12345678-1234-1234-1234-123456789abc'
const identity={subject:'viewer',issuer:'issuer',organizationId:org,role:'admin'}
const workspaceId='wsp_00000000000000000000000001'
const agentId='agt_00000000000000000000000002'
const node='editor'
const employee={agentId,node,position:'Edit',duty:'Check the evidence'}
const directory={...identity,role:undefined,version:7,workspaceId,purpose:'Journal',
  departments:[{name:'Newsroom',mission:'Research',staff:[employee]}],services:[]}

test('a first roster read needs a live company mapping but no dispatch, publication or intake permission',async()=>{
  const chart={...identity,version:7,active:{nodes:[{id:'team',label:'Editorial'},{id:node,label:'Editor'}],
    edges:[{source:node,target:'team',kind:'lead'}]}}
  const snapshot={...identity,workspaceId,departmentId:'dep_00000000000000000000000003',node:'team',version:7,
    mappedVersion:7,revision:1,state:'matched',ready:false,differences:[],work:[],name:'Editorial',
    leader:{type:'agent',id:agentId},members:[],routing:'open',mapping:{routing:'open',leaderRelation:'lead',
      memberRelation:'assist',parties:[{node,id:agentId}]}}
  const read=async (patch={})=>department(identity,workspaceId,'team',new AbortController().signal,undefined,
    async (url,init)=>{
      assert.equal(url,'/api/v1/companies/'+org+'/workspaces/'+workspaceId+'/departments/team')
      assert.equal(init.method,'GET')
      assert.equal(init.headers['X-Orbit-Subject'],identity.subject)
      return Response.json({...snapshot,...patch})
    })
  const found=await read()
  const people=new Map([[node,'lead']])
  assert.deepEqual(mappedRoster(chart,workspaceId,'team',found),people)
  assert.deepEqual(mappedRoster(chart,workspaceId,'team',await read({state:'diverged',differences:['eligibility']})),people)
  for(const patch of [{organizationId:'other'},{issuer:'other'},{subject:'other'},{node:'other'},{workspaceId:'other'}])
    await assert.rejects(read(patch),/department_unconfirmed/)
  for(const patch of [{departmentId:null},{name:'Renamed'},{mappedVersion:6},{leader:null},{state:'unmapped'},
    {routing:'leader'},{state:'archived'},{members:[{type:'agent',id:'agt_other'}]},
    {mapping:{...snapshot.mapping,memberRelation:'lead'}}])
    assert.equal(mappedRoster(chart,workspaceId,'team',await read(patch)),null)
  assert.equal(mappedRoster(chart,'other','team',found),null)
  assert.equal(mappedRoster(chart,workspaceId,'different',found),null)
  assert.equal(departmentRoster(chart,{workspaceId,chartVersion:7,departmentId:''},'team',found),null)
  assert.equal(departmentRoster(chart,{workspaceId,chartVersion:7,departmentId:'other'},'team',found),null)
})

test('a suggested workspace cannot break a tie or replace an existing binding',()=>{
  const a={workspaceId,departmentId:'first',chartVersion:7}
  const b={...a,workspaceId:'wsp_00000000000000000000000002',departmentId:'second'}
  assert.equal(rosterTarget([]),undefined)
  assert.deepEqual(rosterTarget([],workspaceId),{workspaceId,ticket:undefined})
  assert.equal(rosterTarget([a,a],b.workspaceId)?.ticket,a)
  assert.equal(rosterTarget([a,b],workspaceId),undefined)
  assert.equal(rosterTarget([a,b],workspaceId,b.workspaceId)?.ticket,b)
  for(const patch of [{departmentId:b.departmentId},{chartVersion:6},{departmentId:''}])
    assert.equal(rosterTarget([a,{...a,...patch}],workspaceId,workspaceId),undefined)
  assert.equal(rosterTarget([{...a,departmentId:''}],workspaceId),undefined)
})

test('the optional local desk can supply a label and port only',()=>{
  const desk = {label:'Daily operations',port:4200}
  const data = JSON.parse(JSON.stringify(directory))
  assert.equal(directoryFor({...data,desk},identity,7),true)
  for(const patch of [{port:0},{port:80},{port:1.5},{port:65536},{port:'4200'},{label:''},{url:'https://example.org'},{token:'private'}])
    assert.equal(directoryFor({...data,desk:{...desk,...patch}},identity,7),false)
})

test('the approved output cites a non-empty subset of this request, independent of field order',()=>{
  const request = {source:'origin',version:4,fields:['first','second','third'],workflow:8}
  const source = {id:request.source,version:request.version,fields:['third','first']}
  const artifact = {id:'product',source,reviewer:'reviewer',holder:'author',fence:2,run:'run',approval:'decision'}
  const run = {version:8,result:true,work:{request,artifact}}
  assert.equal(approvedWork(run),artifact)
  for(const patch of [{version:1},{id:'other'},{fields:[]},{fields:['first','first']},{fields:['hidden']}])
    assert.equal(citesInput(request,{...source,...patch}),false)
  for(const patch of [{fence:0},{fence:1.5},{holder:'reviewer'},{approval:''},{run:''}])
    assert.equal(approvedWork({...run,work:{request,artifact:{...artifact,...patch}}}),undefined)
  for(const patch of [{result:null},{result:false},{version:9}])
    assert.equal(approvedWork({...run,...patch}),undefined)
})

test('delivery history intersects both publications without adding a writable view or following a migrated row',()=>{
  const fields=['both','old','new','different'].map(key=>({key,label:key,fieldType:{kind:'text'}}))
  const definition={
    objects:[{key:'item',fields}],views:[{key:'list',object:'item',columns:['both','old','different']}],
    handoffs:[{view:'list',label:'act',fields:['both'],workflow:'work',output:'item',role:'staff'}],roles:['staff'],
  }
  const current=structuredClone(definition)
  current.views[0].columns=['new','different','both']
  current.objects[0].fields[3].fieldType.kind='dateTime'
  const request={version:2,workflow:3,source:'origin',fields:['both'],output:'item'}
  const artifact={id:'delivery',source:{id:'origin',version:2,fields:['both']},fence:1,holder:'a',reviewer:'b',approval:'x',run:'y'}
  const data={published:4,views:[{key:'list',rows:[]}],
    versions:[{revision:2,draft:1,definition},{revision:4,draft:3,definition:current}],
    workflows:{runs:[{author:'author',result:true,version:3,work:{request,artifact}}],versions:[]},
    instances:[{version:2,id:'origin',record:{object:'item',values:{both:'shown',old:'hidden',new:'hidden',different:'hidden'}}}]}
  const read=(subject='author')=>deliveryViews(data,subject,studioViews(data,subject)).filter(v=>v.version===2)
  const [prior]=read()
  assert.deepEqual(prior.columns.map(f=>f.key),['both'])
  assert.deepEqual(prior.rows[0].values,{both:'shown'})
  assert.equal(prior.rows[1].id,'delivery')
  assert.equal(studioRequest(prior,'origin','act','key'),undefined)
  assert.equal(studioViews(data,'author').length,1)
  assert.deepEqual(read('other'),[])
  data.instances[0].version=4
  assert.deepEqual(read()[0].rows.map(row=>row.id),['delivery'])
  current.views[0].columns=['new','different']
  assert.deepEqual(read(),[])
})

test('local staff directory requires a live company admin and never passes through raw records',async()=>{
  let reads=0
  async function visit({viewer=identity,data=directory,headers={},method='GET',version=7,dir='/local',url=''}={}){
    const handler=teamDirectory(dir, async(id,sub,cookie)=>{
      assert.deepEqual([id,sub,cookie],[org,'viewer','session'])
      return viewer
    },async path=>{
      reads++
      assert.equal(path,'/local/'+org+'.json')
      return JSON.stringify(data)
    })
    const res=Object.assign(new EventEmitter(),{statusCode:200,cache:'',body:'',
      setHeader(k,v){if (k==='Cache-Control') this.cache=v},end(value){this.body=value}})
    await handler({method,url:url||'/api/v1/companies/'+org+'/team/'+version,
      headers:{'x-orbit-subject':'viewer',cookie:'session',...headers}},res,()=>{res.statusCode=0})
    if(res.statusCode){
      assert.match(res.cache,/no-store/)
      if(res.statusCode===200)assert.deepEqual(JSON.parse(res.body),JSON.parse(JSON.stringify(directory)))
      else assert.equal(res.body,'{}')
    }
    return res.statusCode
  }
  for(const patch of [{role:'member'},{subject:'other'},{organizationId:'other'}])
    assert.equal(await visit({viewer:{...identity,...patch}}),403)
  for(const status of [401,403,404,409,429,503]){
    const denied = teamDirectory('/local', async()=>{ throw Object.assign(new Error('refused'),{status}) },
      async()=>{ reads++; return JSON.stringify(directory) })
    const res=Object.assign(new EventEmitter(),{statusCode:200,body:'',setHeader(){},end(body){this.body=body}})
    await denied({method:'GET',url:'/api/v1/companies/'+org+'/team/7',
      headers:{'x-orbit-subject':'viewer',cookie:'session'}},res,()=>assert.fail())
    assert.equal(res.statusCode,status)
    assert.equal(res.body,'{}')
  }
  for(const patch of [{method:'POST'},{headers:{cookie:''}},{headers:{'sec-fetch-site':'cross-site'}}])
    assert.equal(await visit(patch),403)
  assert.equal(await visit({url:'/api/v1/companies/../team/7'}),0)
  assert.equal(await visit({dir:''}),0)
  assert.equal(reads,0)
  assert.equal(await visit({version:9}),404)
  assert.equal(await visit({data:{...directory,issuer:'other'}}),404)
  for(const person of [{...employee,secret:'private'},{...employee,execution:{run:'r',version:7,at:123,model:'m',backend:'b',token:'private'}}]){
    assert.equal(await visit({data:{...directory,departments:[{...directory.departments[0],staff:[person]}]}}),404)
  }
  assert.equal(await visit(),200)
})

test('names never extend the granted service scope and a stale read cannot keep access current',()=>{
  const names=[{id:'s',label:'Channel',operations:[{id:'read',label:'Read'},{id:'send',label:'Send'}]}]
  const grant={validUntil:30,access:[{serviceId:'s',endpointIds:['read']}]}
  const view={receipt:{update:{change:{kind:'assign',grant}}},state:'unused'}
  const before=serviceSummary(view,names,10)
  assert.equal(before.state,'unused')
  assert.deepEqual(before.services[0].operations,[names[0].operations[0]])
  assert.equal(serviceSummary({...view,state:'verified'},names,30).state,'expired')
  assert.equal(serviceSummary({...view,state:'revoked'},names,10).services.length,0)
  assert.equal(serviceSummary(view,[{...names[0],id:'other'}],10).services[0].operations[0].label,'read')
})

test('department and agent identity constrain local reads even if display names match',()=>{
  const chart={active:{nodes:[{id:node,label:'Editor'},{id:'group',label:'Department'}],edges:[]}}
  const readback={departmentId:'d',revision:3}
  const group=directory.departments[0]
  const data={...directory,departments:[{...group,staff:[{...employee,readback}]}]}
  const linked=(patch={},source=data)=>staffGroups(chart,new Map([['group',new Map([[node,
    {...readback,workspaceId,agentId,...patch}]])]]),source)
  assert.deepEqual(linked()[0].staff[0].readback,readback)
  for(const patch of [{revision:4},{agentId:'other'},{workspaceId:'other'},{departmentId:'other'}])
    assert.equal(linked(patch)[0].staff[0].readback,undefined)
  assert.equal(staffGroups(chart,new Map(),data)[0].staff[0].readback,undefined)
  assert.equal(linked({},null)[0].name,'Department')
})

test('a shared chart node cannot transfer another assignment, service or task',()=>{
  const chart={active:{nodes:[{id:node,label:'Editor'}, {id:'a',label:'A'}, {id:'b',label:'B'}],
    edges:[{source:node,target:'a',kind:'assist',scope:'Other'}, {source:node,target:'a',kind:'lead',scope:'Sign off'}]}}
  const original={agentId,workspaceId,departmentId:'d',relation:'lead',revision:4,leader:true}
  const other={...original,agentId:'second',workspaceId:'another',departmentId:'e'}
  const groups=(next:typeof other)=>staffGroups(chart,new Map([
    ['a',new Map([[node,original]])],['b',new Map([[node,next]])]
  ]),directory).flatMap(g=>g.staff)
  const entries=groups(other)
  assert.equal(entries[0].duty,'Sign off')
  assert.notEqual(staffIdentity(entries[0]),staffIdentity(entries[1]))
  for(const [i,ticket] of [original,other].entries()){
    assert.equal(staffAt(entries,ticket,ticket.agentId),entries[i])
    assert.equal(staffAt(entries,{...ticket,workspaceId:'elsewhere'},ticket.agentId),undefined)
    assert.equal(staffAt(entries,{...ticket,departmentId:'elsewhere'},ticket.agentId),undefined)
    assert.equal(staffAt(entries,ticket,entries[1-i].agentId),undefined)
    assert.equal(staffAt(entries,undefined,ticket.agentId),undefined)
    assert.equal(staffAt([...entries,entries[i]],ticket,ticket.agentId),undefined)
  }
  const both=groups({...original,departmentId:'e'})
  assert.equal(both.length,2)
  assert.equal(staffIdentity(both[0]),staffIdentity(both[1]))
  assert.equal(staffAt(both,original,agentId),both[0])
  assert.equal(staffAt(both,{...original,departmentId:'e'},agentId),both[1])
  assert.equal(staffAt(staffGroups(chart,new Map(),directory)[0].staff,original,agentId),undefined)
})
