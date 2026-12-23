import { invoke } from '@tauri-apps/api/core'
import type { Kind } from './question'
export interface Question {
  kind: Kind
  stem: string
  choices: string[]
  answer: number
  explanation: string
}
export interface Draft {
  source: string
  kind: string
  stem: string
  choices: string[]
  answer: string
  explanation: string
}
export type Filter = 'all' | 'issue' | 'warning'
export interface Entry {
  index:number
  draft:Draft
  question?:Question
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
    const {kind,stem,choices,explanation}=draft
    const question=key===null ? undefined : {kind:kind as Kind,stem,choices,answer:key,explanation}
    return {index,draft,question,issue,warning}
  })
  return {...data,revision,rows,valid:data.total-data.issues}
}

export async function recognize(revision:number, sheet:number, row:number, mapping:string[]) {
  const columns=Array.from(mapping,c=>c || '')
  return review(await invoke<Reply>('recognize',{revision,sheet,row,columns}))
}

export async function changePage(revision:number, filter:Filter, page:number) {
  return review(await invoke<Reply>('preview_page',{revision,filter,page}))
}

export async function editEntry(current:ReturnType<typeof review>,index:number,draft:Draft) {
  const {revision,filter,page}=current
  const result=await invoke<Reply|string>('edit_entry',{revision,filter,page,index,draft})
  if (typeof result==='string') throw Error(result)
  return review(result)
}
