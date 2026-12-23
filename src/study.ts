import { questionKinds, type Kind } from './question'

// Navigation uses original round positions; only the progress counter is relative.
export function kindProgress(states: Uint8Array, kind: Kind, current: number) {
  const code = questionKinds.indexOf(kind)
  let total = 0, answered = 0, correct = 0, position = 0
  let first = 0, previous = 0, pending = 0, unanswered = 0
  for (let i = 0; i < states.length; i++) {
    if (states[i] >> 2 !== code) continue
    const n = i + 1
    first ||= n
    total++
    if (n < current) previous = n
    if (n === current) position = total
    const status = states[i] & 3
    if (status) {
      answered++
      if (status === 1) correct++
    } else {
      unanswered ||= n
      if (n >= current) pending ||= n
    }
  }
  return { total, position, answered, correct, previous, pending: pending || unanswered || null, start: unanswered || first }
}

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
