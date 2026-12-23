<script setup lang="ts">
import { ref, shallowRef, computed, onMounted, onUnmounted, nextTick } from 'vue'
import { useRouter } from 'vue-router'
import { goBack } from './navigation'
import { invoke } from '@tauri-apps/api/core'
import { ChevronLeft, FileUp, Download, ShieldCheck, Pencil, Files, ClipboardPaste } from '@lucide/vue'
import { pickSource, type Source } from './importer'
import { columnProblem, dataColumns, fieldName, fields, preferredSheet, suggestedColumns, type Header } from './tables'
import { labels, questionKinds } from './question'
import { changePage, recognize, type Draft, type Entry, type Filter } from './recognition'
import { banks, loadBanks } from './banks'
import { scale } from './appState'
import AppDialog from './AppDialog.vue'

const router = useRouter()
const desktop = !!import.meta.env.DESKTOP
const title = ref('')
const filename = ref('')
const notice = ref('')
const failure = ref('')
const busy = ref(false)
const saving = ref(false)
const bankTitles = computed(()=>new Set(banks.value.map(b=>b.title.toLowerCase())))
const paste = ref(false)
const pastedText = ref('')
const source = shallowRef<Source>()
const sheetIndex = ref(0)
const table = computed(()=>source.value?.tables[sheetIndex.value])
const header = shallowRef<Header>()
const headerIndex = computed(()=>header.value?.row ?? -1)
const columns = ref<string[]>([])
const showColumns = ref(false)
const populated = computed(()=>header.value ? dataColumns(header.value) : [])
const mappingError = computed(()=>populated.value.length ? columnProblem(columns.value) : '没有读到数据，请检查起始行或工作表')
const content = ref<HTMLElement>()
let appliedMapping: { header:Header, columns:string[], manual:boolean } | undefined
let hasEdits = false
let titleEdited = false
let editorDirty = false
let imported = false
type Review = Awaited<ReturnType<typeof recognize>>
const review = shallowRef<Review>()
let revision=0
function applyReview(next:Review) {
  revision=next.revision
  review.value=next
}
const duplicateTitle = computed(()=>bankTitles.value.has(title.value.trim().toLowerCase()))
const counts=computed(()=>questionKinds.map((kind,i)=>kind.slice(0,-1)+' '+review.value?.counts[i]).join('　'))
const skipIssues = ref(false)
const preview = ref<HTMLElement>()
const dialog = ref<HTMLDialogElement>()
const edit = ref<Draft>()
let editIndex = -1
const editError = ref('')

const confirmChange = shallowRef<(ok: boolean) => void>()
function confirmDiscardEdits(dirty = hasEdits) {
  if (confirmChange.value) return false
  if (!dirty) return true
  return new Promise<boolean>(resolve => { confirmChange.value = resolve })
}
function resolveConfirmation(ok: boolean) {
  confirmChange.value?.(ok)
  confirmChange.value = undefined
}
async function cancelEdit() {
  if (!busy.value && await confirmDiscardEdits(editorDirty)) dialog.value?.close()
}
async function discardPasteAndLeave() {
  if (!await confirmDiscardEdits(true)) return
  pastedText.value=''
  await nextTick()
  goBack(router)
}
onMounted(async()=>{
  try { await loadBanks(false) }
  catch { failure.value = '未能读取本地题库' }
})
async function saveTemplate() {
  try { notice.value = '已保存至 '+await invoke<string>('save_template') }
  catch(e) { notice.value = String(e) }
}
function closeSource() {
  if (!revision) return
  const id=revision
  revision=0
  return invoke('close_source',{revision:id}).catch(()=>{})
}
onUnmounted(closeSource)
async function reset() {
  if (busy.value || !await confirmDiscardEdits(hasEdits || titleEdited)) return
  hasEdits=false
  titleEdited=false
  title.value=''
  void closeSource()
  source.value=undefined
  review.value=undefined
  notice.value=failure.value=filename.value=''
  showColumns.value=false
  setHeader(undefined)
  skipIssues.value=false
  appliedMapping=undefined
}
async function showPreviewPage(nextFilter:Filter, nextPage?:number) {
  if (busy.value || !review.value) return
  busy.value=true
  failure.value=''
  try {
    applyReview(await changePage(revision,nextFilter,nextPage ?? 0))
    if (nextPage !== undefined) nextTick(()=>preview.value?.scrollIntoView({block:'start'}))
  } catch(e) { failure.value=String(e) }
  finally { busy.value=false }
}
function setHeader(next:Header | undefined, saved?:string[]) {
  failure.value=''
  header.value=next
  columns.value=saved ? [...saved] : next ? suggestedColumns(next) : []
}
async function changeStart(event:Event) {
  if (!table.value) return
  const select=event.target as HTMLSelectElement
  const row=Number(select.value)
  busy.value=true
  try {
    setHeader(row===table.value.header.row ? table.value.header :
      await invoke<Header>('map_columns',{revision,sheet:sheetIndex.value,row}))
  } catch(e) {
    select.value=String(headerIndex.value)
    failure.value=String(e)
  } finally { busy.value=false }
}
function setMappingStep(mapping:boolean) {
  showColumns.value=mapping
  failure.value=''
  if (content.value) content.value.scrollTop=0
}
// Registered after the shared dialog guard so Back consumes just one layer.
onUnmounted(router.beforeEach((_to, from) => {
  if (from.name !== 'import' || imported) return true
  if (busy.value) return false
  if (!source.value) {
    if (!pastedText.value.trim()) return true
    void discardPasteAndLeave()
  } else if (showColumns.value) {
    setHeader(appliedMapping?.header ?? table.value?.header, appliedMapping?.columns)
    setMappingStep(false)
  } else void reset()
  return false
}))
async function parseEntries(initial?:Review) {
  failure.value=''
  if (appliedMapping && appliedMapping.header.row === headerIndex.value &&
      appliedMapping.columns.length === columns.value.length &&
      appliedMapping.columns.every((field, index) => field === columns.value[index])) {
    setMappingStep(false)
    return
  }
  if (!await confirmDiscardEdits()) return
  busy.value=true
  try {
    const parsed=initial?.total ? initial : await recognize(revision,sheetIndex.value,headerIndex.value,columns.value)
    skipIssues.value=false
    applyReview(parsed)
    if (header.value) appliedMapping={header:header.value,columns:[...columns.value],manual:showColumns.value}
    hasEdits=false
    setMappingStep(false)
  } catch(e) {
    failure.value=e instanceof Error ? e.message : String(e)
  } finally { busy.value=false }
}
async function switchSheet(event: Event) {
  const select = event.target as HTMLSelectElement
  const next = Number(select.value)
  if (next === sheetIndex.value) return
  select.value = String(sheetIndex.value)
  if (!await confirmDiscardEdits()) return
  sheetIndex.value = next
  await loadSheet()
}
function loadSheet(initial?:Review) {
  setHeader(table.value?.header)
  appliedMapping=undefined
  hasEdits=false
  review.value=undefined
  setMappingStep(false)
  if (table.value && mappingError.value) return
  return parseEntries(initial)
}
async function loadSource() {
  if (busy.value) return
  busy.value=true
  notice.value=failure.value=''
  try {
    const file=await pickSource(paste.value ? pastedText.value : undefined)
    if (!file) return
    filename.value=file.name
    title.value=filename.value.replace(/\.[^.]*$/,'').trim().slice(0,60) || '新题库'
    revision=file.initial.revision
    const data=file.source
    if (!data.tables.length && !data.text) {
      void closeSource()
      throw Error('没有读到文字内容，请检查文件或直接粘贴题目')
    }
    source.value=data
    sheetIndex.value=preferredSheet(data.tables,data.text)
    await loadSheet(file.initial)
  } catch(e) { failure.value=e instanceof Error ? e.message : String(e) }
  finally { busy.value=false }
}
function editQuestion(e:Entry) {
  editorDirty=false
  editIndex=e.index
  edit.value={...e.draft,choices:[...e.draft.choices]}
  editError.value=e.issue || ''
  nextTick(()=>dialog.value?.showModal())
}
async function saveEdit() {
  if (!edit.value || busy.value || !review.value) return
  busy.value=true
  try {
    const current=review.value
    const next=await changePage(revision,current.filter,current.page,[editIndex,edit.value])
    applyReview(next)
    hasEdits=true
    dialog.value?.close()
    if (next.filter!==current.filter || next.page!==current.page)
      nextTick(()=>preview.value?.scrollIntoView({block:'start'}))
  } catch(e) { editError.value=e instanceof Error ? e.message : String(e) }
  finally { busy.value=false }
}
const canSave=computed(()=> !busy.value && !duplicateTitle.value && title.value.trim() && review.value?.valid &&
  (!review.value.issues || skipIssues.value) && !showColumns.value)
async function save() {
  if (!canSave.value) return
  saving.value=true
  busy.value=true
  failure.value=''
  try {
    await invoke('import_bank',{revision,title:title.value.trim(),skip:skipIssues.value})
    imported=true
    revision=0
    hasEdits=false
  } catch {
    failure.value='保存失败，请检查题库名称或磁盘空间。'
    return
  }
  finally { busy.value=false; saving.value=false }
  await goBack(router)
}
</script>
<template>
  <header class="bar">
    <button :disabled="busy" aria-label="返回" @click="goBack(router)"><ChevronLeft /></button>
    {{showColumns ? '确认每列内容' : source ? '核对题库' : '导入题库'}}<span />
  </header>
  <main ref="content" class="importer" :inert="busy">
    <template v-if="!source">
      <div class="switcher">
        <button :class="{on:!paste}" @click="paste=false;reset()"><Files/>本地文件</button>
        <button :class="{on:paste}" @click="paste=true;reset()"><ClipboardPaste/>粘贴文字</button>
      </div>
      <template v-if="paste">
        <textarea v-model="pastedText" class="paste" placeholder="把题目、选项、答案和解析粘贴到这里，也可以粘贴表格。" />
        <button class="primary" :disabled="busy || !pastedText.trim()" @click="loadSource()">开始识别</button>
      </template>
      <button v-else :disabled="busy" class="filebox" @click="loadSource">
        <FileUp/><b>{{busy ? '正在本机识别…' : '选择本地文件'}}</b>
        <small>Word、TXT、Excel、CSV · 最大 10 MB</small>
      </button>
      <p v-if="failure" class="problem" role="alert">{{failure}}</p>
      <h2>可以直接使用原题库</h2>
      <p>Word 和 TXT 支持题号、同行或分行选项、题后答案和解析，也能匹配文末的编号答案。</p>
      <div class="example">1. 下列哪些是偶数？<br>A. 2　 B. 3　 C. 4<br>答案：AC　解析：2 和 4 能被 2 整除。</div>
      <p>表格会自动识别题干、选项和答案。一次最多 10,000 题。</p>
      <button v-if="desktop && scale" class="textlink" @click="saveTemplate"><Download/>保存 Excel 模板</button>
      <p v-if="notice" role="status">{{notice}}</p>
      <p class="privacy"><ShieldCheck/>只在本机识别，不上传文件</p>
    </template>
    <template v-else>
      <div class="import-line"><small>{{filename}}</small><button @click="reset()">更换</button></div>
      <p v-if="source.notice" class="caution">{{source.notice}}</p>
      <p v-if="failure && !showColumns && !review" class="problem" role="alert">{{failure}}</p>
      <select v-if="source.tables.length + Number(!!source.text)>1" :value="sheetIndex" aria-label="选择工作表或正文" @change="switchSheet">
        <option v-if="source.text" :value="-1">Word 正文</option>
        <option v-for="(t,i) in source.tables" :key="i" :value="i">{{t.name}}</option>
      </select>
      <div v-if="table && showColumns" class="mapping">
        <label class="start-row">第一道题
          <select :value="headerIndex" aria-label="第一道题所在行" @change="changeStart">
            <option v-if="headerIndex+1>=table.starts.length" :value="headerIndex" disabled>未找到题目</option>
            <option v-for="(label,i) in table.starts" :key="i" :value="i-1">第 {{i+1}} 行 · {{label || '空行'}}</option>
          </select>
        </label>
        <p>识别到 {{populated.length}} 列，按示例选择用途，多余的选「忽略」。</p>
        <label v-for="col in populated" :key="col.index" class="column" :class="{ignored:!columns[col.index]}">
          <span><b>{{col.letter}} 列</b>{{col.heading}}</span>
          <select v-model="columns[col.index]" :aria-label="col.letter+' 列内容'" @change="failure=''">
            <option value="">忽略</option>
            <option v-for="field in fields" :key="field" :value="field">{{fieldName(field)}}</option>
          </select>
          <small v-for="(sample,i) in col.values" :key="i" :title="sample">{{sample}}</small>
        </label>
      </div>
      <template v-else-if="table && !review">
        <p v-if="mappingError" class="problem" role="alert">{{populated.length ? '未能自动识别表格，请按内容示例选择各列。' : '这张工作表没有题目数据。'}}</p>
        <button v-if="populated.length || headerIndex>=0" class="textlink" @click="setMappingStep(true)">手动选择列</button>
      </template>
      <template v-else-if="review">
        <label class="bank-input">题库名称<input v-model="title" @input="titleEdited=true" maxlength="60" placeholder="请输入题库名称" :disabled="busy"></label>
        <p v-if="duplicateTitle" class="problem" role="alert">已有同名题库，请换个名字。</p>
        <h2>可导入 {{review.valid}} 题</h2>
        <p>{{counts}}</p>
        <div ref="preview" class="switcher review">
          <button :class="{on:review.filter==='all'}" @click="showPreviewPage('all')">全部 {{review.total}}</button>
          <button :class="{on:review.filter==='issue'}" :disabled="!review.issues" @click="showPreviewPage('issue')">待修正 {{review.issues}}</button>
          <button :class="{on:review.filter==='warning'}" :disabled="!review.warnings" @click="showPreviewPage('warning')">提醒 {{review.warnings}}</button>
        </div>
        <p v-if="review.warnings" class="caution">有 {{review.warnings}} 题选项重复，将按原答案字母保留。</p>
        <p v-if="review.issues && !skipIssues" class="problem">{{review.valid ? '请修正待处理题目，或勾选下方跳过。' : '请先修正待处理题目。'}}</p>
        <div v-if="table" class="import-line">
          <small>{{appliedMapping?.manual ? '已手动指定列' : '列识别有误？'}}</small>
          <button @click="setMappingStep(true)">手动选择列</button>
        </div>
        <article v-for="e in review.rows" :key="e.index">
          <div class="import-line"><small>{{e.draft.source}} {{e.draft.kind}}</small>
            <button @click="editQuestion(e)"><Pencil/>修改</button></div>
          <b>{{e.draft.stem || '（缺少题干）'}}</b>
          <p v-for="(opt,j) in e.draft.choices" :key="j">{{labels[j]}}. {{opt}}</p>
          <p class="key">答案：{{e.draft.answer || '未识别'}}</p>
          <p v-if="e.draft.explanation">解析：{{e.draft.explanation}}</p>
          <p v-if="e.issue" class="problem">{{e.issue}}</p><p v-if="e.warning" class="caution">{{e.warning}}</p>
        </article>
        <div v-if="review.pages>1" class="import-line pager">
          <button :disabled="review.page===0" @click="showPreviewPage(review.filter,review.page-1)">上一页</button>
          {{review.page+1}} / {{review.pages}}
          <button :disabled="review.page+1>=review.pages" @click="showPreviewPage(review.filter,review.page+1)">下一页</button>
        </div>
      </template>
    </template>
  </main>
  <footer v-if="showColumns" class="import-footer">
    <p v-if="mappingError || failure" class="problem" role="alert">{{mappingError || failure}}</p>
    <button class="primary" :disabled="busy || !!mappingError" @click="parseEntries()">下一步：核对题目</button>
  </footer>
  <footer v-else-if="review" class="import-footer">
    <p v-if="failure" class="problem" role="alert">{{failure}}</p>
    <label v-if="review.issues && review.valid"><input v-model="skipIssues" :disabled="busy" type="checkbox">跳过 {{review.issues}} 条待修正记录，只导入有效题目</label>
    <button v-if="review.issues && !skipIssues && review.filter!=='issue'" class="primary" :disabled="busy" @click="showPreviewPage('issue',0)">查看 {{review.issues}} 条待修正记录</button>
    <button v-else class="primary" :disabled="!canSave" @click="save">{{saving ? '正在保存…' : '确认导入 '+review.valid+' 题'}}</button>
  </footer>
  <AppDialog v-if="confirmChange" heading="确认继续？" @close="resolveConfirmation(false)">
    <p>继续将丢失尚未保存的内容。</p>
    <div><button @click="resolveConfirmation(false)">取消</button><button class="problem" @click="resolveConfirmation(true)">继续</button></div>
  </AppDialog>
  <dialog ref="dialog" class="edit-question" @cancel.prevent="cancelEdit" aria-labelledby="edit-title" @close="edit=undefined">
    <form v-if="edit" :inert="busy" @input="editorDirty=true" @submit.prevent="saveEdit">
      <h2 id="edit-title">修改题目</h2>
      <section class="dialog-scroll">
        <small>{{edit.source}}</small>
        <label>题型<select v-model="edit.kind">
          <option value="">自动判断</option><option v-for="kind in questionKinds" :key="kind">{{kind}}</option>
        </select></label>
        <label>题干<textarea v-model="edit.stem" rows="3"/></label>
        <label>选项 · 每行一个，不用写字母
          <textarea :value="edit.choices.join('\n')" rows="5" @input="edit.choices=($event.target as HTMLTextAreaElement).value.split('\n')" />
        </label>
        <label>答案<input v-model="edit.answer" placeholder="例如 B、AC 或 对"></label>
        <label>解析<textarea v-model="edit.explanation" rows="2"/></label>
      </section>
      <p v-if="editError" class="problem" role="alert">{{editError}}</p>
      <div><button type="button" @click="cancelEdit">取消</button><button type="submit" class="key">保存修改</button></div>
    </form>
  </dialog>
</template>
