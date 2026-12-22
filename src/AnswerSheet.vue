<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import AppDialog from './AppDialog.vue'
import { scale, type Card, type SheetItem } from './study'

const props = defineProps<{ card: Card, states: SheetItem[] }>()
defineEmits<{ jump: [position: number], close: [] }>()
const kinds = ['单选题', '多选题', '判断题']
const kind = ref('')
const active = ref('全部')
const items = computed(() => props.states.map(({ kind, correct }, i) => ({
  number: i + 1, kind,
  status: correct === null ? '未答' : correct ? '答对' : '答错',
})))
const sections = computed(() => {
  const groups = new Map(kinds.map(name => [name, [] as typeof items.value]))
  for (const item of items.value) groups.get(item.kind)?.push(item)
  return Array.from(groups, ([name, items]) => ({ name, items })).filter(group => group.items.length)
})
const grouped = computed(() => !kind.value && sections.value.length > 1)
const byKind = computed(() => !kind.value ? items.value :
  sections.value.find(section => section.name === kind.value)?.items ?? items.value)
const stats = computed(() => {
  const total = byKind.value.length
  let correct = 0, answered = 0
  for (const item of byKind.value) {
    if (item.status !== '未答') answered++
    if (item.status === '答对') correct++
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
  sum + gapRem + headingRem + gridHeight(group.items.length), -gapRem) : gridHeight(items.value.length))

// Offsets include the heading and each group's partially filled final row.
const layout = computed(() => {
  const groups = []
  let top = 0, current = -1
  for (const section of sections.value) {
    if (kind.value && section.name !== kind.value) continue
    const matches = active.value === '全部' ? section.items :
      section.items.filter(item => item.status === active.value)
    if (!matches.length) continue
    if (groups.length) top += gapRem
    if (grouped.value) top += headingRem
    const index = matches.findIndex(item => item.number === props.card.position)
    if (index >= 0) current = top + (Math.floor(index / columns) + .5) * rowRem
    const height = gridHeight(matches.length)
    groups.push({ name:section.name, matches, top, height })
    top += height
  }
  return { groups, current }
})

// Only mount the visible rows plus a small buffer, including at group boundaries.
const scrollRem = ref(0)
const viewportRem = ref(maxHeightRem)
const visible = computed(() => layout.value.groups.map(group => {
  const first = Math.max(0, Math.floor((scrollRem.value - group.top) / rowRem) - 3)
  const last = Math.ceil((scrollRem.value + maxHeightRem - group.top) / rowRem) + 3
  const buttons = last > first ? group.matches.slice(first * columns, last * columns) : []
  return { ...group, buttons, offset: buttons.length ? first * rowRem : 0 }
}))
const rem = () => parseFloat(getComputedStyle(document.documentElement).fontSize)
function scroll() {
  if (viewport.value) scrollRem.value = Math.floor(viewport.value.scrollTop / rem())
}
function locate() {
  const el = viewport.value
  if (!el) return
  const font = rem()
  viewportRem.value = el.clientHeight / font
  const header = grouped.value ? headingRem : 0
  el.scrollTop = (layout.value.current - header / 2) * font - el.clientHeight / 2
  scroll()
}
function resize() {
  // Both rem row height and the dialog's available space can change.
  nextTick(locate)
}
watch([scale, kind, active], resize)
onMounted(() => {
  locate()
  window.addEventListener('resize', resize)
})
onUnmounted(() => window.removeEventListener('resize', resize))
</script>

<template>
  <AppDialog class="answer-sheet" heading="答题卡" dismiss-on-backdrop @close="$emit('close')">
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
      <button v-for="item in filters" :key="item.name" :aria-pressed="active === item.name"
        :data-status="item.name" @click="active = active === item.name ? '全部' : item.name">
        {{ item.name }} <b>{{ item.count }}</b>
      </button>
    </section>
    <section ref="viewport" class="scroll" tabindex="0" aria-label="按题号选题" @scroll="scroll"
      :style="{ height: Math.min(fullHeight, maxHeightRem) + 'rem', '--heading': headingRem + 'rem', '--group-gap': gapRem + 'rem' }">
      <section v-for="group in visible" :key="group.name" class="group" :aria-label="group.name">
        <h3 v-if="grouped" :class="{ pinned: group.height + headingRem > viewportRem }">{{ group.name }}<small>{{ group.matches.length }} 题</small></h3>
        <section class="grid" :style="{
          height: group.height + 'rem',
          paddingTop: group.offset + 'rem',
          gridAutoRows: rowRem + 'rem',
          gridTemplateColumns: 'repeat(' + columns + ', minmax(0,1fr))'
        }">
          <button v-for="item in group.buttons" :key="item.number" :data-status="item.status" :class="{ long: item.number >= 10000 }"
            :aria-label="'第' + item.number + '题，' + item.kind + '，' + item.status"
            :aria-current="item.number === card.position ? 'step' : undefined"
            @click="$emit('jump', item.number)">{{ item.number }}</button>
        </section>
      </section>
      <p v-if="!visible.length" role="status">
        暂无{{ active === '答错' ? '错题' : active + '题目' }}
        <button @click="active = '全部'">清除筛选</button>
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
.scroll {
  margin:0; min-height:3.5rem; overflow:auto; overscroll-behavior:contain;
  overflow-anchor:none; scrollbar-width:thin; scrollbar-color:#d5dbeb transparent;
  scrollbar-gutter:stable both-edges;
}
.scroll p { display:flex; justify-content:center; align-items:center; gap:.75rem; height:100% }
.scroll p button { color:var(--blue) }
.group { margin:0 auto }
/* Keep the scrollbar in the dialog padding, outside the progress bar's width. */
@supports (width: 1cqi) {
  .answer-sheet { container-type:inline-size }
  .scroll { margin-inline:-.875rem }
  .group { max-width:100cqi }
}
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
