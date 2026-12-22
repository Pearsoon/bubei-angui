<script setup lang="ts">
import { onMounted, ref, useId } from 'vue'
import { X } from '@lucide/vue'

const props = defineProps<{ heading: string, dismissOnBackdrop?: boolean }>()
defineEmits<{ close: [] }>()
const titleId = useId()
const dialog = ref<HTMLDialogElement>()
let startedOutside = false
function outside(event: MouseEvent) {
  const el = dialog.value
  if (!props.dismissOnBackdrop || !el || event.target !== el) return false
  // The backdrop and the dialog's inner padding share the same event target.
  const { left, right, top, bottom } = el.getBoundingClientRect()
  return event.clientX < left || event.clientX >= right || event.clientY < top || event.clientY >= bottom
}
function dismiss(event: MouseEvent) {
  if (startedOutside && outside(event)) dialog.value?.close()
  startedOutside = false
}
onMounted(() => dialog.value?.showModal())
</script>

<template>
  <dialog ref="dialog" class="panel" :aria-labelledby="titleId" @close="$emit('close')"
    @pointerdown="startedOutside = outside($event)" @pointercancel="startedOutside = false" @click.self="dismiss">
    <header>
      <h2 :id="titleId">{{ heading }}</h2>
      <slot name="actions">
        <button v-if="!dismissOnBackdrop" :aria-label="'关闭' + heading" @click="dialog?.close()"><X/></button>
      </slot>
    </header>
    <slot/>
  </dialog>
</template>

<style scoped>
.panel {
  width:min(23rem,92%); max-height:86vh; max-height:86dvh;
  padding:.85rem 1.25rem 1.25rem; border-radius:.75rem;
  box-shadow:0 .75rem 3rem #16254c1a; font-variant-numeric:tabular-nums;
}
.panel[open] { display:flex; flex-direction:column }
.panel::backdrop { background:#111c384d; backdrop-filter:blur(3px) }
header { flex:none; height:2.75rem; justify-content:space-between; margin-bottom:.5rem }
h2 { margin:0; font-size:1.2rem }
h2:only-child { margin-inline:auto }
button {
  width:2.75rem; height:2.75rem; margin-right:-.65rem; display:grid; place-items:center;
  color:var(--muted); border-radius:.4rem;
}
button:hover { color:var(--blue) }
@media (max-width:370px) { .panel { padding-inline:1rem } }
</style>
