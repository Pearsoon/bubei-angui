import { labels } from './question'

export interface Header { row:number; columns:string[]; score:number; samples:string[][]; headings:string[] }
export interface Table { name:string; starts:string[]; header:Header }
export const fields = ['题干','答案','题型','解析','选项',...labels]
export function suggestedColumns({columns,samples}:Header) {
  return samples.map((values,i)=>values.length ? columns[i] || '' : '')
}

// Prefer a populated bank over a cover sheet or an empty template. Ties keep workbook order.
export function preferredSheet(tables:Table[], hasText:boolean) {
  let selected=hasText ? -1 : 0, best=0
  for (const [index,table] of tables.entries()) {
    const {score}=table.header
    if (!score) continue
    const rank=columnProblem(suggestedColumns(table.header)) ? 1 : score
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
export function dataColumns(header:Header) {
  const columns=[]
  for (const [index,values] of header.samples.entries()) {
    if (values.length) columns.push({index,letter:columnLetter(index),heading:header.headings[index] || '',values})
  }
  return columns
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
