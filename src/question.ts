export const questionKinds = ['单选题', '多选题', '判断题'] as const
export type Kind = typeof questionKinds[number]
export const labels = 'ABCDEFGH'

export function includesChoice(kind: Kind, answer: number | null, index: number) {
  return answer !== null && (kind === '多选题' ? Boolean(answer & (1 << index)) : answer === index)
}

const originalOrder = [...labels].map((_, i) => i)

const fixedOrders = Array.from({ length: labels.length + 1 }, (_, count) => originalOrder.slice(0, count))

// Display positions map to the original indices used by SQLite and selection masks.
export function choiceOrder(count: number, shuffle: boolean): readonly number[] {
  if (!shuffle) return fixedOrders[count]
  const order = originalOrder.slice(0, count)
  for (let i = count - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1))
    ;[order[i], order[j]] = [order[j], order[i]]
  }
  return order
}

export function answerLetters(kind: Kind, answer: number, order: readonly number[] = originalOrder) {
  let result = ''
  for (let i = 0; i < order.length; i++) {
    if (includesChoice(kind, answer, order[i])) result += labels[i]
  }
  return result
}
