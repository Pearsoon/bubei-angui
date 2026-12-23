import { invoke, isTauri } from '@tauri-apps/api/core'
import { ref, shallowRef } from 'vue'
import type { Kind } from './question'

export const modes = {
  ordered: '顺序练习', random: '随机练习', wrong: '错题重练', favorites: '我的收藏',
}
export type Mode = keyof typeof modes
export interface Card {
  id: number
  correct: number | null
  answered: number
  pending: number | null
  position: number
  total: number
  kind: Kind
  stem: string
  choices: string
  favorite: boolean
  choice: number | null
  answer: number | null
  explanation: string | null
}
export type Action = { type: 'open' } | { type: 'answer', id: number, choice: number }
  | { type: 'jump', id: number, position: number } | { type: 'finish', id: number }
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
export const error = ref('')
export const scale = ref<number | null>(null)
export const autoNext = ref(false)
export const maxDelay = 3
export const autoNextDelay = ref(0.8)
type Preferences = [autoNext: boolean, delayTenths: number, scale: number]
let savedScale = 100
let ready = false
let saving = false
let pending: Preferences | undefined

// Each portable copy has its own SQLite file. Read the old WebView keys only once.
function legacySettings(): Preferences {
  try {
    const delay = Number(localStorage.getItem('autoNextDelay') ?? 0.8)
    const percent = import.meta.env.DESKTOP ? Number(localStorage.getItem('scale')) : 100
    return [
      localStorage.getItem('autoNext') === 'true',
      Number.isFinite(delay) && delay >= 0 ? Math.round(Math.min(delay, maxDelay) * 10) : 8,
      Number.isSafeInteger(percent) && percent > 0 ? Math.min(150, percent) : 100,
    ]
  } catch { return [false, 8, 100] }
}
export async function initSettings() {
  if (!isTauri()) return
  try {
    const stored = await invoke<Preferences | null>('preferences', { value: null })
    const [next, delay, percent] = stored ?? legacySettings()
    autoNext.value = next
    autoNextDelay.value = delay / 10
    savedScale = percent
    ready = true
    if (!stored) saveSettings()
  } catch { error.value = '读取设置失败，本次使用默认设置' }
}
export async function saveSettings() {
  if (!ready) return
  pending = [autoNext.value, Math.round(autoNextDelay.value * 10), savedScale]
  if (saving) return
  saving = true
  while (pending) {
    const value: Preferences = pending
    pending = undefined
    try { await invoke('preferences', { value }) }
    catch { if (!pending) error.value = '设置仅在本次使用中生效' }
  }
  saving = false
}
export function toggleAutoNext() {
  autoNext.value = !autoNext.value
  saveSettings()
}
export async function resize(percent = savedScale) {
  try {
    const initial = scale.value === null
    scale.value = await invoke<number>('window_scale', { percent, initial })
    if (!initial && scale.value !== savedScale) {
      savedScale = scale.value
      saveSettings()
    }
    document.documentElement.style.fontSize = (16 * scale.value / 100) + 'px'
  } catch { error.value = '窗口调整失败' }
}
