<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import { invoke, isTauri } from '@tauri-apps/api/core'
import {
  ArrowRight, Bookmark, ChevronDown, ChevronRight, CircleX, HardDrive,
  ListOrdered, Minus, Plus, Settings, ShieldCheck, Shuffle, Trash2, FileUp, Check,
} from '@lucide/vue'
import { autoNext, autoNextDelay, error, maxDelay, resize, saveSettings, scale, toggleAutoNext, type Summary } from './study'
import AppDialog from './AppDialog.vue'
import StudyNumbers from './StudyNumbers.vue'
import { version } from '../package.json'

const router = useRouter()
const desktop = !!import.meta.env.DESKTOP
const route = useRoute()
const banks = shallowRef<Summary[]>([])
const stats = computed<Summary | undefined>(()=>banks.value[0])
const working = ref(false)
const removing = ref<Summary>()
const dialog = ref<HTMLDialogElement>()
const settings = ref(false)
const delayText = computed(() => autoNextDelay.value === 0 ? '立即' : autoNextDelay.value.toFixed(1) + ' 秒')
const loadError = ref('')
let dayRefresh: Promise<void> | undefined
onBeforeRouteLeave(to => !working.value || to.name === 'home' || to.name === 'me' || to.name === 'banks')
async function confirmRemoval(bank:Summary) {
  removing.value=bank
  await nextTick()
  dialog.value?.showModal()
}
async function select(bank:number) {
  if (working.value) return
  if (stats.value?.id === bank) return router.replace('/')
  working.value = true
  try {
    await dayRefresh
    await invoke('select_bank',{bank})
    // Match overview's selected-first order without recounting every question.
    banks.value = [...banks.value].sort((a,b) => Number(b.id===bank) - Number(a.id===bank) || b.id-a.id)
    if (route.name === 'banks') await router.replace('/')
  } catch { error.value = '无法切换题库，请重试' }
  finally { working.value = false; refreshDay() }
}
async function remove() {
  if (working.value || !removing.value) return
  const { id, title } = removing.value
  working.value = true
  try {
    await dayRefresh
    await invoke('remove_bank',{bank:id,title})
    dialog.value?.close()
    // The remaining list already has the same selected-first order as SQLite.
    banks.value = banks.value.filter(bank => bank.id !== id)
  } catch { dialog.value?.close(); error.value = '删除失败，请重试' }
  finally { working.value = false; refreshDay() }
}
const loading = ref(true)
const progress = computed(() => {
  const bank = stats.value
  if (!bank) return 0
  return bank.done === bank.total ? 100 : Math.min(99, Math.round(bank.done / bank.total * 100))
})
const shortcuts = [
  { mode: 'ordered', icon: ListOrdered, title: '顺序练习' },
  { mode: 'random', icon: Shuffle, title: '随机练习' },
  { mode: 'wrong', icon: CircleX, title: '错题本' },
  { mode: 'favorites', icon: Bookmark, title: '收藏夹' },
] as const
let loadedDay = ''
async function load() {
  loading.value = !loadedDay || !!loadError.value
  // Claim this day before awaiting SQLite so rapid tab switches share the refresh.
  loadedDay = new Date().toDateString()
  try {
    banks.value = await invoke<Summary[]>('overview')
    loadError.value = ''
  } catch {
    loadError.value = isTauri() ? '未能打开本地题库' : '请从桌面或手机应用打开本地题库'
  } finally { loading.value = false }
}
let midnight: number
function scheduleRefresh() {
  const next = new Date()
  next.setHours(24, 0, 0, 0)
  midnight = window.setTimeout(() => {
    refreshDay()
    scheduleRefresh()
  }, next.getTime() - Date.now() + 100)
}
function refreshDay() {
  if (!document.hidden && loadedDay && loadedDay !== new Date().toDateString() && !working.value)
    dayRefresh = load()
}
watch(() => route.name, () => {
  settings.value = false
  dialog.value?.close()
  refreshDay()
})
onMounted(() => {
  void load()
  scheduleRefresh()
  document.addEventListener('visibilitychange', refreshDay)
})
onUnmounted(() => {
  clearTimeout(midnight)
  document.removeEventListener('visibilitychange', refreshDay)
})
</script>

<template>
  <template v-if="!loading && !loadError">
    <main v-show="route.name === 'home'" class="home" :inert="working">
      <header class="brand">
        <img src="/mark.svg" alt="">不背安规
        <span><ShieldCheck />本地离线</span>
      </header>
      <section v-if="stats" class="hero">
        <RouterLink class="bankname" to="/banks" :title="stats.title"><span>{{ stats.title }}</span><ChevronDown /></RouterLink>
        <div class="dial-space"><div class="dial">
          <img src="/peek.svg" alt="" draggable="false">
          <svg viewBox="0 0 202 202" aria-hidden="true">
            <circle cx="101" cy="101" r="95" />
            <circle v-if="stats.done" cx="101" cy="101" r="95" pathLength="100"
              :stroke-dasharray="(stats.done / stats.total * 100) + ' 100'" />
          </svg>
          <b>{{ progress }}<small>%</small></b>
          <span><i>已练 </i>{{ stats.done }} / {{ stats.total }} 题</span>
        </div></div>
        <RouterLink class="primary" :to="'/practice/'+stats.id+'/ordered'">
          {{ stats.resume ? '继续练习' : '开始练习' }}<ArrowRight />
        </RouterLink>
      </section>
      <div v-if="stats" class="shortcuts">
        <RouterLink v-for="s in shortcuts" :key="s.mode" :to="'/practice/' + stats.id + '/' + s.mode">
          <component :is="s.icon" :class="s.mode"/>{{ s.title }}
        </RouterLink>
      </div>
      <section v-if="stats" class="daily">
        <h2>今日学习 <small>当前题库</small></h2>
        <StudyNumbers :count="stats.today" :correct="stats.correct" />
      </section>
      <div v-else class="welcome">
        <img src="/wink.svg" alt="">
        <h1>导入你的第一套题库</h1>
        <p>支持 Word、TXT、Excel 和 CSV<br>每套题库单独记录进度、错题和收藏</p>
        <RouterLink class="primary" to="/import"><FileUp/>导入题库</RouterLink>
      </div>
    </main>
    <main v-show="route.name === 'banks'" class="banks">
      <header>我的题库
        <RouterLink to="/import" class="textlink"><Plus/>导入题库</RouterLink>
      </header>
      <div v-if="!stats" class="welcome">
        <img src="/focus.svg" alt=""><h1>还没有题库</h1>
        <p>从本机选文件，或粘贴文字识别</p>
        <RouterLink class="primary" to="/import"><FileUp/>导入题库</RouterLink>
      </div>
      <template v-else>
        <p class="subtle">选择题库后，练习和学习记录会一起切换。</p>
        <article v-for="b in banks" :key="b.id" class="bank-item" :class="{current:b.id===stats.id}">
          <button class="pick" :disabled="working" @click="select(b.id)">
            <strong>{{b.title}}</strong>
            <small v-if="b.id===stats.id"><Check/>当前</small>
            <span>已练 {{b.done}} / {{b.total}} 题</span>
            <progress :value="b.done" :max="b.total" aria-label="已练进度"/>
            <span class="counts"><CircleX class="wrong"/>错题 {{b.wrong}}<Bookmark class="favorites"/>收藏 {{b.favorites}}</span>
          </button>
          <button class="delete" :disabled="working" :aria-label="'删除题库 '+b.title"
            @click="confirmRemoval(b)"><Trash2/></button>
        </article>
      </template>
      <dialog v-if="removing" ref="dialog" aria-labelledby="delete-title" @close="removing=undefined"
        @cancel="working && $event.preventDefault()">
        <h2 id="delete-title">删除「{{removing.title}}」？</h2>
        <p>这套题库的 {{removing.total}} 道题、错题、收藏和答题记录将一起删除，无法恢复。</p>
        <div><button :disabled="working" @click="dialog?.close()">取消</button><button :disabled="working" class="problem" @click="remove">确认删除</button></div>
      </dialog>
    </main>
    <main v-show="route.name === 'me'" class="me" :inert="working">
      <header>我的
        <button class="settings-button" aria-label="设置" aria-haspopup="dialog" @click="settings = true"><Settings/></button>
      </header>
      <AppDialog v-if="settings" class="settings" heading="练习设置" dismiss-on-backdrop @close="settings = false">
        <button class="row" role="switch" :aria-checked="autoNext" @click="toggleAutoNext">
          答对后自动下一题<span aria-hidden="true"></span>
        </button>
        <section class="advance-detail">
          <label v-if="autoNext" class="delay">
            跳转时间<strong aria-hidden="true">{{ delayText }}</strong>
            <input v-model.number="autoNextDelay" type="range" min="0" :max="maxDelay" step="0.1" @change="saveSettings"
              :aria-valuetext="delayText" :style="{ '--fill': autoNextDelay / maxDelay * 100 + '%' }">
            <small aria-hidden="true"><span v-for="n in maxDelay + 1" :key="n">{{ n - 1 }} 秒</span></small>
          </label>
          <p v-else><img src="/focus.svg" alt="">点击「下一题」手动切换</p>
        </section>
      </AppDialog>
      <div class="identity">
        <img src="/wink.svg" alt="">
        <div><h1>不背安规</h1><p><ShieldCheck/>本地离线 · v{{version}}</p></div>
      </div>
      <section v-if="stats">
        <h2>学习记录<RouterLink to="/banks" class="record-title" :title="stats.title"><span>{{stats.title}}</span><ChevronRight /></RouterLink></h2>
        <div class="sheet">
          <RouterLink class="row" :to="'/practice/'+stats.id+'/wrong'"><CircleX class="wrong"/>错题本<small>{{stats.wrong}} 题</small><ChevronRight /></RouterLink>
          <RouterLink class="row" :to="'/practice/'+stats.id+'/favorites'"><Bookmark class="favorites"/>收藏夹<small>{{stats.favorites}} 题</small><ChevronRight /></RouterLink>
        </div>
      </section>
      <section v-if="desktop && scale">
        <h2>显示</h2>
        <div class="sheet">
          <div class="row">窗口缩放
            <div class="stepper">
              <button aria-label="缩小" :disabled="scale <= 75" @click="resize(scale-5)"><Minus /></button>
              <button title="恢复默认大小" @click="resize(100)">{{scale}}%</button>
              <button aria-label="放大" :disabled="scale >= 150" @click="resize(scale+5)"><Plus /></button>
            </div>
          </div>
        </div>
      </section>
      <section>
        <h2>数据与隐私</h2>
        <div class="sheet">
          <div class="row"><HardDrive />存储位置<small>仅本机</small></div>
        </div>
      </section>
    </main>
  </template>
  <main v-else class="empty">
    <img src="/focus.svg" alt=""><span role="status">{{loading ? '正在打开题库…' : loadError}}</span>
    <button v-if="!loading" class="primary" @click="load">重新加载</button>
  </main>
</template>
