import assert from 'node:assert/strict'
import test from 'node:test'
import { runnerImport } from 'vite'

// Recognition parity cases are now run in the standalone Rust core.
const { module: { pickSource } } = await runnerImport('./src/importer.ts')
const { module: { recognize, changePage } } = await runnerImport('./src/recognition.ts')
const { module: { dataColumns, preferredSheet, suggestedColumns, columnProblem } } = await runnerImport('./src/tables.ts')
const { module: library } = await runnerImport('./src/banks.ts')
const { module: settings } = await runnerImport('./src/appState.ts')

test('同一轮摘要复用请求，慢响应不覆盖新导入的题库', async () => {
  const requests=[]
  globalThis.window={__TAURI_INTERNALS__:{invoke:()=>new Promise(resolve=>requests.push(resolve))}}
  const old=library.loadBanks()
  const shared=library.loadBanks(false)
  const latest=library.loadBanks()
  assert.equal(requests.length,2)
  requests[1]([{title:'新题库'}])
  await latest
  requests[0]([])
  await Promise.all([old,shared])
  assert.equal(library.banks.value[0].title,'新题库')
})

test('切库和删除只在写入成功后更新摘要，不重新读库', async () => {
  const list=[1,3,2].map(id=>({id,title:String(id)}))
  library.banks.value=list
  const calls=[]
  globalThis.window={__TAURI_INTERNALS__:{invoke:async(name,args)=>{
    calls.push([name,args])
    if(calls.length===2) throw Error('写入失败')
  }}}
  await library.selectBank(2)
  assert.deepEqual(library.banks.value.map(b=>b.id),[2,3,1])
  await assert.rejects(library.removeBank(list[2]),/写入失败/)
  assert.equal(library.banks.value.length,3)
  await library.removeBank(list[2])
  assert.deepEqual(library.banks.value.map(b=>b.id),[3,1])
  assert.deepEqual(calls,[['select_bank',{bank:2}],['remove_bank',{bank:2,title:'2'}],['remove_bank',{bank:2,title:'2'}]])
})

test('快速调整设置只排队最后一次保存', async t => {
  const writes=[]
  let done
  globalThis.isTauri=true
  t.after(()=>{delete globalThis.isTauri})
  globalThis.window={__TAURI_INTERNALS__:{invoke:(_, {value})=>{
    if (!value) return Promise.resolve([false,8,100,true])
    writes.push(value)
    return new Promise(resolve=>{done=resolve})
  }}}
  await settings.initSettings()
  assert.equal(settings.shuffleChoices.value,true)
  const saving=settings.saveSettings()
  settings.autoNext.value=true
  void settings.saveSettings()
  settings.shuffleChoices.value=false
  settings.autoNextDelay.value=0
  await settings.saveSettings()
  assert.deepEqual(writes,[[false,8,100,true]])
  done()
  await new Promise(resolve=>setImmediate(resolve))
  assert.deepEqual(writes[1],[true,0,100,false])
  done()
  await saving
})

const header={headings:['题目','','全部选项','正确答案'],row:0,score:10,columns:['题干','','选项','答案'],samples:[['题目一'],[],['甲;乙'],['A'],['说明']]}
const table={name:'题库',starts:['题目 全部选项 正确答案'],header}
const draft={source:'第 1 行',kind:'单选题',stem:'甲？',choices:['甲','乙'],answer:'A',explanation:''}

test('优先选择有题目的表，空模板不会抢占正文',()=>{
  const empty={...table,header:{...header,score:0,samples:[]}}
  assert.equal(preferredSheet([empty,table],true),1)
  assert.equal(preferredSheet([empty],true),-1)
})

test('稀疏列和延迟出现的示例保持原有列号',()=>{
  const columns=suggestedColumns(header)
  assert.deepEqual(dataColumns(header).map(c=>[c.letter,columns[c.index]]),[['A','题干'],['C','选项'],['D','答案'],['E','']])
  assert.deepEqual(dataColumns(header).at(-1).values,['说明'])
  assert.deepEqual(suggestedColumns({...header,samples:[['甲'],[],['乙']]}),['题干','','选项'])
})

test('手动选择重复、混合或不连续的列时给出提示',()=>{
  assert.match(columnProblem(['题干','答案','','答案']),/B、D/)
  assert.match(columnProblem(['题干','A','C','答案']),/连续/)
  assert.match(columnProblem(['题干','选项','A','B']),/分列/)
  assert.equal(columnProblem(['题干','B','A','答案']),'')
})

const page={total:8349,issues:3,warnings:10,counts:[3611,1868,2867],page:0,pages:1670,filter:'all',
  rows:[[0,{draft,key:0,issue:'',warning:'重复'}],[1,{draft,key:null,issue:'缺少答案',warning:''}]]}

test('两端打开文件只接收第一页，统计来自完整题库',async()=>{
  const source={tables:[table],text:false}
  const bytes=new TextEncoder().encode(JSON.stringify(['粘贴题库',source,5,page]))
  for(const reply of [bytes.buffer,Array.from(bytes)]){
    globalThis.window={__TAURI_INTERNALS__:{invoke(name,{paste}){
      assert.equal(name,'open_source')
      return paste ? reply : null
    }}}
    assert.equal(await pickSource(),undefined)
    const {initial}=await pickSource('表格')
    assert.equal(initial.valid,8346)
    assert.equal(initial.rows[0].draft.answer,'A')
    assert.equal(initial.rows[1].issue,'缺少答案')
    assert.equal(initial.revision,5)
  }
})

test('手动列映射保留空列，翻页不传输题目',async()=>{
  globalThis.window={__TAURI_INTERNALS__:{invoke(name,args){
    if(name==='recognize'){
      assert.deepEqual(args,{revision:5,sheet:2,row:0,columns:header.columns})
      return [6,page]
    }
    assert.equal(name,'preview_page')
    assert.deepEqual(args,{revision:6,filter:'warning',page:1,edit:undefined})
    return [6,{...page,rows:[[203,page.rows[0][1]]]}]
  }}}
  const first=await recognize(5,2,0,['题干',,'选项','答案'])
  const next=await changePage(first.revision,'warning',1)
  assert.equal(next.rows[0].index,203)
})

test('筛选后按原题索引修改，校验失败不切换预览版本',async()=>{
  const current={revision:7,filter:'issue',page:1}
  globalThis.window={__TAURI_INTERNALS__:{invoke(name,args){
    assert.equal(name,'preview_page')
    assert.deepEqual(args,{...current,edit:[33,draft]})
    return '缺少答案'
  }}}
  const edited={...draft,image:'data:image/png;base64,AAAA'}
  await assert.rejects(changePage(current.revision,current.filter,current.page,[33,edited]),/缺少答案/)
  assert.ok(edited.image)
  assert.equal(current.revision,7)
})
