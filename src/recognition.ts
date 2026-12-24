import { invoke } from '@tauri-apps/api/core'
import { answerLetters, type Kind } from './question'
export interface Draft {
  source: string
  kind: string
  stem: string
  image?: string
  choices: string[]
  answer: string
  explanation: string
}
export type Filter = 'all' | 'issue' | 'warning'
export interface Entry {
  index:number
  draft:Draft
  issue:string
  warning:string
}
interface Result { draft: Draft; key: number | null; issue: string; warning: string }
export interface Page {
  total:number
  issues:number
  warnings:number
  counts:number[]
  filter:Filter
  page:number
  pages:number
  rows:[number,Result][]
}
export type Reply = [number,Page]

export function review([revision,data]:Reply) {
  const rows=data.rows.map(([index,{draft,key,issue,warning}]):Entry=>{
    if (key !== null) draft.answer = answerLetters(draft.kind as Kind, key)
    return {index,draft,issue,warning}
  })
  return {...data,revision,rows,valid:data.total-data.issues}
}

export async function recognize(revision:number, sheet:number, row:number, mapping:string[]) {
  const columns=Array.from(mapping,c=>c || '')
  return review(await invoke<Reply>('recognize',{revision,sheet,row,columns}))
}

export async function changePage(revision:number, filter:Filter, page:number, edit?:[number,Draft]) {
  if (edit) {
    const [index,{image,...fields}]=edit
    edit=[index,fields]
  }
  const result=await invoke<Reply|string>('preview_page',{revision,filter,page,edit})
  if (typeof result==='string') throw Error(result)
  return review(result)
}
