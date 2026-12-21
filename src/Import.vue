<script setup lang="ts">
import { ref, shallowRef, computed, onMounted, nextTick } from 'vue'
import { onBeforeRouteLeave, useRouter } from 'vue-router'
import { invoke } from '@tauri-apps/api/core'
import { ChevronLeft, FileUp, Download, ShieldCheck, Pencil, Files, ClipboardPaste } from '@lucide/vue'
import { pasted, readSource, type Source } from './importer'
import { detect, fields, tableEntries } from './tables'
import { textEntries } from './textQuestions'
import { check, displayAnswer, kindOf, labels, type Draft, type Entry } from './recognition'
import { scale } from './study'
import AppDialog from './AppDialog.vue'

const router = useRouter()
const input = ref<HTMLInputElement>()
const customTitle = ref<string>()
const filename = ref('')
const notice = ref('')
const failure = ref('')
const busy = ref(false)
const names = ref<string[]>([])
const paste = ref(false)
const raw = ref('')
const source = shallowRef<Source>()
const sheet = ref(0)
const table = computed(()=>source.value?.tables[sheet.value])
const header = ref(0)
const columns = ref<string[]>([])
const showColumns = ref(false)
let applied: { header: number, columns: string[] } | undefined
const edited = ref(false)
const entries = shallowRef<Entry[]>([])
const group = ref('')
const title = computed({
  get: () => customTitle.value ?? (group.value || filename.value.replace(/\.[^.]*$/,'')).slice(0,60),
  set: (name: string) => { customTitle.value = name },
})
const duplicate = computed(()=>names.value.includes(title.value.trim().toLowerCase()))
const groups = computed(()=>{
  const counts = new Map<string,number>()
  for (const { draft:d } of entries.value) if (d.group) counts.set(d.group,(counts.get(d.group)||0)+1)
  return counts
})
const scope = computed(()=>group.value ? entries.value.filter(e=>e.draft.group===group.value) : entries.value)
const rows = computed(()=>scope.value.flatMap(e=>e.question ? [e.question] : []))
const counts = computed(()=>['单选题','多选题','判断题'].map(t=>
  t.slice(0,-1)+' '+rows.value.filter(q=>q.kind===t).length).join('　'))
const issues = computed(()=>scope.value.filter(e=>e.issue))
const warnings = computed(()=>scope.value.filter(e=>e.warning))
const filter = ref<'all'|'issue'|'warning'>('all')
const list = computed(()=>filter.value==='issue' ? issues.value : filter.value==='warning' ? warnings.value : scope.value)
const page = ref(0)
const size = 5
const skip = ref(false)
const preview = ref<HTMLElement>()
const dialog = ref<HTMLDialogElement>()
const edit = ref<Draft>()
const editIndex = ref(-1)
const editError = ref('')

const confirmChange = shallowRef<{ message: string, resolve: (ok: boolean) => void }>()
function allowChange(losesGroup = false) {
  if (confirmChange.value) return false
  if (!edited.value && !losesGroup) return true
  const message = (edited.value ? '本次手动修改的题目将丢失。' : '') +
    (losesGroup ? '新列中找不到所选专业，导入范围将变为全部题目。' : '')
  return new Promise<boolean>(resolve => { confirmChange.value = { message, resolve } })
}
function respond(ok: boolean) {
  confirmChange.value?.resolve(ok)
  confirmChange.value = undefined
}
onBeforeRouteLeave(() => !busy.value && allowChange())
onMounted(async()=>{
  try { names.value = (await invoke<string[]>('bank_titles')).map(name=>name.toLowerCase()) }
  catch { failure.value = '未能读取本地题库' }
})
async function saveTemplate() {
  try { notice.value = '已保存至 '+await invoke<string>('save_template') }
  catch(e) { notice.value = String(e) }
}
async function reset() {
  if (!await allowChange()) return
  edited.value=false
  customTitle.value=undefined
  source.value=undefined
  entries.value=[]
  notice.value=failure.value=filename.value=''
  showColumns.value=false
}
function show(which:typeof filter.value, p?:number) {
  filter.value=which
  page.value=p ?? 0
  if (p !== undefined) nextTick(()=>preview.value?.scrollIntoView({block:'start'}))
}
function changeGroup() {
  page.value=0
  filter.value='all'
  skip.value=false
}
function toggleColumns() {
  if (showColumns.value && applied) {
    header.value=applied.header
    columns.value=[...applied.columns]
    failure.value=''
  }
  showColumns.value=!showColumns.value
}
async function extract() {
  failure.value=''
  if (applied && applied.header===header.value && applied.columns.every((c,i)=>c===columns.value[i])) {
    showColumns.value=false
    return
  }
  try {
    const parsed=table.value ? tableEntries(table.value,header.value,columns.value) : textEntries(source.value?.text || '')
    if (!parsed.length) throw Error('没有读到题目文字，扫描件请先转成文字')
    if (parsed.length>10000) throw Error('最多导入 10,000 题，请拆分文件')
    const losesGroup = !!group.value && !parsed.some(e=>e.draft.group===group.value)
    if (!await allowChange(losesGroup)) return
    if (losesGroup) group.value=''
    changeGroup()
    entries.value=parsed
    if (table.value) applied={header:header.value,columns:[...columns.value]}
    edited.value=false
    showColumns.value=false
  } catch(e) {
    failure.value=(e as Error).message
    showColumns.value=!!table.value
  }
}
async function switchSheet(event: Event) {
  const select = event.target as HTMLSelectElement
  const next = Number(select.value)
  select.value = String(sheet.value)
  if (!await allowChange()) return
  sheet.value = next
  await chooseSheet()
}
function chooseSheet() {
  applied=undefined
  group.value=''
  edited.value=false
  entries.value=[]
  showColumns.value=false
  if (table.value) {
    const mapping=detect(table.value)
    columns.value=mapping.columns
    header.value=mapping.row
  }
  return extract()
}
async function load(file?:File) {
  if (busy.value) return
  busy.value=true
  notice.value=failure.value=''
  try {
    filename.value=file?.name || '粘贴题库'
    const data=file ? await readSource(file) : pasted(raw.value)
    if (!data.tables.length && !data.text.trim()) throw Error('没有读到文字内容，请检查文件或直接粘贴题目')
    source.value=data
    sheet.value=data.tables.findIndex(t=>detect(t).score>=5)
    if (sheet.value<0 && !data.text.trim()) sheet.value=0
    await chooseSheet()
  } catch(e) { failure.value=(e as Error).message }
  finally { busy.value=false }
}
function pick() {
  const file=input.value?.files?.[0]
  if (file) { input.value!.value=''; void load(file) }
}
function openEditor(e:Entry) {
  editIndex.value=entries.value.indexOf(e)
  const {draft:d,question:q}=e
  edit.value={...d,kind:q?.kind || kindOf(d.kind),choices:[...(q?.choices || d.choices)],
    answer:q ? displayAnswer(q) : d.answer,problem:undefined}
  editError.value=''
  nextTick(()=>dialog.value?.showModal())
}
function apply() {
  if (!edit.value) return
  const updated=check({...edit.value,choices:edit.value.choices.map(s=>s.trim())})
  if (updated.issue) { editError.value=updated.issue;return }
  const copy=entries.value.slice()
  copy[editIndex.value]=updated
  entries.value=copy
  edited.value=true
  dialog.value?.close()
  if (!list.value.length) show('all')
  else if (page.value*size>=list.value.length) page.value--
}
const canSave=computed(()=> !busy.value && !duplicate.value && title.value.trim() && rows.value.length &&
  (!issues.value.length || skip.value) && !showColumns.value)
async function save() {
  if (!canSave.value) return
  busy.value=true
  failure.value=''
  try {
    await invoke('import_bank',{title:title.value.trim(),rows:rows.value})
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
    <button :disabled="busy" aria-label="返回" @click="source ? reset() : router.replace('/banks')"><ChevronLeft /></button>
    {{source ? '核对题库' : '导入题库'}}<span />
  </header>
  <main class="importer" :inert="busy">
    <input ref="input" type="file" hidden accept=".xlsx,.xls,.csv,.docx,.doc,.txt" @change="pick">
    <template v-if="!source">
      <div class="switcher">
        <button :class="{on:!paste}" @click="paste=false;reset()"><Files/>本地文件</button>
        <button :class="{on:paste}" @click="paste=true;reset()"><ClipboardPaste/>粘贴文字</button>
      </div>
      <template v-if="paste">
        <textarea v-model="raw" class="paste" placeholder="把题目、选项、答案和解析粘贴到这里，也可以粘贴表格。" />
        <button class="primary" :disabled="busy || !raw.trim()" @click="load()">开始识别</button>
      </template>
      <button v-else :disabled="busy" class="filebox" @click="input?.click()">
        <FileUp/><b>{{busy ? '正在本机识别…' : '选择本地文件'}}</b>
        <small>Word、TXT、Excel、CSV · 最大 10 MB</small>
      </button>
      <p v-if="failure" class="problem" role="alert">{{failure}}</p>
      <h2>可以直接使用原题库</h2>
      <p>Word 和 TXT 支持题号、同行或分行选项、题后答案和解析，也能匹配文末的编号答案。</p>
      <div class="example">1. 下列哪些是偶数？<br>A. 2　 B. 3　 C. 4<br>答案：AC　解析：2 和 4 能被 2 整除。</div>
      <p>表格支持合并在一列或分列的选项。识别后可选工作表、核对字段，最多 10,000 题。</p>
      <button v-if="scale" class="textlink" @click="saveTemplate"><Download/>保存 Excel 模板</button>
      <p v-if="notice" role="status">{{notice}}</p>
      <p class="privacy"><ShieldCheck/>只在本机识别，不上传文件</p>
    </template>
    <template v-else>
      <div class="import-line"><small>{{filename}}</small><button @click="reset()">更换</button></div>
      <p v-if="source.notice" class="caution">{{source.notice}}</p>
      <p v-if="failure" class="problem" role="alert">{{failure}}</p>
      <select v-if="source.tables.length + Number(!!source.text)>1" :value="sheet" aria-label="选择工作表或正文" @change="switchSheet">
        <option v-if="source.text" :value="-1">Word 正文</option>
        <option v-for="(t,i) in source.tables" :key="i" :value="i">{{t.name}}</option>
      </select>
      <div v-if="table" class="import-line">
        <small>{{table.name}} · 表头在第 {{header+1}} 行</small>
        <button @click="toggleColumns">{{showColumns ? '取消调整' : '调整列'}}</button>
      </div>
      <div v-if="table && showColumns" class="mapping">
        <label>表头行<select v-model="header" @change="columns=table.rows[header].map(()=>'')">
          <option v-for="(row,i) in table.rows.slice(0,50)" :key="i" :value="i">{{i+1}} · {{row.join(' ').slice(0,24)}}</option>
        </select></label>
        <label v-for="(col,i) in table.rows[header]" :key="i">{{col || '第 '+(i+1)+' 列'}}
          <select v-model="columns[i]"><option value="">忽略</option><option v-for="field in fields" :key="field">{{field}}</option></select>
        </label>
        <button class="primary" @click="extract">按以上列重新识别</button>
      </div>
      <template v-else-if="entries.length">
        <select v-if="groups.size" v-model="group" aria-label="专业范围" @change="changeGroup">
          <option value="">全部 {{groups.size}} 个专业 / 分类</option>
          <option v-for="[name,n] in groups" :key="name" :value="name">{{name}}（{{n}} 行）</option>
        </select>
        <label class="bank-input">题库名称<input v-model="title" maxlength="60" placeholder="请输入题库名称" :disabled="busy"></label>
        <p v-if="duplicate" class="problem" role="alert">已有同名题库，请换个名字。</p>
        <h2>可导入 {{rows.length}} 题</h2>
        <p>{{counts}}</p>
        <div ref="preview" class="switcher review">
          <button :class="{on:filter==='all'}" @click="show('all')">全部 {{scope.length}}</button>
          <button :class="{on:filter==='issue'}" :disabled="!issues.length" @click="show('issue')">待修正 {{issues.length}}</button>
          <button :class="{on:filter==='warning'}" :disabled="!warnings.length" @click="show('warning')">提醒 {{warnings.length}}</button>
        </div>
        <p v-if="warnings.length" class="caution">有 {{warnings.length}} 题选项重复，将按原答案字母保留。</p>
        <p v-if="issues.length" class="problem">请修正待处理题目，或勾选下方跳过。</p>
        <article v-for="e in list.slice(page*size,page*size+size)" :key="e.draft.source">
          <div class="import-line"><small>{{e.draft.source}} {{e.question?.kind || e.draft.kind}}</small>
            <button @click="openEditor(e)"><Pencil/>修改</button></div>
          <p v-if="e.draft.group" class="subject">{{e.draft.group}}</p>
          <b>{{e.draft.stem || '（缺少题干）'}}</b>
          <p v-for="(opt,j) in (e.question?.choices || e.draft.choices)" :key="j">{{labels[j]}}. {{opt}}</p>
          <p class="key">答案：{{e.question ? displayAnswer(e.question) : e.draft.answer || '未识别'}}</p>
          <p v-if="e.draft.explanation">解析：{{e.draft.explanation}}</p>
          <p v-if="e.issue" class="problem">{{e.issue}}</p><p v-if="e.warning" class="caution">{{e.warning}}</p>
        </article>
        <div v-if="list.length>size" class="import-line pager">
          <button :disabled="page===0" @click="show(filter,page-1)">上一页</button>
          {{page+1}} / {{Math.ceil(list.length/size)}}
          <button :disabled="(page+1)*size>=list.length" @click="show(filter,page+1)">下一页</button>
        </div>
      </template>
    </template>
  </main>
  <footer v-if="entries.length && !showColumns" class="import-footer">
    <label v-if="issues.length && rows.length"><input v-model="skip" :disabled="busy" type="checkbox">跳过 {{issues.length}} 条待修正记录，只导入有效题目</label>
    <button class="primary" :disabled="!canSave" @click="save">{{busy ? '正在保存…' : '确认导入 '+rows.length+' 题'}}</button>
  </footer>
  <AppDialog v-if="confirmChange" heading="确认继续？" @close="respond(false)">
    <p>{{confirmChange.message}}</p>
    <div><button @click="respond(false)">取消</button><button class="problem" @click="respond(true)">继续</button></div>
  </AppDialog>
  <dialog ref="dialog" class="edit-question" aria-labelledby="edit-title" @close="edit=undefined">
    <form v-if="edit" @submit.prevent="apply">
      <h2 id="edit-title">修改题目</h2>
      <section>
        <small>{{edit.source}}</small>
        <label>题型<select v-model="edit.kind">
          <option value="">自动判断</option><option>单选题</option><option>多选题</option><option>判断题</option>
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
