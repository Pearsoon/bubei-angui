import { CFB, read, utils } from '@e965/xlsx'
import type { Table } from './tables'

export function sheets(bytes:Uint8Array):Table[] {
  const book=read(bytes,{type:'array',dense:true,cellHTML:false,cellFormula:false,nodim:true})
  const result:Table[]=[]
  let budget=2000000
  for (const name of book.SheetNames) {
    const ws=book.Sheets[name]
    if (!ws?.['!ref']) continue
    const range=utils.decode_range(ws['!ref'])
    budget-=(range.e.r+1)*(range.e.c+1)
    if (budget<0 || range.e.c>=256) throw Error('表格范围过大，请去掉空白行列或拆分工作表')
    const values=utils.sheet_to_json<string[]>(ws,{header:1,raw:false,range:0,defval:'',blankrows:true})
    for (const row of values) {
      for (let col=0; col<row.length; col++) row[col]=String(row[col]??'').trim()
    }
    result.push({name,rows:values})
  }
  return result
}

// Word 97–2003 main text only. Read the piece table, not a scan of deleted/unused bytes.
export function legacyText(bytes:Uint8Array) {
  const container=CFB.read(bytes,{type:'array'})
  const stream=(name:string)=>{
    const data=CFB.find(container,name)?.content
    if (!data) throw Error('文档缺少正文')
    return new Uint8Array(data)
  }
  const word=stream('WordDocument')
  const view=new DataView(word.buffer)
  const flags=view.getUint16(10,true)
  if (view.getUint16(0,true)!==0xa5ec || flags & 0x0100 || view.getUint16(2,true)<0xc1)
    throw Error('加密或旧格式文档')
  const table=stream(flags & 0x200 ? '1Table':'0Table')
  const data=new DataView(table.buffer)
  const total=view.getUint32(76,true)
  let offset=view.getUint32(418,true)
  const end=offset+view.getUint32(422,true)
  if (end>table.length || total>8000000) throw Error('文档过大或损坏')
  while (offset<end && table[offset]===1) offset+=3+data.getUint16(offset+1,true)
  if (table[offset]!==2) throw Error('文档结构异常')
  const n=(data.getUint32(offset+1,true)-4)/12
  const pos=offset+5
  if (n<1 || !Number.isInteger(n) || pos+n*12+4>end) throw Error('缺少正文索引')
  let text=''
  for(let i=0;i<n && text.length<total;i++){
    const start=data.getUint32(pos+i*4,true)
    const until=Math.min(total,data.getUint32(pos+i*4+4,true))
    const encoded=data.getUint32(pos+(n+1)*4+i*8+2,true)
    const compressed=Boolean(encoded & 0x40000000)
    const from=(encoded & 0x3fffffff)/(compressed?2:1)
    const to=from+(until-start)*(compressed?1:2)
    if (start!==text.length || until<=start || to>word.length) throw Error('正文片段无效')
    text+=new TextDecoder(compressed?'windows-1252':'utf-16le',{ignoreBOM:true}).decode(word.subarray(from,to))
  }
  if (text.length!==total) throw Error('正文不完整')
  return text.replace(/\x13[^\x13\x14\x15]*\x14/g,'').replace(/[\x13-\x15]/g,'').replace(/[\x07\x0b\x0c]/g,'\n')
}
