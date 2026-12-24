import { questionKinds, type Kind } from './question'

export function groupQuestions(states: Uint8Array) {
  const groups = questionKinds.map(name => ({ name, states, items: [] as number[], correct: 0, answered: 0 }))
  for (let i = 0; i < states.length; i++) {
    const group = groups[states[i] >> 2]
    group.items.push(i + 1)
    if (states[i] & 3) group.answered++
    if ((states[i] & 3) === 1) group.correct++
  }
  return groups.filter(group => group.items.length)
}
export type Group = ReturnType<typeof groupQuestions>[number]

export function recordAnswer(group: Group, position: number, correct: boolean) {
  group.states[position - 1] |= correct ? 1 : 2
  group.answered++
  if (correct) group.correct++
}

// Navigation uses original round positions; only the progress counter is relative.
export function kindProgress(group: Group, current: number) {
  const { items, answered, correct, name, states } = group
  const index = items.indexOf(current)
  const unanswered = questionKinds.indexOf(name) << 2
  const pending = answered === items.length ? null :
    states.indexOf(unanswered, current - 1) + 1 || states.indexOf(unanswered) + 1
  return { total:items.length, position:index + 1, answered, correct, previous:items[index - 1] ?? 0, pending }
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
