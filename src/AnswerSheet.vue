<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import AppDialog from './AppDialog.vue'
import { scale, type Card, type SheetItem } from './study'

const props = defineProps<{ card: Card, states: SheetItem[] }>()
defineEmits<{ jump: [position: number], close: [] }>()
const kinds = ['全部题型', '单选题', '多选题', '判断题']
const kind = ref(kinds[0])
const active = ref('全部')
const items = computed(() => props.states.map(({ kind, correct }, i) => ({
  number: i + 1, kind,
  status: correct === null ? '未答' : correct ? '答对' : '答错',
})))
const sections = computed(() => {
  const groups = new Map(kinds.slice(1).map(name => [name, [] as typeof items.value]))
  for (const item of items.value) groups.get(item.kind)?.push(item)
  return Array.from(groups, ([name, items]) => ({ name, items })).filter(group => group.items.length)
})
const grouped = computed(() => kind.value === kinds[0])
const byKind = computed(() => grouped.value ? items.value :
  sections.value.find(section => section.name === kind.value)?.items ?? [])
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
  { name: '全部', count: null },
  { name: '答对', count: stats.value.correct },
  { name: '答错', count: stats.value.answered - stats.value.correct },
  { name: '未答', count: stats.value.total - stats.value.answered },
])
const viewport = ref<HTMLElement>()
const columns = 5
const rowRem = 3.75
const headingRem = 3
const gapRem = 1
const gridHeight = (count:number) => Math.ceil(count / columns) * rowRem
const maxHeightRem = 26
// Keep the dialog stable as the filters change, even with a short list.
const fullHeight = computed(() => sections.value.reduce((sum, group) =>
  sum + gapRem + headingRem + gridHeight(group.items.length), -gapRem))

// Offsets include the heading and each group's partially filled final row.
const layout = computed(() => {
  const groups = []
  let top = 0, current = -1
  for (const section of sections.value) {
    if (!grouped.value && section.name !== kind.value) continue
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
async function filter(name: string, byType = false) {
  if (byType) kind.value = kind.value === name ? kinds[0] : name
  else active.value = active.value === name ? '全部' : name
  await nextTick()
  locate()
}
function resize() {
  // Both rem row height and the dialog's available space can change.
  nextTick(locate)
}
watch(scale, resize)
onMounted(() => {
  locate()
  window.addEventListener('resize', resize)
})
onUnmounted(() => window.removeEventListener('resize', resize))
</script>

<template>
  <AppDialog class="answer-sheet" heading="答题卡" @close="$emit('close')">
    <section class="kinds" aria-label="筛选题型">
      <button v-for="name in kinds" :key="name" :aria-pressed="kind === name"
        @click="filter(name, true)">{{ name }}</button>
    </section>
    <p class="summary">
      <span>已答 <b>{{ stats.answered }}</b> / {{ stats.total }}</span>
      <span>正确率 <b>{{ stats.answered ? Math.round(stats.correct * 100 / stats.answered) + '%' : '—' }}</b></span>
    </p>
    <progress :value="stats.answered" :max="stats.total || 1" aria-label="已答题数"/>
    <section class="filters" aria-label="筛选题目">
      <button v-for="item in filters" :key="item.name" :aria-pressed="active === item.name"
        :data-status="item.name" @click="filter(item.name)">
        {{ item.name }}<b v-if="item.count !== null">{{ item.count }}</b>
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
          <button v-for="item in group.buttons" :key="item.number" :data-status="item.status"
            :aria-label="'第' + item.number + '题，' + item.kind + '，' + item.status"
            :aria-current="item.number === card.position ? 'step' : undefined"
            @click="$emit('jump', item.number)">{{ item.number }}</button>
        </section>
      </section>
      <p v-if="!stats.total" role="status">本轮没有{{ kind }}</p>
      <p v-else-if="!visible.length" role="status">暂无{{ active === '答错' ? '错题' : active + '题目' }}</p>
    </section>
  </AppDialog>
</template>

<style scoped>
.kinds {
  flex:none; display:grid; grid-template-columns:repeat(4,1fr);
  margin:.15rem 0 .65rem; padding:.2rem; border-radius:.5rem; background:#f2f4fa;
}
.kinds button { min-height:2.3rem; font-size:.86rem; color:var(--muted); border-radius:.35rem }
.kinds button[aria-pressed=true] { color:var(--blue); font-weight:600; background:white; box-shadow:0 1px 3px #182e6814 }
.summary { flex:none; display:flex; align-items:center; justify-content:space-between; margin:.25rem 0 .55rem }
.summary b { color:var(--blue); font-size:1.1rem; margin-left:.2rem }
progress { flex:none }
.filters {
  flex:none; display:grid; grid-template-columns:.7fr repeat(3,1fr);
  margin:.55rem 0 .7rem; border-bottom:1px solid var(--line);
}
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
  margin:0; min-height:3.25rem; overflow:auto; overscroll-behavior:contain;
  overflow-anchor:none; scrollbar-width:thin; scrollbar-color:#d5dbeb transparent;
}
.scroll p { display:grid; place-items:center; height:100% }
.group { margin:0 }
.group + .group { margin-top:var(--group-gap) }
.group h3 {
  display:flex; align-items:center; gap:.65rem;
  height:var(--heading); margin:0; background:white; font-size:.96rem; font-weight:600;
}
.group .pinned { position:sticky; top:0; z-index:1 }
.group h3::after { content:""; flex:1; height:1px; background:var(--line) }
.group small { order:1; font-size:.82rem }
.grid { display:grid; column-gap:.75rem; margin:0; align-items:center; align-content:start }
.grid button {
  height:3rem; border-radius:.375rem; background:var(--tint,#f2f4f9); color:var(--ink,#53617c);
  font-size:.9rem; font-weight:600; font-variant-numeric:tabular-nums;
}
.grid button[aria-current] { box-shadow:inset 0 0 0 2px var(--blue) }
.grid button[aria-current][data-status="未答"] { color:var(--blue); background:#edf0ff }
.grid button:focus-visible { outline-offset:-2px }
@media (max-width:370px) {
  .grid { column-gap:.55rem }
  .grid button,.filters button { font-size:.8rem }
}
</style>
