import assert from 'node:assert/strict'
import test from 'node:test'
import { runnerImport } from 'vite'

const { module: { textEntries } } = await runnerImport('./src/textQuestions.ts')
const { module: { dataColumns, detect, tableEntries } } = await runnerImport('./src/tables.ts')

test('文末答案按题号匹配，保留题型、选项顺序与解析', () => {
  const rows = textEntries('2. 偶数？ A.2 B.3 C.4\n解析：能被 2 整除\n1. 一加一等于二。\n参考答案：1.对 2.CA')
  assert.deepEqual(rows.map(r => r.question), [
    {kind:'多选题', stem:'偶数？', choices:['2','3','4'], answer:5, explanation:'能被 2 整除'},
    {kind:'判断题', stem:'一加一等于二。', choices:['正确','错误'], answer:0, explanation:''},
  ])
})

test('题号重复时所有歧义行都待核对，不能跳过错误后带入第一个猜测', () => {
  const rows = textEntries('单选题\n1. 甲？ A.甲 B.乙\n单选题\n1. 乙？ A.甲 B.乙\n2. 丙？ A.丙 B.丁\n答案表：1.B 2.A')
  assert.deepEqual(rows.map(r => r.question?.answer), [undefined, undefined, 0])
  assert.ok(rows.slice(0,2).every(r => r.issue?.includes('重复')))
  const [duplicate] = textEntries('1. 甲？ A.甲 B.乙\n参考答案：1.A 1.B')
  assert.match(duplicate.issue, /重复/)
  assert.equal(duplicate.draft.answer, '')
})

test('括号、题后和文末答案交叉核对，保留正常选项标记和单位', () => {
  const rows = textEntries('1. 甲（B） A.甲 B.乙\n答案：A\n2. 乙（对）\n答案：错\n3. 丙？ A.甲 B.乙\n答案：A\n参考答案：3.B')
  assert.equal(rows.length, 3)
  assert.ok(rows.every(r => r.issue && !r.question))
  const valid = textEntries('1. 甲？ (A)甲 (B)乙\n答案：B\n2. 单位为安培（A）。\n答案：正确\n3. 乙（√）\n答案：对')
  assert.deepEqual(valid.map(r => r.question?.stem), ['甲？','单位为安培（A）。','乙（　）'])
})

test('表格：反向判断选项、合并选项、跳号和混用列', () => {
  const table = {name:'试题',rows:[['题目','选项','正确答案'],['判断','A.错 B.对','对'],['数字','A.1.2 B.3 C.4','A、C'],['跳号','A.甲 C.乙','A']]}
  const { row, columns } = detect(table)
  const entries = tableEntries(table, row, columns)
  assert.deepEqual(entries.map(e => e.question?.answer), [1,5,undefined])
  assert.match(entries[2].issue, /标号/)
  assert.throws(() => tableEntries(table, row, [...columns, 'B']), /分列/)
})

test('只展示有数据的列，忽略专业，保留空列之后的列号和后续行的解析', () => {
  const table = {name:'试题',rows:[
    ['专业','题干','空列','全部选项','答案'],
    ['甲','第一题','','A.甲 B.乙','B'],
    ['乙','第二题','','A.丙 B.丁','A','第二题的解析'],
  ]}
  const {row} = detect(table)
  const data = dataColumns(table,row)
  assert.deepEqual(data.map(c=>[c.letter,c.field]), [['A',''],['B','题干'],['D','选项'],['E','答案'],['F','']])
  assert.deepEqual(data.at(-1).values,['第二题的解析'])
  const columns = []
  for (const col of data) columns[col.index]=col.field
  columns[5]='解析'
  const rows = tableEntries(table,row,columns)
  assert.deepEqual(rows.map(e=>e.question.answer),[1,0])
  assert.equal(rows[1].question.explanation,'第二题的解析')
})

test('无表头时第一行也是题目，选项按用途排序，重复或不连续的列不能导入', () => {
  const table = {name:'无表头',rows:[['甲题','B.乙','A.甲','A'],['乙题','丁','丙','B']]}
  const {row} = detect(table)
  assert.equal(row,-1)
  const rows = tableEntries(table,row,['题干','B','A','答案'])
  assert.deepEqual(rows.map(e=>e.question.choices),[['甲','乙'],['丙','丁']])
  assert.match(rows[0].draft.source,/第 1 行/)
  assert.throws(()=>tableEntries(table,row,['题干','答案','','答案']),/B、D/)
  assert.throws(()=>tableEntries(table,row,['题干','A','C','答案']),/连续/)
})

test('混合编号保留第一道无编号题、后续带题型的题，以及题首判断答案', () => {
  const rows = textEntries('练习材料\n判断题\n地球是行星。\n答案：对\n2. 月球是行星。\n答案：错\n【判断题】（对）月球是卫星。')
  assert.deepEqual(rows.map(r => r.question?.answer), [0,1,0])
  assert.equal(rows[0].question.stem,'地球是行星。')
  assert.equal(rows[2].question.stem,'（　）月球是卫星。')
})
