<script setup lang="ts">
import { accuracy } from './study'

defineProps<{ count: number, correct: number }>()
</script>

<template>
  <dl class="numbers">
    <div><dt>答题数</dt><dd>{{count}}</dd></div>
    <div><dt>答对数</dt><dd>{{correct}}</dd></div>
    <div><dt>正确率</dt><dd>{{accuracy(correct, count)}}</dd></div>
  </dl>
</template>
