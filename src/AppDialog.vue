<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useId } from 'vue'
import { X } from '@lucide/vue'

const props = defineProps<{ heading: string, dropdown?: boolean, dismissOnBackdrop?: boolean, confirm?: string, busy?: boolean }>()
defineEmits<{ close: [], confirm: [] }>()
const titleId = useId()
const dialog = ref<HTMLDialogElement>()
let startedOutside = false
function outside(event: MouseEvent) {
  const el = dialog.value
  if (props.busy || !props.dismissOnBackdrop || !el || event.target !== el) return false
  // The backdrop and the dialog's inner padding share the same event target.
  const { left, right, top, bottom } = el.getBoundingClientRect()
  return event.clientX < left || event.clientX >= right || event.clientY < top || event.clientY >= bottom
}
function dismiss(event: MouseEvent) {
  if (startedOutside && outside(event)) dialog.value?.close()
  startedOutside = false
}
onMounted(() => dialog.value?.showModal())
onBeforeUnmount(() => dialog.value?.close())
</script>

<template>
  <dialog ref="dialog" class="panel" :aria-labelledby="dropdown ? undefined : titleId" :aria-label="dropdown ? heading : undefined"
    @close="$emit('close')" @cancel="busy && $event.preventDefault()"
    @pointerdown="startedOutside = outside($event)" @pointercancel="startedOutside = false" @click.self="dismiss">
    <header v-if="!dropdown">
      <h2 :id="titleId">{{ heading }}</h2>
      <slot name="actions">
        <button v-if="!dismissOnBackdrop" :disabled="busy" :aria-label="'关闭' + heading" @click="dialog?.close()"><X/></button>
      </slot>
    </header>
    <slot/>
    <div v-if="confirm">
      <button :disabled="busy" @click="dialog?.close()">取消</button>
      <button :disabled="busy" class="problem" @click="$emit('confirm')">{{confirm}}</button>
    </div>
  </dialog>
</template>

<style scoped>
.panel {
  width:min(23rem,92%); max-height:86vh; max-height:86dvh;
  padding:.85rem 1.25rem 1.25rem; border-radius:.75rem;
  box-shadow:0 .75rem 3rem #16254c1a; font-variant-numeric:tabular-nums;
}
.panel[open] { display:flex; flex-direction:column }
.panel::backdrop { background:#111c3859 }
header { flex:none; height:2.75rem; justify-content:space-between; margin-bottom:.5rem }
h2 { margin:0; font-size:1.2rem }
h2:only-child { margin-inline:auto }
header button {
  width:2.75rem; height:2.75rem; margin-right:-.65rem; display:grid; place-items:center;
  color:var(--muted); border-radius:.4rem;
}
header button:hover { color:var(--blue) }
@media (max-width:370px) { .panel { padding-inline:1rem } }
</style>
