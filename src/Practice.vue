<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { useRoute } from 'vue-router'
import { invoke } from '@tauri-apps/api/core'
import { ArrowRight, Bookmark, Check, ChevronLeft, LayoutGrid, X } from '@lucide/vue'
import AnswerSheet from './AnswerSheet.vue'
import StudyNumbers from './StudyNumbers.vue'
import { autoNext, autoNextDelay, error, modes, type Action, type Card, type Mode, type SheetItem } from './study'

const bank = Number(useRoute().params.bank)
const mode = useRoute().params.mode as Mode
const card = ref<Card | null>(null)
const finished = ref<Card>()
const busy = ref(false)
const message = ref('')
const choices = computed<string[]>(() => card.value ? JSON.parse(card.value.choices) : [])
const label = (index: number) => String.fromCharCode(65 + index)
const multi = computed(()=>card.value?.kind === '多选题')
const selected = ref(0)
const drafts = new Map<number, number>()
const sheet = shallowRef<SheetItem[]>()
const pendingFavorites = ref(new Map<number, boolean>())
const saved = computed(() => card.value ? pendingFavorites.value.get(card.value.id) ?? card.value.favorite : false)
async function toggleFavorite() {
  if (!card.value || busy.value || pendingFavorites.value.has(card.value.id)) return
  const { id, favorite } = card.value
  pendingFavorites.value.set(id, !favorite)
  try {
    await invoke('set_favorite', { bank, mode, id, favorite: !favorite })
    if (card.value?.id === id) card.value.favorite = !favorite
  } catch { error.value = '收藏状态未保存，请重试' }
  finally { pendingFavorites.value.delete(id) }
}
const contains = (value:number|null,index:number) => value !== null &&
  (multi.value ? Boolean(value & (1 << index)) : value === index)
const letters = (value:number) => choices.value.map((_,i)=>contains(value,i) ? label(i) : '').join('')
function choose(index:number) {
  if (!card.value || busy.value || card.value.choice !== null) return
  if (multi.value) selected.value ^= (1 << index)
  else void send({type:'answer',id:card.value.id,choice:index})
}
const body = ref<HTMLElement>()
let nextTimer: number | undefined
onUnmounted(() => clearTimeout(nextTimer))
async function showSheet() {
  if (busy.value || !card.value) return
  clearTimeout(nextTimer)
  busy.value = true
  try {
    const states = await invoke<SheetItem[]>('answer_sheet', { bank, mode })
    if (states.length !== card.value.total) throw new Error()
    sheet.value = states
  } catch { error.value = '答题卡读取失败，请重试' }
  finally { busy.value = false }
}
function jump(position: number) {
  sheet.value = undefined
  if (card.value && position !== card.value.position) {
    void send({type:'jump', id:card.value.id, position})
  }
}
function advance() {
  const c = card.value
  if (!c || c.choice === null) return
  if (c.pending === null) void send({type:'finish', id:c.id})
  else jump(c.position === c.total ? c.pending : c.position + 1)
}
async function send(action: Action) {
  if (busy.value) return
  clearTimeout(nextTimer)
  busy.value = true
  try {
    const previous = card.value
    card.value = await invoke<Card | null>('practice', { bank, mode, action })
    if (action.type === 'answer' && card.value) {
      // Answer and bookmark requests can finish in either order.
      if (previous?.id === card.value.id) card.value.favorite = previous.favorite
      drafts.delete(action.id)
      if (autoNext.value && body.value && card.value.answer === action.choice &&
          card.value.pending !== null && card.value.position < card.value.total) {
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
      mode === 'wrong' ? '暂无错题' : '还没有收藏题目'
  } catch {
    error.value = '操作失败，请重试'
    if (!card.value) message.value = '无法打开练习'
  } finally { busy.value = false }
}
onMounted(() => send({ type: 'open' }))
</script>

<template>
  <header class="bar">
    <RouterLink to="/" replace aria-label="返回首页"><ChevronLeft /></RouterLink>
    {{modes[mode]}}
    <button v-if="card" :class="{saved}" :aria-disabled="busy || pendingFavorites.has(card.id)" :aria-pressed="saved"
      aria-label="收藏题目" @click="toggleFavorite"><Bookmark /></button>
    <span v-else />
  </header>
  <template v-if="card">
    <main ref="body" class="question">
      <div class="question-meta"><small>{{card.kind}}</small>
        <span>{{card.position}} / {{card.total}}</span>
        <button class="textlink" :aria-disabled="busy" aria-haspopup="dialog" @click="showSheet"><LayoutGrid/>答题卡</button>
      </div>
      <progress :value="card.answered" :max="card.total" aria-label="本轮已答" />
      <h1>{{card.stem}}</h1>
      <button v-for="(choice,index) in choices" :key="index" class="option"
        :disabled="card.choice !== null" :aria-busy="busy"
        :aria-pressed="multi ? contains(card.choice ?? selected,index) : undefined"
        :class="{picked:multi && !card.choice && contains(selected,index), correct:contains(card.answer,index),
          incorrect:contains(card.choice,index) && !contains(card.answer,index)}"
        @click="choose(index)">
        <b>{{label(index)}}</b><span>{{choice}}</span>
        <Check v-if="contains(card.answer,index)"/><X v-else-if="contains(card.choice,index)"/>
      </button>
      <aside v-if="card.answer !== null" aria-live="polite">
        <div class="result">
          <img :src="card.answer === card.choice ? '/correct.svg' : '/think.svg'" alt="">
          <b v-if="card.answer === card.choice">回答正确</b>
          <b v-else>正确答案：{{letters(card.answer)}}</b>
        </div>
        <p v-if="multi && card.choice !== null && card.choice !== card.answer">你的选择：{{letters(card.choice)}}</p>
        <p>{{card.explanation}}</p>
      </aside>
    </main>
    <footer>
      <button v-if="card.total > 1" :disabled="card.position === 1" :aria-disabled="busy || card.position === 1"
        @click="jump(card.position - 1)"><ChevronLeft/>上一题</button>
      <button v-if="multi && card.choice === null" class="primary" :disabled="!selected" :aria-busy="busy"
        @click="send({type:'answer',id:card.id,choice:selected})">提交答案</button>
      <button v-else class="primary" :disabled="card.choice === null" :aria-busy="busy" @click="advance">
        {{card.pending === null ? '完成练习' : card.position === card.total && card.choice !== null ? '继续未答' : '下一题'}}<ArrowRight/>
      </button>
    </footer>
    <AnswerSheet v-if="sheet" :card="card" :states="sheet" @jump="jump" @close="sheet = undefined" />
  </template>
  <main v-else class="empty">
    <img :src="finished ? '/correct.svg' : '/focus.svg'" alt="">
    <h1>{{message || '正在加载…'}}</h1>
    <StudyNumbers v-if="finished" :count="finished.total" :correct="finished.correct" />
    <RouterLink v-if="message" class="primary" replace to="/">返回首页</RouterLink>
  </main>
</template>
