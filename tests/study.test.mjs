import assert from 'node:assert/strict'
import test from 'node:test'
import { runnerImport } from 'vite'

const { module: { kindProgress } } = await runnerImport('./src/study.ts')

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
