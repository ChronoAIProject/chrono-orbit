import test from 'node:test'
import assert from 'node:assert/strict'
import { workInputs, workRequest, workFlows, softwareStep, supportAction, regulatedInput, salesAction, lifecycleInput, lifecycleMotion, incidentInput, qualityInput, privacyAction, integrityAction, marketAction, foundingTerms, blueprintClient, BlueprintError, changedPaths, portable, recordInput, sampleDefinition, workflowExample, workflowStart, sourceRevision, migrationPlan, planRequest, planScenario, assumptionSource } from './blueprint/client.ts'

import type { Field, Pending, Version, Workspace } from './blueprint/client.ts'
import { sameHandoff } from './blueprint/client.ts'
import { resolveRoute } from './locale.ts'
import { recordList, compareLists, linkedLists, studioViews, studioRecords, transitionBlockers, transitionTargets, deliveryViews, unchangedRecord, viewPresentation, timelinePoints, displayRate, comparedSource, latestRates, matrixRows } from './blueprint/client.ts'

import { pairedResults } from './blueprint/pairing.ts'
import { eventWindows } from './blueprint/windows.ts'
import { referenceGroups, recentRecords, changedColumns } from './blueprint/client.ts'
import { memberOptions, addMembers, recordInput as createInput, listAtReceipt, isListCreation } from './blueprint/client.ts'
import { recordAddress, migratedRecord } from './blueprint/client.ts'
import { filterRecords, type RecordFilter } from './blueprint/client.ts'
import { outputCitations } from './blueprint/client.ts'

test('output reference names the current record and its explicit destination, not every member',()=>{
  const data=linkedWorkspace()
  data.templates={paused:[],jobs:[],origins:[],retired:[]}
  const id='a'.repeat(24), ref='#output-'+id
  const d=data.versions[0].definition
  d.objects[1].fields=[...d.objects[1].fields,
    {key:'second',label:'Other',required:false,fieldType:{kind:'text'}},
    {key:'source',label:'Selected',required:false,fieldType:{kind:'reference',object:'event'}}]
  d.views[1].columns=['ref','name','second','source']
  for (const values of [data.instances[3].record.values,data.views[1].rows[0].values])
    Object.assign(values,{ref,second:ref,source:'b'})
  data.instances[1].record.values.private=ref
  const read=(x:Workspace)=>{
    const views=studioViews(x,'reader')
    return outputCitations(studioRecords(x,views))
  }
  const found=read(data)
  assert.equal(found.length,1)
  assert.deepEqual([found[0].id,found[0].title,found[0].state],[id,'Item set','new'])
  assert.deepEqual(found[0].fields.map(f=>f.key),['ref','second'])
  assert.deepEqual(found[0].links.map(l=>[l.via,l.title,l.id]),[['Selected','Item b','b']])
  for(const mutate of [
    (x:Workspace)=>x.templates.paused.push('b'),
    (x:Workspace)=>x.versions[0].definition.views[1].columns.pop(),
    (x:Workspace)=>x.views[0].rows[1].values.name='wrong',
    (x:Workspace)=>x.instances.push(x.instances[1]),
  ]){
    const x=structuredClone(data)
    mutate(x)
    assert.deepEqual(read(x)[0].links,[])
  }
  for(const mutate of [
    (x:Workspace)=>x.templates.paused.push('set'),
    (x:Workspace)=>x.instances.push(x.instances[3]),
    (x:Workspace)=>x.views[1].rows[0].state='other',
    (x:Workspace)=>x.versions[0].definition.views[1].columns=['name','source'],
    (x:Workspace)=>x.instances[3].version++,
    (x:Workspace)=>x.views[1].rows[0].values.ref='stale'
  ]){
    const x=structuredClone(data)
    mutate(x)
    assert.deepEqual(read(x),[])
  }
  for(const value of [ref+'\n',' '+ref,ref+'x',ref.toUpperCase(),'https://test.invalid/'+ref]){
    for(const values of [data.instances[3].record.values,data.views[1].rows[0].values])
      Object.assign(values,{ref:value,second:value})
    assert.deepEqual(read(data),[])
  }
})

test('record search uses visible columns only and separates missing options from zero matches',()=>{
  const view=listView()
  const by:Field={key:'area',label:'Area',required:false,fieldType:{kind:'choice',options:['west','east','north']}}
  const rows=view.rows.map((r,i)=>({...r,values:{...r.values,...(i<2?{area:i?'east':'west'}:{})}}))
  const columns:Field[]=[by,...view.columns]
  const find=(filter:RecordFilter)=>filterRecords(columns,rows,filter)
  assert.equal(find({text:'hidden'})?.rows.length,0)
  assert.equal(find({field:'private',text:'hidden'}),null)
  assert.equal(find({by:'name'}),null)
  assert.equal(find({by:'area',value:'other'}),null)
  assert.equal(find({value:null}),null)
  assert.equal(find({by:'area',value:'north'})?.rows.length,0)
  assert.deepEqual(find({by:'area',value:null})?.rows.map(r=>r.id),['c'])
  assert.equal(find({by:'area',value:'east',text:'  NAME B '})?.rows[0].id,'b')
  const labels=new Map([['area',new Map([['west','西区']])]])
  assert.equal(filterRecords(columns,rows,{text:'西区'},labels)?.rows[0].id,'a')
  assert.equal(filterRecords(columns,rows,{text:'west'},labels)?.rows.length,0)
  assert.equal(find({text:'name b',field:'ref'})?.rows.length,0)
  assert.deepEqual([...find({by:'area',value:'west'})!.counts], [['west',1],['east',1],[null,1]])
  rows.reverse()
  assert.equal(find({by:'area',value:'east'})!.rows[0].id,'b')
  assert.equal(filterRecords([...columns,by],rows,{by:'area'}),null)
})

test('count distinct visible identifiers within the selection without discarding repeated observations',()=>{
  const columns=listView().columns
  const rows=['abc','abc',null,'','ABC',' abc '].map((ref,i)=>({values:{ref,name:i===4?'omit':'keep'}}))
  const found=filterRecords(columns,rows,{distinct:'ref',text:'keep'})!
  assert.deepEqual([found.rows.length,found.distinct,found.missing],[5,2,2])
  assert.equal(filterRecords(columns,rows,{distinct:'ref'})?.distinct,3)
  assert.equal(filterRecords(columns,rows,{distinct:'private'}),null)
})

test('filter one declared UTC clock with an inclusive start, exclusive end and separate gaps',()=>{
  const columns:Field[]=['issued','read'].map(key=>({key,label:key,required:false,fieldType:{kind:'dateTime'}}))
  const rows=['2027-01-01T08:00:00+08:00','2027-01-02T00:00:00Z','2027-01-01T23:59:59.999Z','2027-02-30T00:00:00Z',null]
    .map((issued,i)=>({id:i,values:{issued,read:'2027-01-01T12:00:00Z'}}))
  const range={at:'issued',from:'2027-01-01',until:'2027-01-02'}
  const find=(patch:RecordFilter)=>filterRecords(columns,rows,{...range,...patch})
  assert.deepEqual(find({})?.rows.map(r=>r.id),[0,2])
  assert.equal(find({})?.undated,2)
  assert.equal(find({at:'read'})?.rows.length,5)
  assert.equal(find({until:''})?.rows.length,3)
  assert.equal(find({from:''})?.rows.length,2)
  assert.equal(find({from:'',until:''})?.rows.length,5)
  for(const patch of [{at:'private'},{at:''},{from:'2027-02-30'},{from:'2027-01-02'},{until:'2026-10-01'}])assert.equal(find(patch),null)
})

test('old links offer the current record only after checking migration and the same view',()=>{
  const data=linkedWorkspace()
  const id='a'.repeat(24), hash='#record-2-'+id
  const original=data.instances[3]
  original.id=id
  data.views[1].rows[0].id=id
  data.versions.push({...structuredClone(data.versions[0]),revision:6,source:'upgrade',draft:5,parent:5})
  data.published=6
  data.revision=8
  data.templates={origins:[],retired:[],paused:[],jobs:[{id:5,publication:6,closed:8,phase:'finished',
    author:'a',copies:[],before:[structuredClone(original)],plan:{local:2,base:1,target:4,
      choices:[{id,disposition:'map',state:original.state}]}}]}
  original.version=6
  function locate(d:Workspace, fragment=hash) {
    const views=studioViews(d,'a')
    return migratedRecord(d,studioRecords(d,views),views[1],fragment)
  }
  assert.deepEqual(recordAddress(hash),{version:2,id})
  assert.deepEqual(locate(data),{version:2,id})
  for(const fragment of ['#record-6-'+id,'#record-8-'+id,'#record-2-'+'f'.repeat(24)]) assert.equal(locate(data,fragment),null)
  for(const fragment of [hash+'x','#record-02-'+id,'#record-0-'+id,'#record-9007199254740992-'+id,
    '#output-'+id,hash.slice(0,-1)]) assert.equal(recordAddress(fragment),null)
  for (const mutate of [
    (d:Workspace)=>d.templates.paused.push(id),
    (d:Workspace)=>d.templates.jobs[0].before[0].record.values.name='other',
    (d:Workspace)=>d.templates.jobs[0].phase='active',
    (d:Workspace)=>d.instances.push(d.instances[3]),
    (d:Workspace)=>d.views[1].rows[0].values.name='mismatch',
    (d:Workspace)=>d.versions[0].definition.views[1].object='event',
    (d:Workspace)=>d.versions[0].definition.views[1].columns=['private'],
    (d:Workspace)=>d.versions[0].definition.views.push(d.versions[0].definition.views[1]),
    (d:Workspace)=>d.versions.push(d.versions[0]),
  ]) {
    const copy=structuredClone(data)
    mutate(copy)
    assert.equal(locate(copy),null)
  }
})

function windowFixture(changes:Record<string,unknown>={}) {
  const field=(key:string,options?:string[]):Field=>({key,label:key,required:false,fieldType:options?
    {kind:'choice',options}:{kind:['start','read'].includes(key)?'dateTime':'text'}})
  const fields=[...['id','start','read','subject','parent','area','total','events'].map(k=>field(k)),
    field('type',['origin','update','task','sample']),field('quality',['full','partial']),
    field('unit',['raw','other']),field('activity',['open','close','other'])]
  const columns=fields.map(f=>f.key)
  const layout='root=Card(['+columns.map(k=>'Paragraph("'+k+'")').join(',')+'])'
  const windows={label:'Checks',by:'id',at:'start',read:'read',batch:'area',batchValue:'north',
    kind:'type',origin:'origin',sync:'update',event:'task',sample:'sample',states:['ok'],where:{quality:['full']},
    unit:'unit',unitValue:'raw',action:'activity',targets:['subject','parent'],metrics:['total','events'],
    beforeMinutes:1440,afterMinutes:1440,
    ranges:[{label:'First',minutes:2160},{label:'Round',start:'2027-01-01T00:00:00Z',minutes:1440,count:3}],...changes}
  const object={key:'x',label:'x',fields,initial:'ok',states:[{key:'ok',terminal:false},{key:'new',terminal:false}],transitions:[]}
  return viewPresentation({key:'v',object:'x',columns,countByState:true,openUi:JSON.stringify({layout,captions:{},windows})},object,[])
}
const epoch=Date.parse('2027-01-01T00:00:00Z')
const hour=(n:number)=>epoch+n*3600000
const entry=(id:string,type:string,n:number,values:Record<string,unknown>={})=>({id,state:'ok',values:{id,area:'north',
  type,start:new Date(hour(n)).toISOString(),read:new Date(hour(n)).toISOString(),unit:'raw',quality:'full',...values}})

test('window roles and bounds must refer only to distinct visible columns and declared options',()=>{
  assert.equal(windowFixture().windows?.ranges.length,2)
  for (const patch of [{batch:'flag'},{sync:'sample'},{unitValue:'no'},{metrics:['total','total']},
    {metrics:['read']},{metrics:['id']},{targets:['id']},{afterMinutes:0},{states:['bad']},
    {ranges:[]},{ranges:[{label:'a',minutes:60,count:33}]},{ranges:[{label:'a',minutes:60,start:'2027-02-29'}]},
    {ranges:[{label:'hi',minutes:60,eval:'()'}]},{input:'url'}])
    assert.deepEqual(windowFixture(patch),{openUi:''},JSON.stringify(patch))
})

test('fixed and relative periods are half-open, retain missing coverage and never manufacture zero',()=>{
  const settings=windowFixture().windows!
  const rows=[entry('root','origin',0),entry('sync','update',72),entry('at','task',0,{activity:'open'}),
    entry('day','task',24,{activity:'close'}),entry('stop','task',36,{activity:'open'}),
    entry('last','task',72,{activity:'close'}),entry('far','task',2,{area:'other',activity:'close'})]
  const r=eventWindows(settings,rows,hour(80))!
  assert.deepEqual(r.windows.map(w=>w.count),[2,3,1,2,0])
  assert.deepEqual(r.windows.map(w=>w.phase),Array(5).fill('complete'))
  assert.deepEqual(r.windows[1].actions.map(a=>a.id),['stop','day','at'])
  const partial=eventWindows(settings,rows,hour(28))!
  assert.equal(partial.windows[2].phase,'unread')
  assert.equal(partial.windows[4].phase,'upcoming')
  assert.equal(partial.windows[4].count,null)
  assert.equal(eventWindows(settings,[],hour(80))!.windows[0].phase,'anchor')
  assert.equal(eventWindows(settings,[...rows,entry('root2','origin',2)],hour(80))!.windows[0].count,null)
  assert.equal(eventWindows(settings,[...rows,entry('dup','task',5,{id:'at',activity:'open'})],hour(80))!.windows[2].phase,'partial')
  assert.equal(eventWindows(settings,[...rows,rows[0]],hour(80)),null)
})

test('intersection counts distinct primary targets and ignores a secondary-only match',()=>{
  const settings=windowFixture({intersection:['open','close']}).windows!
  const rows=[entry('sync','update',74),entry('one','task',0,{activity:'open',subject:'A'}),
    entry('two','task',1,{activity:'open',subject:'A'}),entry('three','task',6,{activity:'close',subject:'A'}),
    entry('four','task',9,{activity:'close',subject:'B'}),entry('five','task',12,{activity:'open',subject:'C',parent:'B'})]
  const r=eventWindows(settings,rows,hour(80))!
  assert.deepEqual(r.windows.map(w=>w.shared),[null,1,1,0,0])
  assert.equal(windowFixture({intersection:['close','close']}).windows,undefined)
})

test('strict before and after samples preserve reversals, simultaneous activity, overlap and per-metric gaps',()=>{
  const target={id:'device'}
  const rows=[entry('root','origin',0),entry('act','task',28,{subject:'device',activity:'open'}),
    entry('also','task',32,{parent:'device',activity:'close'}),entry('same','sample',28,{...target,total:'777'}),
    entry('early','sample',3,{...target,total:'50'}),entry('before','sample',27,{...target,total:'70',events:'2'}),
    entry('first','sample',30,{...target,total:'110'}),entry('end','sample',52,{...target,total:'120',events:'1'}),
    entry('late','sample',53,{...target,total:'150'}),entry('sync','update',74)]
  const read=(time:number,items=rows)=>eventWindows(windowFixture().windows!,items,hour(time))!
    .windows[1].actions.find(a=>a.id==='act')!.comparisons[0]
  assert.equal(read(28).phase,'waiting')
  assert.deepEqual(read(31).delta,['40',null])
  assert.equal(read(31).closed,false)
  assert.deepEqual(read(75).delta,['50','-1'])
  assert.deepEqual(read(75).overlap,['also'])
  assert.equal(read(75).closed,true)
  assert.equal(read(75,rows.filter(r=>r.id!=='before')).phase,'baseline')
  assert.equal(read(75,rows.filter(r=>!['first','end'].includes(r.id))).phase,'missed')
  assert.equal(read(75,[...rows,entry('another','sample',52,target)]).phase,'ambiguous')
  assert.equal(read(75,[...rows,entry('fake','sample',51,{...target,unit:'other'})]).after,'end')
  const bad=structuredClone(rows)
  bad.find(r=>r.id==='end')!.state='new'
  assert.equal(read(75,bad).phase,'partial')
})

// Two inspection shifts. Dates cross midnight in UTC but the local days are seven days apart.
function inspection(changes:Record<string,unknown>={},count=6) {
  const pairs={source:'samples',link:'visit',identity:'serial',start:'began',sample:'read',value:'units',
    unit:'unit',unitValue:'items',stratum:'class',category:'kind',match:['tool','size'],
    from:'registered',until:'expires',minuteOfDay:[30,1200],states:['ok'],planStates:['saved'],
    where:{quality:['clean'],coverage:['full']},excludeAny:{quality:['tainted']},ageMinutes:1440,toleranceMinutes:60,
    startToleranceMinutes:30,daysApart:7,offsetMinutes:480,minPairs:6,liftBps:1500,alphaBps:500,digits:2,...changes}
  const matrix={label:'Test',group:'batch',row:'row',column:'shift',levels:['a','b'],at:'due',where:{},pairs}
  const fields=(keys:string[],kind:'text'|'dateTime'):Field[]=>keys.map(key=>({key,label:key,required:false,fieldType:{kind}}))
  const choice=(key:string,...options:string[]):Field=>({key,label:key,required:false,fieldType:{kind:'choice',options}})
  const object=(key:string,fields:Field[],state:string)=>({key,label:key,fields,initial:state,states:[{key:state,terminal:false},
    {key:'new',terminal:false}],transitions:[]})
  const objects=[
    object('plan',[...fields(['batch','row','shift','tool','size'],'text'),...fields(['due','registered','expires'],'dateTime'),choice('class','x','y')],'saved'),
    object('sample',[...fields(['serial','units','base'],'text'),...fields(['began','read'],'dateTime'),
      choice('kind','x','y'),choice('quality','clean','tainted','unknown'),choice('coverage','full','partial'),
      choice('unit','items','kg'),{key:'visit',label:'Visit',required:true,fieldType:{kind:'reference',object:'plan'}}],'ok')]
  const views=objects.map((o,i)=>{
    const columns=o.fields.map(f=>f.key)
    const layout='root=Card(['+columns.map(k=>'Paragraph("'+k+'")').join(',')+'])'
    return {key:i?'samples':'plans',object:o.key,columns,countByState:false,
      openUi:JSON.stringify({layout,captions:{},matrix:i?undefined:matrix})}
  })
  const day=86400000, first=Date.parse('2026-12-01T00:30:00+08:00')
  const iso=(ms:number)=>new Date(ms).toISOString()
  const instances:Workspace['instances']=[]
  function add(id:string,values:Record<string,unknown>,i:number) {
    instances.push({id,record:{values,object:objects[i].key,links:[]},state:objects[i].initial,version:7,history:[]})
  }
  for(let n=0;n<count;n++) for(const shift of ['a','b']) {
    const id=shift+n, at=first+n*day+(shift==='b'?7*day+1170*60000:0)
    add(id,{batch:'batch',row:String(n),shift,due:iso(at),registered:iso(at-day),expires:iso(at+day),class:'x',tool:'T',size:'S'},0)
    add('s'+id,{serial:'ref-'+id,visit:id,began:iso(at),read:iso(at+day),quality:'clean',coverage:'full',kind:'x',
      unit:'items',units:shift==='a'?'100':'85',base:'100'},1)
  }
  const data={versions:[{revision:7,draft:6,definition:{objects,views,edges:[]}}],published:7,instances,
    workflows:{versions:[],runs:[]}} as unknown as Workspace
  const row=(id:string)=>instances.find(i=>i.id===id)!
  const change=(id:string,patch:Record<string,unknown>)=>Object.assign(row(id).record.values,patch)
  const copy=(id:string,patch:Record<string,unknown>)=>add('extra'+id,{...row(id).record.values,...patch},1)
  function calculate(now=first+40*day) {
    data.views=views.map(v=>({key:v.key,counts:{},rows:instances.filter(i=>i.record.object===v.object)
      .map(i=>({id:i.id,state:i.state,values:i.record.values}))}))
    const all=studioViews(data,'reader'),contexts=studioRecords(data,all)
    return pairedResults(all[0],contexts,now)
  }
  return {row,change,copy,calculate,views,first,iso,day}
}

test('two-sided sign test and exact median thresholds never use rounded inputs',()=>{
  const good=inspection().calculate()!
  assert.deepEqual(good.groups[0],{group:'batch',stratum:'x',wins:[6,0],ties:0,needed:0,median:['100.00','85.00'],
    gap:'15.00',p:'0.03125',candidate:0,decision:'replicate'})
  assert.deepEqual(good.lines[1].selected,['sa1','sb1'])
  assert.equal(inspection({},5).calculate()!.groups[0].needed,1)
  assert.equal(inspection({minPairs:5},5).calculate()!.groups[0].decision,'inconclusive')
  assert.equal(inspection({liftBps:1501}).calculate()!.groups[0].decision,'inconclusive')
  assert.equal(inspection({alphaBps:312}).calculate()!.groups[0].decision,'inconclusive')
  assert.equal(inspection({alphaBps:313}).calculate()!.groups[0].decision,'replicate')
  const swapped=inspection({denominator:'base'})
  for(let n=0;n<6;n++) swapped.change('sa'+n,{units:'7',base:'10'})
  assert.equal(swapped.calculate()!.groups[0].candidate,1)
  const near=inspection()
  for(let n=0;n<6;n++) {
    near.change('sa'+n,{units:'100000000000000000'})
    near.change('sb'+n,{units:'85000000000000001'})
  }
  assert.equal(near.calculate()!.groups[0].gap,'15.00')
  assert.equal(near.calculate()!.groups[0].candidate,null)
})

test('ties are real observations, missing is not zero and strata never pool',()=>{
  const f=inspection({},3)
  for(const id of ['sa0','sb0'])f.change(id,{units:'0'})
  for(const id of ['a1','b1']){f.change(id,{class:'y'});f.change('s'+id,{kind:'y'})}
  f.change('sa2',{units:undefined})
  const result=f.calculate()!
  assert.equal(result.lines[2].reason,'value')
  assert.deepEqual(result.groups.map(g=>[g.stratum,g.wins,g.ties,g.needed,g.p,g.gap]),
    [['x',[0,0],1,6,null,'0.00'],['y',[1,0],0,5,'1.00000','15.00']])
  const no=inspection({denominator:'base'},1)
  no.change('sb0',{base:'0'})
  assert.equal(no.calculate()!.lines[0].reason,'zero')
  assert.equal(no.calculate()!.groups.length,0)
})

test('the closest reading is chosen before quality checks and ties remain unresolved',()=>{
  const f=inspection({},1)
  f.copy('sa0',{read:f.iso(f.first+f.day-60000),units:'999'})
  assert.equal(f.calculate()!.lines[0].selected[0],'sa0')
  f.change('sa0',{quality:'unknown'})
  assert.equal(f.calculate()!.lines[0].reason,'scope')
  f.change('sa0',{read:f.iso(f.first+f.day+60000)})
  assert.equal(f.calculate()!.lines[0].reason,'tie')
  f.change('sa0',{quality:'tainted',read:f.iso(f.first+3*f.day)})
  assert.equal(f.calculate()!.lines[0].reason,'disqualified')
  f.change('sa0',{visit:undefined})
  assert.equal(f.calculate()!.lines[0].reason,'disqualified')
})

test('replay at the maturity boundary, time tolerance, wrong unit, source, scope and missing references',()=>{
  const f=inspection({},1)
  const end=f.first+8*f.day+1230*60000
  assert.equal(f.calculate(end-1)!.lines[0].reason,'maturing')
  assert.equal(f.calculate(end)!.lines[0].gap,'15.00')
  f.change('sa0',{read:f.iso(f.first+f.day-3600000)})
  assert.equal(f.calculate()!.lines[0].gap,'15.00')
  f.change('sa0',{read:f.iso(f.first+f.day-3600001)})
  assert.equal(f.calculate()!.lines[0].reason,'window')
  for(const [id,patch,reason] of [
    ['sa0',{visit:undefined},'receipt'],['sa0',{serial:'ref-b0'},'identity'],['sa0',{began:f.iso(f.first-1800001)},'start'],
    ['sa0',{began:'2026-12-01'},'time'],['sa0',{coverage:'partial'},'scope'],['sa0',{unit:'kg'},'unit'],
    ['sa0',{kind:'y'},'match'],['sa0',{units:'1.0'},'value'],['b0',{size:'M'},'match'],['a0',{registered:f.iso(f.first+1)},'start']
  ] as const) {
    const g=inspection({},1)
    g.change(id,patch)
    assert.equal(g.calculate()!.lines[0].reason,reason,JSON.stringify(patch))
  }
  const stale=inspection()
  stale.row('a0').state='new'
  assert.equal(stale.calculate()!.lines[0].reason,'plan')
  stale.row('sa0').version=6
  assert.equal(stale.calculate(),null)
})

test('pair bindings reject hidden fields, self references, scripts, wrong types and invalid limits',()=>{
  for(const patch of [{source:'plans'},{link:'units'},{unitValue:'unknown'},{planStates:[]},{states:['bad']},
    {match:['size','size']},{match:[]},{value:'serial'},{denominator:'units'},{sample:'began'},{ageMinutes:0},
    {toleranceMinutes:1441},{offsetMinutes:-999},{minuteOfDay:[-1,30]},{minPairs:0},{alphaBps:0},
    {liftBps:10001},{digits:1.5},{compute:'x()'},{where:{quality:['bad']}},{excludeAny:{coverage:['full']}}])
    assert.equal(inspection(patch).calculate(),null,JSON.stringify(patch))
  const f=inspection()
  f.views[1].columns=f.views[1].columns.filter(k=>k!=='units')
  assert.equal(f.calculate(),null)
})

test('window audit keeps both sides and recomputes the same inputs under a different clock',()=>{
  const f=inspection({},1)
  const target=f.first+f.day
  f.change('sa0',{read:f.iso(target+3600001)})
  const late=f.calculate()!.lines[0]
  assert.deepEqual(late.evidence[0],{target,at:target+3600001,id:'sa0',reason:'window'})
  assert.equal(late.evidence[1].score,'85.00')
  assert.deepEqual(late.selected,[])
  const wider=inspection({toleranceMinutes:61},1)
  wider.change('sa0',{read:f.iso(target+3600001)})
  assert.equal(wider.calculate()!.groups.length,1)
  assert.equal(f.calculate()!.groups.length,0)
  const earlier=wider.calculate(f.first+5*f.day)!.lines[0]
  assert.equal(earlier.reason,'receipt')
  assert.equal(earlier.evidence[1].id,undefined)
  assert.equal(inspection({offsetMinutes:0,minuteOfDay:undefined},1).calculate()!.lines[0].reason,'days')
  const conflict=inspection({},1)
  conflict.copy('sa0',{serial:'other'})
  assert.equal(conflict.calculate()!.lines[0].reason,'identity')
})

function matrixFixture(changes:Record<string,unknown>={}) {
  const base=listView().object
  const fields:Field[]=[...base.fields,
    ...['batch','comment'].map(key=>({key,label:key,required:false,fieldType:{kind:'text' as const}})),
    ...['due','actual'].map(key=>({key,label:key,required:false,fieldType:{kind:'dateTime' as const}})),
    {key:'kind',label:'Scope',required:true,fieldType:{kind:'choice',options:['group','other']}}]
  const columns=fields.map(f=>f.key).filter(k=>k!=='private')
  const layout='root=Card(['+columns.map(k=>'Paragraph("'+k+'")').join(',')+'])'
  const matrix={label:'Two visits',group:'batch',row:'ref',column:'name',levels:['b','a'],at:'due',
    note:'comment',observed:'actual',where:{kind:['group']},...changes}
  return viewPresentation({key:'visits',object:base.key,columns,countByState:false,
    openUi:JSON.stringify({layout,captions:{},matrix})},{...base,fields},[])
}

test('matrix roles require distinct visible typed columns and unique levels',()=>{
  assert.deepEqual(matrixFixture().matrix?.levels,['b','a'])
  for(const patch of [{at:'name'},{at:'private'},{note:'due'},{row:'name'},{column:'batch'},
    {note:'private'},{observed:'due'},{levels:[]},{levels:['one']},{levels:['a',' a ']},
    {levels:['a','<b>']},{levels:['a','b',7]},{levels:Array.from({length:9},(_,i)=>String(i))},
    {where:{kind:['unknown']}},{target:'url'}])assert.deepEqual(matrixFixture(patch),{openUi:''})
})

test('matrix separates groups, excludes other rows, and never picks a duplicate cell',()=>{
  const spec=matrixFixture().matrix!
  const line=(id:string,name:string,batch='x',kind='group')=>({id,state:'new',values:{batch,name,kind,
    ref:'r',due:'2027-01-03T06:00:00Z',comment:'note',private:'hidden'}})
  const rows=[line('1','a'),line('2','b'),line('3','b','y'),line('4','a','x','other')]
  const result=matrixRows(spec,rows)!
  assert.equal(result.outside,1)
  assert.equal(result.unmatched,0)
  const cells=result.lines.map(l=>l.cells.map(c=>c?.id))
  assert.deepEqual(cells,[['2','1'],['3',undefined]])
  assert.ok(!JSON.stringify(result).includes('hidden'))
  const conflicts=matrixRows(spec,[...rows,line('5','a'),line('6','a'),line('7','unknown')])!
  assert.equal(conflicts.unmatched,1)
  assert.equal(conflicts.lines[0].cells[1],null)
  assert.equal(matrixRows(spec,[...rows,rows[0]]),null)
  const swapped=matrixFixture({levels:['a','b','c']}).matrix!
  assert.deepEqual(matrixRows(swapped,rows)!.lines[0].cells.map(c=>c?.id),['1','2',undefined])
})

function timelineFixture(timeline: unknown) {
  const object = listView().object
  const fields: Field[] = [
    ...object.fields,
    ...['start','finish','review'].map(key=>({key,label:key,required:false,fieldType:{kind:'dateTime' as const}})),
    {key:'item',label:'Target',required:false,fieldType:{kind:'reference',object:'target'}},
  ]
  const columns=fields.map(f=>f.key).filter(k=>k!=='private')
  const layout='root=Card(['+columns.map(k=>'Paragraph("'+k+'")').join(',')+'])'
  return viewPresentation({key:'v',object:object.key,columns,countByState:false,
    openUi:JSON.stringify({layout,captions:{},timeline})},{...object,fields},[])
}

test('timeline uses only unique projected times and typed, visible references and notes',()=>{
  const valid={at:'start',item:'item',note:'name'}
  const view=timelineFixture([valid])
  assert.deepEqual(view.timeline?.map(p=>[p.at.key,p.item?.key,p.note?.key]),[['start','item','name']])
  for(const bad of [null,{},[],[null],[valid,valid],[{at:'unknown'}],[{at:'name'}],[{...valid,item:'name'}],
    [{...valid,note:'item'}],[{...valid,note:'private'}],[{...valid,note:null}],[{...valid,href:'external'}],
    [valid,{at:'review',note:'name'}],Array(9).fill(valid)]) {
    assert.deepEqual(timelineFixture(bad),{openUi:''})
  }
  assert.equal(timelineFixture(undefined).timeline,undefined)
})

test('record time ordering respects offsets, equal times and an exact boundary without inventing missing dates',()=>{
  const view=timelineFixture([{at:'review'},{at:'finish'},{at:'start'}])
  const values={start:'2027-01-02T08:30:00+08:00',finish:'2027-01-02T01:00:00Z',review:'2027-01-01T20:00:00-05:00'}
  const now=Date.parse('2027-01-02T00:30:00Z')
  const result=(row:Record<string,unknown>)=>timelinePoints(view.timeline!,row,now).map(p=>[p.at.key,p.phase])
  assert.deepEqual(result(values),[['start','past'],['review','next'],['finish','next']])
  for(const missing of [undefined,null,0,'','2027-01-02','2027-01-02T10:00:00','2027-02-30T01:00:00Z']){
    assert.deepEqual(result({start:values.start,finish:values.finish,review:missing}),
      [['start','past'],['finish','next'],['review','unknown']])
  }
  assert.deepEqual(result({}),[['review','unknown'],['finish','unknown'],['start','unknown']])
  assert.deepEqual(timelinePoints(view.timeline!,values,Date.parse(values.finish)).map(p=>p.phase),['past','past','past'])
})

test('a transition needs all projected fields and an allowed choice, never a caption or hidden value', () => {
  const columns = [
    {key:'summary',label:'Note',required:false,fieldType:{kind:'text' as const}},
    {key:'code',label:'Priority',required:false,fieldType:{kind:'choice' as const,options:['a','b','c']}},
  ]
  const note = {kind:'fieldPresent' as const,field:'summary'}
  const choice = {kind:'choiceIn' as const,field:'code',options:['a','c']}
  const both = {kind:'allOf' as const,rules:[note,choice]}
  for (const code of ['a','c']) assert.deepEqual(transitionBlockers(both,columns,{summary:'OK',code}),[])
  for (const code of ['A','b',undefined,['c'],1]) {
    assert.deepEqual(transitionBlockers(both,columns,{summary:'OK',code}),[choice])
  }
  assert.deepEqual(transitionBlockers(both,columns,{}),[note,choice])
  assert.equal(transitionBlockers(both,columns.slice(0,1),{summary:'OK',code:'c'}),null)
  assert.equal(transitionBlockers({...both,rules:[]},columns,{}),null)
  assert.equal(transitionBlockers({...both,rules:[note,note]},columns,{summary:'OK'}),null)
  assert.equal(transitionBlockers({...both,rules:[{...choice,options:['unknown']}]},columns,{code:'unknown'}),null)
  assert.deepEqual(transitionBlockers({kind:'always'},[],{}),[])
  assert.deepEqual(transitionBlockers(note,columns,{summary:'OK'}),[])
})

test('scaled ratios bind only visible count columns and never evaluate code or other metrics',()=>{
  const {object}=listView()
  const source={key:'v',object:object.key,columns:['ref','name'],countByState:false}
  const layout='root=Card([Metric("ref"),Metric("name")])'
  const show=(rates:unknown)=>viewPresentation({...source,openUi:JSON.stringify({layout,captions:{},rates})},object,[])
  const definition={label:'Events per thousand visits',numerator:'ref',denominator:'name',scale:1000,digits:2}
  assert.equal(show([definition]).rates?.[0].denominator.key,'name')
  for (const bad of [{numerator:'private'},{numerator:'name'},{numerator:'missing'},{denominator:'ref'},
    {denominator:'ref/name'},{denominator:'outside'},{label:'<'},{scale:0},{scale:0.1},{scale:1000001},
    {digits:7},{digits:-1},{digits:'2'},{formula:'ref+1'},{href:'next'}]) {
    assert.deepEqual(show([{...definition,...bad}]),{openUi:''})
  }
  for (const bad of [false,{},null,[],[definition,definition],Array(5).fill(definition)]) {
    assert.deepEqual(show(bad),{openUi:''})
  }
  const rate=show([definition]).rates![0]
  const result=(ref:unknown,name:unknown)=>displayRate(rate,{ref,name})
  assert.deepEqual(result('8','2138'),{value:'3.74'})
  assert.deepEqual(result('0','3'),{value:'0.00'})
  assert.deepEqual(result('1','64'),{value:'15.63'})
  assert.deepEqual(result('999999999999999999','1'),{value:'999999999999999999000.00'})
  assert.deepEqual(result('9','0'),{error:'zero'})
  assert.deepEqual(result(undefined,'5'),{error:'missing'})
  assert.deepEqual(result('7',undefined),{error:'missing'})
  for (const bad of [1,-1,'0.2','-1','01','1e3','3 ','4 ms','9999999999999999999','<b>1</b>']) {
    assert.deepEqual(result(bad,'8'),{error:'invalid'})
  }
  assert.deepEqual(displayRate({...rate,scale:100,digits:0},{ref:'1',name:'8'}),{value:'13'})
})

function summaryFixture(changes:Record<string,unknown>={}) {
  const base=listView().object
  const fields:Field[]=[...base.fields,
    {key:'key',label:'Key',required:true,fieldType:{kind:'text'}},
    {key:'logged',label:'Logged',required:true,fieldType:{kind:'dateTime'}},
    {key:'team',label:'Team',required:true,fieldType:{kind:'choice',options:['a','b']}}]
  const object={...base,fields,states:[{key:'new',terminal:false},{key:'old',terminal:true}]}
  const columns=['ref','name','key','logged','team']
  const layout='root=Card(['+columns.map(k=>'Paragraph("'+k+'")').join(',')+'])'
  const rates=[{label:'Share',numerator:'ref',denominator:'name',scale:100,digits:2}]
  const latest={label:'New entries',by:'key',at:'logged',states:['new'],where:{team:['a']},...changes}
  return viewPresentation({key:'test',object:base.key,columns,countByState:false,
    openUi:JSON.stringify({layout,captions:{},rates,latest})},object,[])
}

test('latest totals only bind visible, distinct keys, times, states and option values',()=>{
  assert.equal(summaryFixture().latest?.by.key,'key')
  for (const patch of [{by:'private'},{by:'ref'},{by:'team'},{at:'ref'},{by:'name'},
    {states:[]},{states:['new','new']},{states:['other']},{where:{team:['unknown']}},
    {where:{team:[]}},{where:{key:['a']}},{where:{private:['a']}},{compute:'x()'}]) {
    assert.deepEqual(summaryFixture(patch),{openUi:''})
  }
})

const countRow=(id:string,key:string,ref?:string,name?:string,logged='2027-01-01T00:00:00Z',state='new',team='a')=>
  ({id,state,values:{key,ref,name,logged,team}})

function archiveFixture(patch:Record<string,unknown>={}) {
  const item=listView().object
  const fields:Field[]=[...item.fields,...['id','text'].map(key=>({key,label:key,required:true,fieldType:{kind:'text' as const}})),
    ...['issued','read'].map(key=>({key,label:key,required:false,fieldType:{kind:'dateTime' as const}})),
    {key:'unit',label:'Unit',required:false,fieldType:{kind:'choice',options:['cycles','hours']}},
    {key:'class',label:'Class',required:false,fieldType:{kind:'choice',options:['alpha','beta','gamma']}}]
  const object={...item,fields,states:[{key:'ok',terminal:true},{key:'blocked',terminal:true}]}
  const columns=fields.map(f=>f.key).filter(k=>k!=='private')
  const layout='root=Card(['+columns.map(k=>'Paragraph("'+k+'")').join(',')+'])'
  const latest={label:'Totals',by:'id',at:'read',states:['ok'],where:{},history:{
    label:'History',created:'issued',category:'class',include:['alpha','beta'],body:'text',
    metrics:['ref','name'],limit:2,offsetMinutes:300,...patch}}
  return viewPresentation({key:'test',object:item.key,columns,countByState:false,openUi:JSON.stringify({
    layout,captions:{},latest,rates:[{label:'Ratio',numerator:'ref',denominator:'name',scale:1,digits:1}]
  })},object,[])
}

test('history is opt-in and can only select approved columns, instants and distinct categories',()=>{
  assert.equal(summaryFixture().latest?.history,undefined)
  assert.equal(archiveFixture().latest?.history?.offsetMinutes,300)
  for(const patch of [{category:'ref'},{include:[]},{include:['alpha','alpha']},{include:['missing']},
    {offsetMinutes:845},{limit:0},{limit:2.5},{created:'read'},{body:'private'},{metrics:['private']},
    {metrics:['text']},{metrics:['id']},{metrics:['ref','ref']},{url:'https://example.org'}]){
    assert.deepEqual(archiveFixture(patch),{openUi:''})
  }
})

test('history orders by creation, reads the latest sample and keeps missing counts separate from zero',()=>{
  const spec=archiveFixture().latest!
  const row=(id:string,key:string,day:number,at:number,value?:string,kind='alpha',state='ok')=>({
    id,state,values:{id:key,class:kind,text:'Title '+id,ref:value,private:'never show',
      issued:'2026-12-0'+day+'T00:00:00Z',read:'2027-01-0'+at+'T00:00:00Z'}})
  const rows=[row('a','x',2,1,'4'),row('b','x',2,5,'0'),row('c','y',3,2,undefined,'beta'),
    row('d','z',1,7,'2'),row('e','outside',5,8,'3','gamma')]
  const report=recentRecords(spec,rows)!
  assert.deepEqual(report.entries.map(e=>[e.id,e.samples,e.counts]),[['c',1,[null,null]],['b',2,['0',null]]])
  assert.equal(report.extra,1)
  assert.equal(report.outside,1)
  assert.deepEqual(report.gaps,[])
  assert.equal(JSON.stringify(report).includes('never show'),false)
  assert.deepEqual(recentRecords(spec,[...rows].reverse()),report)
  assert.equal(recentRecords(spec,[...rows,rows[0]]),null)
  const incomplete=row('u','uncertain',3,8,'3','')
  const missing=recentRecords(spec,[{...incomplete,values:{...incomplete.values,issued:''}}])!
  assert.deepEqual(missing.gaps,[{key:'uncertain',id:'u',fields:['issued','class']}])
  const tied=recentRecords(spec,[rows[0],row('tie','x',2,1,'5')])!
  assert.deepEqual(tied.gaps,[{key:'x',id:undefined,fields:['read']}])
  for(const bad of [row('t','x',2,5,'4'),row('t','x',3,6,'5'),row('t','x',2,6,'3','beta'),
    row('t','x',2,6,'4','alpha','blocked'),row('t','x',2,6,'1',''),
    {...rows[1],id:'t',values:{...rows[1].values,read:'bad'}}]){
    const result=recentRecords(spec,[rows[0],rows[1],bad])!
    assert.equal(result.unresolved,1)
    assert.equal(result.entries.length,0)
  }
})

test('compare the latest pair in one unit, independently of sort, missing counts and display rounding',()=>{
  const spec=archiveFixture({unit:'unit'}).latest!
  const row=(id:string,day:number,ref:string,name?:string)=>({id,state:'ok',values:{
    id:'press',text:'Series',class:'alpha',unit:'cycles',ref,name,private:'never show',
    issued:'2026-12-01T00:00:00Z',read:'2027-01-0'+day+'T00:00:00Z'}})
  const first=row('first',1,'5','7'),prev=row('middle',2,'9007199254740995','0'),last=row('newest',3,'2','0')
  const report=recentRecords(spec,[prev,first,last])!
  const pair=report.entries[0].comparison!
  assert.deepEqual(pair,{id:prev.id,at:Date.parse(prev.values.read),unit:'cycles',
    counts:['9007199254740995','0'],delta:['-9007199254740993','0']})
  assert.deepEqual(recentRecords(spec,[last,prev,first]),report)
  assert.equal(JSON.stringify(report).includes('never show'),false)
  const incomplete=recentRecords(spec,[row('past',2,'5'),row('now',3,'8','1')])!.entries[0]
  assert.deepEqual(incomplete.comparison?.delta,['3',null])
  assert.deepEqual(recentRecords(spec,[prev,row('bad',3,'-3','6')])!.entries[0].comparison?.delta,[null,'6'])
  assert.equal(recentRecords(spec,[last])!.entries[0].comparison,undefined)
  const manual=archiveFixture().latest!
  assert.equal(recentRecords(manual,[prev,last])!.entries[0].comparison,undefined)
  assert.deepEqual(recentRecords(manual,[prev,last],undefined,'unit')!.entries[0].comparison,pair)
  for (const unit of ['private','ref','class','issued','absent']) {
    assert.equal(recentRecords(manual,[prev,last],undefined,unit)!.entries[0].comparison,undefined)
    assert.deepEqual(archiveFixture({unit}),{openUi:''})
  }
  const invalid=[
    [{...prev,state:'blocked'}],[prev,{...prev,id:'tie'}],
    ...[{unit:'hours'},{unit:undefined},{unit:'invented'},{text:'Changed'},{issued:undefined},{class:undefined}]
      .map(change=>[{...prev,values:{...prev.values,...change}}])
  ]
  for (const middle of invalid) {
    const current=recentRecords(spec,[first,...middle,last])!.entries[0]
    assert.equal(current.id,'newest')
    assert.equal(current.comparison,null)
  }
  const changed={...last,values:{...last.values,unit:'hours'}}
  assert.equal(recentRecords(spec,[prev,changed],undefined,'class')!.entries[0].comparison,null)
  const blocked=(rows:Parameters<typeof recentRecords>[1])=>recentRecords(spec,rows)!.entries[0].gap
  const missing={...prev,values:{...prev.values,class:undefined,issued:undefined,unit:undefined}}
  assert.deepEqual(blocked([first,missing,last]),{id:prev.id,at:Date.parse(prev.values.read),
    fields:['unit','class','issued'],state:false})
  assert.deepEqual(blocked([prev,{...prev,id:'same instant'},last]),{fields:['read'],state:false})
  assert.deepEqual(blocked([{...prev,state:'blocked'},last]),{id:prev.id,at:Date.parse(prev.values.read),fields:[],state:true})
  assert.deepEqual(blocked([row('empty',1,''),last])?.fields,['ref','name'])
  assert.equal(blocked([prev,last]),undefined)
})

test('compare across the full eligible history before limiting, including ties and exact day boundaries',()=>{
  const spec=archiveFixture().latest!
  const row=(id:string,day:number,ref?:string,kind='alpha')=>({id,state:'ok',values:{
    id,text:'Body '+id,class:kind,ref,name:'0',private:'never show',
    issued:'2027-01-0'+day+'T00:00:00Z',read:'2027-01-08T00:00:00Z'}})
  const rows=[row('first',7),row('latest',6,'0'),row('old',1,'9007199254740993'),
    row('tie',2,'9007199254740993'),row('low',3,'9007199254740992'),row('out',5,'999999999999999999','gamma')]
  const focus={metric:'ref',days:7}
  const report=recentRecords(spec,rows,focus)!
  assert.deepEqual(report.entries.map(r=>r.id),['first','latest'])
  const chart=report.chart!
  assert.deepEqual(chart.newest.map(r=>r.id),['first'])
  assert.deepEqual(chart.bars.map(r=>[r.id,r.value,r.peak]),[
    ['tie','9007199254740993',true],['old','9007199254740993',true]])
  assert.deepEqual([chart.missing,chart.omitted,chart.size,chart.ties],[1,2,5,2])
  assert.equal(chart.start,Date.parse('2027-01-01T00:00:00Z'))
  assert.equal(JSON.stringify(chart).includes('never show'),false)
  assert.deepEqual(recentRecords(spec,[...rows].reverse(),focus)!.chart,chart)
  const narrow=recentRecords(spec,rows,{metric:'ref',days:2})!.chart!
  assert.deepEqual([narrow.size,narrow.missing,narrow.bars[0].value,narrow.bars[0].share],[2,1,'0',0])
  const empty=recentRecords(spec,rows,{metric:'ref',days:1})!.chart!
  assert.deepEqual([empty.bars.length,empty.missing,empty.ties],[0,1,0])
  assert.equal(recentRecords(spec,rows,{metric:'name'})!.chart!.ties,5)
  for(const invalid of [{metric:'private'},{metric:'ref',days:0},{metric:'ref',days:1.5},{metric:'ref',days:Infinity}]){
    assert.equal(recentRecords(spec,rows,invalid)!.chart,null)
  }
})

test('latest totals weight counts once, independent of order, without reviving an older usable value',()=>{
  const {latest,rates}=summaryFixture()
  const rows=[countRow('1','x','2','2'),countRow('2','x','1','2','2027-01-01T01:00:00Z'),
    countRow('3','y','0','98'),countRow('4','z','3','4'),countRow('5','z',undefined,'4','2027-01-02T00:00:00Z'),
    countRow('6','u','7','8',undefined,'old'),countRow('7','other','3','3',undefined,'new','b')]
  for(const input of [rows,[...rows].reverse()]){
    const [result]=latestRates(latest!,rates!,input)!
    assert.deepEqual([result.value,result.a,result.b,result.used],['1.00','1','100',2])
    assert.deepEqual(Object.fromEntries(result.reasons),{'1':'older','2':'used','3':'used','4':'older','5':'missing','6':'excluded','7':'excluded'})
  }
  assert.equal(latestRates(latest!,rates!,[rows[0],rows[0]]),null)
  const big='999999999999999999'
  assert.equal(latestRates(latest!,rates!,[countRow('1','x',big,'2'),countRow('2','y',big,'3')])![0].value,'39999999999999999960.00')
})

test('unorderable, tied and absent readings cannot supply a denominator',()=>{
  const {latest,rates}=summaryFixture()
  const rows=[countRow('1','x','3','4'),countRow('2','x','3','4','2027-01-01T08:00:00+08:00'),
    countRow('3','y','2','2'),countRow('4','y','2','3','bad'),countRow('5','z','1','0'),
    countRow('6','p','1.0','2'),countRow('7','','1','1'),countRow('8','q')]
  const [result]=latestRates(latest!,rates!,rows)!
  assert.deepEqual([result.value,result.a,result.b,result.used],[null,null,null,0])
  assert.deepEqual([...result.reasons.values()],['ambiguous','ambiguous','ambiguous','ambiguous','zero','invalid','ambiguous','missing'])
})

function listView() {
  const fields = ['ref','name','private'].map(key => ({key,label:key,required:true,fieldType:{kind:'text' as const}}))
  return {key:'recent',version:2,countByState:false,object:{key:'event',label:'Events',initial:'new',states:[],fields,transitions:[]},
    actions:[],columns:fields.slice(0,2),rows:['a','b','c'].map(id=>({id,state:'new',origin:undefined,
      values:{ref:id,name:'Name '+id,private:'hidden'}}))}
}

test('compare list membership and projected values independently of row order or the total', () => {
  const view = listView()
  const original = structuredClone(recordList(view, 'company', 'ref', new Set(['a','b'])))!
  assert.deepEqual(Object.keys(original.rows.get('a')!.values), ['ref','name'])
  view.rows.reverse()
  view.rows[2].values.private = 'changed'
  const same = recordList(view, 'company', 'ref', new Set(['b','a']))!
  assert.deepEqual(compareLists(original, same)?.map(i=>i.kind), ['same','same'])
  view.rows[2].id = 'later'
  assert.equal(compareLists(original,recordList(view,'company','ref')!)?.find(i=>i.key==='a')?.kind,'changed')
  view.rows[2].values.name = 'revised'
  view.rows[2].id = 'a'
  const current = recordList(view, 'company', 'ref', new Set(['c','a']))!
  const diff = compareLists(original,current)!
  assert.deepEqual(Object.fromEntries(diff.map(i=>[i.key,i.kind])), {a:'changed',b:'removed',c:'added'})
  assert.equal(diff.find(i=>i.key==='a')!.before?.values.name, 'Name a')
  assert.equal(diff.find(i=>i.key==='a')!.after?.values.name, 'revised')
  assert.equal(compareLists(original,recordList(view,'company','ref',new Set())!)?.filter(i=>i.kind==='removed').length,2)
})

test('open the pinned source only while its exact projected row remains independently visible',()=>{
  const view=listView()
  const original=structuredClone(recordList(view,'company','ref',new Set(['a'])))!
  const before=original.rows.get('a')!
  const match=()=>comparedSource(before,recordList(view,'company',''))
  assert.equal(match(),true)
  view.rows[0].values.private='unseen'
  assert.equal(match(),true)
  view.rows[0].values.name='changed'
  assert.equal(match(),false)
  view.rows[0].values.name='Name a'
  view.rows[0].state='inactive'
  assert.equal(match(),false)
  view.rows[0].state='new'
  view.rows[0].id='another'
  assert.equal(match(),false)
  view.rows[0].id=view.rows[1].id='a'
  assert.equal(match(),false)
  view.rows.splice(0,2)
  assert.equal(match(),false)
})

test('comparison never chooses a different scope, missing reference, duplicate or delivery', () => {
  const view = listView()
  const original = recordList(view,'company','ref')!
  for(const other of [{...view,version:3},{...view,key:'other'},{...view,columns:view.columns.slice(0,1)}]){
    assert.equal(compareLists(original,recordList(other,'company','ref')!),null)
  }
  assert.equal(compareLists(original,recordList(view,'other','ref')!),null)
  assert.equal(compareLists(original,recordList(view,'company','')!),null)
  assert.equal(recordList(view,'company','private'),null)
  assert.equal(recordList(view,'company','ref',new Set(['missing'])),null)
  const delivery = {...view.rows[0],id:'work',origin:{} as never,values:undefined}
  assert.equal(recordList({...view,rows:[...view.rows,delivery]},'company','')!.rows.size,3)
  assert.equal(recordList({...view,rows:[...view.rows,delivery]},'company','',new Set(['work'])),null)
  view.rows[1].values.ref='a'
  assert.equal(recordList(view,'company','ref'),null)
  view.rows[1].values.ref='  '
  assert.equal(recordList(view,'company','ref'),null)
  view.rows[1].id='a'
  assert.equal(recordList(view,'company',''),null)
})

test('a surviving ID keeps its history when keys swap, move or get reused', () => {
  const view = listView()
  const original = recordList(view,'company','ref')!
  view.rows[0].values.ref = 'b'
  view.rows[1].values.ref = 'a'
  const compare = () => compareLists(original,recordList(view,'company','ref')!)!
    .map(({before,after,kind}) => [before?.id,after?.id,kind])
  assert.deepEqual(compare(), [['a','a','changed'],['b','b','changed'],['c','c','same']])
  view.rows[1].id = 'next'
  assert.deepEqual(compare(), [['a','a','changed'],['b',undefined,'removed'],['c','c','same'],[undefined,'next','added']])
  view.rows[0].values.ref = 'other'
  view.rows[1].values.ref = 'b'
  assert.deepEqual(compare(), [['a','a','changed'],['b','next','changed'],['c','c','same']])
})

test('a state transition alone requires review even with identical visible columns', () => {
  const view = listView()
  const original = recordList(view,'company','ref')!
  view.rows[0].state = 'ready'
  const [change] = compareLists(original,recordList(view,'company','ref')!)!
  assert.deepEqual([change.kind,change.before?.state,change.after?.state], ['changed','new','ready'])
  assert.deepEqual(change.before?.values,change.after?.values)
})

function linkedWorkspace(edge = 'contains') {
  const {object} = listView()
  const model = {...object,states:[{key:'new',terminal:false}]}
  const definition = {
    objects:[model,{...model,key:'bundle',label:'Bundle'}],
    views:[model.key,'bundle'].map(key=>({key,object:key,columns:['name'],countByState:false})),
    edges:[{key:edge,from:'bundle',to:model.key,maxTargets:2}]
  }
  const instances = ['a','b','c','set'].map(id=>({
    id,version:2,state:'new',history:[],
    record:{object:id==='set'?'bundle':model.key,values:{name:'Item '+id,private:'never show'},
      links:id==='set'?['b','a'].map(target=>({edge,target})):[]}
  }))
  const views = definition.views.map(({key})=>({key,rows:instances.filter(i=>i.record.object===key)
    .map(i=>({id:i.id,state:i.state,values:{name:i.record.values.name}}))}))
  return {published:2,views,instances,versions:[{revision:2,draft:1,definition}],workflows:{versions:[],runs:[]}} as unknown as Workspace
}

test('a linked state must have a unique live projection in this publication', () => {
  const base = linkedWorkspace()
  base.templates = {paused:[]} as Workspace['templates']
  const columns = [{key:'ref',label:'Origin',required:false,fieldType:{kind:'reference' as const,object:'event'}}]
  const link = {kind:'referenceStateIn' as const,field:'ref',states:['new']}
  const when = {kind:'allOf' as const,rules:[link]}
  const check = (data:Workspace) => {
    const contexts = studioRecords(data,studioViews(data,'reader'))
    const targets = transitionTargets(data,contexts)
    return transitionBlockers(when,columns,{ref:'a'},targets,2)
  }
  assert.deepEqual(check(base),[])
  const targets = transitionTargets(base)
  assert.equal(transitionBlockers(when,columns,{ref:'a'}),null)
  assert.equal(transitionBlockers(when,columns,{ref:'a'},targets,1),null)
  assert.equal(transitionBlockers(when,columns,{ref:'set'},targets,2),null)
  assert.deepEqual(transitionBlockers(when,columns,{},targets,2),[link])
  for (const alter of [
    (d:Workspace)=>d.views.splice(0,1),
    (d:Workspace)=>d.instances[0].version++,
    (d:Workspace)=>d.views[0].rows[0].state='unconfirmed',
    (d:Workspace)=>d.instances.push(d.instances[0]),
    (d:Workspace)=>d.templates.paused.push('a'),
  ]) {
    const data = structuredClone(base)
    alter(data)
    assert.equal(check(data),null)
  }
  base.versions[0].definition.objects[0].states.push({key:'closed',terminal:true})
  base.instances[0].state = base.views[0].rows[0].state = 'closed'
  assert.deepEqual(check(base),[link])
})

test('rechecking entry requires the last recorded transition and its still visible conditions', () => {
  const data = linkedWorkspace()
  data.templates = {paused:[]} as Workspace['templates']
  const ref = {key:'original',label:'Original',required:true,fieldType:{kind:'reference' as const,object:'event'}}
  const rule = {kind:'referenceStateIn' as const,field:'original',states:['new']}
  const step = {key:'enter',from:'new',to:'current',when:{kind:'allOf' as const,rules:[rule]}}
  const model = data.versions[0].definition.objects[1]
  model.states.push({key:'current',terminal:false})
  model.fields.push(ref)
  model.transitions.push(step)
  data.versions[0].definition.views[1].columns.push('original')
  const set = data.instances[3]
  set.state = data.views[1].rows[0].state = 'current'
  set.record.values.original = data.views[1].rows[0].values.original = 'a'
  const gate = {...rule,states:['current'],recheckEntry:true}
  const destination = [{...ref,fieldType:{kind:'reference' as const,object:'bundle'}}]
  const run = () => transitionBlockers({kind:'allOf',rules:[gate]},destination,{original:'set'},
    transitionTargets(data,studioRecords(data,studioViews(data,'reader'))),2)
  assert.equal(run(),null)
  set.history.push({revision:7,author:'author',transition:'enter',state:'current'})
  assert.deepEqual(run(),[])
  data.versions[0].definition.objects[0].states.push({key:'stale',terminal:true})
  data.instances[0].state=data.views[0].rows[0].state='stale'
  assert.deepEqual(run(),[gate])
  data.versions[0].definition.views[1].columns.pop()
  assert.equal(run(),null)
})

test('a past handoff must be the only exact match, including its role, workflow, columns and skill',()=>{
  const step={label:'Decide',workflow:'decide',role:'group',view:'brief',output:'decision',
    fields:['question','constraint'],skill:'review',skillVersion:'3'}
  const current={spec:step,workflow:42}
  const old=[{spec:structuredClone(step)}]
  assert.equal(sameHandoff(current,42,old),true)
  assert.equal(sameHandoff(current,43,old),false)
  assert.equal(sameHandoff(current,42,[]),false)
  assert.equal(sameHandoff(current,42,[...old,...old]),false)
  for (const change of [{label:'Renamed'},{role:'other'},{skillVersion:'2'},{workflow:'other'},
    {fromWorkflow:'another'},{fields:['constraint','question']},{view:'later'},{output:'other'}]) {
    assert.equal(sameHandoff(current,42,[{spec:{...step,...change}}]),false)
  }
})

test('a completed migration keeps the exact source from the original publication, without granting a new action', () => {
  const data = linkedWorkspace()
  const old = structuredClone(data.instances[0])
  old.history.push({author:'reader',transition:'move',revision:3,state:'new'})
  data.instances[0].record.values.name='Changed later'
  data.views[0].rows[0].values.name='Changed later'
  data.instances[0].version=6
  data.published=6
  data.revision=8
  data.versions.push({...structuredClone(data.versions[0]),revision:6,parent:5,draft:5,source:'upgrade'})
  data.templates={origins:[],retired:[],paused:[],jobs:[{
    id:5,phase:'finished',publication:6,closed:8,author:'reader',copies:[],before:[old],
    plan:{local:2,base:1,target:4,choices:[{id:old.id,disposition:'map',state:old.state}]}
  }]}
  data.workflows.runs.push({author:'reader',version:1,result:true,work:{sourceRevision:3,
    request:{version:2,source:old.id,fields:['name'],workflow:1,output:'bundle'},
    artifact:{id:'output',holder:'a',reviewer:'b',approval:'ok',run:'run',fence:1,
      source:{id:old.id,version:2,fields:['name']}}
  }} as unknown as Workspace['workflows']['runs'][number])
  const find=(d:Workspace,user='reader')=>deliveryViews(d,user,studioViews(d,user))
    .find(v=>v.key==='event' && v.version===2)?.rows.find(r=>r.id===old.id)
  assert.deepEqual(find(data)?.values,{name:'Item a'})
  assert.equal(find(data)?.historyRevision,3)
  assert.equal(find(data,'other'),undefined)
  for (const change of [
    (d:Workspace)=>d.templates.jobs[0].phase='active',
    (d:Workspace)=>d.templates.jobs[0].before.push(old),
    (d:Workspace)=>d.templates.jobs[0].plan.choices[0].disposition='keep',
    (d:Workspace)=>d.templates.jobs[0].before[0].version++,
    (d:Workspace)=>d.versions[1].definition.views[0].columns=[],
    (d:Workspace)=>d.versions[1].draft=4,
    (d:Workspace)=>d.instances.push(d.instances[0]),
    (d:Workspace)=>d.templates.jobs[0].before=[]
  ]) {
    const copy=structuredClone(data)
    change(copy)
    assert.equal(find(copy),undefined)
  }
})

test('current references survive two completed unchanged migrations only', () => {
  const data = linkedWorkspace()
  const row = data.instances[3]
  data.published=12
  data.revision=14
  row.version=12
  data.templates={origins:[],retired:[],paused:[],jobs:[]}
  for (const [local,publication] of [[2,6],[6,12]]) {
    const id = publication-1
    data.versions.push({...structuredClone(data.versions[0]),revision:publication,parent:id,draft:id,source:'upgrade'})
    data.templates.jobs.push({id,publication,closed:publication+2,phase:'finished',author:'a',copies:[],
      before:[{...structuredClone(row),version:local}],
      plan:{local,base:1,target:id-1,choices:[{id:row.id,disposition:'map',state:row.state}]}})
  }
  assert.ok(unchangedRecord(data,row,2))
  assert.ok(unchangedRecord(data,row,6))
  assert.ok(unchangedRecord(data,row,12))
  assert.ok(!unchangedRecord(data,row,8))
  for (const change of [
    (d: Workspace)=>d.templates.jobs[0].before[0].record.links.pop(),
    (d: Workspace)=>d.templates.jobs[1].before[0].record.values.name='changed',
    (d: Workspace)=>d.templates.jobs[1].before[0].history.push({revision:8,author:'a',state:'new',transition:'again'}),
    (d: Workspace)=>d.templates.jobs[0].plan.choices[0].disposition='keep',
    (d: Workspace)=>d.templates.jobs[0].phase='reverted',
    (d: Workspace)=>d.templates.jobs[0].closed=11,
    (d: Workspace)=>d.templates.jobs.push(d.templates.jobs[0]),
    (d: Workspace)=>d.templates.jobs[1].plan.local=12,
    (d: Workspace)=>d.versions[2].draft=3,
    (d: Workspace)=>d.templates.paused.push(row.id),
  ]) {
    const copy=structuredClone(data)
    change(copy)
    assert.ok(!unchangedRecord(copy,copy.instances[3],2))
  }
})

function memberFixture() {
  const data=linkedWorkspace('receipts')
  data.templates={paused:[]} as Workspace['templates']
  const definition=data.versions[0].definition
  const target=definition.objects[0]
  target.fields.push({key:'when',label:'Collected',required:false,fieldType:{kind:'dateTime'}})
  const view=definition.views[0]
  view.columns.push('when','ref')
  view.openUi=JSON.stringify({layout:'root=Card([Heading("name"),Badge("when"),Metric("ref")])',
    rates:[{label:'Ratio',numerator:'name',denominator:'ref',scale:1,digits:1}],
    latest:{label:'Last',by:'identity',at:'when',states:['new'],where:{}},
    captions:{states:{new:'Logged'}}})
  target.fields.push({key:'identity',label:'Key',required:false,fieldType:{kind:'text'}})
  view.columns.push('identity')
  for (const item of [...data.views[0].rows,...data.instances.slice(0,3)]) {
    const values='record' in item ? item.record.values : item.values
    values.when='2027-01-01T0'+(item.id==='a'?1:2)+':00:00Z'
    values.identity='same source'
  }
  return data
}

function memberChoices(data:Workspace) {
  const views=studioViews(data,'reader')
  return memberOptions(data,studioRecords(data,views),views[1],data.versions[0].definition.edges[0])
}

test('a declared time groups ordinary links without merging repeated sources or silently replacing a selection',()=>{
  const data=memberFixture()
  const result=memberChoices(data)!
  assert.equal(result.clock,'Collected')
  assert.ok(result.rows.every(row=>!row.excerpt && !row.tag))
  assert.deepEqual(result.groups.map(g=>[g.at,g.ids]),[
    ['2027-01-01T02:00:00Z',['b','c']],['2027-01-01T01:00:00Z',['a']]])
  assert.ok(!JSON.stringify(result).includes('never show'))
  const {definition}=data.versions[0], edge=definition.edges[0], ids=result.groups[0].ids
  const selected=addMembers(new Set(['b']),ids,edge.maxTargets)!
  assert.deepEqual([...selected],['b','c'])
  assert.equal(addMembers(new Set(['a']),ids,edge.maxTargets),null)
  assert.equal(addMembers(new Set(),['b','b'],edge.maxTargets),null)
  const form=new FormData()
  for (const id of selected) form.append('edge:'+edge.key,id)
  const record=createInput(definition,definition.objects[1],form)
  assert.deepEqual(record.links,[{edge:'receipts',target:'b'},{edge:'receipts',target:'c'}])
  data.instances[3].record=record
  data.instances[3].record.values={name:'Item set'}
  assert.deepEqual(reopen(data).groups[0].ids,['b','c'])
  data.instances[2].record.values.when=data.views[0].rows[2].values.when='2027-01-01T02:00:00.0001Z'
  assert.equal(memberChoices(data)!.groups.length,3)
})

test('relationship cards take previews from the published history and choice labels only',()=>{
  const data=memberFixture(), def=data.versions[0].definition, view=def.views[0]
  def.objects[0].fields.push({key:'type',label:'Group',required:false,fieldType:{kind:'choice',options:['paid','free']}},
    {key:'created',label:'Start',required:false,fieldType:{kind:'dateTime'}},
    {key:'body',label:'Text',required:false,fieldType:{kind:'text'}})
  view.columns.push('type','created','body')
  const spec=JSON.parse(view.openUi!)
  spec.latest.history={label:'Samples',created:'created',category:'type',include:['paid'],body:'body',metrics:['ref'],limit:5,offsetMinutes:0}
  spec.captions.options={type:{paid:'Invoice',free:'Gift'}}
  view.openUi=JSON.stringify(spec)
  for (const values of [data.instances[0].record.values,data.views[0].rows[0].values]) {
    values.type='free'
    values.body='Delivery'
  }
  const result=memberChoices(data)!
  assert.deepEqual([result.rows[0].tag,result.rows[0].excerpt],['Gift','Delivery'])
  spec.latest.history.body='private'
  view.openUi=JSON.stringify(spec)
  assert.equal(memberChoices(data),null)
})

test('missing projections and invalid or hidden times cannot silently shorten a time group',()=>{
  for(const change of [
    (d:Workspace)=>d.templates.paused.push('b'),
    (d:Workspace)=>d.instances[1].version++,
    (d:Workspace)=>d.instances.push(d.instances[1]),
    (d:Workspace)=>d.views[0].rows.splice(1,1),
    (d:Workspace)=>d.views[0].rows[1].values.when='different',
    (d:Workspace)=>d.views[0].rows.push(d.views[0].rows[1]),
  ]) {
    const data=memberFixture()
    change(data)
    const result=memberChoices(data)!
    assert.deepEqual(result.groups,[])
    assert.deepEqual(result.rows.map(r=>r.id),['a','c'])
  }
  for(const change of [
    (d:Workspace)=>d.versions[0].definition.views[0].columns=['name'],
    (d:Workspace)=>d.versions[0].definition.views.push({...d.versions[0].definition.views[0],key:'other'}),
    (d:Workspace)=>d.versions[0].definition.edges[0].maxTargets=1,
  ]) {
    const data=memberFixture()
    change(data)
    assert.equal(memberChoices(data),null)
  }
  for(const value of ['',undefined,'2027-02-29T14:17:00Z']){
    const data=memberFixture()
    data.instances[1].record.values.when=data.views[0].rows[1].values.when=value
    const result=memberChoices(data)!
    assert.deepEqual(result.groups,[])
    assert.equal(result.rows[1].at,undefined)
  }
})

test('an output links to every visible list member with its own declared observation time and state',()=>{
  const groups=(data:Workspace)=>{
    const views=studioViews(data,'reader')
    return referenceGroups(data,studioRecords(data,views),views[1],'set')
  }
  const fixture=memberFixture()
  const [group]=groups(fixture)
  assert.equal(group.via,'receipts')
  assert.deepEqual(group.rows?.map(r=>[r.id,r.at,r.state]),[
    ['b','2027-01-01T02:00:00Z','Logged'],['a','2027-01-01T01:00:00Z','Logged']])
  assert.equal(group.clock,'Collected')
  assert.equal(JSON.stringify(group.rows).includes('never show'),false)
  fixture.views[0].rows.reverse()
  assert.deepEqual(groups(fixture)[0].rows,group.rows)
  fixture.versions[0].definition.views[0].columns=['name']
  assert.deepEqual(groups(fixture)[0].rows?.map(r=>r.at),[undefined,undefined])
  const invalid=memberFixture()
  invalid.instances[0].record.values.when=invalid.views[0].rows[0].values.when='2027-02-29T14:17:00Z'
  assert.equal(groups(invalid)[0].rows?.[1].at,undefined)
  for(const change of [
    (d:Workspace)=>d.templates.paused.push('a'),
    (d:Workspace)=>d.instances[0].version++,
    (d:Workspace)=>d.instances.push(d.instances[0]),
    (d:Workspace)=>d.views[0].rows.shift(),
    (d:Workspace)=>d.views[0].rows[0].values.when='different',
    (d:Workspace)=>d.instances[3].record.links[0].target='a',
    (d:Workspace)=>d.views[0].rows.push(d.views[0].rows[0]),
    (d:Workspace)=>d.versions[0].definition.views.push({...d.versions[0].definition.views[0],key:'other'}),
  ]){
    const data=memberFixture()
    change(data)
    assert.equal(groups(data)[0].rows,null)
  }
  const paused=memberFixture()
  paused.templates.paused.push('set')
  assert.deepEqual(groups(paused),[])
})

function relatedFixture(key='anchor') {
  const data=memberFixture()
  const def=data.versions[0].definition
  def.objects[1].fields.push({key,label:'Reference',required:false,fieldType:{kind:'reference',object:'bundle'}})
  def.views[1].columns.push(key)
  const old=structuredClone(data.instances[3]),snapshot=structuredClone(data.views[1].rows[0])
  old.id=snapshot.id='earlier'
  old.record.links[0].target='c'
  data.instances.push(old)
  data.views[1].rows.push(snapshot)
  data.instances[3].record.values[key]=data.views[1].rows[0].values[key]=old.id
  data.instances[0].record.values.identity=data.views[0].rows[0].values.identity='kept'
  return data
}

function comparisonLink(data:Workspace) {
  const views=studioViews(data,'reader')
  return referenceGroups(data,studioRecords(data,views),views[1],'set')[0]?.peer
}

test('compare both saved sets by the declared visible reference and the same member relationship',()=>{
  for (const key of ['anchor','other']) {
    const data=relatedFixture(key)
    const {groups,view}=reopen(data)
    const link=comparisonLink(data)
    assert.deepEqual(link,{key:groups[1].key,match:'identity',label:'Reference'})
    const [now,then]=groups.map(g=>recordList(view,'org',link!.match,new Set(g.ids!))!)
    assert.deepEqual(compareLists(then,now)?.map(c=>[c.before?.id,c.after?.id,c.kind]),
      [['a','a','same'],['c','b','changed']])
    data.views[1].rows.reverse()
    data.instances.reverse()
    assert.deepEqual(comparisonLink(data),link)
  }
})

test('column counts separate replaced IDs, state, missing values and changes in comparable pairs',()=>{
  const view=listView()
  const first=recordList(view,'company','ref',new Set(['a','b']))!
  view.rows[0].id='other'
  view.rows[0].state='complete'
  view.rows[0].values.private='should not count'
  view.rows[1].values.name='0'
  const current=recordList(view,'company','ref')!
  const summary=()=>changedColumns(view,compareLists(first,current)!)
  assert.deepEqual(summary(),{pairs:2,replaced:1,states:1,columns:[
    {key:'ref',label:'ref',changed:0,missing:0},
    {key:'name',label:'name',changed:1,missing:0},
  ]})
  delete first.rows.get('b')!.values.name
  assert.deepEqual(summary().columns[1],{key:'name',label:'name',changed:1,missing:1})
  delete current.rows.get('b')!.values.name
  assert.deepEqual(summary().columns[1],{key:'name',label:'name',changed:0,missing:1})
  assert.equal(changedColumns(view,compareLists(first,recordList(view,'company','ref',new Set(['c']))!)!).pairs,0)
})

test('no automatic match from a title, ambiguous reference, hidden column, stale view, or repeated key',()=>{
  for (const edit of [
    (d:Workspace)=>d.templates.paused.push('earlier'),
    (d:Workspace)=>d.templates.paused.push('c'),
    (d:Workspace)=>d.templates.paused.push('set'),
    (d:Workspace)=>d.instances[4].version--,
    (d:Workspace)=>d.instances[4].record.links.splice(0),
    (d:Workspace)=>d.instances[4].record.links[0].edge='different',
    (d:Workspace)=>d.instances[4].record.links[0].target='a',
    (d:Workspace)=>d.versions[0].source='rollback',
    (d:Workspace)=>d.versions[0].definition.views[1].columns.pop(),
    (d:Workspace)=>d.versions[0].definition.views[0].columns.pop(),
    (d:Workspace)=>d.views[1].rows.pop(),
    (d:Workspace)=>d.instances[3].record.values.anchor=d.views[1].rows[0].values.anchor='set',
    (d:Workspace)=>d.instances[0].record.values.identity=d.views[0].rows[0].values.identity='same source',
    (d:Workspace)=>d.instances[2].record.values.identity=d.views[0].rows[2].values.identity='kept',
    (d:Workspace)=>d.instances[2].record.values.identity=d.views[0].rows[2].values.identity=' ',
    (d:Workspace)=>d.views[0].rows[2].values.identity='mismatch',
    (d:Workspace)=>{
      const def=d.versions[0].definition
      def.objects[1].fields.push({key:'extra',label:'Reference',required:false,fieldType:{kind:'reference',object:'bundle'}})
      def.views[1].columns.push('extra')
      d.instances[3].record.values.extra=d.views[1].rows[0].values.extra='earlier'
    },
  ]) {
    const data=relatedFixture()
    edit(data)
    assert.equal(comparisonLink(data),undefined,String(edit))
  }
})

function reopen(data: Workspace) {
  const copy = JSON.parse(JSON.stringify(data))
  const views = studioViews(copy,'reader')
  const groups = linkedLists(studioRecords(copy,views),views[0])
  return {groups,view:views[0]}
}

test('saved multi-target links recover exact members after reopening, with current projected values only', () => {
  for (const edge of ['contains','renamed']) {
    const data = linkedWorkspace(edge)
    const {groups:[group],view} = reopen(data)
    assert.deepEqual(group.ids,['b','a'])
    assert.equal(group.via,edge)
    assert.equal(group.title,'Item set')
    assert.equal(JSON.stringify(group).includes('never show'),false)
    const base = recordList(view,'company','',new Set(group.ids))!
    data.instances[0].record.values.name = data.views[0].rows[0].values.name = 'New'
    data.instances[3].record.links.reverse()
    const next = reopen(data)
    assert.equal(next.groups[0].key,group.key)
    const changes = compareLists(base,recordList(next.view,'company','')!)!
    assert.deepEqual(changes.map(c=>[c.key,c.kind]),[['a','changed'],['b','same'],['c','added']])
    assert.equal(changes[0].before!.values.name,'Item a')
    data.instances[3].record.links[0].target='c'
    assert.notEqual(reopen(data).groups[0].key,group.key)
  }
})

test('pausing a source or a member invalidates the same saved list in both directions',()=>{
  for(const id of ['a','b','set']){
    const data=memberFixture()
    const views=studioViews(data,'reader')
    const [before]=referenceGroups(data,studioRecords(data,views),views[1],'set')
    const group=reopen(data).groups[0]
    assert.ok(group.ids)
    data.templates.paused.push(id)
    assert.equal(reopen(data).groups.some(g=>g.key===group.key && g.ids),false)
    assert.equal(referenceGroups(data,studioRecords(data,views),views[1],'set').some(g=>g.rows),false)
    assert.equal(before.key,group.key)
    data.templates.paused=[]
    data.instances[3].record.links.reverse()
    assert.equal(reopen(data).groups[0].key,before.key)
    data.instances[3].record.links[0].target='c'
    assert.notEqual(reopen(data).groups[0].key,before.key)
  }
})

test('a scoped creation receipt restores original states from the same immutable publication after reloading',()=>{
  const fixture=memberFixture()
  fixture.revision=13
  fixture.templates.jobs=[]
  const model=fixture.versions[0].definition.objects[0]
  model.initial='new'
  model.states.push({key:'review',terminal:false},{key:'done',terminal:true})
  model.transitions=[
    {key:'inspect',from:'new',to:'review',when:{kind:'always'}},
    {key:'accept',from:'review',to:'done',when:{kind:'always'}},
  ]
  const a=fixture.instances[0]
  a.history=[{state:'review',transition:'inspect',author:'reader',revision:6},
    {state:'done',transition:'accept',author:'reader',revision:11}]
  a.state=fixture.views[0].rows[0].state='done'
  const key=reopen(fixture).groups[0].key
  const restore=(data:Workspace,revision=7,version=2,instance='set')=>{
    const views=studioViews(data,'reader')
    return listAtReceipt(data,studioRecords(data,views),views[0],'owner','',key,{revision,version,instance})
  }
  const previous=restore(JSON.parse(JSON.stringify(fixture)))!
  const scoped={instance:'set',version:2,revision:7}
  // A reload loses the command body. Only an original creation can offer a reusable key.
  assert.ok(isListCreation(fixture,scoped))
  assert.equal(isListCreation(fixture,{...scoped,instance:'b'}),false)
  assert.equal(isListCreation(fixture,{...scoped,version:1}),false)
  const updated=structuredClone(fixture)
  const owner=updated.versions[0].definition.objects[1]
  owner.states.push({key:'closed',terminal:true})
  owner.transitions=[{key:'archive',from:'new',to:'closed',when:{kind:'always'}}]
  updated.instances[3].state=updated.views[1].rows[0].state='closed'
  updated.instances[3].history=[{revision:12,author:'reader',transition:'archive',state:'closed'}]
  assert.ok(restore(updated))
  assert.equal(isListCreation(updated,{...scoped,revision:12}),false)
  assert.equal(restore(updated,12),null)
  for (const rev of [11,12]) {
    const duplicated=structuredClone(updated)
    duplicated.instances[3].history[0].revision=rev
    if (rev===12) duplicated.instances[3].history.push({...duplicated.instances[3].history[0]})
    assert.equal(restore(duplicated),null)
  }
  updated.instances[3].history=[]
  assert.equal(restore(updated),null)
  assert.equal(isListCreation(updated,scoped),false)
  const live=recordList(reopen(fixture).view,'owner','',new Set(['a','b']))!
  assert.equal(previous.rows.get('a')?.state,'review')
  assert.equal(restore(fixture,4)?.rows.get('a')?.state,'new')
  assert.equal(restore(fixture,12)?.rows.get('a')?.state,'done')
  const upgraded=structuredClone(fixture)
  upgraded.versions[0].source='upgrade'
  upgraded.versions[0].parent=1
  const original=structuredClone(upgraded.instances[0])
  original.version=1
  original.history=[{state:'old',transition:'previous',author:'reader',revision:1}]
  upgraded.instances[0].history.unshift(...original.history)
  upgraded.templates.jobs=[{id:1,phase:'finished',publication:2,closed:3,before:[original],
    plan:{choices:[{id:'a',disposition:'map',state:'new'}]}} as Workspace['templates']['jobs'][number]]
  assert.equal(restore(upgraded)?.rows.get('a')?.state,'review')
  upgraded.templates.jobs[0].before[0].history[0]={...original.history[0],state:'changed'}
  assert.equal(restore(upgraded),null)
  assert.deepEqual(compareLists(previous,live)?.map(v=>v.kind),['changed','same'])
  assert.ok(!JSON.stringify([...previous.rows]).includes('never show'))
  for(const invalid of [restore(fixture,7,1),restore(fixture,7,2,'a'),restore(fixture,14),
    restore(fixture,2),restore(fixture,11),restore(fixture,7.5)]) assert.equal(invalid,null)
  for(const alter of [
    (d:Workspace)=>d.instances[3].history.push({revision:7,state:'new',transition:'advance',author:'reader'}),
    (d:Workspace)=>d.views[0].rows[0].values.name='mutated',
    (d:Workspace)=>d.instances[3].record.links[0].target='c',
    (d:Workspace)=>d.instances[0].history.reverse(),
    (d:Workspace)=>d.instances[0].history[1].transition='unknown',
    (d:Workspace)=>d.instances[0].history[1].state='review',
    (d:Workspace)=>d.instances[0].history.splice(0),
    (d:Workspace)=>d.templates.paused.push('b'),
    (d:Workspace)=>d.templates.jobs=[{publication:2,phase:'active'} as Workspace['templates']['jobs'][number]],
    (d:Workspace)=>d.templates.jobs=[{publication:2,phase:'finished',closed:9,before:[]} as Workspace['templates']['jobs'][number]],
  ]) {
    const copy=structuredClone(fixture)
    alter(copy)
    assert.equal(restore(copy),null)
  }
})

test('an unavailable, ambiguous, self-referential or over-limit member invalidates the entire saved selection', () => {
  for (const edit of [
    (d:Workspace)=>d.views[0].rows.shift(),
    (d:Workspace)=>d.instances[0].version--,
    (d:Workspace)=>d.views[0].rows.push(d.views[0].rows[0]),
    (d:Workspace)=>d.instances[0].record.values.name='conflict',
    (d:Workspace)=>d.instances[3].record.links[0].target='a',
    (d:Workspace)=>d.instances[3].record.links[0].target='set',
    (d:Workspace)=>d.instances[3].record.links.push({edge:'contains',target:'c'})
  ]) {
    const data = linkedWorkspace()
    edit(data)
    assert.equal(reopen(data).groups[0].ids,null)
  }
})

test('unknown or ambiguous relationships and unavailable owners cannot supply saved selections', () => {
  for (const edit of [
    (d:Workspace)=>d.views.pop(),
    (d:Workspace)=>d.versions[0].definition.views.push(d.versions[0].definition.views[1]),
    (d:Workspace)=>d.instances[3].version++,
    (d:Workspace)=>d.instances.push(d.instances[3]),
    (d:Workspace)=>d.versions[0].definition.edges[0].from='other',
    (d:Workspace)=>d.versions[0].definition.edges[0].maxTargets=1,
    (d:Workspace)=>d.versions[0].definition.edges.push(d.versions[0].definition.edges[0])
  ]) {
    const data = linkedWorkspace()
    edit(data)
    assert.deepEqual(reopen(data).groups,[])
  }
})

test('source markers are restricted to current visible choice columns and their published labels', () => {
  const data = linkedWorkspace()
  const definition = data.versions[0].definition
  const source = definition.views[1]
  definition.objects[1].fields.push({key:'scope',label:'Range',required:false,fieldType:{kind:'choice',options:['some']}})
  data.instances[3].record.values.scope='some'
  assert.deepEqual(reopen(data).groups[0].markers,[])
  data.views[1].rows[0].values.scope='some'
  source.columns.push('scope')
  source.openUi=JSON.stringify({layout:'root=Card([Paragraph("name"),Paragraph("scope")])',captions:{options:{scope:{some:'Limited'}}}})
  assert.deepEqual(reopen(data).groups[0].markers,['Range · Limited'])
})

import { inspectWork, newWorkflow, portableWork, previewWork } from './blueprint/client.ts'

function packageSource() {
  const {object} = listView()
  const step = {view:'entry',role:'team',fields:['ref'],label:'Review',workflow:'run',output:object.key,skill:'read',skillVersion:'1'}
  const definition = {roles:['team'],objects:[object],edges:[],handoffs:[step],
    views:[{key:step.view,object:object.key,columns:['ref'],countByState:false}]}
  const graph = newWorkflow('work')
  graph.key = step.workflow
  Object.assign(graph.nodes[0].action,{role:step.role,goal:'Read',acceptance:'Cite'})
  const current = {graph,revision:5,published:true,base:4,author:'local-only'}
  const version = {revision:2,namespace:'local-only',author:'local-only',source:'published',draft:1,definition}
  return {published:2,versions:[version],workflows:{versions:[current],effects:[],runs:[],schedules:[]}}
}

test('a work export uses the publication, excluding drafts, other graphs and tenant metadata', () => {
  const data = packageSource()
  const current = data.workflows.versions[0]
  const other = {...current,graph:{...current.graph,key:'unrelated'}}
  const stale = structuredClone(current)
  stale.revision = 3
  stale.graph.nodes[0].action.parent = 'local-only'
  data.workflows.versions.push(other,stale,{...stale,published:false,revision:6})
  const pack = portableWork(data)!
  assert.deepEqual(pack,{format:'orbit.work/1',definition:data.versions[0].definition,workflows:[current.graph]})
  assert.equal(JSON.stringify(pack).includes('local-only'),false)
  assert.deepEqual(previewWork(JSON.stringify(pack)),pack)
  assert.equal(previewWork(JSON.stringify(pack.definition)),undefined)
  assert.equal(portableWork({...data,published:null}),null)
  data.workflows.versions.push({...stale,revision:7})
  assert.equal(portableWork(data),null)
})

test('portable reads require the new format, visible fields and a local role with bounded choices', () => {
  const data = packageSource()
  const definition: Version['definition'] = data.versions[0].definition
  const object = definition.objects[0]
  object.fields = [
    {key:'ref',label:'Category',required:true,fieldType:{kind:'choice',options:['one','two']}},
    {key:'private',label:'Notes',required:false,fieldType:{kind:'text'}}
  ]
  const read = {key:'notes',label:'Read',role:'team',view:'entry',service:'catalog',operation:'lookup',
    fields:['ref'],limit:64,choices:[{field:'ref',options:['one']}]}
  definition.reads = [read]
  const pack = portableWork(data)!
  assert.equal(pack.format,'orbit.work/2')
  assert.deepEqual(previewWork(JSON.stringify(pack)),pack)
  assert.equal(previewWork(JSON.stringify({...pack,format:'orbit.work/1'})),null)
  const preview = (reads:unknown) => previewWork(JSON.stringify({...pack,definition:{...definition,reads}}))
  definition.edges=[{key:'basis',from:object.key,to:object.key,maxTargets:1}]
  object.states=[{key:'new',terminal:true}]
  const link={edge:'basis',view:'entry',state:'new'}
  const withLinks=(links:unknown)=>preview([{...read,links}])
  for(const links of [[],[link]]) assert.deepEqual(withLinks(links)?.definition.reads,[{...read,links}])
  for(const links of [null,'basis',[link,link],[{...link,view:'missing'}],[{...link,state:'old'}],
    [{...link,edge:'other'}],[{...link,target:'private'}]]) assert.equal(withLinks(links),null)
  definition.edges.push(...['item','contains'].map(key=>({...definition.edges[0],key})))
  const membership={group:'basis',edge:'contains',fields:['ref']}
  const one=(memberOf:unknown,limit=1,group:unknown=link)=>preview([{...read,limit,links:[group,{...link,edge:'item',memberOf}]}])
  assert.ok(one(membership))
  assert.ok(one(null))
  assert.equal(one(membership,2),null)
  assert.equal(one(membership,1,{...link,memberOf:membership}),null)
  for(const bad of [{group:'item'},{group:'missing'},{edge:'bad'},{fields:[]},{fields:['ref','ref']},
    {fields:['private']},{fields:'ref'},{target:'internal'}]) assert.equal(one({...membership,...bad}),null)
  definition.edges[2].from='unknown'
  assert.equal(one(membership),null)
  definition.edges[0].from='unknown'
  assert.equal(withLinks([link]),null)
  definition.edges=[]
  for (const invalid of [undefined,null,{},[read,read],Array.from({length:65},(_,i)=>({...read,key:'key'+i})),
      ...[{key:'../remote'},{role:'lost'},{view:'missing'},{limit:0},{limit:1.5},{limit:65},
        {service:'http://example.invalid'},{operation:'run()'},{credential:'hidden'},{fields:['private']},
        {fields:['ref','ref']},{choices:[{field:'ref',options:['other']}]},{choices:[...read.choices,...read.choices]},
        {choices:[{field:'ref',options:['one','one']}]},{choices:[{field:'private',options:['one']}]},
        {choices:[{...read.choices[0],token:'hidden'}]}].map(bad=>[{...read,...bad}])]) {
    assert.equal(preview(invalid),null)
  }
  object.fields[1].required=true
  assert.equal(portableWork(data),null)
  definition.reads=[]
  assert.deepEqual(preview([])?.definition.reads,[])
  assert.equal(portableWork(data)?.format,'orbit.work/2')
})

test('missing, foreign, cyclic and malformed graphs never become a valid package preview', () => {
  const pack = portableWork(packageSource())!
  const step = pack.definition.handoffs![0]
  for (const value of [{...pack,format:'orbit.work/2'},{...pack,credential:'secret'},{...pack,workflows:[]},
      {...pack,workflows:[null]}, {...pack,definition:{...pack.definition,objects:[null]}},
      {...pack,definition:{...pack.definition,objects:[{...pack.definition.objects[0],fields:[{key:'ref',label:{}}]}]}},
      ...[{fromWorkflow:step.workflow},{fromWorkflow:'other'},{role:'other'},{label:{}},{fields:['hidden']}]
      .map(change=>({...pack,definition:{...pack.definition,handoffs:[{...step,...change}]}}))]) {
    assert.equal(previewWork(JSON.stringify(value)),null)
  }
  for (const change of [{parent:'local-only'},{blockers:['other']},{role:'other'},{failed:'done'}]) {
    const data = packageSource()
    Object.assign(data.workflows.versions[0].graph.nodes[0].action,change)
    assert.equal(portableWork(data),null)
  }
})

test('a package cannot choose between two current definitions or two latest publications of one workflow',()=>{
  const data=packageSource()
  const current=data.workflows.versions[0]
  data.workflows.versions.push(structuredClone(current))
  assert.equal(portableWork(data),null)
  assert.equal(workFlows(data.workflows.versions).length,0)
  data.workflows.versions.unshift({...current,revision:7})
  assert.ok(portableWork(data))
  data.versions.push(structuredClone(data.versions[0]))
  assert.equal(portableWork(data),null)
})

test('the preview and the final submission reject a bad package at the same pointer before transport',async()=>{
  const original=portableWork(packageSource())!
  let calls=0
  const client=blueprintClient('actor','org',new AbortController().signal,async (_url,init)=>{
    calls++
    assert.equal(new Headers(init?.headers).get('Idempotency-Key'),'original')
    assert.deepEqual(JSON.parse(String(init?.body)).change.package,original)
    return Response.json({version:4,revision:4,instance:null})
  })
  const cases:[string,(pack:typeof original)=>void][]=[
    ['/format',p=>Object.assign(p,{format:'unsupported'})],
    ['/definition/roles/1',p=>p.definition.roles!.push('team')],
    ['/definition/objects/0/fields/1/key',p=>p.definition.objects[0].fields[1].key='ref'],
    ['/definition/objects/0/fields/0/fieldType/script',p=>Object.assign(p.definition.objects[0].fields[0].fieldType,{script:'not executable'})],
    ['/definition/objects/0/fields/0/required',p=>Object.assign(p.definition.objects[0].fields[0],{required:'yes'})],
    ['/definition/views/0/openUi',p=>Object.assign(p.definition.views[0],{openUi:{token:'untrusted'}})],
    ['/definition/views/0/columns/1',p=>p.definition.views[0].columns.push('ref')],
    ['/definition/handoffs/0/approval',p=>Object.assign(p.definition.handoffs![0],{approval:'untrusted'})],
    ['/definition/handoffs/0/fromWorkflow',p=>p.definition.handoffs![0].fromWorkflow='run'],
    ['/definition/handoffs/0/fields/0',p=>p.definition.handoffs![0].fields=['private']],
    ['/definition/handoffs/0/output',p=>p.definition.objects[0].fields[1].fieldType={kind:'reference',object:'event'}],
    ['/definition/reads/0/keyId',p=>{
      p.format='orbit.work/2'
      p.definition.reads=[Object.assign({key:'r',label:'Read',service:'api',operation:'read',role:'team',
        view:'entry',fields:['ref'],choices:[],limit:1},{keyId:'untrusted'})]
    }],
    ['/workflows/0/limits/budgetMinor',p=>p.workflows[0].limits.budgetMinor=Number.MAX_SAFE_INTEGER+1],
    ['/workflows/0/nodes/1/key',p=>p.workflows[0].nodes[1].key='begin'],
    ['/workflows/0/nodes/0/action/key~1~0',p=>p.workflows[0].nodes[0].action['key/~']='untrusted'],
    ['/workflows/0/nodes/0/action/parent',p=>p.workflows[0].nodes[0].action.parent='untrusted'],
    ['/workflows/0/nodes/0/action/goal',p=>Object.assign(p.workflows[0].nodes[0].action,{goal:{keyId:'untrusted'}})],
  ]
  const submit=(pack:typeof original)=>client.commit({key:'original',
    body:{expectedRevision:0,change:{kind:'installWork',package:pack}}})
  for(const [path,mutate] of cases){
    const pack=structuredClone(original)
    mutate(pack)
    const result=inspectWork(JSON.stringify(pack))
    assert.equal(result.pack,null,path)
    assert.deepEqual(result.problem,{path,code:'invalid_work_package'})
    await assert.rejects(submit(pack),(error:unknown)=>error instanceof BlueprintError &&
      error.status===422 && error.problems[0].path==='/change/package'+path)
  }
  assert.equal(calls,0)
  assert.equal((await submit(original)).version,4)
  assert.equal(calls,1)
})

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

test('blank, template and dialogue preserve the goal, source, constraints and unknown estimates', () => {
  const data = new FormData()
  for (const [name, value] of Object.entries({ mode: 'blank', mission: 'Consult', product: 'Report',
    customers: '企业，学校, 社区', currency: 'SGD', jurisdiction: 'SG', timezone: 'Asia/Singapore', budgetMinor: '5000',
    reserved: 'Sign', requestedPermissions: 'read,write', allowedPermissions: 'read', instruction: 'Add review' })) {
    data.set(name, value)
  }
  const version: Version = { revision: 3, namespace: 'a', draft: null, author: 'creator', source: 'codex', definition: sampleDefinition(false) }
  assert.equal(planRequest(data, version).synthetic, false)
  data.set('synthetic', 'on')
  const blank = planRequest(data, version)
  assert.equal(blank.base, null)
  assert.equal(blank.instruction, null)
  assert.deepEqual(blank.goal.customers, ['企业','学校','社区'])
  data.set('mode', 'template')
  assert.deepEqual(planRequest(data, version), { ...blank, mode: 'template', base: 3 })
  data.set('mode', 'dialogue')
  const dialogue = planRequest(data, version)
  assert.deepEqual(dialogue, { ...blank, mode: 'dialogue', base: 3, instruction: 'Add review' })
  const sample = { object: 'plan_order', values: { title: 'Synthetic' }, links: [] }
  assert.deepEqual(planScenario({ request: dialogue, sample }), { sample, estimatedMinor: null, budgetMinor: 5000,
    reviewer: null, qualification: false, requestedPermissions: ['read','write'], allowedPermissions: ['read'], stepLimit: 8 })
  data.set('minMinor', '1000')
  data.set('maxMinor', '3000')
  assert.equal(planScenario({ request: planRequest(data, version), sample }).estimatedMinor, 3000)
})

test('one bounded wait for the exact plan returns a draft without publishing or polling', async () => {
  const paths: string[] = []
  const client = blueprintClient('author', 'org', new AbortController().signal, async (path, init) => {
    assert.equal(init?.method, 'GET')
    assert.equal(new Headers(init.headers).get('X-Orbit-Subject'), 'author')
    paths.push(String(path))
    return Response.json({ job: { id: 1, result: 3 } })
  })
  assert.equal((await client.job(1, true)).job.result, 3)
  assert.deepEqual(paths, ['/api/v1/companies/org/blueprint/plans/1?wait=true'])
})

test('assumptions follow the selected lineage, even if a different branch adds the same words', () => {
  const create = (revision: number, parent: number | null, source: string, assumptions: string[]) =>
    ({ revision, parent, source, plan: { requestId: 1, outline: { assumptions } } }) as Version
  const versions = [
    create(3, null, 'codex', ['A']), create(4, 3, 'manual', ['A', 'B']),
    create(5, 3, 'manual', ['B']), create(6, 4, 'published', ['A', 'B']),
  ]
  assert.equal(assumptionSource(versions, versions[3], 'B').revision, 4)
  assert.equal(assumptionSource(versions, versions[3], 'A').revision, 3)
})

test('preview uses the selected company and a vote carries the original run and activation', async () => {
  const graph = workflowExample('purchase', true)
  const sample = { graph, input: { amountMinor: 1000, values: { brief: 'synthetic' } }, events: [] }
  const action = { kind: 'signal', run: 'old', activation: 3, key: 'branch-a', signal: { kind: 'vote', branch: 'check', approved: false } } as const
  const client = blueprintClient('admin', 'org/a', new AbortController().signal, async (path, init) => {
    const headers = new Headers(init?.headers)
    assert.equal(headers.get('X-Orbit-Subject'), 'admin')
    const write = headers.has('Idempotency-Key')
    assert.equal(path, '/api/v1/companies/org%2Fa/blueprint' + (write ? '' : '/flows/preview'))
    assert.deepEqual(JSON.parse(String(init?.body)), write
      ? { expectedRevision: 12, change: { kind: 'flow', action } } : sample)
    return Response.json(write ? { revision: 13, version: 4, instance: 'old' } : { result: null })
  })
  assert.equal((await client.previewFlow(sample)).result, null)
  assert.equal((await client.commit({ key: 'vote-once', body: { expectedRevision: 12, change: { kind: 'flow', action } } })).version, 4)
})

test('brief permits one revision and keeps customer confirmation separate from Guild completion', () => {
  const graph = workflowExample('brief', false)
  const step = (key: string) => graph.nodes.find(n => n.key === key)!.action
  assert.equal(step('begin').role, 'author')
  assert.equal(step('verify').role, 'reviewer')
  assert.equal(step('verify').rejected, 'revise')
  assert.equal(step('revise').completed, 'recheck')
  assert.equal(step('recheck').rejected, 'refused')
  assert.equal(step('recheck').completed, 'confirm')
  assert.equal(step('confirm').kind, 'wait')
  assert.equal(step('confirm').next, 'done')
})

test('daily and numbered triggers keep wall time, zone and original input across versions', () => {
  const form = new FormData()
  const input = { amountMinor: 8, values: { brief: 'synthetic' } }
  for (const [k, v] of Object.entries({ trigger: 'daily', zone: 'America/New_York', days: '3', first: '2030-11-02', time: '01:30' })) form.set(k, v)
  assert.deepEqual(workflowStart(18, input, form), { kind: 'schedule', version: 18, input,
    calendar: { zone: 'America/New_York', first: '2030-11-02', hour: 1, minute: 30, days: 3 } })
  form.set('key', 'request')
  form.set('sequence', '3')
  for (const trigger of ['manual', 'event', 'callback']) {
    form.set('trigger', trigger)
    assert.deepEqual(workflowStart(18, input, form), { kind: 'start', version: 18, input, trigger, key: 'request', sequence: trigger === 'manual' ? null : 3 })
  }
})

test('upgrade selects the immutable origin and sends a complete explicit mapping without defaulting missing rows', async () => {
  const data = { published: 4, versions: [{ revision: 1 }, { revision: 2, parent: 1 }, { revision: 3, parent: 2 },
    { revision: 4, parent: 3 }, { revision: 6 }], templates: { jobs: [] }, instances: [{ id: 'x' }, { id: 'y' }, { id: 'z' }] } as unknown as Workspace
  assert.equal(sourceRevision(data), 1)
  const form = new FormData()
  form.set('mode-x', 'keep')
  form.set('mode-y', 'map')
  form.set('state-y', 'pending')
  form.set('rename-y', '{"old":"heading"}')
  form.set('fill-y', '{"reviewer":"audit"}')
  assert.throws(() => migrationPlan(data, form), /missing_instance/)
  form.set('mode-z', 'pause')
  const plan = migrationPlan(data, form)
  assert.deepEqual(plan, { base: 1, local: 4, target: 6, choices: [
    { id: 'x', disposition: 'keep' }, { id: 'y', disposition: 'map', state: 'pending', rename: { old: 'heading' }, fill: { reviewer: 'audit' } },
    { id: 'z', disposition: 'pause' }] })
  const client = blueprintClient('admin', 'a', new AbortController().signal, async (path, init) => {
    assert.equal(path, '/api/v1/companies/a/blueprint/upgrades/preview')
    assert.equal(new Headers(init?.headers).has('Idempotency-Key'), false)
    assert.deepEqual(JSON.parse(String(init?.body)), plan)
    return Response.json({ affected: 1 })
  })
  assert.equal((await client.previewUpgrade(plan)).affected, 1)
  data.templates.jobs.push({ phase: 'finished', publication: 8, id: 7, author: 'admin', plan, closed: 9, before: [], copies: [] })
  data.published = 8
  assert.equal(sourceRevision(data), 6)
})

test('decision preview preserves explicit null and only the original server binding is returned on a vote', async () => {
  const graph = workflowExample('decision', true)
  const table = graph.nodes[0].action.table!
  assert.equal(table.rows[0].ceiling, table.rows[1].minimum)
  assert.deepEqual(table.rows.map(r => r.verdict.kind), ['permit','review'])
  const sample = {graph,at:123,input:{values:{brief:'sample'},amountMinor:1000,facts:{risk:null}},events:[]}
  const binding = {subject:'requester',object:'invoice',run:'r',action:'order',digest:'server-digest',amountMinor:1000,deadline:200,step:'begin',activation:1,version:2}
  const client = blueprintClient('reviewer','org',new AbortController().signal,async(path,init)=>{
    const body = JSON.parse(String(init?.body))
    if(String(path).endsWith('/preview')){
      assert.deepEqual(body,sample)
      return Response.json({decisions:[{binding}]})
    }
    const action=body.change.action
    assert.equal(action.run,'r')
    assert.equal(action.activation,1)
    if(action.kind==='signal')assert.deepEqual(action.signal,{kind:'decide',reply:{binding,seat:0,approved:true}})
    else assert.equal(action.kind,'revoke')
    return Response.json({version:2,revision:body.expectedRevision+1})
  })
  const original = (await client.previewFlow(sample)).decisions[0].binding
  await client.commit({key:'answer',body:{expectedRevision:3,change:{kind:'flow',action:{kind:'signal',run:'r',activation:1,key:'one',signal:{kind:'decide',reply:{binding:original,seat:0,approved:true}}}}}})
  await client.commit({key:'stop',body:{expectedRevision:4,change:{kind:'flow',action:{kind:'revoke',run:'r',activation:1}}}})
})

test('effect commands keep one business key, separate transport replays and no client proof', async () => {
  const operation='original'
  const seen:string[]=[]
  const client=blueprintClient('admin','one',new AbortController().signal,async (path,init)=>{
    assert.equal(path,'/api/v1/companies/one/blueprint')
    const key=new Headers(init?.headers).get('Idempotency-Key')!
    seen.push(key)
    const body=JSON.parse(String(init?.body))
    assert.equal(body.change.action.kind,'effect')
    assert.equal(body.change.action.request.key,operation)
    assert.equal('proof' in body.change.action.request,false)
    assert.equal('amountMinor' in body.change.action.request,false)
    assert.deepEqual(body.change.action.request.funding,key==='funded'?{period:202701,currency:'SGD',reservation:'cap-A'}:undefined)
    return Response.json({instance:'r',revision:body.expectedRevision+1,version:2})
  })
  const send=(op:Pending)=>client.commit(op)
  const original:Pending={key:'prepare',body:{expectedRevision:3,change:{kind:'flow',action:{kind:'effect',request:{kind:'prepare',key:operation,owner:'finance',run:'r'}}}}}
  assert.deepEqual(await send(original),await send(original))
  await send({key:'execute',body:{expectedRevision:4,change:{kind:'flow',action:{kind:'effect',request:{kind:'recover',key:operation}}}}})
  await send({key:'repair',body:{expectedRevision:7,change:{kind:'flow',action:{kind:'effect',request:{kind:'compensate',key:operation,reason:'adjust'}}}}})
  assert.deepEqual(seen,['prepare','prepare','execute','repair'])
  await send({key:'funded',body:{expectedRevision:8,change:{kind:'flow',action:{kind:'effect',request:{
    kind:'prepare',key:operation,owner:'finance',run:'r',funding:{period:202701,currency:'SGD',reservation:'cap-A'},
  }}}}})
})

test('desk fetches a new no-store projection after reconnect and rejects subject, scope and field drift',async()=>{
  const inbox={key:'release',topic:'review',due:130,closed:false,escalated:false}
  const original={issuer:'trusted',subject:'self',organizationId:'one',role:'member',revision:null,layoutVersion:4,admin:null,panels:['inbox'],inbox:[inbox],activities:[]}
  let response:unknown=original
  const session=blueprintClient('self','one',new AbortController().signal,async(path,init)=>{
    assert.equal(path,'/api/v1/companies/one/blueprint/desk')
    assert.equal(init?.cache,'no-store')
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'self')
    return Response.json(response)
  })
  assert.deepEqual(await session.desk(),original)
  for(const patch of [{role:'viewer'},{admin:{}},{organizationId:'two'},{subject:'another'},{activities:[{run:'private'}]}]){
    response={...original,...patch}
    await assert.rejects(session.desk(),/account_changed/)
  }
  response={...original,role:'viewer',layoutVersion:8,inbox:[]}
  assert.deepEqual(await session.desk(),response)
})

test('a desk subscription consumes one change and stops on an unchanged cursor, denial or identity drift',async()=>{
  const previous={issuer:'trusted',cursor:'a'.repeat(43)}
  const review={object:'meeting-one',action:'orders',responsible:'owner',decision:'deliver',canReview:true}
  const fresh={issuer:'trusted',cursor:'b'.repeat(43),organizationId:'one',subject:'manager',role:'member',activities:[],
    admin:null,revision:null,inbox:[{key:'one',review}]}
  let next:unknown=fresh, status=200, requests=0
  const controller=new AbortController()
  const session=blueprintClient('manager','one',controller.signal,async(path,init)=>{
    assert.equal(path,'/api/v1/companies/one/blueprint/desk?after='+previous.cursor)
    assert.equal(init?.signal,controller.signal)
    assert.equal(init?.cache,'no-store')
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'manager')
    ++requests
    return Response.json(next,{status})
  },false)
  assert.deepEqual(await session.desk(previous),fresh)
  next={...fresh,cursor:previous.cursor}
  await assert.rejects(session.desk(previous),/desk_unconfirmed/)
  for(const change of [{issuer:'another'},{subject:'owner'},{organizationId:'two'},{role:'viewer'},
    {inbox:[{key:'two',review}]},{inbox:[{key:'one',review:{...review,responsible:'manager'}}]}]){
    next={...fresh,...change}
    await assert.rejects(session.desk(previous),/account_changed/)
  }
  next={error:'expired'}
  status=401
  await assert.rejects(session.desk(previous),/expired/)
  await assert.rejects(session.desk({...previous,cursor:'bad&after=x'}),/invalid_cursor/)
  assert.equal(requests,9)
})

test('desk joins only same-tenant observations to the original activation and excludes drafts and private fields', async()=>{
  const identity={issuer:'trusted',subject:'self',organizationId:'one'}
  const view={...identity,role:'admin',admin:{agenda:[],versions:[]},inbox:[],panels:['details','organization'],activities:[
    {run:'r',step:'done',activation:3,entries:[{step:'begin',activation:1},{step:'revise',activation:2}]}
  ]}
  const observed={key:'flow-r-1',run:'r',step:'begin',attempt:1,workspaceId:'w',ticket:'wrk_one',revision:8,
    observedAt:180,status:'waiting',assignee:{type:'agent',id:'u'},blockedBy:['wrk_other'],waitingFor:'review',dueAt:null}
  const older={...observed,key:'flow-r-2',attempt:2,step:'revise',ticket:'wrk_two',observedAt:null}
  const active={nodes:[{id:'d',kind:'office',label:'North'}],edges:[]}
  let replace:Record<string,unknown>={}
  const seen:string[]=[]
  const session=blueprintClient('self','one',new AbortController().signal,async(path,init)=>{
    assert.equal(init?.method,'GET')
    assert.equal(init?.cache,'no-store')
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'self')
    seen.push(String(path))
    if(String(path).endsWith('/desk'))return Response.json(view)
    if(String(path).endsWith('/chart'))return Response.json({...identity,version:5,at:200,active,draft:{key:'private'}})
    return Response.json({...identity,tickets:[{...observed,question:'private',leaderId:'private'},older,
      {...observed,key:'flow-r-3',attempt:3},{...observed,step:'wrong'},{...observed,run:'foreign'}],...replace})
  },false)
  const result=await session.desk()
  assert.deepEqual(seen.sort(),['/api/v1/companies/one/blueprint/desk','/api/v1/companies/one/chart','/api/v1/companies/one/dispatches'])
  assert.deepEqual(result.chart,{version:5,at:200,active})
  assert.deepEqual(result.observations,[observed])
  assert.equal(JSON.stringify(result).includes('private'),false)
  for(const patch of [{subject:'other'},{issuer:'untrusted'},{organizationId:'two'}]){
    replace=patch
    await assert.rejects(session.desk(),/account_changed/)
  }
})

test('an absent optional route requires a fresh desk read, and secondary denials discard the admin view',async()=>{
  let status=404
  let count=0
  const initial={issuer:'a',subject:'self',organizationId:'one',role:'admin',admin:{agenda:[],versions:[]},inbox:[],panels:['organization'],activities:[]}
  const viewer={...initial,admin:null,role:'viewer'}
  const session=blueprintClient('self','one',new AbortController().signal,async(path)=>{
    if(String(path).endsWith('/desk'))return Response.json(++count===2?viewer:initial)
    return Response.json({error:'denied'},{status})
  })
  assert.deepEqual(await session.desk(),viewer)
  for(status of [401,403,409,503])await assert.rejects(session.desk(),/denied/)
})

test('one editable charter model varies seats, rules and holdings without borrowing current admin rights',()=>{
  const people=['a','b','c']
  const templates=(['sole','partners','board'] as const).map(model=>foundingTerms(model,people,'r'))
  assert.deepEqual(templates.map(c=>c.assemblies[0].seats.length),[1,2,3])
  assert.deepEqual(templates.map(c=>c.assemblies[0].procedure.weighted),[true,true,false])
  assert.deepEqual(templates.map(c=>c.holdings.reduce((n,h)=>n+h.units,0)),[100,100,100])
  for(const doc of templates){
    assert.equal(doc.legalBasis,'')
    assert.equal(doc.articles.find(c=>c.action==='amend')?.limit,'reserved')
    assert.equal(doc.articles.find(c=>c.action==='sign')?.assembly,null)
    assert.equal(doc.assemblies[0].seats.includes(doc.reviewer),false)
  }
})

test('governance recovers a dropped response by exact motion, revision and original key and rejects unrelated history',async()=>{
  const sent:string[]=[]
  const snapshot={issuer:'trusted',subject:'self',organizationId:'company',revision:9,active:4,at:100}
  let view=snapshot
  const client=blueprintClient('self','company',new AbortController().signal,async(url,init)=>{
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'self')
    assert.equal(init?.cache,'no-store')
    if(init?.method==='GET'){
      assert.equal(url,'/api/v1/companies/company/blueprint/governance?at=100')
      return Response.json(view)
    }
    assert.equal(url,'/api/v1/companies/company/blueprint/governance')
    assert.equal(new Headers(init?.headers).get('Idempotency-Key'),'same')
    sent.push(String(init?.body))
    if(sent.length===1)throw Error('lost')
    return Response.json({version:7,revision:9,instance:null})
  },false)
  const vote=()=>client.govern('same',8,{kind:'vote',motion:7,principal:'self',choice:'yes'})
  await assert.rejects(vote(),/lost/)
  assert.equal((await vote()).revision,9)
  assert.equal(sent[0],sent[1])
  assert.deepEqual(JSON.parse(sent[0]),{expectedRevision:8,action:{kind:'vote',motion:7,principal:'self',choice:'yes'}})
  assert.deepEqual(await client.governance(100),snapshot)
  for(const change of [{subject:'other'},{organizationId:'other'},{at:101}]){
    view={...snapshot,...change}
    await assert.rejects(client.governance(100),/account_changed/)
  }
})

test('control writes only send requested selectors, reuse the original CAS after loss, and discard cross-account views',async()=>{
  const cmd={expectedRevision:4,edition:4,need:{scope:'orders'},action:{kind:'process' as const,action:'order',grant:'maker',
    entries:[{object:'order-1',amountMinor:10,run:null,emergency:null}]}}
  let calls=0
  let current={issuer:'test',organizationId:'org',subject:'actor',revision:5}
  const client=blueprintClient('actor','org',new AbortController().signal,async(path,init)=>{
    assert.equal(path,'/api/v1/companies/org/blueprint/controls')
    const h=new Headers(init?.headers)
    assert.equal(h.get('X-Orbit-Subject'),'actor')
    if(init?.method==='POST'){
      assert.deepEqual(JSON.parse(String(init.body)),cmd)
      assert.equal(h.get('Idempotency-Key'),'case')
      if(++calls===1)throw Error('lost')
      return Response.json({revision:5,version:4,instance:null})
    }
    return Response.json(current)
  })
  await assert.rejects(client.control('case',cmd),/lost/)
  assert.equal((await client.control('case',cmd)).revision,5)
  assert.deepEqual(await client.controls(),current)
  for(const change of [{subject:'other'},{issuer:''},{subject:'actor',issuer:'test',organizationId:'other'}]){
    current={...current,...change}
    await assert.rejects(client.controls(),/account_changed/)
  }
})

test('live position reads encode only the selector returned by the charter',async()=>{
  const need={scope:'ops & books',node:'desk',version:5,edge:'reports',position:'review',workspace:'w',agent:'e'}
  const client=blueprintClient('actor','org',new AbortController().signal,async(path,init)=>{
    const url=new URL(String(path),'https://example.test')
    assert.equal(url.pathname,'/api/v1/companies/org/blueprint/controls')
    assert.equal(init?.method,'GET')
    assert.deepEqual(JSON.parse(url.searchParams.get('need')!),need)
    assert.equal(new Headers(init?.headers).has('X-Chrono-Expected-Subject'),false)
    return Response.json({error:'duty_unconfirmed'},{status:503})
  },false)
  await assert.rejects(client.controls(need),/duty_unconfirmed/)
})

test('a forecast binds year, revision and parent across preview and recovery',async()=>{
  let view={issuer:'trusted',subject:'me',organizationId:'org',year:2027,revision:6}
  const writes:string[]=[]
  const cmd={expectedRevision:6,edition:4,base:6,plan:{year:2027,demand:3}}
  const c=blueprintClient('me','org',new AbortController().signal,async(path,init)=>{
    const url=new URL(String(path),'https://local.test')
    if(init?.method==='GET'){
      assert.equal(url.search,'?year=2027')
      return Response.json(view)
    }
    const key=new Headers(init?.headers).get('Idempotency-Key')
    assert.deepEqual(JSON.parse(String(init?.body)),cmd)
    if(url.pathname.endsWith('/preview')){
      assert.equal(key,null)
      return Response.json({blocked:['safety']})
    }
    assert.equal(key,'frozen')
    writes.push(String(init?.body))
    if(writes.length===1)throw Error('lost')
    return Response.json({revision:7,version:7,instance:null})
  })
  assert.deepEqual((await c.previewStrategy(cmd)).blocked,['safety'])
  await assert.rejects(c.freeze('frozen',cmd),/lost/)
  assert.equal((await c.freeze('frozen',cmd)).revision,7)
  assert.equal(writes[0],writes[1])
  assert.deepEqual(await c.strategy(2027),view)
  view.year=2026
  await assert.rejects(c.strategy(2027),/account_changed/)
})

test('journal retries keep the controlling charter, year, source event and key, discarding a foreign response',async()=>{
  const calls:string[]=[]
  const view={issuer:'trusted',subject:'me',organizationId:'org',year:2027,revision:12}
  const action={kind:'prepare',input:{instance:'origin',event:'event',entry:{kind:'deliver',sale:9}}}
  const cmd={edition:4,year:2027,expectedRevision:10,action}
  const c=blueprintClient('me','org',new AbortController().signal,async(path,init)=>{
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'me')
    if(init?.method==='GET'){
      assert.equal(path,'/api/v1/companies/org/blueprint/accounting?year=2027')
      return Response.json(view)
    }
    assert.equal(path,'/api/v1/companies/org/blueprint/accounting')
    assert.equal(new Headers(init?.headers).get('Idempotency-Key'),'journal')
    calls.push(String(init?.body))
    if(calls.length===1)throw Error('lost')
    return Response.json({revision:11,version:11,instance:null})
  },false)
  await assert.rejects(c.journal('journal',cmd),/lost/)
  assert.equal((await c.journal('journal',cmd)).revision,11)
  assert.equal(calls[0],calls[1])
  assert.deepEqual(JSON.parse(calls[1]),cmd)
  assert.deepEqual(await c.accounting(2027),view)
  view.organizationId='other'
  await assert.rejects(c.accounting(2027),/account_changed/)
})

test('settlement recovery is the same order and key, never a new bank instruction',async()=>{
  const writes:string[]=[]
  const view={issuer:'trusted',subject:'me',organizationId:'org',year:2027,revision:13,paymentsEnabled:false}
  const cmd={year:2027,edition:4,expectedRevision:12,action:{kind:'send',order:11,account:'alias',party:'supplier',month:1}}
  const c=blueprintClient('me','org',new AbortController().signal,async(path,init)=>{
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'me')
    if(init?.method==='GET'){
      assert.equal(path,'/api/v1/companies/org/blueprint/settlements?year=2027')
      return Response.json(view)
    }
    assert.equal(path,'/api/v1/companies/org/blueprint/settlements')
    assert.equal(new Headers(init?.headers).get('Idempotency-Key'),'original')
    writes.push(String(init?.body))
    if(writes.length===1)throw Error('ack lost')
    return Response.json({revision:13,version:11,instance:null})
  },false)
  await assert.rejects(c.settle('original',cmd),/ack lost/)
  assert.equal((await c.settle('original',cmd)).version,11)
  assert.deepEqual(writes,[JSON.stringify(cmd),JSON.stringify(cmd)])
  assert.deepEqual(await c.settlement(2027),view)
  for(const field of ['subject','organizationId','year','issuer']){
    const before=view[field]
    view[field]=field==='year'?2028:''
    await assert.rejects(c.settlement(2027),/account_changed/)
    view[field]=before
  }
})

test('market actions keep the exact scope and UTC seconds and never infer a grant from an empty expiry', () => {
  const form = new FormData()
  for(const [k,v] of Object.entries({kind:'consent', customer:'alpha', purpose:'service', channel:'mail', evidence:'ref'})) form.set(k,v)
  assert.throws(()=>marketAction(form), BlueprintError)
  form.set('until','2027-01-01T00:00:01')
  const expected = { kind:'consent', customer:'alpha', purpose:'service', channel:'mail', evidence:'ref', until:1798761601 }
  assert.deepEqual(marketAction(form),expected)
  form.set('kind','withdraw')
  assert.deepEqual(marketAction(form),{...expected,until:null})
  form.set('kind','queue')
  assert.deepEqual(marketAction(form),{kind:'queue',customer:'alpha',purpose:'service',channel:'mail'})
  form.set('kind','measure')
  form.set('from','2026-12-31T23:59')
  assert.deepEqual(marketAction(form),{kind:'measure',from:1798761540,until:1798761601})
})
test('capture preserves missing campaign and separation requires another customer without transferring consent', () => {
  const f=new FormData()
  const fields={customer:'buyer',owner:'anne',instance:'src',evidence:'interview'}
  for(const [k,v] of Object.entries({...fields,kind:'capture',segment:'design',due:'2027-01-01T00:00',purpose:'marketing'}))f.set(k,v)
  assert.deepEqual(marketAction(f),{...fields,kind:'capture',segment:'design',due:1798761600,campaign:null})
  f.set('kind','separate')
  f.set('target','new')
  assert.deepEqual(marketAction(f),{...fields,kind:'separate',target:'new',due:1798761600})
})
test('consolidation requires both identities and the exact peer and period, with no retry on denial',async()=>{
  const record={issuer:'test',subject:'me',organizationId:'a',counterparty:'b',year:2027,month:1,eliminated:100}
  let response=record,reads=0
  const client=blueprintClient('me','a',new AbortController().signal,async(path,init)=>{
    assert.equal(path,'/api/v1/companies/a/blueprint/reporting/consolidation?year=2027&month=1&counterparty=b')
    assert.equal(init.method,'GET')
    assert.equal(new Headers(init.headers).get('X-Orbit-Subject'),'me')
    reads++
    return response?Response.json(response):Response.json({error:'not_found'},{status:404})
  },false)
  assert.equal((await client.consolidate(2027,1,'b')).eliminated,100)
  for(const key of ['issuer','subject','organizationId','counterparty','year','month']){
    response={...record,[key]:key==='month'?2:''}
    await assert.rejects(client.consolidate(2027,1,'b'),/account_changed/)
  }
  response=null
  await assert.rejects(client.consolidate(2027,1,'b'),/not_found/)
  assert.equal(reads,8)
})
test('publishing freezes the preview input, recovering with the exact closing key',async()=>{
  let posts=0
  const command={year:2027,month:1,edition:4,expectedRevision:11,checklist:{cutoff:'original'},scenarios:[]}
  const client=blueprintClient('me','a',new AbortController().signal,async(path,init)=>{
    const key=new Headers(init.headers).get('Idempotency-Key')
    assert.deepEqual(JSON.parse(init.body),command)
    if(path.endsWith('/reporting/preview')){
      assert.equal(key,null)
      return Response.json({blocked:['delivery_period']})
    }
    assert.ok(path.endsWith('/reporting'))
    assert.equal(key,'close1')
    if(++posts===1)throw Error('lost')
    return Response.json({revision:12,version:12,instance:null})
  },false)
  assert.deepEqual((await client.previewReport(command)).blocked,['delivery_period'])
  await assert.rejects(client.publishReport('close1',command),/lost/)
  assert.equal((await client.publishReport('close1',command)).revision,12)
})

test('operating reviews bind the organization, year and person before showing measured outcomes',async()=>{
  const identity={issuer:'local',year:2027,subject:'me',organizationId:'acme'}
  let response={...identity}
  const client=blueprintClient('me','acme',new AbortController().signal,async(path,init)=>{
    assert.equal(path,'/api/v1/companies/acme/blueprint/improvement?year=2027')
    assert.equal(new Headers(init.headers).get('X-Orbit-Subject'),'me')
    assert.equal(init.method,'GET')
    return Response.json(response)
  },false)
  assert.deepEqual(await client.improvement(2027),identity)
  for(const k of Object.keys(identity)){
    response={...identity,[k]:k==='year'?2028:''}
    await assert.rejects(client.improvement(2027),/account_changed/)
  }
})

test('a retest submits only the observation and decision and recovers a lost receipt with the same key',async()=>{
  const input={year:2027,edition:4,expectedRevision:10,action:{kind:'study',key:'fix_one',meeting:'Retest',
    lesson:'Refunds rose',decision:'reopen',after:{start:105,end:106,evidence:'export',events:[{event:'x',at:105,revenue:100,refund:30}]}}}
  let writes=0
  const client=blueprintClient('me','acme',new AbortController().signal,async(path,init)=>{
    const key=new Headers(init.headers).get('Idempotency-Key')
    assert.equal(init.method,'POST')
    assert.deepEqual(JSON.parse(init.body),input)
    if(path.endsWith('/improvement/preview')){
      assert.equal(key,null)
      return Response.json({verdict:'reopen',refund:30,revenue:100})
    }
    assert.ok(path.endsWith('/improvement'))
    assert.equal(key,'study-key')
    if(++writes===1)throw Error('lost')
    return Response.json({revision:11,version:11,instance:'run'})
  },false)
  assert.equal((await client.measure(input)).verdict,'reopen')
  assert.equal(writes,0)
  await assert.rejects(client.improve('study-key',input),/lost/)
  assert.equal((await client.improve('study-key',input)).revision,11)
  assert.equal(writes,2)
})

test('sales preserves exact version, UTC dates, decimal-safe minor inputs and the original receipt key', async () => {
  const form = new FormData()
  for(const [k,v] of Object.entries({kind:'propose',type:'amend',agreement:'alpha',customer:'buyer',scope:'report',
    sellerSigner:'seller',buyerSigner:'signer',capacity:'schedule',obligation:'handover',policy:'4',catalog:'7',
    delivery:'2028-01-30T12:00',expires:'2028-01-28T12:00',replaces:'10'})) form.set(k,v)
  for(const mode of ['once','recurring','metered']) {
    form.append('mode',mode)
    form.append('sku','item')
    form.append('quantity','2')
    form.append('periods',mode==='recurring'?'3':'1')
    form.append('discountBps','0')
  }
  const action=salesAction(form)
  assert.equal(action.kind,'propose')
  if(action.kind!=='propose') throw Error()
  assert.equal(action.terms.replaces,10)
  assert.equal(action.terms.delivery,Date.UTC(2028,0,30,12)/1000)
  assert.deepEqual(action.terms.lines.map(x=>x.periods),[1,3,1])
  assert.equal(action.terms.deliverables,undefined)
  form.set('milestones','on')
  for(const id of ['one','two','three']) {
    form.append('milestone',id==='three'?'final':'draft')
    form.append('item',id)
    form.append('standard','approve '+id)
    form.append('prerequisite',id==='three'?'one':'')
    form.append('due','2028-01-29T09:00')
  }
  const milestones=salesAction(form)
  if(milestones.kind!=='propose') throw Error()
  assert.deepEqual(milestones.terms.deliverables?.map(x=>[x.item,x.prerequisite,x.due]),
    ['one','two','three'].map(id=>[id,id==='three'?'one':null,Date.UTC(2028,0,29,9)/1000]))
  for(const n of ['1.1','1e2','9007199254740992','']) {
    form.set('quantity',n)
    assert.throws(()=>salesAction(form),BlueprintError)
  }
  const request=blueprintClient('maker','first/second',new AbortController().signal,async (path,init)=>{
    if(init?.method==='POST'){
      assert.equal(String(path),'/api/v1/companies/first%2Fsecond/blueprint/sales')
      assert.equal(new Headers(init.headers).get('Idempotency-Key'),'offer-a')
      assert.deepEqual(JSON.parse(String(init.body)),{expectedRevision:12,action})
    } else assert.equal(String(path),'/api/v1/companies/first%2Fsecond/blueprint/operations/offer-a')
    return Response.json({revision:13,version:13,instance:'one'})
  })
  const ack=await request.commit({key:'offer-a',body:{expectedRevision:12,change:{kind:'sales',action}}})
  assert.deepEqual(await request.reconcile('offer-a'),ack)
})
test('integrity reads bind the current organization, year and actor and do not persist private submissions',async()=>{
 const input=new FormData()
 for(const [k,v] of Object.entries({kind:'submit',category:'report',handler:'reviewer',evidence:'restricted',identity:'forged',key:'general'})) input.set(k,v)
 const action=integrityAction(input)
 assert.deepEqual(action,{kind:'submit',category:'report',handler:'reviewer',evidence:'restricted'})
 const cmd={year:2027,edition:4,expectedRevision:2,action}
 const scope={organizationId:'acme',subject:'a',issuer:'test',year:2027}
 let data:unknown=scope
 const client=blueprintClient('a','acme',new AbortController().signal,async(url,init)=>{
   assert.equal(init?.cache,'no-store')
   assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'a')
   if(init?.method==='POST'){
      assert.equal(url,'/api/v1/companies/acme/blueprint/integrity')
      assert.equal(new Headers(init.headers).get('Idempotency-Key'),'private')
      assert.deepEqual(JSON.parse(String(init.body)),cmd)
      return Response.json({revision:3,version:3,instance:null})
   }
   assert.equal(url,'/api/v1/companies/acme/blueprint/integrity?year=2027')
   return Response.json(data)
 })
 assert.equal((await client.commitIntegrity('private',cmd)).revision,3)
 assert.deepEqual(await client.integrity(2027),scope)
 for(const wrong of [{organizationId:'other'},{subject:'other'},{issuer:''},{year:2028}]){
    data={...scope,...wrong}
    await assert.rejects(client.integrity(2027),/account_changed/)
 }
})
test('risk assessments preserve unknown, sample failures and time-limited acceptance',()=>{
 const f=new FormData()
 for(const [k,v] of Object.entries({kind:'assess',appetite:'5',key:'risk',applicable:'unknown',evidence:'review',selected:'11',passed:'no',until:'2028-01-01T00:00',residual:'4',treatment:'accept'}))f.set(k,v)
 assert.deepEqual(integrityAction(f),{kind:'assess',key:'risk',appetite:5,applicable:null,evidence:'review'})
 f.set('kind','sample')
 assert.deepEqual(integrityAction(f),{kind:'sample',key:'risk',passed:false,selected:11,evidence:'review'})
 f.set('kind','respond')
 assert.deepEqual(integrityAction(f),{kind:'respond',key:'risk',treatment:'accept',residual:4,until:Date.UTC(2028,0,1)/1000,evidence:'review'})
})

test('delivery preserves the slot, refuses incomplete decisions and never sends a client amount',()=>{
  const f=new FormData()
  for(const [k,v] of Object.entries({kind:'deliver',order:'7',item:'three',step:'reserve',resource:'desk',
    calendar:'shift 2',start:'2028-01-29T08:00',end:'2028-01-29T08:00',minor:'900'})) f.set(k,v)
  assert.throws(()=>salesAction(f),BlueprintError)
  f.set('end','2028-01-29T08:30:04')
  assert.deepEqual(salesAction(f), {kind:'deliver',order:7,step:{kind:'reserve',resource:'desk',item:'three',
    calendar:'shift 2',start:Date.UTC(2028,0,29,8)/1000,end:Date.UTC(2028,0,29,8,30,4)/1000}})
  f.set('step','start')
  f.set('workflow','4')
  assert.deepEqual(salesAction(f),{kind:'deliver',order:7,step:{kind:'start',item:'three',workflow:4}})
  f.set('step','inspect')
  f.set('evidence','check')
  assert.deepEqual(salesAction(f),{kind:'deliver',order:7,step:{kind:'inspect',item:'three',evidence:'check'}})
  f.set('step','respond')
  f.set('signature','proof')
  assert.throws(()=>salesAction(f),BlueprintError)
  for(const choice of ['accept','reject']) {
    f.set('choice',choice)
    assert.deepEqual(salesAction(f),{kind:'deliver',order:7,step:{kind:'respond',item:'three',accepted:choice==='accept',signature:'proof'}})
  }
  f.set('step','handover')
  f.set('serviceOwner','care')
  f.set('documentation','manual')
  assert.deepEqual(salesAction(f),{kind:'deliver',order:7,step:{kind:'handover',serviceOwner:'care',documentation:'manual'}})
})

test('data access checks bind the respondent, copy and period without trusting submitted identity',async()=>{
 const form=new FormData()
 form.set('kind','hold');form.set('reference','case_a');form.set('subject','other')
 assert.deepEqual(privacyAction(form,3),{kind:'hold',id:3,freeze:true,reference:'case_a'})
 form.set('kind','release')
 assert.deepEqual(privacyAction(form,3),{kind:'hold',id:3,freeze:false,reference:'case_a'})
 form.set('kind','withdraw')
 const action=privacyAction(form,3)
 const cmd={year:2027,edition:4,expectedRevision:1,action}
 const client=blueprintClient('a','org',new AbortController().signal,async(url,init)=>{
   if(init?.method==='POST'){
      assert.equal(url,'/api/v1/companies/org/blueprint/privacy')
      assert.equal(new Headers(init.headers).get('Idempotency-Key'),'data')
      assert.deepEqual(JSON.parse(String(init.body)),{...cmd,action:{kind:'withdraw',id:3}})
      return Response.json({revision:2,version:2,instance:null})
   }
   assert.equal(url,'/api/v1/companies/org/blueprint/privacy?year=2027')
   return Response.json({year:2027,issuer:'issuer',subject:'b',organizationId:'org',items:[]})
 })
 await assert.rejects(client.privacy(2027),/account_changed/)
 assert.equal((await client.commitPrivacy('data',cmd)).revision,2)
})

test('evaluation rejects omitted outcomes and preserves unknown cost for one child',async()=>{
 const f=new FormData()
 f.set('kind','evaluate')
 const rows=Array.from({length:32},(_,i)=>({baseline:{id:i+1,output:null,cost:1,ms:40},candidate:{id:i+1,ms:1,cost:null}}))
 f.set('rows',JSON.stringify(rows))
 assert.throws(()=>qualityInput(f,1))
 f.set('kind','measure');f.set('task','child');f.set('actual','')
 const action=qualityInput(f,4)
 assert.deepEqual(action,{kind:'measure',id:4,task:'child',actual:null})
 const cmd={year:2027,edition:4,expectedRevision:6,action}
 const c=blueprintClient('owner','org',new AbortController().signal,async(path,init)=>{
   assert.equal(new Headers(init?.headers).get('Idempotency-Key'),'pilot')
   assert.equal(path,'/api/v1/companies/org/blueprint/quality')
   assert.deepEqual(JSON.parse(String(init?.body)),cmd)
   return Response.json({revision:7,version:7,instance:null})
 })
 assert.equal((await c.commitQuality('pilot',cmd)).revision,7)
})

test('incident handoff cannot forge receiver, effect outcome or authority',async()=>{
 const f=new FormData()
 f.set('kind','signal');f.set('impact','misdirection');f.set('level','1');f.set('customers','aa，bb')
 f.set('effects','source, correction');f.set('key','wrong');f.set('evidence','report')
 f.set('resolved','true');f.set('owner','fake')
 assert.deepEqual(incidentInput(f,'',''),{kind:'signal',key:'wrong',impact:'misdirection',level:1,customers:['aa','bb'],effects:['source','correction'],evidence:'report'})
 f.set('kind','take')
 const action=incidentInput(f,'wrong','old')
 const c=blueprintClient('other','org',new AbortController().signal,async(path,init)=>{
   assert.equal(path,'/api/v1/companies/org/blueprint/incident')
   assert.deepEqual(JSON.parse(String(init?.body)).action,{kind:'take',key:'wrong'})
   assert.equal(new Headers(init?.headers).get('Idempotency-Key'),'shift')
   return Response.json({revision:8,version:8,instance:null})
 })
 assert.equal((await c.commitIncident('shift',{year:2027,edition:4,expectedRevision:7,action})).revision,8)
})

test('subscriber forms bind daily terms and submit only metering facts without payment authority',()=>{
  const f=new FormData()
  for(const [k,v] of Object.entries({kind:'propose',type:'initial',agreement:'cycle',customer:'c',sellerSigner:'s',buyerSigner:'b',
    policy:'2',catalog:'4',scope:'service',obligation:'daily',capacity:'5',delivery:'2028-02-04T00:00',expires:'2027-12-30T00:00',
    subscription:'on',cycleStart:'2028-01-01',trialDays:'1',graceDays:'2',retentionDays:'30',meterSku:'call'})) f.set(k,v)
  for(const id of ['basic','pro']) {
    for(const [k,v] of Object.entries({sku:id,mode:'recurring',quantity:'1',discountBps:'0',periods:'15'})) f.append(k,v)
  }
  const result=salesAction(f)
  if(result.kind!=='propose') throw Error()
  assert.deepEqual(result.terms.subscription,{start:Date.UTC(2028,0,1)/1000,trialDays:1,graceDays:2,autoRenew:false,meterSku:'call',retentionDays:30})
  f.set('milestones','on')
  assert.throws(()=>salesAction(f),BlueprintError)
  for(const [k,v] of Object.entries({kind:'subscription',order:'9',step:'usage',event:'evt',occurred:'2028-01-10T12:34:00',
    units:'3',evidence:'meter ticket',paid:'true',amount:'500'})) f.set(k,v)
  assert.deepEqual(salesAction(f),{kind:'subscription',order:9,step:{kind:'usage',event:'evt',occurred:Date.UTC(2028,0,10,12,34)/1000,units:3,evidence:'meter ticket'}})
  f.set('step','seal')
  assert.deepEqual(salesAction(f),{kind:'subscription',order:9,step:{kind:'seal'}})
  f.set('step','charge')
  assert.throws(()=>salesAction(f),BlueprintError)
})

test('successor requires the same account, year and both explicit organizations',async()=>{
 const f=new FormData()
 for(const [k,v] of Object.entries({kind:'decide',directive:'split',peer:'b',source:'from',destination:'to',permit:'payroll',until:'2100-01-01T00:00:00Z',motion:'12',actor:'forged'}))f.set(k,v)
 assert.equal(lifecycleMotion(2027,8,f),'2027 8 Split b from to payroll 4102444800')
 const action=lifecycleInput(f)
 const terms={peer:'b',source:'from',destination:'to',permit:'payroll',until:4102444800}
 assert.deepEqual(action,{kind:'decide',motion:12,directive:'split',terms})
 const cmd={year:2027,edition:4,expectedRevision:8,action}
 const match={issuer:'i',subject:'owner',organizationId:'a',year:2027,counterparty:'b',terms}
 let result=match
 const c=blueprintClient('owner','a',new AbortController().signal,async(path,init)=>{
   if(init?.method==='POST'){
     assert.equal(path,'/api/v1/companies/a/blueprint/lifecycle')
     assert.equal(new Headers(init.headers).get('Idempotency-Key'),'link')
     assert.deepEqual(JSON.parse(String(init.body)),cmd)
     return Response.json({revision:9,version:9,instance:null})
   }
   assert.equal(path,'/api/v1/companies/a/blueprint/lifecycle/relationship?year=2027&counterparty=b')
   return Response.json(result)
 })
 assert.equal((await c.commitLifecycle('link',cmd)).revision,9)
 assert.deepEqual(await c.relationship(2027,'b'),match)
 for(const change of [{year:2026},{subject:'different'},{counterparty:'c'},{terms:{...terms,peer:'c'}}]){
   result={...match,...change}
   await assert.rejects(c.relationship(2027,'b'),/account_changed/)
 }
})

test('editorial portable guide and scoped writes keep the original key and tenant', async()=>{
  const {starterManual}=await import('./blueprint/client.ts')
  const manual=starterManual(true,false)
  assert.equal(manual.channels.length,2)
  assert.equal(starterManual(false,true).channels.length,1)
  assert.equal('account' in manual.channels[0],false)
  const client=blueprintClient('a','company',new AbortController().signal,async(path,init)=>{
    assert.equal(path,'/api/v1/companies/company/blueprint/editorial')
    if(init?.method==='GET')return Response.json({subject:'b',organizationId:'company',issuer:'issuer'})
    assert.equal(new Headers(init?.headers).get('Idempotency-Key'),'original')
    assert.deepEqual(JSON.parse(String(init?.body)),{expectedRevision:2,action:{kind:'install',manual}})
    return Response.json({revision:3,version:3,instance:null})
  })
  await assert.rejects(client.editorial(),/account_changed/)
  assert.equal((await client.commit({key:'original',body:{expectedRevision:2,change:{kind:'editorial',action:{kind:'install',manual}}}})).revision,3)
})

test('editorial comparisons show the revised content and constraints, not just the version',async()=>{
 const {copyChanges}=await import('./blueprint/client.ts')
 const a={brief:1,replaces:null,channel:'a',column:'brief',link:null,asset:null,body:'42 seats',start:100,end:200}
 assert.deepEqual(copyChanges(a,{...a,replaces:2}),[])
 assert.deepEqual(copyChanges(a,{...a,body:'43 seats',channel:'b',asset:'img',end:250}),['body','asset','channel','end'])
})

test('a sandbox reference alone cannot display confirmation',async()=>{
  const {postStatus}=await import('./blueprint/client.ts')
  const post={stamp:{revision:7,at:1,actor:'x'},reference:'sandbox-7',response:'loseResponse'}
  assert.equal(postStatus(post,[6]),'unknown')
  assert.equal(postStatus(post,[7]),'confirmed')
  assert.equal(postStatus({...post,response:'reject'},[]),'rejected')
})

test('unknown counts stay null and an observed zero stays zero',async()=>{
  const {audienceCount}=await import('./blueprint/client.ts')
  const form=new FormData()
  assert.equal(audienceCount(form,'n'),null)
  for(const entry of ['-1','1.2','4294967296']){form.set('n',entry);assert.throws(()=>audienceCount(form,'n'))}
  form.set('n','0')
  assert.equal(audienceCount(form,'n'),0)
})
test('professional service binds the reference and carries neither a private key nor self-certified outcomes',async()=>{
 const f=new FormData()
 f.set('signature','proof');f.set('qualified','true');f.set('reference','fake');f.set('privateKey','excluded')
 assert.equal((regulatedInput(f,'open','') as {request:{consent:boolean}}).request.consent,false)
 const action=regulatedInput(f,'sign','bound')
 assert.deepEqual(action,{kind:'sign',reference:'bound',signature:'proof'})
 const cmd={year:2027,edition:4,expectedRevision:9,action}
 const c=blueprintClient('owner','org',new AbortController().signal,async(path,init)=>{
   if(init?.method==='POST'){
    assert.equal(path,'/api/v1/companies/org/blueprint/regulated')
    assert.equal(new Headers(init.headers).get('Idempotency-Key'),'signed')
    assert.deepEqual(JSON.parse(String(init.body)),cmd)
    return Response.json({revision:10,version:10,instance:null})
   }
   assert.equal(path,'/api/v1/companies/org/blueprint/regulated?year=2027')
   return Response.json({organizationId:'other',issuer:'issuer',year:2027,subject:'owner'})
 })
 assert.equal((await c.commitRegulated('signed',cmd)).revision,10)
 await assert.rejects(c.regulated(2027),/account_changed/)
})
test('support locks calendar, customer, payment and technical evidence to the server and reconciles a dropped receipt', async () => {
  const f = new FormData()
  for (const [key,value] of Object.entries({
    kind:'open',channel:'phone',reference:'call-1',text:'Customer text',open:'09:00',close:'00:00',
    first:'15',solve:'180',priority:'urgent',holidays:'2027-01-01, 2027-05-01',duty:'2027-01-03',
    customer:'someone',resolved:'true',paid:'true',ticket:'elsewhere',at:'0',
  })) f.append(key,value)
  const action=supportAction(f)
  assert.deepEqual(action,{kind:'open',priority:'urgent',contact:{channel:'phone',reference:'call-1',text:'Customer text'},
    calendar:{open:540,close:1440,first:15,solve:180,holidays:['2027-01-01','2027-05-01'],duty:['2027-01-03']}})
  const paths:string[]=[]
  const client=blueprintClient('current','org/a',new AbortController().signal,async (url,init)=>{
    paths.push(String(url))
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'current')
    if(init?.method==='POST'){
      assert.equal(new Headers(init.headers).get('Idempotency-Key'),'lost-1')
      assert.deepEqual(JSON.parse(String(init.body)),{expectedRevision:9,order:7,incident:'slow',action})
      throw new Error('response lost')
    }
    return Response.json(String(url).endsWith('/7')?[]:{revision:10,version:7,instance:null})
  })
  await assert.rejects(client.commit({key:'lost-1',body:{expectedRevision:9,change:{kind:'support',order:7,incident:'slow',action}}}),/response lost/)
  assert.equal((await client.reconcile('lost-1')).revision,10)
  assert.deepEqual(await client.customer(7),[])
  assert.deepEqual(paths,['/support','/operations/lost-1','/support/7'].map(x=>'/api/v1/companies/org%2Fa/blueprint'+x))
  f.set('kind','reply')
  f.set('wait','on')
  assert.deepEqual(supportAction(f),{kind:'reply',contact:action.contact,wait:true})
  f.set('kind','confirm')
  f.set('signature','proof')
  assert.deepEqual(supportAction(f),{kind:'confirm',signature:'proof'})
  f.set('kind','refund')
  f.set('payment','10')
  assert.deepEqual(supportAction(f),{kind:'refund',payment:10})
  f.set('kind','learn')
  f.set('trial','fix_one')
  assert.deepEqual(supportAction(f),{kind:'learn',trial:'fix_one'})
  f.set('kind','createPayment')
  assert.throws(()=>supportAction(f),BlueprintError)
})

test('consulting sends a scoped action without client-supplied money or facts in the archive',async()=>{
  const {consultingInput}=await import('./blueprint/client.ts')
  const f=new FormData()
  f.set('fact','private')
  f.set('minor','999')
  f.set('method','peerReview')
  f.set('reference','other')
  const action=consultingInput(f,'close')
  assert.deepEqual(action,{kind:'close',method:'peerReview'})
  assert.deepEqual(consultingInput(f,'approveTime','hour01'),{kind:'approveTime',reference:'hour01',overtimeApproval:null})
  f.set('start','2027-01-01T01:00:00Z')
  f.set('end','2027-01-01T02:00:00Z')
  f.set('sku','advice')
  f.set('extra','on')
  assert.deepEqual(consultingInput(f,'log'),{kind:'log',reference:'other',sku:'advice',start:1798765200,end:1798768800,extra:true})
  const cmd={year:2027,edition:4,expectedRevision:10,order:15,action}
  const c=blueprintClient('user','org',new AbortController().signal,async(url,init)=>{
    if(init?.method==='POST'){
      assert.equal(url,'/api/v1/companies/org/blueprint/consulting')
      assert.equal(new Headers(init.headers).get('Idempotency-Key'),'archive')
      assert.deepEqual(JSON.parse(String(init.body)),cmd)
      return Response.json({revision:11,version:11,instance:null})
    }
    assert.equal(url,'/api/v1/companies/org/blueprint/consulting?year=2027')
    return Response.json({organizationId:'org',issuer:'issuer',year:2027,subject:'other'})
  })
  assert.equal((await c.commitConsulting('archive',cmd)).revision,11)
  await assert.rejects(c.consulting(2027),/account_changed/)
})

test('software accepts facts only, reconciles an interrupted commit and rejects a mismatched order',async()=>{
  const form=new FormData()
  const set=(data:Record<string,string>)=>Object.entries(data).forEach(([key,value])=>form.set(key,value))
  const candidate='a'.repeat(64)
  set({kind:'propose',candidate,cohort:'3, 7',baseline:'base',before:'100',errors:'2',minimum:'100',maxErrorBps:'100',order:'3',feedback:'9',
    workflow:'11',sku:'basic',hypothesis:'Response time',risk:'Load',actor:'self',entitled:'true',result:'true'})
  const step=softwareStep(form)
  assert.deepEqual(step,{kind:'propose',plan:{order:3,candidate,cohort:[3,7],baseline:{event:'base',requests:100,failures:2},minimum:100,maxErrorBps:100,feedback:9,
    workflow:11,sku:'basic',hypothesis:'Response time',risk:'Load'}})
  set({before:'99'})
  assert.throws(()=>softwareStep(form),BlueprintError)
  set({before:'100'})
  for (const cohort of ['7','3,3','3,1.2','3,9007199254740992']) {
    set({cohort})
    assert.throws(()=>softwareStep(form),BlueprintError)
  }
  const paths:string[]=[]
  const client=blueprintClient('registered','org/1',new AbortController().signal,async(url,init)=>{
    paths.push(String(url))
    assert.equal(new Headers(init?.headers).get('X-Orbit-Subject'),'registered')
    if(init?.method==='POST'){
      assert.equal(new Headers(init.headers).get('Idempotency-Key'),'version-1')
      assert.deepEqual(JSON.parse(String(init.body)),{expectedRevision:11,step})
      throw new Error('interrupted')
    }
    return Response.json(String(url).endsWith('version-1')?{revision:12,version:12,instance:'run'}:{order:3,release:12,candidate})
  })
  await assert.rejects(client.commit({key:'version-1',body:{expectedRevision:11,change:{kind:'software',step}}}),/interrupted/)
  assert.equal((await client.reconcile('version-1')).revision,12)
  assert.equal((await client.software(3)).candidate,candidate)
  await assert.rejects(client.software(7),BlueprintError)
  assert.deepEqual(paths,['/software','/operations/version-1','/software/3','/software/7'].map(path=>'/api/v1/companies/org%2F1/blueprint'+path))
  set({kind:'inspect',release:'12',test:'suite',ticket:'fake',time:'0'})
  assert.deepEqual(softwareStep(form),{kind:'inspect',release:12,test:'suite'})
  set({kind:'observe',event:'bad',requests:'100',failures:'2'})
  assert.deepEqual(softwareStep(form),{kind:'observe',event:'bad',requests:100,failures:2,order:3,release:12})
  set({kind:'recover',event:'good',failures:'101'})
  assert.throws(()=>softwareStep(form),BlueprintError)
  set({failures:'0',seconds:'100'})
  assert.deepEqual(softwareStep(form),{kind:'recover',release:12,event:'good',requests:100,failures:0})
  set({kind:'followUp',contact:'34'})
  assert.deepEqual(softwareStep(form),{kind:'followUp',release:12,contact:34,order:3})
  set({kind:'decide',reason:'Slow',choice:'unknown'})
  assert.throws(()=>softwareStep(form),BlueprintError)
  set({choice:'stop'})
  assert.deepEqual(softwareStep(form),{kind:'decide',release:12,adopt:false,reason:'Slow'})
  set({kind:'review',correction:'Lower cap'})
  assert.deepEqual(softwareStep(form),{kind:'review',release:12,correction:'Lower cap'})
  set({kind:'deploy'})
  assert.throws(()=>softwareStep(form),BlueprintError)
})

test('switching companies during plan decoding discards the old result and stops follow-up reads', async () => {
  for (const status of [200, 404]) {
    const scope = new AbortController()
    const paths: string[] = []
    const client = blueprintClient('admin', 'a', scope.signal, async path => {
      paths.push(String(path))
      const response = Response.json({}, { status })
      response.json = async () => {
        scope.abort()
        return status === 200 ? { job: { id: 1, result: 3 } } : { error: 'not_found' }
      }
      return response
    })
    await assert.rejects(client.job(1, true), { name: 'AbortError' })
    await assert.rejects(client.load(), { name: 'AbortError' })
    assert.deepEqual(paths, ['/api/v1/companies/a/blueprint/plans/1?wait=true'])
  }
})

test('handoff only offers published fields and selected references, never record contents', () => {
  const definition = sampleDefinition(false)
  const item = definition.objects[0]
  item.fields = [
    { key:'prompt', label:'Question', fieldType:{kind:'text'}, required:true },
    { key:'hidden', label:'Hidden', fieldType:{kind:'text'}, required:true },
    { key:'doc', label:'File', fieldType:{kind:'attachment',media:[],maxBytes:200}, required:false },
    { key:'empty', label:'Absent', fieldType:{kind:'text'}, required:false },
  ]
  definition.views = [{key:'selected',object:item.key,columns:['doc','prompt','empty'],countByState:false}]
  const record = { id:'source', version:7, state:'draft', history:[], record:{ object:item.key,links:[],values:{prompt:'visible',hidden:'private',doc:'sensitive'} } }
  const inputs = workInputs({ revision:7, definition }, [record, {...record,id:'old',version:4}], [], 'owner')
  assert.equal(inputs.length, 1)
  assert.deepEqual(inputs[0].fields.map(f => f.key), ['prompt'])
  assert.equal(JSON.stringify(inputs).includes('private'), false)
  const form = new FormData()
  for (const [field,value] of [['key','a'],['skill','review'],['skillVersion','v1'],['field','prompt']]) form.append(field,value)
  const cmd = workRequest(inputs[0], 12, 'out', form)
  assert.deepEqual(cmd, {kind:'requestWork', request:{source:'source',version:7,workflow:12,fields:['prompt'],
    key:'a',skill:'review',skillVersion:'v1',view:'selected',output:'out'}})
  form.append('field','hidden')
  assert.equal(workRequest(inputs[0],12,'out',form), undefined)
  form.delete('field')
  assert.equal(workRequest(inputs[0],12,'out',form), undefined)
})

test('handoffs use only the initiating account’s completed artifacts and current manual Guild graphs', () => {
  const definition = sampleDefinition(true)
  const type = definition.objects[0]
  definition.views = [{ key:'visible',object:type.key,columns:[type.fields[0].key],countByState:false }]
  const run = { author:'author',result:true,work:{request:{output:type.key,version:3},artifact:{id:'approved'}} }
  const sources = workInputs({revision:3,definition},[], [run, {...run,result:null}, {...run,author:'other'},
    {...run,work:{...run.work,request:{output:type.key,version:2}}}], 'author')
  assert.deepEqual(sources.map(s => s.id), ['approved'])
  const graph = workflowExample('work',false)
  const published = {graph,revision:3,published:true,author:'author',base:null}
  assert.deepEqual(workFlows([published]).map(x => x.revision),[3])
  assert.deepEqual(workFlows([published,{...published,revision:5,graph:{...graph,fields:['raw']}}]),[])
  assert.deepEqual(workFlows([published,{...published,revision:6,published:false}]).map(x=>x.revision),[3])
  assert.deepEqual(workFlows([{...published, graph: workflowExample('brief',true)}]),[])
})
