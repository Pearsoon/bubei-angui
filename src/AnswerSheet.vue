<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import AppDialog from './AppDialog.vue'
import { questionKinds, type Kind } from './question'
import { scale } from './appState'
import type { Card } from './study'

const props = defineProps<{ card: Card, states: Uint8Array, selectedKind: Kind | '' }>()
defineEmits<{ close: [kind: Kind | '', position?: number] }>()
const kind = ref(props.selectedKind)
const statusFilter = ref('全部')
const statuses = ['未答', '答对', '答错']
const status = (number: number) => statuses[props.states[number - 1] & 3]
const sections = computed(() => {
  const groups = questionKinds.map(name => ({ name, items: [] as number[], correct: 0, answered: 0 }))
  const states = props.states
  for (let i = 0; i < states.length; i++) {
    const group = groups[states[i] >> 2]
    group.items.push(i + 1)
    if (states[i] & 3) group.answered++
    if ((states[i] & 3) === 1) group.correct++
  }
  return groups.filter(group => group.items.length)
})
const grouped = computed(() => !kind.value && sections.value.length > 1)
const stats = computed(() => {
  let total = 0, correct = 0, answered = 0
  for (const group of sections.value) {
    if (kind.value && group.name !== kind.value) continue
    total += group.items.length
    answered += group.answered
    correct += group.correct
  }
  return { total, correct, answered }
})
const filters = computed(() => [
  { name: '答对', count: stats.value.correct },
  { name: '答错', count: stats.value.answered - stats.value.correct },
  { name: '未答', count: stats.value.total - stats.value.answered },
])
const viewport = ref<HTMLElement>()
const columns = 5
const rowRem = 3.5
const headingRem = 2.5
const gapRem = .75
const gridHeight = (count:number) => Math.ceil(count / columns) * rowRem
const maxHeightRem = headingRem + 7 * rowRem
// Keep the dialog stable as the filters change, even with a short list.
const fullHeight = computed(() => sections.value.length > 1 ? sections.value.reduce((sum, group) =>
  sum + gapRem + headingRem + gridHeight(group.items.length), -gapRem) : gridHeight(props.states.length))

// Offsets include the heading and each group's partially filled final row.
const layout = computed(() => {
  const groups = []
  let top = 0, current = -1
  const statusCode = statuses.indexOf(statusFilter.value)
  for (const section of sections.value) {
    if (kind.value && section.name !== kind.value) continue
    const matches = statusCode < 0 ? section.items :
      section.items.filter(number => (props.states[number - 1] & 3) === statusCode)
    if (!matches.length) continue
    if (groups.length) top += gapRem
    if (grouped.value) top += headingRem
    const index = matches.indexOf(props.card.position)
    if (index >= 0) current = top + (Math.floor(index / columns) + .5) * rowRem
    const height = gridHeight(matches.length)
    groups.push({ name:section.name, matches, top, height })
    top += height
  }
  return { groups, current }
})

// Only mount the visible rows plus a small buffer, including at group boundaries.
const scrollTopRem = ref(0)
const viewportHeightRem = ref(maxHeightRem)
const visible = computed(() => layout.value.groups.map(group => {
  const first = Math.max(0, Math.floor((scrollTopRem.value - group.top) / rowRem) - 3)
  const last = Math.ceil((scrollTopRem.value + viewportHeightRem.value - group.top) / rowRem) + 3
  const buttons = last > first ? group.matches.slice(first * columns, last * columns) : []
  return { ...group, buttons, offset: buttons.length ? first * rowRem : 0 }
}))
let rootFontPx = 16
function scroll() {
  if (viewport.value) scrollTopRem.value = Math.floor(viewport.value.scrollTop / rootFontPx)
}
function locate() {
  const el = viewport.value
  if (!el) return
  rootFontPx = parseFloat(getComputedStyle(document.documentElement).fontSize)
  viewportHeightRem.value = el.clientHeight / rootFontPx
  const header = grouped.value ? headingRem : 0
  el.scrollTop = (layout.value.current - header / 2) * rootFontPx - el.clientHeight / 2
  scroll()
}
function resize() {
  // Both rem row height and the dialog's available space can change.
  nextTick(locate)
}
watch([scale, kind, statusFilter], resize)
onMounted(() => {
  locate()
  window.addEventListener('resize', resize)
})
onUnmounted(() => window.removeEventListener('resize', resize))
</script>

<template>
  <AppDialog class="answer-sheet" heading="答题卡" dismiss-on-backdrop @close="$emit('close', kind)">
    <template #actions>
      <section v-if="sections.length > 1" class="kinds" aria-label="筛选题型">
        <button aria-label="全部题型" :aria-pressed="!kind" @click="kind = ''">全部</button>
        <button v-for="section in sections" :key="section.name" :aria-label="section.name"
          :aria-pressed="kind === section.name" @click="kind = section.name">{{ section.name.slice(0, 2) }}</button>
      </section>
      <small v-else>{{ sections[0]?.name }}</small>
    </template>
    <p class="summary">
      <span>已答 <b>{{ stats.answered }}</b> / {{ stats.total }}</span>
      <span>正确率 <b>{{ stats.answered ? Math.round(stats.correct * 100 / stats.answered) + '%' : '—' }}</b></span>
    </p>
    <progress :value="stats.answered" :max="stats.total || 1" aria-label="已答题数"/>
    <section class="filters" aria-label="筛选题目">
      <button v-for="item in filters" :key="item.name" :aria-pressed="statusFilter === item.name"
        :data-status="item.name" @click="statusFilter = statusFilter === item.name ? '全部' : item.name">
        {{ item.name }} <b>{{ item.count }}</b>
      </button>
    </section>
    <section ref="viewport" class="scroll dialog-scroll" tabindex="0" aria-label="按题号选题" @scroll="scroll"
      :style="{ height: Math.min(fullHeight, maxHeightRem) + 'rem', '--heading': headingRem + 'rem', '--group-gap': gapRem + 'rem' }">
      <section v-for="group in visible" :key="group.name" class="group" :aria-label="group.name">
        <h3 v-if="grouped" :class="{ pinned: viewportHeightRem >= headingRem + rowRem && group.height + headingRem > viewportHeightRem }">{{ group.name }}<small>{{ group.matches.length }} 题</small></h3>
        <section class="grid" :style="{
          height: group.height + 'rem',
          paddingTop: group.offset + 'rem',
          gridAutoRows: rowRem + 'rem',
          gridTemplateColumns: 'repeat(' + columns + ', minmax(0,1fr))'
        }">
          <button v-for="number in group.buttons" :key="number" :data-status="status(number)" :class="{ long: number >= 10000 }"
            :aria-label="'第' + number + '题，' + group.name + '，' + status(number)"
            :aria-current="number === card.position ? 'step' : undefined"
            @click="$emit('close', kind, number)">{{ number }}</button>
        </section>
      </section>
      <p v-if="!visible.length" role="status">
        暂无{{ statusFilter === '答错' ? '错题' : statusFilter + '题目' }}
        <button @click="statusFilter = '全部'">清除筛选</button>
      </p>
    </section>
  </AppDialog>
</template>

<style scoped>
.kinds { display:flex; margin:0 -.45rem 0 0; font-size:.875rem; font-weight:400 }
.kinds button { width:3.15rem; height:2.75rem; color:var(--muted) }
.kinds button[aria-pressed=true] { color:var(--blue); font-weight:700 }
.summary { flex:none; display:flex; justify-content:space-between; margin:.15rem 0 .6rem; font-size:.875rem }
.summary b { color:var(--blue); font-size:1.05rem; margin-left:.15rem }
progress { flex:none }
.filters {
  flex:none; display:grid; grid-template-columns:repeat(3,1fr); justify-items:center;
  font-size:.875rem; margin:.1rem 0 .25rem;
}
.filters button:first-child { justify-self:start }
.filters button:last-child { justify-self:end }
.filters button { position:relative; min-width:2.75rem; min-height:2.75rem; color:var(--muted); white-space:nowrap }
.filters b { color:var(--ink,inherit); font-weight:600 }
.filters button[aria-pressed=true] { color:var(--ink,var(--blue)); font-weight:600 }
.filters button[aria-pressed=true]::after {
  content:""; position:absolute; inset:auto 0 -1px; height:2px; background:currentColor;
}
[data-status="答对"] { --ink:#087854; --tint:#e6f8f1 }
[data-status="答错"] { --ink:#c54134; --tint:#ffedea }
.scroll { margin-block:0; min-height:3.5rem; overflow-anchor:none }
.scroll p { display:flex; justify-content:center; align-items:center; gap:.75rem; height:100% }
.scroll p button { color:var(--blue) }
.group { margin-block:0 }
.group + .group { margin-top:var(--group-gap) }
.group h3 {
  display:flex; align-items:center; gap:.65rem;
  height:var(--heading); margin:0; background:white; font-size:.9rem; font-weight:600;
}
.group .pinned { position:sticky; top:0; z-index:1 }
.group h3::after { content:""; flex:1; height:1px; background:var(--line) }
.group small { order:1; font-size:.8rem }
.grid { display:grid; column-gap:.65rem; margin:0; place-items:center; align-content:start }
.grid button {
  width:min(2.75rem,100%); height:2.75rem; border-radius:50%;
  background:var(--tint,#f4f6fa); color:var(--ink,#53617c); font:.9rem Arial,sans-serif; white-space:nowrap;
}
.grid .long { font-size:.75rem }
.grid button[aria-current] { box-shadow:inset 0 0 0 2px var(--blue); font-weight:700 }
.grid button[aria-current][data-status="未答"] { color:white; background:var(--blue) }
.grid button:focus-visible { outline-offset:-2px }
@media (max-width:380px) {
  .kinds button { width:2.75rem }
  .grid { column-gap:.5rem }
  .filters { font-size:.8rem }
}
</style>
