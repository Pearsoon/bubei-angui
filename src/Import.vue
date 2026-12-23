<script setup lang="ts">
import { ref, shallowRef, computed, onMounted, onUnmounted, nextTick } from 'vue'
import { onBeforeRouteLeave, useRouter } from 'vue-router'
import { invoke } from '@tauri-apps/api/core'
import { ChevronLeft, FileUp, Download, ShieldCheck, Pencil, Files, ClipboardPaste } from '@lucide/vue'
import { pickSource, type Source } from './importer'
import { columnProblem, dataColumns, fieldName, fields, preferredSheet, type Header } from './tables'
import { answerLetters, labels, questionKinds } from './question'
import { check, recognize, type Draft, type Entry, type Question } from './recognition'
import { scale } from './study'
import AppDialog from './AppDialog.vue'

const router = useRouter()
const desktop = !!import.meta.env.DESKTOP
const title = ref('')
const filename = ref('')
const notice = ref('')
const failure = ref('')
const busy = ref(false)
const bankTitles = ref<string[]>([])
const paste = ref(false)
const raw = ref('')
const source = shallowRef<Source>()
const sheetIndex = ref(0)
const table = computed(()=>source.value?.tables[sheetIndex.value])
const headerIndex = ref(-1)
const columns = ref<string[]>([])
const showColumns = ref(false)
const customHeader=shallowRef<Header>()
const populated = computed(()=>table.value ? dataColumns(table.value,customHeader.value) : [])
const mappingError = computed(()=>populated.value.length ? columnProblem(columns.value) : '没有读到数据，请检查起始行或工作表')
const content = ref<HTMLElement>()
let appliedMapping: { headerIndex: number, columns: string[], manual: boolean, custom?:Header } | undefined
const edited = ref(false)
const entries = shallowRef<Entry[]>([])
const duplicate = computed(()=>bankTitles.value.includes(title.value.trim().toLowerCase()))
const review = computed(() => {
  const rows:Question[]=[], issues:Entry[]=[], warnings:Entry[]=[]
  const counts={ 单选题:0, 多选题:0, 判断题:0 }
  for (const entry of entries.value) {
    if (entry.question) {
      rows.push(entry.question)
      counts[entry.question.kind]++
    }
    if (entry.issue) issues.push(entry)
    if (entry.warning) warnings.push(entry)
  }
  return { rows, issues, warnings, counts: Object.entries(counts).map(([kind,n])=>kind.slice(0,-1)+' '+n).join('　') }
})
const filter = ref<'all'|'issue'|'warning'>('all')
const filteredEntries = computed(()=>filter.value==='issue' ? review.value.issues : filter.value==='warning' ? review.value.warnings : entries.value)
const page = ref(0)
const pageSize = 5
const skipIssues = ref(false)
const preview = ref<HTMLElement>()
const dialog = ref<HTMLDialogElement>()
const edit = ref<Draft>()
const editIndex = ref(-1)
const editError = ref('')

const confirmChange = shallowRef<(ok: boolean) => void>()
function allowChange() {
  if (confirmChange.value) return false
  if (!edited.value) return true
  return new Promise<boolean>(resolve => { confirmChange.value = resolve })
}
function respond(ok: boolean) {
  confirmChange.value?.(ok)
  confirmChange.value = undefined
}
onBeforeRouteLeave(() => !busy.value && allowChange())
onMounted(async()=>{
  try { bankTitles.value = (await invoke<string[]>('bank_titles')).map(name=>name.toLowerCase()) }
  catch { failure.value = '未能读取本地题库' }
})
async function saveTemplate() {
  try { notice.value = '已保存至 '+await invoke<string>('save_template') }
  catch(e) { notice.value = String(e) }
}
function closeSource() {
  return invoke('close_source').catch(()=>{})
}
onUnmounted(closeSource)
async function reset() {
  if (busy.value || !await allowChange()) return
  edited.value=false
  title.value=''
  void closeSource()
  source.value=undefined
  entries.value=[]
  notice.value=failure.value=filename.value=''
  showColumns.value=false
  appliedMapping=undefined
}
function showPage(nextFilter: typeof filter.value, nextPage?: number) {
  filter.value = nextFilter
  page.value = nextPage ?? 0
  if (nextPage !== undefined) nextTick(()=>preview.value?.scrollIntoView({block:'start'}))
}
function suggestColumns() {
  failure.value=''
  const next:string[]=Array(table.value?.header.samples.length || 0).fill('')
  for (const col of populated.value) next[col.index]=col.field
  columns.value=next
}
async function changeStart() {
  if (!table.value) return
  const index=headerIndex.value
  busy.value=true
  try {
    customHeader.value=index===table.value.header.row ? undefined :
      await invoke<Header>('map_columns',{sheet:sheetIndex.value,row:index})
    suggestColumns()
  } catch(e) {
    headerIndex.value=customHeader.value?.row ?? table.value.header.row
    failure.value=String(e)
  } finally { busy.value=false }
}
function setStep(mapping:boolean) {
  showColumns.value=mapping
  failure.value=''
  if (content.value) content.value.scrollTop=0
}
function back() {
  if (!source.value) return router.replace('/banks')
  if (!showColumns.value) return reset()
  if (appliedMapping) {
    headerIndex.value=appliedMapping.headerIndex
    columns.value=[...appliedMapping.columns]
    customHeader.value=appliedMapping.custom
  } else if (table.value) {
    customHeader.value=undefined
    headerIndex.value=table.value.header.row
    suggestColumns()
  }
  setStep(false)
}
async function parseEntries(initial?:Entry[]) {
  failure.value=''
  if (appliedMapping && appliedMapping.headerIndex === headerIndex.value &&
      appliedMapping.columns.length === columns.value.length &&
      appliedMapping.columns.every((field, index) => field === columns.value[index])) {
    setStep(false)
    return
  }
  busy.value=true
  try {
    const parsed=initial ?? await recognize(sheetIndex.value,table.value ? headerIndex.value : -1,table.value ? columns.value : [])
    if (!parsed.length) throw Error('没有读到题目文字，扫描件请先转成文字')
    if (!await allowChange()) return
    showPage('all')
    skipIssues.value=false
    entries.value=parsed
    if (table.value) appliedMapping={headerIndex:headerIndex.value,columns:[...columns.value],manual:showColumns.value,custom:customHeader.value}
    edited.value=false
    setStep(false)
  } catch(e) {
    failure.value=e instanceof Error ? e.message : String(e)
  } finally { busy.value=false }
}
async function switchSheet(event: Event) {
  const select = event.target as HTMLSelectElement
  const next = Number(select.value)
  if (next === sheetIndex.value) return
  select.value = String(sheetIndex.value)
  if (!await allowChange()) return
  sheetIndex.value = next
  await chooseSheet()
}
function chooseSheet(initial?:Entry[]) {
  customHeader.value=undefined
  appliedMapping=undefined
  edited.value=false
  entries.value=[]
  setStep(false)
  if (table.value) {
    headerIndex.value=table.value.header.row
    suggestColumns()
    if (mappingError.value) return
  }
  return parseEntries(initial)
}
async function loadSource() {
  if (busy.value) return
  busy.value=true
  notice.value=failure.value=''
  try {
    const file=await pickSource(paste.value ? raw.value : undefined)
    if (!file) return
    filename.value=file.name
    title.value=filename.value.replace(/\.[^.]*$/,'').trim().slice(0,60) || '新题库'
    const data=file.source
    if (!data.tables.length && !data.text) throw Error('没有读到文字内容，请检查文件或直接粘贴题目')
    source.value=data
    sheetIndex.value=preferredSheet(data.tables,data.text)
    await chooseSheet(file.entries)
  } catch(e) { failure.value=e instanceof Error ? e.message : String(e) }
  finally { busy.value=false }
}
function openEditor(e:Entry) {
  editIndex.value=entries.value.indexOf(e)
  const {draft:d,question:q}=e
  edit.value={...d,kind:q?.kind || d.kind,choices:[...(q?.choices || d.choices)],
    answer:q ? answerLetters(q.kind,q.answer) : d.answer}
  editError.value=e.issue || ''
  nextTick(()=>dialog.value?.showModal())
}
async function saveEdit() {
  if (!edit.value || busy.value) return
  const draft=edit.value
  busy.value=true
  let updated:Entry
  try { updated=await check({ ...draft, choices:[...draft.choices] }) }
  catch(e) { editError.value=String(e); return }
  finally { busy.value=false }
  if (edit.value!==draft) return
  if (updated.issue) { editError.value=updated.issue;return }
  const copy=entries.value.slice()
  copy[editIndex.value]=updated
  entries.value=copy
  edited.value=true
  dialog.value?.close()
  if (!filteredEntries.value.length) showPage('all',0)
  else if (page.value*pageSize>=filteredEntries.value.length) showPage(filter.value,page.value-1)
}
const canSave=computed(()=> !busy.value && !duplicate.value && title.value.trim() && review.value.rows.length &&
  (!review.value.issues.length || skipIssues.value) && !showColumns.value)
async function save() {
  if (!canSave.value) return
  busy.value=true
  failure.value=''
  try {
    const rows=review.value.rows
    // Bound both round trips and message size for long explanations.
    for (let offset=0; offset<rows.length;) {
      let end=offset, chars=0
      while (end<rows.length && end-offset<1024) {
        const q=rows[end]
        const size=q.stem.length+q.explanation.length+q.choices.reduce((n,s)=>n+s.length,0)
        if (end>offset && chars+size>192*1024) break
        chars+=size
        end++
      }
      await invoke('import_bank',{title:title.value.trim(),offset,
        rows:rows.slice(offset,end),complete:end===rows.length})
      offset=end
    }
    edited.value=false
  } catch {
    failure.value='保存失败，请检查题库名称或磁盘空间。'
    return
  }
  finally { busy.value=false }
  await router.replace('/')
}
</script>
<template>
  <header class="bar">
    <button :disabled="busy" aria-label="返回" @click="back"><ChevronLeft /></button>
    {{showColumns ? '确认每列内容' : source ? '核对题库' : '导入题库'}}<span />
  </header>
  <main ref="content" class="importer" :inert="busy">
    <template v-if="!source">
      <div class="switcher">
        <button :class="{on:!paste}" @click="paste=false;reset()"><Files/>本地文件</button>
        <button :class="{on:paste}" @click="paste=true;reset()"><ClipboardPaste/>粘贴文字</button>
      </div>
      <template v-if="paste">
        <textarea v-model="raw" class="paste" placeholder="把题目、选项、答案和解析粘贴到这里，也可以粘贴表格。" />
        <button class="primary" :disabled="busy || !raw.trim()" @click="loadSource()">开始识别</button>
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
      <p v-if="failure && !showColumns && !entries.length" class="problem" role="alert">{{failure}}</p>
      <select v-if="source.tables.length + Number(!!source.text)>1" :value="sheetIndex" aria-label="选择工作表或正文" @change="switchSheet">
        <option v-if="source.text" :value="-1">Word 正文</option>
        <option v-for="(t,i) in source.tables" :key="i" :value="i">{{t.name}}</option>
      </select>
      <div v-if="table && showColumns" class="mapping">
        <label class="start-row">第一道题
          <select v-model="headerIndex" aria-label="第一道题所在行" @change="changeStart">
            <option v-if="headerIndex+1>=table.rows.length" :value="headerIndex" disabled>未找到题目</option>
            <option v-for="(row,i) in table.rows.slice(0,51)" :key="i" :value="i-1">第 {{i+1}} 行 · {{row.filter(Boolean).join(' ').slice(0,32) || '空行'}}</option>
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
      <template v-else-if="table && !entries.length">
        <p v-if="mappingError" class="problem" role="alert">{{populated.length ? '未能自动识别表格，请按内容示例选择各列。' : '这张工作表没有题目数据。'}}</p>
        <button v-if="populated.length || headerIndex>=0" class="textlink" @click="setStep(true)">手动选择列</button>
      </template>
      <template v-else-if="entries.length">
        <label class="bank-input">题库名称<input v-model="title" maxlength="60" placeholder="请输入题库名称" :disabled="busy"></label>
        <p v-if="duplicate" class="problem" role="alert">已有同名题库，请换个名字。</p>
        <h2>可导入 {{review.rows.length}} 题</h2>
        <p>{{review.counts}}</p>
        <div ref="preview" class="switcher review">
          <button :class="{on:filter==='all'}" @click="showPage('all')">全部 {{entries.length}}</button>
          <button :class="{on:filter==='issue'}" :disabled="!review.issues.length" @click="showPage('issue')">待修正 {{review.issues.length}}</button>
          <button :class="{on:filter==='warning'}" :disabled="!review.warnings.length" @click="showPage('warning')">提醒 {{review.warnings.length}}</button>
        </div>
        <p v-if="review.warnings.length" class="caution">有 {{review.warnings.length}} 题选项重复，将按原答案字母保留。</p>
        <p v-if="review.issues.length && !skipIssues" class="problem">{{review.rows.length ? '请修正待处理题目，或勾选下方跳过。' : '请先修正待处理题目。'}}</p>
        <div v-if="table && (!review.rows.length || filter==='issue' || appliedMapping?.manual)" class="import-line">
          <small>{{appliedMapping?.manual ? '已手动指定列' : '列识别有误？'}}</small>
          <button @click="setStep(true)">手动选择列</button>
        </div>
        <article v-for="e in filteredEntries.slice(page*pageSize,page*pageSize+pageSize)" :key="e.draft.source">
          <div class="import-line"><small>{{e.draft.source}} {{e.question?.kind || e.draft.kind}}</small>
            <button @click="openEditor(e)"><Pencil/>修改</button></div>
          <b>{{e.draft.stem || '（缺少题干）'}}</b>
          <p v-for="(opt,j) in (e.question?.choices || e.draft.choices)" :key="j">{{labels[j]}}. {{opt}}</p>
          <p class="key">答案：{{e.question ? answerLetters(e.question.kind,e.question.answer) : e.draft.answer || '未识别'}}</p>
          <p v-if="e.draft.explanation">解析：{{e.draft.explanation}}</p>
          <p v-if="e.issue" class="problem">{{e.issue}}</p><p v-if="e.warning" class="caution">{{e.warning}}</p>
        </article>
        <div v-if="filteredEntries.length>pageSize" class="import-line pager">
          <button :disabled="page===0" @click="showPage(filter,page-1)">上一页</button>
          {{page+1}} / {{Math.ceil(filteredEntries.length/pageSize)}}
          <button :disabled="(page+1)*pageSize>=filteredEntries.length" @click="showPage(filter,page+1)">下一页</button>
        </div>
      </template>
    </template>
  </main>
  <footer v-if="showColumns" class="import-footer">
    <p v-if="mappingError || failure" class="problem" role="alert">{{mappingError || failure}}</p>
    <button class="primary" :disabled="busy || !!mappingError" @click="parseEntries()">下一步：核对题目</button>
  </footer>
  <footer v-else-if="entries.length" class="import-footer">
    <p v-if="failure" class="problem" role="alert">{{failure}}</p>
    <label v-if="review.issues.length && review.rows.length"><input v-model="skipIssues" :disabled="busy" type="checkbox">跳过 {{review.issues.length}} 条待修正记录，只导入有效题目</label>
    <button v-if="review.issues.length && !skipIssues && filter!=='issue'" class="primary" :disabled="busy" @click="showPage('issue',0)">查看 {{review.issues.length}} 条待修正记录</button>
    <button v-else class="primary" :disabled="!canSave" @click="save">{{busy ? '正在保存…' : '确认导入 '+review.rows.length+' 题'}}</button>
  </footer>
  <AppDialog v-if="confirmChange" heading="确认继续？" @close="respond(false)">
    <p>本次手动修改的题目将丢失。</p>
    <div><button @click="respond(false)">取消</button><button class="problem" @click="respond(true)">继续</button></div>
  </AppDialog>
  <dialog ref="dialog" class="edit-question" aria-labelledby="edit-title" @close="edit=undefined">
    <form v-if="edit" :inert="busy" @submit.prevent="saveEdit">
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
      <div><button type="button" @click="dialog?.close()">取消</button><button type="submit" class="key">保存修改</button></div>
    </form>
  </dialog>
</template>
