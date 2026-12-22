import { invoke } from '@tauri-apps/api/core'
import { ref, watch } from 'vue'
import type { Kind } from './question'

export const modes = {
  ordered: '顺序练习', random: '随机练习', wrong: '错题重练', favorites: '我的收藏',
}
export type Mode = keyof typeof modes
export interface SheetItem {
  kind: Kind
  correct: boolean | null
}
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
export const error = ref('')
function setting(key: string) {
  try { return localStorage.getItem(key) }
  catch { return null }
}
function save(key: string, value: number | boolean) {
  try { localStorage.setItem(key, String(value)) }
  catch { error.value = '设置仅在本次使用中生效' }
}
export const scale = ref<number | null>(null)
export const autoNext = ref(setting('autoNext') === 'true')
export const maxDelay = 3
const savedDelay = Number(setting('autoNextDelay') ?? 0.8)
export const autoNextDelay = ref(Number.isFinite(savedDelay) && savedDelay >= 0 ? Math.min(savedDelay, maxDelay) : 0.8)
watch(autoNextDelay, seconds => save('autoNextDelay', seconds))
export function toggleAutoNext() {
  autoNext.value = !autoNext.value
  save('autoNext', autoNext.value)
}
export async function resize(percent = Number(setting('scale'))) {
  try {
    percent = Number.isSafeInteger(percent) && percent > 0 ? Math.min(150, percent) : 100
    scale.value = await invoke<number | null>('window_scale', { percent, initial: scale.value === null })
    if (scale.value) {
      save('scale', scale.value)
      document.documentElement.style.fontSize = (16 * scale.value / 100) + 'px'
      document.documentElement.classList.add('desktop')
    }
  } catch { error.value = '窗口调整失败' }
}
