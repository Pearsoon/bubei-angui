import { questionKinds, type Kind } from './question'

// Navigation uses original round positions; only the progress counter is relative.
export function kindProgress(states: Uint8Array, kind: Kind, currentPosition: number) {
  const kindIndex = questionKinds.indexOf(kind)
  let total = 0, answered = 0, correct = 0, position = 0
  let firstPosition = 0, previous = 0, pending = 0, firstUnanswered = 0
  for (let i = 0; i < states.length; i++) {
    if (states[i] >> 2 !== kindIndex) continue
    const roundPosition = i + 1
    firstPosition ||= roundPosition
    total++
    if (roundPosition < currentPosition) previous = roundPosition
    if (roundPosition === currentPosition) position = total
    const status = states[i] & 3
    if (status) {
      answered++
      if (status === 1) correct++
    } else {
      firstUnanswered ||= roundPosition
      if (roundPosition >= currentPosition) pending ||= roundPosition
    }
  }
  return { total, position, answered, correct, previous, pending: pending || firstUnanswered || null, start: firstUnanswered || firstPosition }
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
  image?: string
  choices: string
  favorite: boolean
  choice: number | null
  answer: number | null
  explanation: string | null
}
export type Action = { type: 'open' } | { type: 'answer', id: number, choice: number }
  | { type: 'jump', id: number, position: number } | { type: 'finish', id: number }
