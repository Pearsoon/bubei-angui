export const questionKinds = ['单选题', '多选题', '判断题'] as const
export type Kind = typeof questionKinds[number]
export const labels = 'ABCDEFGH'
export const maxQuestions = 10_000

export function includesChoice(kind: Kind, answer: number | null, index: number) {
  return answer !== null && (kind === '多选题' ? Boolean(answer & (1 << index)) : answer === index)
}

export function answerLetters(kind: Kind, answer: number) {
  return kind === '多选题'
    ? [...labels].filter((_, index) => includesChoice(kind, answer, index)).join('')
    : labels[answer]
}
