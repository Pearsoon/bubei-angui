<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { ChevronLeft, ChevronRight, ChevronDown, X } from '@lucide/vue'
import type { Card } from './study'

const props = defineProps<{ card: Card, states: (boolean | null)[] }>()
defineEmits<{ jump: [position: number], close: [] }>()
const dialog = ref<HTMLDialogElement>()
const size = 25
const page = ref(Math.floor((props.card.position - 1) / size))
const start = computed(() => page.value * size)
const pages = Math.ceil(props.card.total / size)
const items = computed(() => props.states.slice(start.value, start.value + size)
  .map((state, i) => ({
    number: start.value + i + 1,
    status: state === null ? '未答' : state ? '答对' : '答错',
  })))
onMounted(() => dialog.value?.showModal())
</script>

<template>
  <dialog ref="dialog" class="answer-sheet" aria-labelledby="sheet-title" @close="$emit('close')">
    <header>
      <h2 id="sheet-title">答题卡</h2>
      <button aria-label="关闭答题卡" @click="dialog?.close()"><X/></button>
    </header>
    <p class="summary">
      <span>已答 <b>{{ card.answered }}</b> / {{ card.total }}</span>
      <span>正确率 <b>{{ card.answered ? Math.round(card.correct * 100 / card.answered) + '%' : '—' }}</b></span>
    </p>
    <progress :value="card.answered" :max="card.total" aria-label="已答题数"/>
    <p class="legend">
      <span data-status="答对">答对 {{ card.correct }}</span>
      <span data-status="答错">答错 {{ card.answered - card.correct }}</span>
      <span>未答 {{ card.total - card.answered }}</span>
    </p>
    <section class="grid" aria-label="按题号选题" :key="page">
      <button v-for="item in items" :key="item.number" :data-status="item.status"
        :aria-label="'第' + item.number + '题，' + item.status"
        :aria-current="item.number === card.position ? 'step' : undefined"
        @click="$emit('jump', item.number)">{{ item.number }}</button>
    </section>
    <section v-if="pages > 1" class="pages" aria-label="题号分组">
      <button aria-label="上一组" :disabled="page === 0" @click="page--"><ChevronLeft/></button>
      <label>
        <select v-model.number="page" aria-label="选择题号范围">
          <option v-for="n in pages" :key="n" :value="n - 1">
            {{ (n - 1) * size + 1 }} – {{ Math.min(n * size, card.total) }} 题
          </option>
        </select>
        <ChevronDown/>
      </label>
      <button aria-label="下一组" :disabled="page + 1 === pages" @click="page++"><ChevronRight/></button>
    </section>
  </dialog>
</template>

<style scoped>
.answer-sheet { width:min(23rem,92%); padding:1rem 1.3rem 1.3rem; font-variant-numeric:tabular-nums }
.summary,.legend,.pages { display:flex; align-items:center; justify-content:space-between }
.summary { margin:.3rem 0 .5rem }
.summary b { color:var(--blue); font-size:1.1rem; margin-left:.2rem }
.legend { margin:.85rem 0 1.1rem; font-size:.84rem }
.legend span::before {
  content:""; display:inline-block; width:.55rem; height:.55rem; margin-right:.32rem;
  border-radius:50%; background:var(--dot,#cbd2e3);
}
[data-status="答对"] { --dot:#18ab80; --ink:#087854; --tint:#e4f8f0 }
[data-status="答错"] { --dot:#ed6857; --ink:#c54134; --tint:#ffedea }
.grid { display:grid; grid-template-columns:repeat(5,minmax(0,1fr)); gap:.65rem .55rem; margin:0 }
.grid button {
  height:2.75rem; border-radius:.8rem; background:var(--tint,#f1f4fa); color:var(--ink,#53617c);
  font-size:.9rem; font-weight:600; font-variant-numeric:tabular-nums;
}
.grid button[aria-current] { box-shadow:inset 0 0 0 2px var(--blue) }
.grid button[aria-current][data-status="未答"] { color:var(--blue); background:#edf0ff }
.pages { margin:.9rem 0 -.45rem; color:var(--blue) }
.pages button { display:grid; place-items:center; width:2.75rem; height:2.75rem }
.pages label { display:flex; align-items:center }
.pages select { font:inherit; font-size:.92rem; color:inherit; appearance:none; background:none; border:0; padding:.7rem 1.5rem .7rem .5rem; cursor:pointer }
.pages label svg { margin-left:-1.25rem; width:1rem; pointer-events:none }
@media (max-width:370px) {
  .answer-sheet { padding-inline:1rem }
  .grid { column-gap:.4rem }
  .grid button { font-size:.8rem }
}
</style>
