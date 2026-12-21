<script setup lang="ts">
defineProps<{ count: number, correct: number }>()
</script>

<template>
  <dl class="numbers">
    <div><dt>答题数</dt><dd>{{count}}</dd></div>
    <div><dt>答对数</dt><dd>{{correct}}</dd></div>
    <div><dt>正确率</dt><dd>{{count ? Math.round(correct / count * 100) + '%' : '—'}}</dd></div>
  </dl>
</template>
