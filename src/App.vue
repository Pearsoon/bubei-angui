<script setup lang="ts">
import { House, LibraryBig, UserRound, X } from '@lucide/vue'
import { isTauri } from '@tauri-apps/api/core'
import { error, resize, scale } from './appState'

if (import.meta.env.DESKTOP && isTauri()) {
  void resize()
  const zoom = (direction: number) => {
    if (scale.value) void resize(direction ? scale.value + direction * 5 : 100)
  }
  window.addEventListener('wheel', e => {
    if (!e.ctrlKey || !scale.value) return
    e.preventDefault()
    zoom(Math.sign(-e.deltaY))
  }, { passive: false })
  window.addEventListener('keydown', e => {
    if ((!e.ctrlKey && !e.metaKey) || !scale.value || !['-', '=', '+', '0'].includes(e.key)) return
    e.preventDefault()
    zoom(e.key === '0' ? 0 : e.key === '-' ? -1 : 1)
  })
}
</script>

<template>
  <RouterView :key="$route.name === 'practice' ? $route.fullPath : undefined" />
  <nav v-if="$route.name !== 'practice' && $route.name !== 'import'">
    <RouterLink to="/"><House />练习</RouterLink>
    <RouterLink to="/banks"><LibraryBig />题库</RouterLink>
    <RouterLink to="/me"><UserRound />我的</RouterLink>
  </nav>
  <button v-if="error" class="toast" role="alert" @click="error = ''">{{ error }} <X /></button>
</template>
