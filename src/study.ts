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
