import Papa from 'papaparse'
import { unzipSync } from 'fflate'
import { detect, type Table } from './tables'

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
const value=(node:Element,name:string)=>all(node,name)[0]?.getAttribute('w:val') || ''

function word(files:Record<string,Uint8Array>):Source {
  if (!files['word/document.xml']) throw Error('缺少 Word 正文，请另存为 .docx')
  const doc=xml(files['word/document.xml'])
  const body=all(doc,'body')[0]
  if(!body) throw Error('Word 正文为空')
  const formats=new Map<string,string>()
  if (files['word/numbering.xml']) {
    const nums=xml(files['word/numbering.xml'])
    const definitions=new Map(all(nums,'abstractNum').map(n=>[n.getAttribute('w:abstractNumId'),all(n,'lvl')]))
    for (const num of all(nums,'num')) {
      for (const lvl of definitions.get(value(num,'abstractNumId')) || []) {
        formats.set(num.getAttribute('w:numId')+':'+lvl.getAttribute('w:ilvl'),value(lvl,'numFmt'))
      }
    }
  }
  let serial=0, letter=0
  const paragraph=(p:Element)=>{
    let s=''
    for (const el of all(p,'*')) {
      if (el.localName==='t') s+=el.textContent
      if (el.localName==='tab') s+='\t'
      if (el.localName==='br' || el.localName==='cr') s+='\n'
    }
    const key=value(p,'numId')+':'+(value(p,'ilvl') || '0')
    const format=formats.get(key)
    if (format==='decimal') { letter=0; return ++serial+'. '+s }
    if (format==='upperLetter' || format==='lowerLetter') return String.fromCharCode(65+letter++)+'. '+s
    letter=0
    return s.trim()
  }
  const tables:Table[]=[], lines:string[]=[]
  for (const el of Array.from(body.children)) {
    if (el.localName==='p') lines.push(paragraph(el))
    if (el.localName!=='tbl') continue
    const rows=all(el,'tr').map(tr=>all(tr,'tc').map(td=>all(td,'p').map(paragraph).join('\n').trim()))
    const table={name:'表格 '+(tables.length+1),rows}
    if (detect(table).score>=5) tables.push(table)
    else lines.push(...rows.map(row=>row.join(' ')))
  }
  return {text:lines.join('\n').trim(),tables,notice:all(doc,'drawing').length || all(doc,'pict').length
    ? '文档含图片，本次只读取文字，请核对图示题。' : ''}
}

export function pasted(text:string):Source {
  if (text.length>8000000) throw Error('内容过长，请拆分后识别')
  if (text.includes('\t')) {
    const rows=Papa.parse<string[]>(text,{delimiter:'\t'}).data.map(row=>row.map(x=>x.trim()))
    const table={name:'表格',rows}
    if (detect(table).score>=5) return {tables:[table],text:''}
  }
  return {tables:[],text}
}

export async function readSource(file:File):Promise<Source> {
  if (file.size>10*1024*1024) throw Error('文件超过 10 MB，请拆分后导入')
  if (!file.size) throw Error('文件为空')
  const bytes=new Uint8Array(await file.arrayBuffer())
  const ext=file.name.split('.').pop()?.toLowerCase()
  if (ext==='txt') return pasted(decode(bytes))
  if (ext==='csv') {
    const parsed=Papa.parse<string[]>(decode(bytes),{delimitersToGuess:[',','\t',';']})
    if (parsed.errors.length) throw Error('CSV 分列失败，请检查分隔符和成对的双引号')
    return {tables:[{name:'CSV',rows:parsed.data.map(row=>row.map(s=>s.trim()))}],text:''}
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
  if (ext==='doc' || ext==='docx') {
    try { return {text:(await import('./office')).legacyText(bytes),tables:[]} }
    catch { throw Error('无法读取该 Word 文件，请另存为 .docx 或复制正文粘贴识别') }
  }
  if (ext==='xls' || ext==='xlsx') {
    try { return {tables:(await import('./office')).sheets(bytes),text:''} }
    catch { throw Error('无法读取表格，请检查文件范围、格式或加密状态，也可以复制粘贴表格') }
  }
  throw Error('请选择 Excel、Word、CSV 或 TXT 文件')
}
