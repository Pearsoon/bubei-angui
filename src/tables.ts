import { invoke } from '@tauri-apps/api/core'
import headerPair from '../src-tauri/core/src/header-pair.txt?raw'
import { labels, maxQuestions } from './question'
import { check, kindOf, norm, type Entry } from './recognition'
import { parseBlock, splitChoices } from './textQuestions'

interface Header { row:number; columns:string[]; score:number; samples?:number[][] }
export interface Table { name:string; rows:string[][]; header:Header }
export const fields = ['题干','答案','题型','解析','选项',...labels]
// Excel arrives preclassified. For other sources pass only possible header cells.
export function headers(tables:string[][][]) {
  const samples=tables.map(rows=>rows.slice(0,50).map(row=>
    row.map(value=>value.length>100 ? '' : value.normalize('NFKC'))))
  return invoke<Header[]>('detect_headers',{samples})
}

export function detect(table:Table) {
  return table.header
}

// Prefer a populated bank over a cover sheet or an empty template. Ties keep workbook order.
export function preferredSheet(tables:Table[], hasText:boolean) {
  let selected=hasText ? -1 : 0, best=0
  for (const [index,table] of tables.entries()) {
    const {row,columns,score}=detect(table)
    const stem=columns.indexOf('题干')
    const samples=table.header.samples
    if (stem<0 || !score || (!samples && !table.rows.some((r,i)=>i>row && r[stem]))) continue
    const active=samples ? columns.map((c,i)=>samples[i]?.length ? c : '') : columns
    const rank=columnProblem(active) ? 1 : score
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
  const suggested=header===table.header.row ? table.header.columns : []
  const samples = new Map<number,string[]>()
  const native=header===table.header.row && table.header.samples
  if (native) {
    native.forEach((indices,i)=>{
      if (indices.length) samples.set(i,indices.map(r=>table.rows[r][i]))
    })
  } else for (let r=header+1; r<table.rows.length; r++) {
    if (header>=0 && table.rows[r].length===table.rows[header].length &&
        table.rows[r].every((cell,i)=>cell===table.rows[header][i])) continue
    table.rows[r].forEach((cell,i)=>{
      if (!cell) return
      const values=samples.get(i)
      if (!values) samples.set(i,[cell])
      else if (values.length<2 && values[0]!==cell) values.push(cell)
    })
  }
  return [...samples].sort(([a],[b])=>a-b).map(([index,values])=>{
    const heading=table.rows[header]?.[index] || ''
    return {index,letter:columnLetter(index),heading,values,field:suggested[index] || ''}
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

const [stems,keys]=headerPair.trim().split(/\r?\n/).map(line=>new Set(line.split(' ')))
const heading=(s:string)=>s.length>100 ? '' : norm(s).replace(/\(.*?\)|【.*?】|[*:]/g,'').replace(/[.、]$/,'')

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
    const source=table.name+' · 第 '+(i+1)+' 行'
    const stem=cell('题干'), kind=cell('题型'), answer=cell('答案'), explanation=cell('解析')
    if (answer && keys.has(heading(answer)) && stems.has(heading(stem))) continue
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
