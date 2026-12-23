import type { Router } from 'vue-router'

// A history back should follow the same cancel path as Escape, including busy guards.
export function allowPageNavigation() {
  const dialog = document.activeElement?.closest<HTMLDialogElement>('dialog[open]')
    ?? document.querySelector<HTMLDialogElement>('dialog[open]')
  if (!dialog) return true
  if (dialog.dispatchEvent(new Event('cancel', { cancelable: true }))) dialog.close()
  return false
}

export function goBack(router: Router) {
  // Browser history length also counts pages outside the app.
  if (router.options.history.state.back) return router.back()
  return router.replace('/')
}
