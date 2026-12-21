import { check, labels, norm, type Entry } from './recognition'
import { parseBlock, splitChoices } from './textQuestions'

export interface Table { name:string; rows:string[][] }
export const fields = ['题干','题型','选项',...labels,'答案','解析','专业']
const aliases: Record<string,string> = {
  题目:'题干',题目名称:'题干',题目内容:'题干',试题内容:'题干',题干内容:'题干',问题:'题干',问题描述:'题干',试题:'题干',内容:'题干',QUESTION:'题干',STEM:'题干',
  题型名称:'题型',类型:'题型',题目类型:'题型',试题类型:'题型',TYPE:'题型',
  备选项:'选项',候选项:'选项',选项内容:'选项',全部选项:'选项',答案选项:'选项',OPTIONS:'选项',
  正确答案:'答案',标准答案:'答案',参考答案:'答案',正确选项:'答案',答案内容:'答案',ANSWER:'答案',KEY:'答案',
  答案解析:'解析',试题解析:'解析',题目解析:'解析',解题思路:'解析',解析内容:'解析',解释:'解析',EXPLANATION:'解析',
  分类:'专业',章节:'专业',科目:'专业',知识点:'专业',题目分类:'专业',所属专业:'专业',CATEGORY:'专业',
}
function column(value:string) {
  const name=norm(value).replace(/\(.*?\)|[*:：]/g,'')
  const letter = name.match(/^(?:选项|选项内容|答案|OPTION)?([A-H1-8])(?:选项|项)?$/)?.[1]
  if (letter) return labels[Number(letter)-1] || letter
  return fields.includes(name) ? name : Object.hasOwn(aliases,name) ? aliases[name] : ''
}

export function detect(table:Table) {
  let best=0, row=0
  const rows=table.rows
  rows.slice(0,50).forEach((values,i)=>{
    const names=values.map(column)
    const score = (names.includes('题干')?5:0) + (names.includes('答案')?3:0)
      + (names.includes('选项') || names.includes('A') && names.includes('B') ? 2:0)
    if (score>best) { best=score; row=i }
  })
  return {row,columns:rows[row]?.map(column) || [],score:best}
}

export function tableEntries(table:Table, first:number, columns:string[]): Entry[] {
  const out:Entry[]=[]
  const configured=columns.filter(Boolean)
  if (!configured.includes('题干')) throw Error('请选择对应题干的列')
  if (new Set(configured).size!==configured.length) throw Error('列用途重复，请把多余的列设为忽略')
  if (configured.includes('选项') && [...labels].some(c=>configured.includes(c))) throw Error('请在整列选项和分列选项中选择一种')
  for (let i=first+1;i<table.rows.length;i++) {
    const row=table.rows[i]
    if (!row.some(Boolean)) continue
    const cell=(key:string)=>row[columns.indexOf(key)] || ''
    if (column(cell('题干'))==='题干' && column(cell('答案'))==='答案') continue
    const source=table.name+' · 第 '+(i+1)+' 行'
    const stem=cell('题干'), kind=cell('题型'), answer=cell('答案'), explanation=cell('解析')
    const combined=cell('选项')
    let choices=[...labels].map(c=>cell(c))
    let problem=''
    if (combined) {
      const parts=splitChoices(combined)
      choices=parts.choices
      problem=parts.problem
      if (!choices.length) choices=combined.split(/\r?\n|\||[;；]/).map(x=>x.trim())
      else if (parts.stem) problem='选项前有未识别的文字'
    } else {
      choices=choices.map((c,j)=>c.replace(new RegExp('^'+labels[j]+'[.．、:：)）]\\s*','i'),''))
    }
    if (!choices.some(Boolean)) {
      const d=parseBlock(stem,source,kind,answer)
      out.push(check({...d,group:cell('专业'),explanation:explanation || d.explanation}))
    } else {
      out.push(check({source,group:cell('专业'),stem,kind,choices,answer,explanation,problem}))
    }
    if (out.length>10000) throw Error('超过 10,000 题，请拆分后导入')
  }
  if (!out.length) throw Error('表头下没有可导入的题目')
  return out
}
