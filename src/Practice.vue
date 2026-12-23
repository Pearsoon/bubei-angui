<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { onBeforeRouteLeave, useRoute } from 'vue-router'
import { invoke } from '@tauri-apps/api/core'
import { ArrowRight, Bookmark, Check, ChevronLeft, LayoutGrid, X } from '@lucide/vue'
import AnswerSheet from './AnswerSheet.vue'
import StudyNumbers from './StudyNumbers.vue'
import { answerLetters, includesChoice, labels } from './question'
import { autoNext, autoNextDelay, error } from './appState'
import { modes, type Action, type Card, type Mode } from './study'

const bank = Number(useRoute().params.bank)
const mode = useRoute().params.mode as Mode
const card = shallowRef<Card | null>(null)
const finished = shallowRef<Card>()
const busy = ref(false)
const message = ref('')
const choiceText = computed(() => card.value?.choices)
const choices = computed<string[]>(() => choiceText.value ? JSON.parse(choiceText.value) : [])
const multi = computed(()=>card.value?.kind === '多选题')
const selected = ref(0)
const drafts = new Map<number, number>()
const sheet = shallowRef<Uint8Array>()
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
function jump(position: number) {
  sheet.value = undefined
  if (card.value && position !== card.value.position) {
    send({type:'jump', id:card.value.id, position})
  }
}
function advance() {
  const c = card.value
  if (!c || c.choice === null) return
  if (c.pending === null) send({type:'finish', id:c.id})
  else jump(c.pending)
}
function send(action: Action) {
  if (busy.value) return
  operation = perform(action)
}
async function perform(action: Action) {
  stopAutoNext()
  busy.value = true
  try {
    // SQLite only accepts a bookmark for the active question. Commit it before moving.
    if (favoriteWrite.value) await favoriteWrite.value
    const previous = card.value
    if (action.type === 'answer') {
      if (!previous || previous.id !== action.id) return
      const result = await invoke<Omit<Card, 'stem' | 'choices'>>('practice', { bank, mode, action })
      card.value = { ...previous, ...result }
    } else {
      card.value = await invoke<Card | null>('practice', { bank, mode, action })
    }
    if (action.type === 'answer' && card.value) {
      drafts.delete(action.id)
      if (autoNext.value && !document.hidden && body.value && card.value.answer === action.choice &&
          card.value.pending !== null && card.value.pending > card.value.position) {
        nextTimer = window.setTimeout(advance, autoNextDelay.value * 1000)
      }
    }
    if (action.type === 'jump' && card.value && previous) {
      if (previous.choice === null && selected.value) drafts.set(previous.id, selected.value)
      else drafts.delete(previous.id)
      selected.value = drafts.get(card.value.id) ?? 0
      if (body.value) body.value.scrollTop = 0
    }
    if (action.type === 'finish' && previous) finished.value = previous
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
    <RouterLink to="/" replace aria-label="返回首页"><ChevronLeft /></RouterLink>
    {{modes[mode]}}
    <button v-if="card" :class="{saved:card.favorite}" :aria-disabled="busy || !!favoriteWrite" :aria-pressed="card.favorite"
      aria-label="收藏题目" @click="toggleFavorite"><Bookmark /></button>
    <span v-else />
  </header>
  <template v-if="card">
    <div class="question-status">
      <div class="question-meta"><small>{{card.kind}}</small>
        <span>{{card.position}} / {{card.total}}</span>
        <button class="textlink" :aria-disabled="busy" aria-haspopup="dialog" @click="showSheet"><LayoutGrid/>答题卡</button>
      </div>
      <progress :value="card.answered" :max="card.total" aria-label="本轮已答" />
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
      <button v-if="card.total > 1" :disabled="card.position === 1" :aria-disabled="busy || card.position === 1"
        @click="jump(card.position - 1)"><ChevronLeft/>上一题</button>
      <button v-if="multi && card.choice === null" class="primary" :disabled="!selected" :aria-busy="busy"
        @click="send({type:'answer',id:card.id,choice:selected})">提交答案</button>
      <button v-else class="primary" :disabled="card.choice === null" :aria-busy="busy" @click="advance">
        {{card.pending === null ? '完成练习' : card.choice !== null && card.pending !== card.position + 1 ? '继续未答' : '下一题'}}<ArrowRight/>
      </button>
    </footer>
    <AnswerSheet v-if="sheet" :card="card" :states="sheet" @jump="jump" @close="sheet = undefined" />
  </template>
  <main v-else class="empty">
    <img :src="finished ? '/correct.svg' : '/focus.svg'" alt="">
    <h1>{{message || '正在加载…'}}</h1>
    <StudyNumbers v-if="finished && finished.correct !== null" :count="finished.total" :correct="finished.correct" />
    <RouterLink v-if="message" class="primary" replace to="/">返回首页</RouterLink>
  </main>
</template>
