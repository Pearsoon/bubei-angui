import assert from 'node:assert/strict'
import test from 'node:test'
import { runnerImport } from 'vite'

const { module: { accuracy, groupQuestions, positionIndex, nextUnanswered, studyProgress, recordAnswer } } = await runnerImport('./src/study.ts')
const { module: { choiceOrder, answerLetters } } = await runnerImport('./src/question.ts')

test('正确率在半个百分点时向上取整，未答时不显示百分比', () => {
  assert.equal(accuracy(23, 40), '58%')
  assert.equal(accuracy(0, 0), '—')
  assert.equal(accuracy(0, 1), '0%')
})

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

test('背题切回答题后上一题仍相邻，只有右侧按钮跟随待答位置', () => {
  const card = { position:50, total:60, answered:9, correct:8, pending:10 }
  for (const reading of [true, false]) {
    const progress = studyProgress(card, null, reading)
    assert.equal(progress.previous, 49)
    assert.equal(progress.next, 51)
    assert.equal(progress.pending, reading ? 51 : 10)
  }
  assert.equal(studyProgress({...card,position:1}, null, false).previous, 0)
  assert.equal(studyProgress({...card,position:60}, null, true).pending, null)
})

test('按题型跳过其他题型，回到漏题，独立完成并统计', () => {
  const states = Uint8Array.of(0, 4, 8, 5, 0, 4)
  const [, group, judgment] = groupQuestions(states)
  const multi = position => studyProgress({position}, group, false)
  assert.equal(nextUnanswered(group), 2)
  assert.equal(multi(2).previous, 0)
  assert.equal(multi(4).pending, 6)
  assert.equal(multi(6).previous, 4)
  recordAnswer(group, 6, false)
  assert.equal(multi(6).pending, 2)
  recordAnswer(group, 2, true)
  assert.deepEqual(group, groupQuestions(states)[1])
  assert.deepEqual(multi(2), {
    total:3, position:1, answered:3, correct:2, previous:0, next:4, pending:null
  })
  assert.equal(nextUnanswered(judgment), 3)
})

test('背题按同题型顺序浏览，包含已答题，末题不回绕', () => {
  const [, group] = groupQuestions(Uint8Array.of(0, 4, 8, 5, 0, 6))
  const read = position => studyProgress({position}, group, true)
  assert.equal(read(2).pending, 4)
  assert.equal(read(4).pending, 6)
  assert.equal(read(6).pending, null)
  assert.equal(read(6).previous, 4)
  const practice = studyProgress({position:6}, group, false)
  assert.equal(practice.previous, 4)
  assert.equal(practice.pending, 2)
  assert.equal(practice.next, null)
})

test('稀疏题号和筛选后缺失的当前位置，非法状态拒绝显示', () => {
  const items = [2, 5, 19, 23, 10000]
  for (const n of [1, 2, 5, 17, 19, 23, 10000, 10001])
    assert.equal(positionIndex(items, n), items.indexOf(n))
  assert.equal(positionIndex([], 1), -1)
  assert.throws(() => groupQuestions(new Uint8Array()))
  for (const n of [3, 7, 11, 12, 255]) assert.throws(() => groupQuestions(Uint8Array.of(n)))
})
