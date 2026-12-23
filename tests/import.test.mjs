import assert from 'node:assert/strict'
import test from 'node:test'
import { runnerImport } from 'vite'

const { module: { readSource: decodeSource, pasted } } = await runnerImport('./src/importer.ts')
const readSource = async file => decodeSource(file.name, new Uint8Array(await file.arrayBuffer()))
const { module: { unpack } } = await runnerImport('./src/office.ts')

// The recognition rules are tested in bubei-core. Supply explicit IPC responses here.
const absent = {row:-1,columns:[],score:0}
const combined = {row:0,columns:['题干','选项','答案'],score:10}
globalThis.window = { __TAURI_INTERNALS__: { invoke(command,{samples}) {
  assert.equal(command,'detect_headers')
  return samples.map(rows=>{
    assert.ok(rows.length<=50 && rows.every(row=>row.every(s=>s.length<=100)))
    const key=rows[0].join('|')
    if (key==='题目|选项|答案|解析') return {...combined,columns:[...combined.columns,'解析']}
    if (key==='题干|选项|答案') return combined
    return absent
  })
}}}

test('原生导入保留空行、空列、特殊字符及多个工作表', () => {
  const num = n => Buffer.from([n,0,0,0])
  const str = s => Buffer.concat([num(Buffer.byteLength(s)),Buffer.from(s)])
  const packet = Buffer.concat([str('试题.xls'),Buffer.from([1]),str(''),str('提示'),
    str('一'),str(JSON.stringify(absent)),num(2),num(0),num(2),str(''),str('题\n干\t𠮷'),str('二'),str(JSON.stringify(absent)),num(1),num(1),str('A')])
  const {name,source} = unpack(Uint8Array.from(packet).buffer)
  assert.equal(name,'试题.xls')
  assert.equal(source.notice,'提示')
  assert.deepEqual(source.tables,[{name:'一',header:absent,rows:[[],['','题\n干\t𠮷']]},{name:'二',header:absent,rows:[['A']]}])
  assert.throws(()=>unpack(Uint8Array.from(packet.subarray(0,-1)).buffer))
})
const { module: { textEntries } } = await runnerImport('./src/textQuestions.ts')
const { module: { dataColumns, detect, preferredSheet, tableEntries } } = await runnerImport('./src/tables.ts')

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
  const table = {name:'试题',header:combined,rows:[['题目','选项','正确答案'],['判断','A.错 B.对','对'],['数字','A.1.2 B.3 C.4','A、C'],['跳号','A.甲 C.乙','A']]}
  const { row, columns } = detect(table)
  const entries = tableEntries(table, row, columns)
  assert.deepEqual(entries.map(e => e.question?.answer), [1,5,undefined])
  assert.match(entries[2].issue, /标号/)
  assert.throws(() => tableEntries(table, row, [...columns, 'B']), /分列/)
})

test('只展示有数据的列，忽略专业，保留空列之后的列号和后续行的解析', () => {
  const table = {name:'试题',header:{...combined,columns:['','题干','','选项','答案']},rows:[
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

test('原生列样本与手动扫描一致，说明页不抢占题库，重复表头保留原行号', () => {
  const first=['题目','选项','正确答案']
  const rows=[first,['甲','A.1 B.2','B'],first,['乙','A.1 B.2','A']]
  const table={name:'题库',rows,header:{...combined,samples:[[1,3],[1],[1,3]]}}
  const cover={name:'说明',rows:[first,['说明']],header:{...combined,score:5,samples:[[1]]}}
  assert.equal(preferredSheet([cover,table],false),1)
  assert.deepEqual(dataColumns(table,0),dataColumns({...table,header:combined},0))
  assert.deepEqual(tableEntries(table,0,combined.columns).map(e=>e.draft.source),['题库 · 第 2 行','题库 · 第 4 行'])
})

test('无表头时第一行也是题目，选项按用途排序，重复或不连续的列不能导入', () => {
  const table = {name:'无表头',header:absent,rows:[['甲题','B.乙','A.甲','A'],['乙题','丁','丙','B']]}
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

test('全角题号和文末多选不改变题干中的数字和单位', () => {
  const rows=textEntries('第２题 额定值为１０Ａ？ A.是 B.否 C.未知\n１．题目？ A.甲 B.乙\n参考答案：\n１．Ｂ\n２．Ａ、Ｃ')
  assert.deepEqual(rows.map(e=>e.question?.answer),[5,1])
  assert.equal(rows[0].question.stem,'额定值为１０Ａ？')
  const [literal]=textEntries('1. 电流？ A.10A B.20A\n答案：10A')
  assert.equal(literal.question.answer,0)
})

test('分行答案、先解析后答案和连续的无编号题不会串题', () => {
  const rows=textEntries('甲？\nA 甲\nB 乙\n解析：说明\n答案：\nB\n乙？ A.丙 B.丁\n【答案】A\n解析：理由\n丙\nA.甲 B.乙\n答案：B')
  assert.deepEqual(rows.map(e=>[e.question?.stem,e.question?.answer,e.question?.explanation]),[
    ['甲？',1,'说明'],['乙？',0,'理由'],['丙',1,''],
  ])
  assert.deepEqual(textEntries('甲（对）\n乙（错）\n丙（√）').map(e=>e.question?.answer),[0,1,0])
  assert.equal(textEntries('判断内容\n答案：正确。')[0].question.kind,'判断题')
})

test('选项空缺、超过八项和解析后另写冲突答案要确认', () => {
  const rows=textEntries('1. 甲？ A.甲 B.乙 C.\n答案：A\n2. 乙？ A.甲 B.乙 C.丙 D.丁 E.戊 F.己 G.庚 H.辛 I.壬\n答案：A\n3. 丙？ A.甲 B.乙\n答案：A\n解析：说明\n答案：B')
  assert.equal(rows.length,3)
  assert.match(rows[0].issue,/为空/)
  assert.match(rows[1].issue,/8 个/)
  assert.match(rows[2].issue,/不一致/)
})

test('跳过空模板，自动识别选项列，并核对题干、选项前缀和答案列', () => {
  const header=['试题题干','选项一','选项B内容','试题答案（必填）']
  const detected={...combined,columns:['题干','A','B','答案']}
  const table={name:'试题',header:detected,rows:[header,
    ['第一题（B）','Ａ．甲','（Ｂ）乙','B'],
    ['第二题（A）','甲','乙','B'],
    ['第三题','B.位置错了','A.乙','A'],
    ['第四题（B）','甲','乙',''],
    ['单位为安培（A）。','甲','乙','B'],
  ]}
  assert.equal(preferredSheet([{name:'模板',header:detected,rows:[header]},table],false),1)
  assert.equal(preferredSheet([{name:'模板',header:detected,rows:[header]}],true),-1)
  const {row,columns}=detect(table)
  const rows=tableEntries(table,row,columns)
  assert.deepEqual(rows[0].question.choices,['甲','乙'])
  assert.equal(rows[0].question.stem,'第一题（　）')
  assert.match(rows[1].issue,/不一致/)
  assert.match(rows[2].issue,/所在列/)
  assert.equal(rows[3].question.answer,1)
  assert.equal(rows[4].question.stem,'单位为安培（A）。')
})

test('TXT 文件识别 UTF-16 与国标编码，表格粘贴保留无表头的首行', async () => {
  const utf16=new File([Buffer.from('\uFEFF1. 甲（对）','utf16le')],'题库.TXT')
  const gbk=new File([Uint8Array.of(49,46,0xbc,0xd7,40,0xb6,0xd4,41)],'题库.txt')
  for (const file of [utf16,gbk]) {
    const {text}=await readSource(file)
    assert.equal(textEntries(text)[0].question.answer,0)
  }
  const {tables}=await pasted('甲题\t甲\t乙\tB\n乙题\t丙\t丁\tA')
  assert.equal(detect(tables[0]).row,-1)
  assert.equal(tables[0].rows[0][0],'甲题')
  assert.equal((await pasted('1. 甲题\tA.甲\tB.乙\t答案：B\n2. 乙题\tA.丙\tB.丁\t答案：A')).tables.length,0)
})

test('CSV 引号中的逗号和换行不能截断题目，空文件给出明确提示', async () => {
  const csv=new File(['题目,选项,答案,解析\r\n"甲,乙","A.甲\nB.乙",B,"第一行\n第二行"'],'题库.csv')
  const {tables:[table]}=await readSource(csv)
  const {row,columns}=detect(table)
  const [entry]=tableEntries(table,row,columns)
  assert.equal(entry.question.stem,'甲,乙')
  assert.equal(entry.question.explanation,'第一行\n第二行')
  await assert.rejects(readSource(new File([],'空白.txt')),/文件为空/)
})

test('分隔文本保留空列、字面值、转义引号和多行字段，拒绝不完整记录', async () => {
  const source=async s=>(await readSource(new File([s],'题库.csv'))).tables[0].rows
  const header='题干;A;B;解析;答案'
  const row='"他说""甲,乙""";001;=2+1;;A'
  for (const hint of ['', 'sep=;\r\n']) {
    assert.deepEqual(await source(hint+header+'\r\n'+row),[
      ['题干','A','B','解析','答案'],['他说"甲,乙"','001','=2+1','','A'],
    ])
  }
  const [table]=(await pasted('题干\t选项\t答案\n"跨行\n题干"\t"A.甲\t乙\nB.丙"\tB')).tables
  assert.deepEqual(table.rows[1],['跨行\n题干','A.甲\t乙\nB.丙','B'])
  await assert.rejects(source(header+'\n"甲;乙'),/引号/)
  await assert.rejects(source(header+'\n"甲"乙;丙'),/引号/)
  await assert.rejects(source(','.repeat(256)),/范围过大/)
})

test('字母缩写与选项编号有歧义时不猜答案，明确题型优先', () => {
  const question = '交流缩写？ A.AC B.DC C.EF\n答案：AC'
  const [unknown, single, multi] = textEntries('1. '+question+'\n2. 【单选题】'+question+'\n3. 【多选题】'+question)
  assert.match(unknown.issue, /核对/)
  assert.equal(single.question.answer, 0)
  assert.equal(multi.question.answer, 5)
  const table = {name:'题库', rows:[['单选题','【多选题】示例','A.甲 B.乙','AB']]}
  assert.match(tableEntries(table, -1, ['题型','题干','选项','答案'])[0].issue, /题型列/)
})

test('编号题后跟无编号题，选项分隔符后可有空格且不吞正文标点', () => {
  const entries = textEntries('1. 甲？ A.甲， B.乙， C.丙\n答案：乙\n\n乙？ A.甲；， B.乙\n答案：A')
  assert.deepEqual(entries.map(e => e.question?.answer), [1, 0])
  assert.deepEqual(entries[0].question.choices, ['甲','乙','丙'])
  assert.deepEqual(entries[1].question.choices, ['甲；','乙'])
})
