import { invoke } from '@tauri-apps/api/core'
import { shallowRef } from 'vue'

export interface Summary {
  id: number
  title: string
  total: number
  done: number
  wrong: number
  favorites: number
  today: number
  correct: number
  resume: boolean
}
export const banks = shallowRef<Summary[]>([])
let loaded = false
let overviewRequest: Promise<void> | undefined
export async function loadBanks(refresh = true) {
  if (!refresh && (loaded || overviewRequest)) return overviewRequest
  const request = invoke<Summary[]>('overview').then(result => {
    if (overviewRequest !== request) return
    banks.value = result
    loaded = true
  }).finally(() => {
    if (overviewRequest === request) overviewRequest = undefined
  })
  overviewRequest = request
  return request
}

export async function selectBank(bank:number) {
  await invoke('select_bank',{bank})
  // Match SQLite's selected-first order without another overview request.
  banks.value = [...banks.value].sort((a,b) => Number(b.id===bank) - Number(a.id===bank) || b.id-a.id)
}

export async function removeBank({id,title}:Summary) {
  await invoke('remove_bank',{bank:id,title})
  banks.value = banks.value.filter(bank => bank.id !== id)
}
