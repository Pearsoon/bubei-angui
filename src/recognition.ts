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
export interface Entry {
  draft: Draft
  question?: Question
  issue?: string
  warning?: string
}

export interface Result { draft: Draft; key: number | null; issue: string; warning: string }

export function entry({draft,key,issue,warning}:Result):Entry {
  if (key===null) return {draft,issue}
  const {kind,stem,choices,explanation}=draft
  return {draft,question:{kind:kind as Kind,stem,choices,answer:key,explanation},warning}
}

export async function recognize(sheet:number, row:number, mapping:string[]) {
  const columns=Array.from(mapping,c=>c || '')
  const bytes=await invoke<ArrayBuffer|number[]>('recognize',{sheet,row,columns})
  const data=new TextDecoder().decode(Array.isArray(bytes) ? Uint8Array.from(bytes) : bytes)
  return (JSON.parse(data) as Result[]).map(entry)
}

export async function check(draft:Draft) {
  return entry(await invoke<Result>('check_edit',{draft}))
}
