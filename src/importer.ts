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
const first=(node:Document|Element,name:string)=>node.getElementsByTagNameNS('*',name)[0]
const value=(node:Element,name:string)=>attr(first(node,name),'val')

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
    if (!lists.size || !text) return text
    const id=value(p,'numId')
    if (!id) return text
    const level=Number(value(p,'ilvl'))
    const list=lists.get(id+':'+level)
    if (!list || !Number.isInteger(level) || level<0 || level>8) return text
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

function pictureReader(files:Map<string,Uint8Array>, images:string[]) {
  const rels=files.get('word/_rels/document.xml.rels')
  const targets=new Map<string,string>()
  if (rels) for (const rel of all(xml(rels),'Relationship')) {
    const path=rel.getAttribute('Target') || ''
    if (rel.getAttribute('TargetMode')!=='External' && rel.getAttribute('Type')?.endsWith('/image')) {
      targets.set(rel.getAttribute('Id') || '',path.startsWith('/') ? path.slice(1) : 'word/'+path)
    }
  }
  const markers=new Map<Uint8Array,string>()
  let total=0
  return (el:Element)=>{
    const ref=first(el,'blip') ?? first(el,'imagedata')
    const id=ref && Array.from(ref.attributes).find(a=>a.localName==='embed' || a.localName==='id')?.value
    const path=id && targets.get(id)
    const bytes=path?.startsWith('word/media/') && files.get(path)
    if (!bytes) return '【图片未读取】'
    const type=bytes[0]===255 && bytes[1]===216 && bytes[2]===255 ? 'jpeg' :
      bytes[0]===137 && bytes[1]===80 && bytes[2]===78 && bytes[3]===71 ? 'png' : ''
    if (!type) return '【图片未读取】'
    total+=bytes.length
    if (total>10*1024*1024) throw Error('题图超过 10 MB，请拆分文件')
    const cached=markers.get(bytes)
    if (cached) return cached
    let binary=''
    for (let i=0;i<bytes.length;i+=8192) binary+=String.fromCharCode(...bytes.subarray(i,i+8192))
    const index=images.push('data:image/'+type+';base64,'+btoa(binary))-1
    const marker='\x1a'+index+'\x1a'
    markers.set(bytes,marker)
    return marker
  }
}

function word(files:Map<string,Uint8Array>) {
  const document=files.get('word/document.xml')
  if (!document?.length) throw Error('缺少 Word 正文，请另存为 .docx')
  const doc=xml(document)
  const body=first(doc,'body')
  if(!body) throw Error('Word 正文为空')
  const prefix=listPrefix(files.get('word/numbering.xml'))
  const images:string[]=[]
  const picture=pictureReader(files,images)
  const paragraph=(p:Element)=>{
    let s=''
    for (const run of p.getElementsByTagNameNS('*','r')) {
      if (run.namespaceURI!==p.namespaceURI || run.closest('del, moveFrom') || run.closest('p')!==p) continue
      for (const el of run.children) {
        if (el.localName==='t') s+=el.textContent
        if (el.localName==='tab') s+='\t'
        if (el.localName==='br' || el.localName==='cr') s+='\n'
        if (el.localName==='drawing' || el.localName==='pict') s+=picture(el)
      }
    }
    return prefix(p,s.trim())
  }
  const paragraphs:string[]=[], tables:string[][][]=[]
  let lines:string[]=[]
  for (const el of body.querySelectorAll('p, tbl')) {
    if (el.namespaceURI!==body.namespaceURI || el.parentElement?.closest('tbl, p, del, moveFrom')) continue
    if (el.localName==='p') lines.push(paragraph(el))
    if (el.localName!=='tbl') continue
    paragraphs.push(lines.join('\n'))
    lines=[]
    tables.push(all(el,'tr').filter(tr=>tr.closest('tbl')===el).map(tr=>
      all(tr,'tc').filter(td=>td.closest('tr')===tr).map(td=>all(td,'p').map(paragraph).join('\n').trim())))
  }
  paragraphs.push(lines.join('\n'))
  return {paragraphs,tables,images}
}

// Only DOCX needs the platform XML parser. All other formats stay in Rust.
export async function pickSource(paste?:string) {
  type Packet=ArrayBuffer|number[]
  const bufferOf=(bytes:Packet)=>Array.isArray(bytes) ? Uint8Array.from(bytes).buffer : bytes
  function ready(data:ArrayBuffer) {
    const [name,source,revision,page]=JSON.parse(new TextDecoder().decode(data)) as [string,Source,number,Page]
    return {name,source,initial:review([revision,page])}
  }
  const result=await invoke<Packet | null>('open_source',{paste})
  if (!result) return
  const buffer=bufferOf(result)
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
  const files=new Map<string,Uint8Array>()
  while (pos<buffer.byteLength) files.set(decode(field()),field())
  const doc=word(files)
  // Decode sequentially so a broken picture can be flagged without dropping the question.
  for (const [i,url] of doc.images.entries()) {
    const img=new Image()
    img.src=url
    try { await img.decode() }
    catch { doc.images[i]='' }
  }
  return {...ready(bufferOf(await invoke<Packet>('open_source',{word:doc}))),name}
}
