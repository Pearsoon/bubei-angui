<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { onBeforeRouteLeave, useRoute } from 'vue-router'
import { goBack } from './navigation'
import { invoke } from '@tauri-apps/api/core'
import { ArrowRight, Bookmark, Check, ChevronLeft, LayoutGrid, X } from '@lucide/vue'
import AnswerSheet from './AnswerSheet.vue'
import StudyNumbers from './StudyNumbers.vue'
import { answerLetters, includesChoice, labels } from './question'
import { autoNext, autoNextDelay, error } from './appState'
import { kindProgress, modes, type Action, type Card, type Mode } from './study'

const bank = Number(useRoute().params.bank)
const mode = useRoute().params.mode as Mode
const card = shallowRef<Card | null>(null)
const finished = shallowRef<Pick<Card, 'total' | 'correct'>>()
const busy = ref(false)
const message = ref('')
const choiceText = computed(() => card.value?.choices)
const choices = computed<string[]>(() => choiceText.value ? JSON.parse(choiceText.value) : [])
const multi = computed(()=>card.value?.kind === '多选题')
const selected = ref(0)
const drafts = new Map<number, number>()
const sheet = shallowRef<Uint8Array>()
type Filter = { kind: Card['kind'], states: Uint8Array }
const filter = shallowRef<Filter | null>(null)
const progress = computed(() => {
  const c = card.value
  if (!c) return
  const f = filter.value
  return f ? kindProgress(f.states, f.kind, c.position) : { ...c, previous: c.position - 1 }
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
  if (multi.value) selected.value ^= (1 << index)
  else send({type:'answer',id:card.value.id,choice:index})
}
const body = ref<HTMLElement>()
let nextTimer: number | undefined
let operation: Promise<void> | undefined
function stopAutoNext() {
  clearTimeout(nextTimer)
}
onBeforeRouteLeave(async () => {
  stopAutoNext()
  await favoriteWrite.value
  await operation
  stopAutoNext()
})
onUnmounted(() => {
  stopAutoNext()
  document.removeEventListener('visibilitychange', stopAutoNext)
})
async function showSheet() {
  if (busy.value || !card.value) return
  stopAutoNext()
  busy.value = true
  try {
    const data = await invoke<ArrayBuffer | number[]>('answer_sheet', { bank, mode })
    const states = new Uint8Array(data)
    if (states.length !== card.value.total || states.some(n => n > 10 || (n & 3) === 3)) throw new Error()
    sheet.value = states
  } catch { error.value = '答题卡读取失败，请重试' }
  finally { busy.value = false }
}
function closeSheet(kind: Card['kind'] | '', position?: number) {
  if (!sheet.value || !card.value) return
  const states = sheet.value
  sheet.value = undefined
  const next = kind ? { kind, states } : null
  if (kind && card.value.kind !== kind) position ??= kindProgress(states, kind, card.value.position).start
  if (!position || position === card.value.position) filter.value = next
  else send({type:'jump', id:card.value.id, position}, next)
}
function advance() {
  const c = card.value
  const p = progress.value
  if (!c || !p || c.choice === null || busy.value) return
  if (p.pending !== null) send({type:'jump', id:c.id, position:p.pending})
  else if (c.pending === null) send({type:'finish', id:c.id})
  else {
    // Other kinds are still pending. Keep the SQLite round resumable.
    stopAutoNext()
    finished.value = p
    message.value = '本轮练习已完成'
  }
}
function send(action: Action, nextFilter = filter.value) {
  if (busy.value) return
  operation = perform(action, nextFilter)
}
async function perform(action: Action, nextFilter: Filter | null) {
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
      if (filter.value) filter.value.states[previous.position - 1] |= result.answer === action.choice ? 1 : 2
      card.value = { ...previous, ...result }
    } else {
      card.value = await invoke<Card | null>('practice', { bank, mode, action })
    }
    if (action.type === 'answer' && card.value) {
      drafts.delete(action.id)
      const pending = progress.value?.pending
      if (autoNext.value && !document.hidden && body.value && card.value.answer === action.choice &&
          pending && pending > card.value.position) {
        nextTimer = window.setTimeout(advance, autoNextDelay.value * 1000)
      }
    }
    if (action.type === 'jump' && card.value && previous) {
      filter.value = nextFilter
      if (previous.choice === null && selected.value) drafts.set(previous.id, selected.value)
      else drafts.delete(previous.id)
      selected.value = drafts.get(card.value.id) ?? 0
      if (body.value) body.value.scrollTop = 0
    }
    if (action.type === 'finish') finished.value = previousProgress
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
    <button v-if="card && !finished" :class="{saved:card.favorite}" :aria-disabled="busy || !!favoriteWrite" :aria-pressed="card.favorite"
      aria-label="收藏题目" @click="toggleFavorite"><Bookmark /></button>
    <span v-else />
  </header>
  <template v-if="card && progress && !finished">
    <div class="question-status">
      <div class="question-meta"><small>{{card.kind}}</small>
        <span>{{progress.position}} / {{progress.total}}</span>
        <button class="textlink" :aria-disabled="busy" aria-haspopup="dialog" @click="showSheet"><LayoutGrid/>答题卡</button>
      </div>
      <progress :value="progress.answered" :max="progress.total" aria-label="本轮已答" />
    </div>
    <main ref="body" class="question">
      <h1>{{card.stem}}</h1>
      <button v-for="(choice,index) in choices" :key="index" class="option"
        :disabled="card.choice !== null" :aria-busy="busy"
        :aria-pressed="multi ? contains(card.choice ?? selected,index) : undefined"
        :class="{picked:multi && card.choice === null && contains(selected,index), correct:contains(card.answer,index),
          incorrect:contains(card.choice,index) && !contains(card.answer,index)}"
        @click="choose(index)">
        <b>{{labels[index]}}</b><span>{{choice}}</span>
        <Check v-if="contains(card.answer,index)"/><X v-else-if="contains(card.choice,index)"/>
      </button>
      <aside v-if="card.answer !== null" aria-live="polite">
        <div class="result">
          <img :src="card.answer === card.choice ? '/correct.svg' : '/think.svg'" alt="">
          <b v-if="card.answer === card.choice">回答正确</b>
          <b v-else>正确答案：{{answerLetters(card.kind,card.answer)}}</b>
        </div>
        <p v-if="multi && card.choice !== null && card.choice !== card.answer">你的选择：{{answerLetters(card.kind,card.choice)}}</p>
        <p>{{card.explanation}}</p>
      </aside>
    </main>
    <footer>
      <button v-if="progress.total > 1" :disabled="!progress.previous" :aria-disabled="busy || !progress.previous"
        @click="send({type:'jump', id:card.id, position:progress.previous})"><ChevronLeft/>上一题</button>
      <button v-if="multi && card.choice === null" class="primary" :disabled="!selected" :aria-busy="busy"
        @click="send({type:'answer',id:card.id,choice:selected})">提交答案</button>
      <button v-else class="primary" :disabled="card.choice === null" :aria-busy="busy" @click="advance">
        {{progress.pending === null ? '完成练习' : card.choice !== null && (filter ? progress.pending <= card.position : progress.pending !== card.position + 1) ? '继续未答' : '下一题'}}<ArrowRight/>
      </button>
    </footer>
    <AnswerSheet v-if="sheet" :card="card" :states="sheet" :selected-kind="filter?.kind ?? ''" @close="closeSheet" />
  </template>
  <main v-else class="empty">
    <img :src="finished ? '/correct.svg' : '/focus.svg'" alt="">
    <h1>{{message || '正在加载…'}}</h1>
    <StudyNumbers v-if="finished && finished.correct !== null" :count="finished.total" :correct="finished.correct" />
    <button v-if="message" class="primary" @click="goBack($router)">返回</button>
  </main>
</template>
