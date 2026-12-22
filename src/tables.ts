import { labels, maxQuestions } from './question'
import { check, kindOf, norm, type Entry } from './recognition'
import { parseBlock, splitChoices } from './textQuestions'

export interface Table { name:string; rows:string[][] }
export const fields = ['题干','答案','题型','解析','选项',...labels]
const aliases: Record<string,string> = {
  试题题干:'题干',题目题干:'题干',题目:'题干',题目名称:'题干',题目内容:'题干',试题内容:'题干',题干内容:'题干',问题:'题干',问题描述:'题干',试题:'题干',内容:'题干',QUESTION:'题干',STEM:'题干',
  题型名称:'题型',类型:'题型',题目类型:'题型',试题类型:'题型',TYPE:'题型',
  参考选项:'选项',试题选项:'选项',备选项:'选项',候选项:'选项',选项内容:'选项',全部选项:'选项',答案选项:'选项',OPTIONS:'选项',
  试题答案:'答案',题目答案:'答案',正确答案:'答案',标准答案:'答案',参考答案:'答案',正确选项:'答案',答案内容:'答案',ANSWER:'答案',KEY:'答案',
  答案解析:'解析',试题解析:'解析',题目解析:'解析',解题思路:'解析',解析内容:'解析',解释:'解析',EXPLANATION:'解析',
}
function column(value:string) {
  if (value.length>100) return ''
  const name=norm(value).replace(/\(.*?\)|【.*?】|[*:]/g,'').replace(/[.、]$/,'')
  const letter = name.match(/^(?:选项|选项内容|答案|OPTION)?([A-H1-8一二三四五六七八])(?:选项|项|选项内容|内容)?$/)?.[1]
  if (letter) return labels[Number(letter)-1] || labels['一二三四五六七八'.indexOf(letter)] || letter
  return fields.includes(name) ? name : Object.hasOwn(aliases,name) ? aliases[name] : ''
}

export function detect(table:Table) {
  let best=0, row=-1
  const rows=table.rows
  rows.slice(0,50).forEach((values,i)=>{
    const names=values.map(column)
    const score = (names.includes('题干')?5:0) + (names.includes('答案')?3:0)
      + (names.includes('选项') || names.includes('A') && names.includes('B') ? 2:0)
    if (names.includes('题干') && score>best) { best=score; row=i }
  })
  return {row,columns:rows[row]?.map(column) || [],score:best}
}

// Prefer a populated bank over a cover sheet or an empty template. Ties keep workbook order.
export function preferredSheet(tables:Table[], hasText:boolean) {
  let selected=hasText ? -1 : 0, best=0
  for (const [index,table] of tables.entries()) {
    const {row,columns,score}=detect(table)
    const stem=columns.indexOf('题干')
    if (stem<0 || !table.rows.some((r,i)=>i>row && r[stem])) continue
    const rank=columnProblem(columns) ? 1 : score
    if (rank>best) { best=rank; selected=index }
    if (best===10) break
  }
  return selected
}

function columnLetter(index:number) {
  let name=''
  for (let n=index+1; n>0; n=Math.floor((n-1)/26))
    name=String.fromCharCode(65+(n-1)%26)+name
  return name
}

// Keep original indices: a sparse header or an empty column must not shift answers.
export function dataColumns(table:Table, header:number) {
  const samples = new Map<number,string[]>()
  for (let r=header+1; r<table.rows.length; r++) {
    table.rows[r].forEach((cell,i)=>{
      if (!cell) return
      const values=samples.get(i)
      if (!values) samples.set(i,[cell])
      else if (values.length<2 && values[0]!==cell) values.push(cell)
    })
  }
  return [...samples].sort(([a],[b])=>a-b).map(([index,values])=>{
    const heading=table.rows[header]?.[index] || ''
    return {index,letter:columnLetter(index),heading,values,field:column(heading)}
  })
}

export function fieldName(field:string) {
  if (field==='选项') return '全部选项'
  return field.length===1 ? '选项 '+field : field
}

export function columnProblem(columns:string[]) {
  const used=new Map<string,number>()
  for (const [i,field] of columns.entries()) {
    if (!field) continue
    const previous=used.get(field)
    if (previous!==undefined)
      return columnLetter(previous)+'、'+columnLetter(i)+' 列都选了「'+fieldName(field)+'」，请只保留一列'
    used.set(field,i)
  }
  if (!used.has('题干')) return '请选择哪一列是题干'
  const parts=[...labels].filter(c=>used.has(c))
  if (used.has('选项') && parts.length) return '全部选项和分列选项只能选一种'
  if (parts.length===1 || parts.join('')!==labels.slice(0,parts.length))
    return '分列选项请从 A、B 开始连续选择'
  return ''
}

export function tableEntries(table:Table, headerIndex:number, columns:string[]): Entry[] {
  const out:Entry[]=[]
  const error=columnProblem(columns)
  if (error) throw Error(error)
  const indices = new Map<string, number>()
  columns.forEach((field, index) => { if (field) indices.set(field, index) })
  const optionColumns = [...labels].filter(letter => indices.has(letter)).map(letter => ({
    index:indices.get(letter)!, letter,
  }))
  for (let i=headerIndex+1;i<table.rows.length;i++) {
    const row=table.rows[i]
    const cell=(key:string)=>row[indices.get(key) ?? -1] || ''
    if (!row.some((text,j)=>text && columns[j])) continue
    if (column(cell('题干'))==='题干' && column(cell('答案'))==='答案') continue
    const source=table.name+' · 第 '+(i+1)+' 行'
    const stem=cell('题干'), kind=cell('题型'), answer=cell('答案'), explanation=cell('解析')
    const combined=cell('选项')
    let choices:string[]
    let problem=''
    if (combined) {
      const parts=splitChoices(combined)
      choices=parts.choices
      problem=parts.problem
      if (!choices.length) choices=combined.split(/\r?\n|\||[;；]/).map(x=>x.trim())
      else if (parts.stem) problem='选项前有未识别的文字'
    } else {
      choices=optionColumns.map(({index,letter})=>{
        const value=row[index] || ''
        const prefix=value.match(/^(?:[（(]([A-HＡ-Ｈａ-ｈ])[)）]|([A-HＡ-Ｈａ-ｈ])[.．、:：)）])\s*/i)
        if (!prefix) return value
        if (norm(prefix[1] || prefix[2])!==letter) {
          problem='选项标号与所在列不符，请核对'
          return value
        }
        return value.slice(prefix[0].length)
      })
    }
    const d=parseBlock(stem,source,kind,answer,choices.some(Boolean) ? choices : undefined)
    if (kind !== d.kind && kindOf(kind) && kindOf(kind)!==kindOf(d.kind)) problem='题型列与题干标注不一致，请核对'
    out.push(check({...d,explanation:explanation || d.explanation,problem:problem || d.problem}))
    if (out.length>maxQuestions) throw Error('超过 10,000 题，请拆分后导入')
  }
  if (!out.length) throw Error('没有找到题目，请检查起始行和所选列')
  return out
}
