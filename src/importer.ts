import { review, type Page } from './recognition'
import { invoke } from '@tauri-apps/api/core'
import type { Table } from './tables'

export interface Source { tables:Table[]; text:boolean; notice?:string }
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

function word(files:Record<string,Uint8Array>) {
  if (!files['word/document.xml']) throw Error('缺少 Word 正文，请另存为 .docx')
  const doc=xml(files['word/document.xml'])
  const body=all(doc,'body')[0]
  if(!body) throw Error('Word 正文为空')
  const prefix=listPrefix(files['word/numbering.xml'])
  const paragraph=(p:Element)=>{
    let s=''
    for (const run of all(p,'r')) {
      if (run.namespaceURI!==p.namespaceURI || run.closest('del, moveFrom') || run.closest('p')!==p) continue
      for (const el of Array.from(run.children)) {
        if (el.localName==='t') s+=el.textContent
        if (el.localName==='tab') s+='\t'
        if (el.localName==='br' || el.localName==='cr') s+='\n'
      }
    }
    return prefix(p,s.trim())
  }
  const paragraphs:string[]=[], tables:string[][][]=[]
  let lines:string[]=[]
  for (const el of Array.from(body.querySelectorAll('p, tbl'))) {
    if (el.namespaceURI!==body.namespaceURI || el.parentElement?.closest('tbl, p, del, moveFrom')) continue
    if (el.localName==='p') lines.push(paragraph(el))
    if (el.localName!=='tbl') continue
    paragraphs.push(lines.join('\n'))
    lines=[]
    tables.push(all(el,'tr').filter(tr=>tr.closest('tbl')===el).map(tr=>
      all(tr,'tc').filter(td=>td.closest('tr')===tr).map(td=>all(td,'p').map(paragraph).join('\n').trim())))
  }
  paragraphs.push(lines.join('\n'))
  return {paragraphs,tables,images:!!(all(doc,'drawing').length || all(doc,'pict').length)}
}

// Only DOCX needs the platform XML parser. All other formats stay in Rust.
export async function pickSource(paste?:string) {
  type Packet=ArrayBuffer|number[]
  function ready(bytes:Packet) {
    const data=Array.isArray(bytes) ? Uint8Array.from(bytes) : bytes
    const [name,source,revision,page]=JSON.parse(new TextDecoder().decode(data)) as [string,Source,number,Page]
    return {name,source,initial:review([revision,page])}
  }
  const result=await invoke<Packet | null>('open_source',{paste})
  if (!result) return
  const buffer=result instanceof ArrayBuffer ? result : Uint8Array.from(result).buffer
  const view=new DataView(buffer)
  if (view.getUint8(0)!==0) return ready(buffer)
  let pos=1
  function field() {
    const size=view.getUint32(pos,true)
    pos+=4
    const data=new Uint8Array(buffer,pos,size)
    pos+=size
    return data
  }
  const name=decode(field())
  const document=field(), numbering=field()
  const files:Record<string,Uint8Array>={'word/document.xml':document}
  if (numbering.length) files['word/numbering.xml']=numbering
  const doc=ready(await invoke<Packet>('open_source',{word:word(files)}))
  return {...doc,name}
}
