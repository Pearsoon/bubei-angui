import type { Router } from 'vue-router'

export function goBack(router: Router) {
  // Browser history length also counts pages outside the app.
  if (router.options.history.state.back) return router.back()
  return router.replace('/')
}
