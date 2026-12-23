import assert from 'node:assert/strict'
import test from 'node:test'
import { runnerImport } from 'vite'

// Recognition parity cases are now run in the standalone Rust core.
const { module: { pickSource } } = await runnerImport('./src/importer.ts')
const { module: { recognize, check } } = await runnerImport('./src/recognition.ts')
const { module: { dataColumns, preferredSheet, columnProblem } } = await runnerImport('./src/tables.ts')

const header={row:0,score:10,columns:['题干','','选项','答案'],samples:[['题目一'],[],['甲;乙'],['A'],['说明']]}
const table={name:'题库',rows:[['题目','','全部选项','正确答案']],header}
const draft={source:'第 1 行',kind:'单选题',stem:'甲？',choices:['甲','乙'],answer:'A',explanation:''}

test('优先选择有题目的表，空模板不会抢占正文',()=>{
  const empty={...table,header:{...header,score:0,samples:[]}}
  assert.equal(preferredSheet([empty,table],true),1)
  assert.equal(preferredSheet([empty],true),-1)
})

test('稀疏列和延迟出现的示例保持原有列号',()=>{
  assert.deepEqual(dataColumns(table).map(c=>[c.letter,c.field]),[['A','题干'],['C','选项'],['D','答案'],['E','']])
  assert.deepEqual(dataColumns(table).at(-1).values,['说明'])
})

test('手动选择重复、混合或不连续的列时给出提示',()=>{
  assert.match(columnProblem(['题干','答案','','答案']),/B、D/)
  assert.match(columnProblem(['题干','A','C','答案']),/连续/)
  assert.match(columnProblem(['题干','选项','A','B']),/分列/)
  assert.equal(columnProblem(['题干','B','A','答案']),'')
})

test('取消选文件和粘贴内容走相同本机入口',async()=>{
  const source={tables:[table],text:false}
  globalThis.window={__TAURI_INTERNALS__:{invoke(name,{paste}){
    assert.equal(name,'open_source')
    return paste ? new TextEncoder().encode(JSON.stringify(['粘贴题库',source,null])).buffer : null
  }}}
  assert.equal(await pickSource(),undefined)
  assert.deepEqual(await pickSource('表格'),{name:'粘贴题库',source,entries:undefined})
})

test('识别只发送映射，兼容两端的原始字节返回，保留索引零和待修正记录',async()=>{
  const bytes=new TextEncoder().encode(JSON.stringify([
    {draft,key:0,issue:'',warning:'重复'}, {draft,key:null,issue:'缺少答案',warning:''},
  ]))
  for(const reply of [bytes.buffer,Array.from(bytes)]){
    globalThis.window={__TAURI_INTERNALS__:{invoke(name,args){
      assert.equal(name,'recognize')
      assert.deepEqual(args,{sheet:2,row:0,columns:header.columns})
      return reply
    }}}
    const [ok,bad]=await recognize(2,0,['题干',,'选项','答案'])
    assert.equal(ok.question.answer,0)
    assert.equal(ok.warning,'重复')
    assert.equal(bad.question,undefined)
    assert.equal(bad.issue,'缺少答案')
  }
})

test('编辑后的选项与题型取自核心返回的校验结果',async()=>{
  globalThis.window={__TAURI_INTERNALS__:{invoke(name,args){
    assert.equal(name,'check_edit')
    assert.equal(args.draft.answer,'对')
    return {draft:{...draft,kind:'判断题',choices:['正确','错误']},key:0}
  }}}
  const result=await check({...draft,answer:'对'})
  assert.deepEqual(result.question.choices,['正确','错误'])
  assert.equal(result.question.kind,'判断题')
})
