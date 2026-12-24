<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { onBeforeRouteLeave, useRoute } from 'vue-router'
import { goBack } from './navigation'
import { invoke } from '@tauri-apps/api/core'
import { ArrowRight, Bookmark, Check, ChevronLeft, LayoutGrid, X } from '@lucide/vue'
import AnswerSheet from './AnswerSheet.vue'
import StudyStats from './StudyStats.vue'
import { answerLetters, choiceOrder, includesChoice, labels } from './question'
import { autoNext, autoNextDelay, error, shuffleChoices } from './appState'
import { kindProgress, modes, type Action, type Card, type Mode } from './study'

const bank = Number(useRoute().params.bank)
const mode = useRoute().params.mode as Mode
const card = shallowRef<Card | null>(null)
const finalStats = shallowRef<Pick<Card, 'total' | 'correct'>>()
const busy = ref(false)
const message = ref('')
const choicesJson = computed(() => card.value?.choices)
const choices = computed<string[]>(() => choicesJson.value ? JSON.parse(choicesJson.value) : [])
const orders = new Map<number, number[]>()
const order = computed(() => {
  const current = card.value
  if (!current || !shuffleChoices.value || current.kind === '判断题') return choiceOrder(choices.value.length, false)
  const cached = orders.get(current.id)
  if (cached) return cached
  const shuffled = choiceOrder(choices.value.length, true)
  orders.set(current.id, shuffled)
  return shuffled
})
const isMultiChoice = computed(()=>card.value?.kind === '多选题')
const selectionMask = ref(0)
const draftSelections = new Map<number, number>()
const sheetStates = shallowRef<Uint8Array>()
type KindFilter = { kind: Card['kind'], states: Uint8Array }
const kindFilter = shallowRef<KindFilter | null>(null)
const progress = computed(() => {
  const currentCard = card.value
  if (!currentCard) return
  const scope = kindFilter.value
  return scope ? kindProgress(scope.states, scope.kind, currentCard.position) : { ...currentCard, previous: currentCard.position - 1 }
})
const favoriteWrite = shallowRef<Promise<void>>()
function toggleFavorite() {
  const current = card.value
  if (!current || busy.value || favoriteWrite.value) return
  const favorite = !current.favorite
  card.value = { ...current, favorite }
  favoriteWrite.value = invoke<void>('set_favorite', { bank, mode, id: current.id, favorite })
    .catch(() => {
      card.value = current
      error.value = '收藏状态未保存，请重试'
    })
    .finally(() => { favoriteWrite.value = undefined })
}
const contains = (value:number|null,index:number) =>
  !!card.value && includesChoice(card.value.kind, value, index)
function choose(index:number) {
  if (!card.value || busy.value || card.value.choice !== null) return
  if (isMultiChoice.value) selectionMask.value ^= (1 << index)
  else send({type:'answer',id:card.value.id,choice:index})
}
const questionPanel = ref<HTMLElement>()
let autoNextTimer: number | undefined
let pendingAction: Promise<void> | undefined
function stopAutoNext() {
  clearTimeout(autoNextTimer)
}
onBeforeRouteLeave(async () => {
  stopAutoNext()
  await favoriteWrite.value
  await pendingAction
  stopAutoNext()
})
onUnmounted(() => {
  stopAutoNext()
  document.removeEventListener('visibilitychange', stopAutoNext)
})
async function openAnswerSheet() {
  if (busy.value || !card.value) return
  stopAutoNext()
  busy.value = true
  try {
    const data = await invoke<ArrayBuffer | number[]>('answer_sheet', { bank, mode })
    const states = new Uint8Array(data)
    if (states.length !== card.value.total || states.some(n => n > 10 || (n & 3) === 3)) throw new Error()
    sheetStates.value = states
  } catch { error.value = '答题卡读取失败，请重试' }
  finally { busy.value = false }
}
function closeAnswerSheet(kind: Card['kind'] | '', position?: number) {
  if (!sheetStates.value || !card.value) return
  const states = sheetStates.value
  sheetStates.value = undefined
  const nextFilter = kind ? { kind, states } : null
  if (kind && card.value.kind !== kind) position ??= kindProgress(states, kind, card.value.position).start
  if (!position || position === card.value.position) kindFilter.value = nextFilter
  else send({type:'jump', id:card.value.id, position}, nextFilter)
}
function advance() {
  const currentCard = card.value
  const currentProgress = progress.value
  if (!currentCard || !currentProgress || currentCard.choice === null || busy.value) return
  if (currentProgress.pending !== null) send({type:'jump', id:currentCard.id, position:currentProgress.pending})
  else if (currentCard.pending === null) send({type:'finish', id:currentCard.id})
  else {
    // Other kinds are still pending. Keep the SQLite round resumable.
    stopAutoNext()
    finalStats.value = currentProgress
    message.value = '本轮练习已完成'
  }
}
function send(action: Action, nextFilter = kindFilter.value) {
  if (busy.value) return
  pendingAction = perform(action, nextFilter)
}
async function perform(action: Action, nextFilter: KindFilter | null) {
  stopAutoNext()
  busy.value = true
  try {
    // SQLite only accepts a bookmark for the active question. Commit it before moving.
    if (favoriteWrite.value) await favoriteWrite.value
    const previous = card.value
    const previousProgress = progress.value
    if (action.type === 'answer') {
      if (!previous || previous.id !== action.id) return
      const result = await invoke<Omit<Card, 'stem' | 'choices'>>('practice', { bank, mode, action })
      if (kindFilter.value) kindFilter.value.states[previous.position - 1] |= result.answer === action.choice ? 1 : 2
      card.value = { ...previous, ...result }
    } else {
      card.value = await invoke<Card | null>('practice', { bank, mode, action })
    }
    if (action.type === 'answer' && card.value) {
      draftSelections.delete(action.id)
      const pending = progress.value?.pending
      if (autoNext.value && !document.hidden && questionPanel.value && card.value.answer === action.choice &&
          pending && pending > card.value.position) {
        autoNextTimer = window.setTimeout(advance, autoNextDelay.value * 1000)
      }
    }
    if (action.type === 'jump' && card.value && previous) {
      kindFilter.value = nextFilter
      if (previous.choice === null && selectionMask.value) draftSelections.set(previous.id, selectionMask.value)
      else draftSelections.delete(previous.id)
      selectionMask.value = draftSelections.get(card.value.id) ?? 0
      if (questionPanel.value) questionPanel.value.scrollTop = 0
    }
    if (action.type === 'finish') finalStats.value = previousProgress
    if (!card.value) message.value = action.type === 'finish' ? '本轮练习已完成' :
      mode === 'wrong' ? '暂无错题' : mode === 'favorites' ? '还没有收藏题目' : '题库不存在或已被删除'
  } catch {
    error.value = '操作失败，请重试'
    if (!card.value) message.value = '无法打开练习'
  } finally { busy.value = false }
}
onMounted(() => {
  document.addEventListener('visibilitychange', stopAutoNext)
  send({ type: 'open' })
})
</script>

<template>
  <header class="bar">
    <button aria-label="返回" @click="goBack($router)"><ChevronLeft /></button>
    {{modes[mode]}}
    <button v-if="card && !finalStats" :class="{saved:card.favorite}" :aria-disabled="busy || !!favoriteWrite" :aria-pressed="card.favorite"
      aria-label="收藏题目" @click="toggleFavorite"><Bookmark /></button>
    <span v-else />
  </header>
  <template v-if="card && progress && !finalStats">
    <div class="question-status">
      <div class="question-meta"><small>{{card.kind}}</small>
        <span>{{progress.position}} / {{progress.total}}</span>
        <button class="textlink" :aria-disabled="busy" aria-haspopup="dialog" @click="openAnswerSheet"><LayoutGrid/>答题卡</button>
      </div>
      <progress :value="progress.answered" :max="progress.total" aria-label="本轮已答" />
    </div>
    <main ref="questionPanel" class="question">
      <h1>{{card.stem}}</h1>
      <img v-if="card.image" :src="card.image" class="question-image" alt="题目配图">
      <button v-for="(index,position) in order" :key="card.id + ':' + index" class="option"
        :disabled="card.choice !== null" :aria-busy="busy"
        :aria-pressed="isMultiChoice ? contains(card.choice ?? selectionMask,index) : undefined"
        :class="{picked:isMultiChoice && card.choice === null && contains(selectionMask,index), correct:contains(card.answer,index),
          incorrect:contains(card.choice,index) && !contains(card.answer,index)}"
        @click="choose(index)">
        <b>{{labels[position]}}</b><span>{{choices[index]}}</span>
        <Check v-if="contains(card.answer,index)"/><X v-else-if="contains(card.choice,index)"/>
      </button>
      <aside v-if="card.answer !== null" aria-live="polite">
        <div class="result">
          <img :src="card.answer === card.choice ? '/correct.svg' : '/think.svg'" alt="">
          <b v-if="card.answer === card.choice">回答正确</b>
          <b v-else>正确答案：{{answerLetters(card.kind,card.answer,order)}}</b>
        </div>
        <p v-if="isMultiChoice && card.choice !== null && card.choice !== card.answer">你的选择：{{answerLetters(card.kind,card.choice,order)}}</p>
        <p>{{card.explanation}}</p>
      </aside>
    </main>
    <footer>
      <button v-if="progress.total > 1" :disabled="!progress.previous" :aria-disabled="busy || !progress.previous"
        @click="send({type:'jump', id:card.id, position:progress.previous})"><ChevronLeft/>上一题</button>
      <button v-if="isMultiChoice && card.choice === null" class="primary" :disabled="!selectionMask" :aria-busy="busy"
        @click="send({type:'answer',id:card.id,choice:selectionMask})">提交答案</button>
      <button v-else class="primary" :disabled="card.choice === null" :aria-busy="busy" @click="advance">
        {{progress.pending === null ? '完成练习' : card.choice !== null && (kindFilter ? progress.pending <= card.position : progress.pending !== card.position + 1) ? '继续未答' : '下一题'}}<ArrowRight/>
      </button>
    </footer>
    <AnswerSheet v-if="sheetStates" :card="card" :states="sheetStates" :selected-kind="kindFilter?.kind ?? ''" @close="closeAnswerSheet" />
  </template>
  <main v-else class="empty">
    <img :src="finalStats ? '/correct.svg' : '/focus.svg'" alt="">
    <h1>{{message || '正在加载…'}}</h1>
    <StudyStats v-if="finalStats && finalStats.correct !== null" :count="finalStats.total" :correct="finalStats.correct" />
    <button v-if="message" class="primary" @click="goBack($router)">返回</button>
  </main>
</template>
