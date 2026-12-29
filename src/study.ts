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

export function nextUnanswered(group: Group, from = 1) {
  if (group.answered === group.items.length) return null
  const code = questionKinds.indexOf(group.name) << 2
  return group.states.indexOf(code, from - 1) + 1 || group.states.indexOf(code) + 1
}

// Only the displayed position is relative to the filter. Jump targets use round positions.
export function studyProgress(card: Card, group: Group | null, reading: boolean) {
  const items = group?.items
  const position = items ? positionIndex(items, card.position) + 1 : card.position
  const total = items?.length ?? card.total
  const previous = items ? items[position - 2] ?? 0 : position - 1
  const next = items ? items[position] ?? null : position < total ? position + 1 : null
  const pending = reading ? next : group ? nextUnanswered(group, card.position) : card.pending
  const { answered, correct } = group ?? card
  return { total, position, answered, correct, previous, next, pending }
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
