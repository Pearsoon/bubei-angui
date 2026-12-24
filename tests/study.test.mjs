import assert from 'node:assert/strict'
import test from 'node:test'
import { runnerImport } from 'vite'

const { module: { kindProgress } } = await runnerImport('./src/study.ts')
const { module: { choiceOrder, answerLetters } } = await runnerImport('./src/question.ts')

test('乱序后按原编号提交，单选和多选按显示顺序反馈', t => {
  t.mock.method(Math, 'random', () => 0)
  assert.deepEqual(choiceOrder(4, false), [0, 1, 2, 3])
  const order = choiceOrder(4, true)
  assert.deepEqual(order, [1, 2, 3, 0])
  assert.equal(answerLetters('单选题', order[3], order), 'D')
  const mask = (1 << order[0]) | (1 << order[3])
  assert.equal(answerLetters('多选题', mask, order), 'AD')
  assert.equal(answerLetters('多选题', mask), 'AB')
})

test('按题型跳过其他题型，回到漏题，独立完成并统计', () => {
  const states = Uint8Array.of(0, 4, 8, 5, 0, 4)
  const multi = current => kindProgress(states, '多选题', current)
  assert.equal(multi(1).start, 2)
  assert.equal(multi(2).previous, 0)
  assert.equal(multi(4).pending, 6)
  assert.equal(multi(6).previous, 4)
  states[5] = 6
  assert.equal(multi(6).pending, 2)
  states[1] = 5
  assert.deepEqual(multi(2), {
    total:3, position:1, answered:3, correct:2, previous:0, pending:null, start:2
  })
  assert.equal(kindProgress(states, '判断题', 3).pending, 3)
})
