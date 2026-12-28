<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, shallowRef } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import { goBack } from './navigation'
import { invoke } from '@tauri-apps/api/core'
import { ArrowRight, Bookmark, Check, ChevronDown, ChevronLeft, LayoutGrid, X } from '@lucide/vue'
import AppDialog from './AppDialog.vue'
import AnswerSheet from './AnswerSheet.vue'
import StudyStats from './StudyStats.vue'
import { answerLetters, choiceOrder, includesChoice, labels } from './question'
import { autoNext, autoNextDelay, error, shuffleChoices } from './appState'
import { groupQuestions, kindProgress, recordAnswer, modes, type Action, type Card, type Group, type Mode } from './study'

const { params } = useRoute()
const router = useRouter()
const bank = Number(params.bank)
const mode = params.mode as Mode
const [practiceTitle, readingTitle] = modes[mode]
const card = shallowRef<Card | null>(null)
// Reading leaves the practice cursor on the original question.
const practiceId = ref<number>()
const reading = computed(() => practiceId.value !== undefined)
const title = computed(() => reading.value ? readingTitle : practiceTitle)
const modeMenu = ref(false)
const finalStats = shallowRef<Pick<Card, 'total' | 'correct'>>()
const busy = ref(false)
const message = ref('')
const choicesJson = computed(() => card.value?.choices)
const choices = computed<string[]>(() => choicesJson.value ? JSON.parse(choicesJson.value) : [])
const orders = new Map<number, readonly number[]>()
const order = computed(() => {
  const current = card.value
  if (!current || reading.value || !shuffleChoices.value || current.kind === '判断题') return choiceOrder(choices.value.length, false)
  const cached = orders.get(current.id)
  if (cached) return cached
  const shuffled = choiceOrder(choices.value.length, true)
  orders.set(current.id, shuffled)
  return shuffled
})
const isMultiChoice = computed(()=>card.value?.kind === '多选题')
const draftSelections = reactive(new Map<number, number>())
const selectionMask = computed(() => card.value ? draftSelections.get(card.value.id) ?? 0 : 0)
const sections = shallowRef<Group[]>()
const kindFilter = shallowRef<Group | null>(null)
const progress = computed(() => {
  const currentCard = card.value
  if (!currentCard) return
  const scope = kindFilter.value
  return scope ? kindProgress(scope, currentCard.position, reading.value) : {
    position: currentCard.position, previous: currentCard.position - 1, total: currentCard.total,
    correct: currentCard.correct, answered: currentCard.answered,
    pending: reading.value ? (currentCard.position < currentCard.total ? currentCard.position + 1 : null) : currentCard.pending,
  }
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
  if (!card.value || reading.value || busy.value || card.value.choice !== null) return
  if (isMultiChoice.value) draftSelections.set(card.value.id, selectionMask.value ^ (1 << index))
  else send({type:'answer',id:card.value.id,choice:index})
}
const questionPanel = ref<HTMLElement>()
let swipeStart: Touch | undefined
function startSwipe(event: TouchEvent) {
  swipeStart = !busy.value && event.touches.length === 1 ? event.touches[0] : undefined
}
function moveSwipe(event: TouchEvent) {
  const point = event.touches[0]
  if (!swipeStart || event.touches.length !== 1) return
  const dx = Math.abs(point.clientX - swipeStart.clientX)
  const dy = Math.abs(point.clientY - swipeStart.clientY)
  if (dy > 10 && dy > dx) swipeStart = undefined
  else if (dx > 10 && dx > dy && event.cancelable) event.preventDefault()
}
function endSwipe(event: TouchEvent) {
  const start = swipeStart
  swipeStart = undefined
  const end = event.changedTouches[0]
  const current = progress.value
  if (!start || event.touches.length || end.identifier !== start.identifier || !current || busy.value || sections.value || modeMenu.value) return
  const dx = end.clientX - start.clientX
  if (Math.abs(dx) < 48 || Math.abs(dx) < 2 * Math.abs(end.clientY - start.clientY)) return
  if (event.cancelable) event.preventDefault()
  // Swipe through adjacent questions, even when the next unanswered one is elsewhere.
  if (dx > 0) {
    if (current.previous) jump(current.previous)
  } else if (current.position < current.total) {
    jump(kindFilter.value ? kindFilter.value.items[current.position] : current.position + 1)
  }
}
let autoNextTimer: number | undefined
let pendingAction: Promise<void> | undefined
function stopAutoNext() {
  swipeStart = undefined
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
    if (states.length !== card.value.total) throw new Error()
    sections.value = groupQuestions(states)
  } catch { error.value = '答题卡读取失败，请重试' }
  finally { busy.value = false }
}
function closeAnswerSheet(group: Group | undefined, position?: number) {
  if (!sections.value || !card.value) return
  sections.value = undefined
  if (group && card.value.kind !== group.name) position ??= reading.value ? group.items[0] : kindProgress(group, 1).pending ?? group.items[0]
  if (!position || position === card.value.position) kindFilter.value = group ?? null
  else jump(position, group ?? null)
}
function jump(position: number, filter = kindFilter.value) {
  if (!card.value) return
  send(practiceId.value === undefined
    ? {type:'jump', id:card.value.id, position}
    : {type:'read', id:practiceId.value, position}, filter)
}
function openModeMenu() {
  if (busy.value) return
  stopAutoNext()
  modeMenu.value = true
}
function switchMode() {
  modeMenu.value = false
  if (!card.value) return
  if (practiceId.value === undefined) send({type:'read', id:card.value.id})
  else send({type:'jump', id:practiceId.value, position:card.value.position})
}
function advance() {
  const currentCard = card.value
  const currentProgress = progress.value
  if (!currentCard || !currentProgress || busy.value || (!reading.value && currentCard.choice === null)) return
  if (currentProgress.pending !== null) jump(currentProgress.pending)
  else if (reading.value) goBack(router)
  else if (currentCard.pending === null) send({type:'finish', id:currentCard.id})
  else {
    // Other kinds are still pending. Keep the SQLite round resumable.
    stopAutoNext()
    finalStats.value = currentProgress
    message.value = '本轮练习已完成'
  }
}
function send(action: Action, nextFilter = kindFilter.value) {
  if (busy.value || (reading.value && (action.type === 'answer' || action.type === 'finish'))) return
  pendingAction = perform(action, nextFilter)
}
async function submitAnswer(action: Extract<Action, {type:'answer'}>, group: Group | null) {
  const previous = card.value
  if (!previous || previous.id !== action.id || previous.choice !== null) return
  const result = await invoke<Omit<Card, 'stem' | 'choices' | 'image'>>('practice', { bank, mode, action })
  const correct = result.answer === action.choice
  if (group) recordAnswer(group, previous.position, correct)
  card.value = { ...previous, ...result }
  draftSelections.delete(action.id)
  const pending = progress.value?.pending
  if (correct && autoNext.value && !document.hidden && questionPanel.value && pending && pending > result.position) {
    autoNextTimer = window.setTimeout(advance, autoNextDelay.value * 1000)
  }
}
async function perform(action: Action, nextFilter: Group | null) {
  stopAutoNext()
  busy.value = true
  try {
    // SQLite only accepts a bookmark for the active question. Commit it before moving.
    if (favoriteWrite.value) await favoriteWrite.value
    if (action.type === 'answer') {
      await submitAnswer(action, nextFilter)
    } else {
      const next = await invoke<Card | null>('practice', { bank, mode, action })
      if (action.type === 'finish') finalStats.value = progress.value
      card.value = next
      if ((action.type === 'jump' || action.type === 'read') && next) {
        practiceId.value = action.type === 'read' ? action.id : undefined
        kindFilter.value = nextFilter
        if (questionPanel.value) questionPanel.value.scrollTop = 0
      }
    }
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
    <button v-if="card && !finalStats" class="study-title" aria-haspopup="dialog" :aria-expanded="modeMenu"
      :aria-disabled="busy" @click="openModeMenu">
      {{title}}<ChevronDown/>
    </button>
    <template v-else>{{practiceTitle}}</template>
    <button v-if="card && !finalStats" :class="{saved:card.favorite}" :aria-disabled="busy || !!favoriteWrite" :aria-pressed="card.favorite"
      aria-label="收藏题目" @click="toggleFavorite"><Bookmark /></button>
    <span v-else />
  </header>
  <template v-if="card && progress && !finalStats">
    <AppDialog v-if="modeMenu" class="mode-menu" heading="切换模式" dropdown dismiss-on-backdrop @close="modeMenu = false">
      <button class="study-title" aria-current="true" @click="modeMenu = false">{{title}}<ChevronDown/></button>
      <button @click="switchMode">{{reading ? practiceTitle : readingTitle}}</button>
    </AppDialog>
    <div class="question-status">
      <div class="question-meta"><small>{{card.kind}}</small>
        <span>{{progress.position}} / {{progress.total}}</span>
        <button class="textlink" :aria-disabled="busy" aria-haspopup="dialog" @click="openAnswerSheet"><LayoutGrid/>答题卡</button>
      </div>
      <progress :value="reading ? progress.position : progress.answered" :max="progress.total" :aria-label="reading ? '背题位置' : '本轮已答'" />
    </div>
    <main ref="questionPanel" class="question" @touchstart.passive="startSwipe"
      @touchmove="moveSwipe" @touchend="endSwipe" @touchcancel="swipeStart = undefined">
      <button v-if="reading && card.resume && !kindFilter" class="textlink resume-reading"
        :aria-disabled="busy" @click="jump(card.resume)">续背第 {{card.resume}} 题<ArrowRight/></button>
      <h1>{{card.stem}}</h1>
      <img v-if="card.image" :src="card.image" class="question-image" alt="题目配图">
      <button v-for="(index,position) in order" :key="card.id + ':' + reading + ':' + index" class="option"
        :disabled="reading || card.choice !== null" :aria-busy="busy"
        :aria-pressed="!reading && isMultiChoice ? contains(card.choice ?? selectionMask,index) : undefined"
        :class="{picked:!reading && isMultiChoice && card.choice === null && contains(selectionMask,index), correct:contains(card.answer,index),
          incorrect:contains(card.choice,index) && !contains(card.answer,index)}"
        @click="choose(index)">
        <b>{{labels[position]}}</b><span>{{choices[index]}}</span>
        <Check v-if="contains(card.answer,index)"/><X v-else-if="contains(card.choice,index)"/>
      </button>
      <aside v-if="card.answer !== null" aria-live="polite">
        <div class="result">
          <img v-if="!reading" :src="card.answer === card.choice ? '/correct.svg' : '/think.svg'" alt="">
          <b v-if="card.answer === card.choice">回答正确</b>
          <b v-else>正确答案：{{answerLetters(card.kind,card.answer,order)}}</b>
        </div>
        <p v-if="isMultiChoice && card.choice !== null && card.choice !== card.answer">你的选择：{{answerLetters(card.kind,card.choice,order)}}</p>
        <p v-if="card.explanation">{{card.explanation}}</p>
      </aside>
    </main>
    <footer>
      <button v-if="progress.total > 1" :disabled="!progress.previous" :aria-disabled="busy || !progress.previous"
        @click="jump(progress.previous)"><ChevronLeft/>上一题</button>
      <button v-if="!reading && isMultiChoice && card.choice === null" class="primary" :disabled="!selectionMask" :aria-busy="busy"
        @click="send({type:'answer',id:card.id,choice:selectionMask})">提交答案</button>
      <button v-else class="primary" :disabled="!reading && card.choice === null" :aria-busy="busy" @click="advance">
        {{progress.pending === null ? (reading ? '结束背题' : '完成练习') :
          card.choice !== null && (kindFilter ? progress.pending <= card.position : progress.pending !== card.position + 1) ? '继续未答' : '下一题'}}<ArrowRight/>
      </button>
    </footer>
    <AnswerSheet v-if="sections" :card="card" :reading="reading" :sections="sections" :selected-kind="kindFilter?.name ?? ''" @close="closeAnswerSheet" />
  </template>
  <main v-else class="empty">
    <img :src="finalStats ? '/correct.svg' : '/focus.svg'" alt="">
    <h1>{{message || '正在加载…'}}</h1>
    <StudyStats v-if="finalStats && finalStats.correct !== null" :count="finalStats.total" :correct="finalStats.correct" />
    <button v-if="message" class="primary" @click="goBack($router)">返回</button>
  </main>
</template>
