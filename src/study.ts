import { invoke } from '@tauri-apps/api/core'
import { ref, watch } from 'vue'

export const modes = {
  ordered: '顺序练习', random: '随机练习', wrong: '错题重练', favorites: '我的收藏',
}
export type Mode = keyof typeof modes
export interface SheetItem {
  kind: string
  correct: boolean | null
}
export interface Card {
  id: number
  correct: number
  answered: number
  pending: number | null
  position: number
  total: number
  kind: string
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
export const scale = ref<number | null>(null)
export const autoNext = ref(localStorage.getItem('autoNext') === 'true')
export const maxDelay = 3
const savedDelay = Number(localStorage.getItem('autoNextDelay') ?? 0.8)
export const autoNextDelay = ref(savedDelay >= 0 ? Math.min(savedDelay, maxDelay) : 0.8)
watch(autoNextDelay, seconds => localStorage.setItem('autoNextDelay', String(seconds)))
export function toggleAutoNext() {
  const enabled = !autoNext.value
  localStorage.setItem('autoNext', String(enabled))
  autoNext.value = enabled
}
export const error = ref('')
export async function resize(percent: number) {
  try {
    scale.value = await invoke<number | null>('window_scale', { percent })
    if (scale.value) {
      localStorage.setItem('scale', String(scale.value))
      document.documentElement.style.fontSize = (16 * scale.value / 100) + 'px'
      document.documentElement.classList.add('desktop')
    }
  } catch { error.value = '窗口调整失败' }
}
