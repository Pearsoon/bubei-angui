<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue'
import AppDialog from './AppDialog.vue'
import type { Card } from './study'

const props = defineProps<{ card: Card, states: (boolean | null)[] }>()
defineEmits<{ jump: [position: number], close: [] }>()
const filters = computed(() => [
  { name: '全部', count: null },
  { name: '答对', count: props.card.correct },
  { name: '答错', count: props.card.answered - props.card.correct },
  { name: '未答', count: props.card.total - props.card.answered },
])
const active = ref('全部')
const items = computed(() => props.states.map((state, i) => ({
  number: i + 1,
  status: state === null ? '未答' : state ? '答对' : '答错',
})))
const filtered = computed(() => active.value === '全部' ? items.value :
  items.value.filter(item => item.status === active.value))

// Keep the full scroll height, but mount only the visible rows and a small buffer.
const viewport = ref<HTMLElement>()
const panelTop = ref<string>()
const columns = 5
const rowRem = 3.25
const rows = (count: number) => Math.ceil(count / columns)
const first = ref(0)
const visible = computed(() => filtered.value.slice(first.value * columns, (first.value + 16) * columns))
function rowHeight() {
  return rowRem * parseFloat(getComputedStyle(document.documentElement).fontSize)
}
function scroll() {
  if (viewport.value) first.value = Math.max(0, Math.floor(viewport.value.scrollTop / rowHeight()) - 3)
}
function locate() {
  const el = viewport.value
  if (!el) return
  const index = filtered.value.findIndex(item => item.number === props.card.position)
  el.scrollTop = index < 0 ? 0 : (Math.floor(index / columns) + .5) * rowHeight() - el.clientHeight / 2
  scroll()
}
async function filter(name: string) {
  // Keep the tabs under the pointer when a short list shrinks the panel.
  if (active.value === '全部') {
    const panel = viewport.value?.closest('dialog')
    if (panel) panelTop.value = panel.getBoundingClientRect().top + 'px'
  }
  active.value = active.value === name ? '全部' : name
  first.value = 0
  await nextTick()
  locate()
}
onMounted(locate)
</script>

<template>
  <AppDialog class="answer-sheet" heading="答题卡" @close="$emit('close')"
    :style="{ marginTop: active === '全部' ? undefined : panelTop }">
    <p class="summary">
      <span>已答 <b>{{ card.answered }}</b> / {{ card.total }}</span>
      <span>正确率 <b>{{ card.answered ? Math.round(card.correct * 100 / card.answered) + '%' : '—' }}</b></span>
    </p>
    <progress :value="card.answered" :max="card.total" aria-label="已答题数"/>
    <section class="filters" aria-label="筛选题目">
      <button v-for="item in filters" :key="item.name" :aria-pressed="active === item.name"
        :data-status="item.name" @click="filter(item.name)">
        {{ item.name }}<b v-if="item.count !== null">{{ item.count }}</b>
      </button>
    </section>
    <section ref="viewport" class="scroll" tabindex="0" aria-label="按题号选题" @scroll="scroll"
      :style="{ height: rows(filtered.length) * rowRem + 'rem' }">
      <section v-if="filtered.length" class="grid" :style="{
        height: rows(filtered.length) * rowRem + 'rem',
        paddingTop: first * rowRem + 'rem',
        gridAutoRows: rowRem + 'rem',
        gridTemplateColumns: 'repeat(' + columns + ', minmax(0,1fr))'
      }">
        <button v-for="item in visible" :key="item.number" :data-status="item.status"
          :aria-label="'第' + item.number + '题，' + item.status"
          :aria-current="item.number === card.position ? 'step' : undefined"
          @click="$emit('jump', item.number)">{{ item.number }}</button>
      </section>
      <p v-else role="status">暂无{{ active === '答错' ? '错题' : active + '题目' }}</p>
    </section>
  </AppDialog>
</template>

<style scoped>
.summary,.filters { flex:none; display:flex; align-items:center; justify-content:space-between }
.summary { margin:.25rem 0 .55rem }
.summary b { color:var(--blue); font-size:1.1rem; margin-left:.2rem }
progress { flex:none }
.filters { margin:.55rem 0 .7rem; border-bottom:1px solid var(--line) }
.filters button { position:relative; min-width:2.75rem; height:2.8rem; font-size:.85rem; color:var(--muted) }
.filters b { margin-left:.26rem; color:var(--ink,inherit); font-weight:600 }
.filters button[aria-pressed=true] { color:var(--blue); font-weight:600 }
.filters button[aria-pressed=true]::after {
  content:""; position:absolute; bottom:-1px; left:50%; transform:translateX(-50%);
  width:1.8rem; height:2px; background:var(--blue);
}
[data-status="答对"] { --ink:#087854; --tint:#e4f8f0 }
[data-status="答错"] { --ink:#c54134; --tint:#ffedea }
.scroll {
  margin:0; max-height:26rem; min-height:3.25rem; overflow:auto; overscroll-behavior:contain;
  overflow-anchor:none; scrollbar-width:thin; scrollbar-color:#d5dbeb transparent;
}
.scroll p { text-align:center; padding:.75rem 0 }
.grid { display:grid; column-gap:.55rem; margin:0; align-items:center; align-content:start }
.grid button {
  height:2.75rem; border-radius:.375rem; background:var(--tint,#f2f4f9); color:var(--ink,#53617c);
  font-size:.9rem; font-weight:600; font-variant-numeric:tabular-nums;
}
.grid button[aria-current] { box-shadow:inset 0 0 0 2px var(--blue) }
.grid button[aria-current][data-status="未答"] { color:var(--blue); background:#edf0ff }
.grid button:focus-visible { outline-offset:-2px }
@media (max-width:370px) {
  .grid { column-gap:.4rem }
  .grid button,.filters button { font-size:.8rem }
}
</style>
