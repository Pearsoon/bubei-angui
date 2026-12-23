import { delimited } from './delimited'
import { unzipSync } from 'fflate'
import { invoke } from '@tauri-apps/api/core'
import { unpack } from './office'
import { headers, type Table } from './tables'

export interface Source { tables:Table[]; text:string; notice?:string }
function decode(bytes:Uint8Array) {
  if (bytes[0]===0xff && bytes[1]===0xfe) return new TextDecoder('utf-16le').decode(bytes)
  if (bytes[0]===0xfe && bytes[1]===0xff) return new TextDecoder('utf-16be').decode(bytes)
  try { return new TextDecoder('utf-8',{fatal:true}).decode(bytes) }
  catch { return new TextDecoder('gb18030').decode(bytes) }
}

function xml(bytes:Uint8Array) {
  const text=decode(bytes)
  if (/<!DOCTYPE/i.test(text)) throw Error('文档结构不支持')
  const doc=new DOMParser().parseFromString(text,'application/xml')
  if (doc.querySelector('parsererror')) throw Error('文档 XML 损坏')
  return doc
}
const all=(node:Document|Element,name:string)=>Array.from(node.getElementsByTagNameNS('*',name))
const attr=(el:Element | undefined,name:string)=>el?.getAttributeNS(el.namespaceURI,name) || ''
const value=(node:Element,name:string)=>attr(all(node,name)[0],'val')

function listPrefix(bytes?:Uint8Array) {
  const lists=new Map<string,{format:string,start:number,next:number}>()
  if (bytes) {
    const nums=xml(bytes)
    const definitions=new Map(all(nums,'abstractNum').map(n=>[attr(n,'abstractNumId'),all(n,'lvl')]))
    for (const num of all(nums,'num')) {
      const id=attr(num,'numId')
      const overrides=all(num,'lvlOverride')
      for (const lvl of definitions.get(value(num,'abstractNumId')) || []) {
        const level=attr(lvl,'ilvl')
        const override=overrides.find(n=>attr(n,'ilvl')===level)
        const start=Number((override && (value(override,'startOverride') || value(override,'start'))) || value(lvl,'start') || 1)
        const format=(override && value(override,'numFmt')) || value(lvl,'numFmt')
        lists.set(id+':'+level,{format,start,next:start})
      }
    }
  }
  // Some editors use independent lists for questions and their choices.
  const activeLetters=new Set<{next:number,start:number}>()
  return (p:Element,text:string)=>{
    const id=value(p,'numId')
    const level=Number(value(p,'ilvl'))
    const list=lists.get(id+':'+level)
    if (!list || !text || !Number.isInteger(level) || level<0 || level>8) return text
    for (let i=level+1;i<=8;i++) {
      const child=lists.get(id+':'+i)
      if (child) child.next=child.start
    }
    const n=list.next++
    if (list.format==='decimal') {
      for (const letter of activeLetters) letter.next=letter.start
      activeLetters.clear()
      return /^(?:第\s*\d+\s*题|\d+[、.．](?!\d))/.test(text) ? text : n+'. '+text
    }
    if (/^(upper|lower)Letter$/.test(list.format)) {
      activeLetters.add(list)
      if (n<1 || n>26) throw Error('Word 选项编号异常，请检查列表起始值')
      return /^[A-H][.、．:：]/i.test(text) ? text : String.fromCharCode(64+n)+'. '+text
    }
    return text
  }
}

async function word(files:Record<string,Uint8Array>):Promise<Source> {
  if (!files['word/document.xml']) throw Error('缺少 Word 正文，请另存为 .docx')
  const doc=xml(files['word/document.xml'])
  const body=all(doc,'body')[0]
  if(!body) throw Error('Word 正文为空')
  const prefix=listPrefix(files['word/numbering.xml'])
  const paragraph=(p:Element)=>{
    let s=''
    for (const run of all(p,'r')) {
      if (run.namespaceURI!==p.namespaceURI) continue
      for (const el of Array.from(run.children)) {
        if (el.localName==='t') s+=el.textContent
        if (el.localName==='tab') s+='\t'
        if (el.localName==='br' || el.localName==='cr') s+='\n'
      }
    }
    return prefix(p,s.trim())
  }
  const tables:Table[]=[], blocks:(string|string[][])[]=[]
  // Content controls may wrap whole paragraphs or tables; never read their cells twice.
  for (const el of Array.from(body.querySelectorAll('p, tbl'))) {
    if (el.namespaceURI!==body.namespaceURI || el.parentElement?.closest('tbl, p, del')) continue
    if (el.localName==='p') blocks.push(paragraph(el))
    if (el.localName!=='tbl') continue
    const rows=all(el,'tr').map(tr=>all(tr,'tc').map(td=>all(td,'p').map(paragraph).join('\n').trim()))
    blocks.push(rows)
  }
  const samples=blocks.filter(block=>typeof block!=='string')
  const results=samples.length ? await headers(samples) : []
  const lines:string[]=[]
  let index=0
  for (const block of blocks) {
    if (typeof block==='string') { lines.push(block); continue }
    const header=results[index++]
    if (header.row>=0) tables.push({name:'表格 '+(tables.length+1),rows:block,header})
    else for (const row of block) lines.push(row.join(' '))
  }
  return {text:lines.join('\n').trim(),tables,notice:all(doc,'drawing').length || all(doc,'pict').length
    ? '文档含图片，本次只读取文字，请核对图示题。' : ''}
}

export async function pasted(text:string):Promise<Source> {
  if (text.length>8000000) throw Error('内容过长，请拆分后识别')
  if (text.includes('\t')) {
    let rows:string[][]
    try { rows=delimited(text,'\t') }
    catch (e) {
      // A tab in a prose paragraph need not start a quoted spreadsheet cell.
      if (text.split('\n',1)[0].includes('\t')) throw e
      return {tables:[],text}
    }
    const [header]=await headers([rows])
    const filled=rows.filter(row=>row.some(Boolean))
    const rectangular=filled.length>=2 && filled[0].length>=3 &&
      filled.every(row=>row.length===filled[0].length && row.filter(Boolean).length>=2 &&
        !row.some(cell=>/(?:答案|解析)\s*[:：】\]]/.test(cell)))
    if (header.row>=0 || rectangular) return {tables:[{name:'表格',rows,header}],text:''}
  }
  return {tables:[],text}
}

export async function pickSource() {
  const result = await invoke<ArrayBuffer | number[]>('pick_source')
  const buffer = result instanceof ArrayBuffer ? result : Uint8Array.from(result).buffer
  if (!buffer.byteLength) return
  const file = unpack(buffer)
  return { name:file.name, source:file.source ?? await readSource(file.name, file.bytes!) }
}

export async function readSource(name:string, bytes:Uint8Array):Promise<Source> {
  if (!bytes.length) throw Error('文件为空')
  const ext=name.split('.').pop()?.toLowerCase()
  if (ext==='txt') return pasted(decode(bytes))
  if (ext==='csv') {
    const content=decode(bytes)
    const hint=content.match(/^sep=([,;\t])(?:\r\n?|\n)/i)
    const rows=hint ? delimited(content.slice(hint[0].length),hint[1]) : delimited(content)
    const [header]=await headers([rows])
    return {tables:[{name:'CSV',rows,header}],text:''}
  }
  const zip=bytes[0]===80 && bytes[1]===75
  if (zip) {
    let size=0
    const files=unzipSync(bytes,{filter:f=>{
      size+=f.originalSize
      if (size>80*1024*1024) throw Error('文档解压后过大，请拆分文件')
      return ['word/document.xml','word/numbering.xml'].includes(f.name)
    }})
    if (files['word/document.xml']) return word(files)
  }
  throw Error('请选择 Excel、Word、CSV 或 TXT 文件')
}
