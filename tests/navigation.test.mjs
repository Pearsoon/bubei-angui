import assert from 'node:assert/strict'
import test from 'node:test'
import { createMemoryHistory, createRouter } from 'vue-router'
import { runnerImport } from 'vite'

const { module: { goBack, allowPageNavigation } } = await runnerImport('./src/navigation.ts')

test('后退只取消最上层弹窗，忙碌时保留弹窗，不跳过当前页面', async t => {
  const history = createMemoryHistory()
  const router = createRouter({ history, routes: [{ path:'/:pathMatch(.*)*', component:{} }] })
  await router.push('/')
  await router.push('/me')
  const dialog = new EventTarget()
  let open = true
  dialog.close = () => { open = false }
  globalThis.document = { querySelector: () => open ? dialog : null }
  t.after(() => { delete globalThis.document })
  router.beforeEach(allowPageNavigation)
  dialog.addEventListener('cancel', event => event.preventDefault(), { once:true })
  await router.replace('/')
  assert.equal(open,true)
  assert.equal(history.location,'/me')
  await router.replace('/')
  assert.equal(open,false)
  assert.equal(history.location,'/me')
  await router.replace('/')
  assert.equal(history.location,'/')
})

test('逐层返回来源页，不重复插入来源，直接打开时回首页', async () => {
  for (const path of [
    ['/', '/me', '/practice/1/wrong'],
    ['/', '/me', '/practice/1/favorites'],
    ['/', '/import'],
    ['/', '/me', '/banks', '/import'],
    ['/', '/banks'],
    ['/practice/1/ordered'],
  ]) {
    const history = createMemoryHistory()
    const router = createRouter({ history, routes: [{ path:'/:pathMatch(.*)*', component:{} }] })
    // Memory history needs the back field that hash history supplies automatically.
    for (const page of path) await router.push({ path:page, state:{ back:history.location || null } })
    for (const expected of path.slice(0,-1).reverse()) {
      const done = new Promise(resolve => {
        const off = router.afterEach(() => { off(); resolve() })
      })
      goBack(router)
      await done
      assert.equal(router.currentRoute.value.fullPath, expected)
    }
    assert.ok(!history.state.back)
    await goBack(router)
    assert.equal(history.location, '/')
  }
})
