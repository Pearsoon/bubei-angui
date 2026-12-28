import { questionKinds, type Kind } from './question'

export function groupQuestions(states: Uint8Array) {
  if (!states.length) throw new Error('答题卡为空')
  const groups = questionKinds.map(name => ({ name, states, items: [] as number[], correct: 0, answered: 0 }))
  for (let i = 0; i < states.length; i++) {
    const group = groups[states[i] >> 2]
    const status = states[i] & 3
    if (!group || status === 3) throw new Error('答题卡状态无效')
    group.items.push(i + 1)
    if (status) group.answered++
    if (status === 1) group.correct++
  }
  return groups.filter(group => group.items.length)
}
export type Group = ReturnType<typeof groupQuestions>[number]

export function recordAnswer(group: Group, position: number, correct: boolean) {
  group.states[position - 1] |= correct ? 1 : 2
  group.answered++
  if (correct) group.correct++
}

// Both the full group and its filtered view are in round order.
export function positionIndex(items: number[], current: number) {
  let low = 0, high = items.length - 1
  while (low <= high) {
    const mid = (low + high) >>> 1
    if (items[mid] === current) return mid
    if (items[mid] < current) low = mid + 1
    else high = mid - 1
  }
  return -1
}

// Navigation uses original round positions; only the progress counter is relative.
export function kindProgress(group: Group, current: number, reading = false) {
  const { items, answered, correct, name, states } = group
  const index = positionIndex(items, current)
  const unanswered = questionKinds.indexOf(name) << 2
  const next = items[index + 1] ?? null
  const pending = reading ? next : answered === items.length ? null :
    states.indexOf(unanswered, current - 1) + 1 || states.indexOf(unanswered) + 1
  return { total:items.length, position:index + 1, answered, correct, previous:items[index - 1] ?? 0, next, pending }
}

export function accuracy(correct: number, answered: number) {
  return answered ? Math.round(correct * 100 / answered) + '%' : '—'
}

export const modes = {
  ordered: ['顺序答题', '顺序背题'],
  random: ['随机答题', '随机背题'],
  wrong: ['错题重练', '错题背诵'],
  favorites: ['收藏答题', '收藏背题'],
}
export type Mode = keyof typeof modes
export interface Card {
  resume?: number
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
  | { type: 'read', id: number, position?: number }
  | { type: 'jump', id: number, position: number } | { type: 'finish', id: number }
