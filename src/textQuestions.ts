import { check, labels, markers, norm, type Draft, type Entry } from './recognition'

const number = /^(?:第\s*(\d{1,5})\s*题[.．、:：]?|[（(](\d{1,5})[）)]|(\d{1,5})\s*(?:[、:：)）]|[.．](?!\d)))\s*/
const typePrefix = /^[【\[(（]?(单项选择题?|多项选择题?|单选题?|多选题?|判断题?|是非题)[】\])）:：]\s*/
const heading = /^(?:[一二三四五六七八九十\d]+[、.．]\s*)?[【\[]?(单项选择题|多项选择题|单选题|多选题|判断题|是非题)[】\]]?\s*(?:[（(].*|[：:]?|共.*)$/
const answerLabel = /(?:[【\[]\s*(?:(?:正确|参考|标准)答案|答案)\s*[】\]]\s*[:：]?|(?:正确答案|参考答案|标准答案|答案|答)\s*[:：]|(?:^|\n)(?:正确答案|参考答案|答案)\s+(?=\S))\s*/i
const noteLabel = /(?:[【\[]\s*(?:答案解析|试题解析|解析|解答|解释|分析)\s*[】\]]\s*[:：]?|(?:答案解析|试题解析|解析|解答|解释|分析)\s*[:：])\s*/
const inline = /[（(]\s*((?:[A-HＡ-Ｈ][\s、,，]*){1,8}|对|错|正确|错误|√|×|✓|✗)\s*[)）]/i

export function splitChoices(text:string) {
  const found = markers(text)
  if (!found.length) return {choices:[] as string[],stem:text,problem:''}
  const problem = found.some((o,i)=>o.letter!==labels[i]) ? '选项标号不连续，请核对' : ''
  return {stem:text.slice(0,found[0].start).trim(),choices:found.map(o=>o.text),problem}
}

export function parseBlock(body:string, source:string, kind='', key=''): Draft {
  let text = body.trim()
  const prefix = text.match(typePrefix)
  if (prefix) { kind=prefix[1]; text=text.slice(prefix[0].length) }
  const note = noteLabel.exec(text)
  const explanation = note ? text.slice(note.index+note[0].length).trim() : ''
  if (note) text=text.slice(0,note.index)
  const label = answerLabel.exec(text)
  let answer = label ? text.slice(label.index+label[0].length).trim() : ''
  if (label) text=text.slice(0,label.index)
  // A parenthesized answer in the stem is not an option marker.
  const blank=text.match(inline)
  const beforeOptions=blank && !markers(text.slice(0,blank.index)).length
  if (blank && beforeOptions && (!answer || norm(answer)===norm(blank[1])) && !/^[(（][A-H][)）]/i.test(text.trim())) {
    const rest=text.slice(blank.index!+blank[0].length).trimStart()
    if (!/^A$/i.test(norm(blank[1])) || !/[(（]B[)）]/.test(rest)) {
      answer ||= blank[1]
      text=text.replace(inline,'（　）')
    }
  }
  const parts = splitChoices(text)
  const stem = parts.stem.trim()
  let problem = parts.problem
  if (!answer) answer=key
  else if (key && norm(key)!==norm(answer)) problem='题内答案与文末答案不一致'
  return {source,group:'',kind,stem,choices:parts.choices,answer,explanation,problem}
}

// A trailing key is used only by explicit question number, never by array position.
function extractKey(lines:string[]) {
  const keys = new Map<string,string>()
  for (let i=lines.length-1;i>=0;i--) {
    const label = lines[i].match(/^(?:[【\[])?(?:参考答案|答案汇总|答案表|标准答案|答案)[】\]]?\s*[:：]?\s*/)
    if (!label) continue
    const head=lines[i].slice(label[0].length).trim()
    if (head && !/^\d/.test(head)) continue
    const tail = [head, ...lines.slice(i+1)].join(' ').trim()
    if (!/^\d/.test(tail)) continue
    const rest = tail.replace(/(\d{1,5})\s*[.．、:：)）]?\s*([A-H]+|正确|错误|对|错|√|×|✓|✗)/gi,(_,n,k)=>{
      keys.set(n,keys.has(n) ? '文末题号重复' : k)
      return ''
    })
    if (keys.size && !rest.replace(/[\s,，;；、。]/g,'')) lines.splice(i)
    else keys.clear()
    break
  }
  return keys
}

export function textEntries(content:string, origin=''): Entry[] {
  const lines = content.replace(/\r\n?/g,'\n').split('\n').map(l=>l.trim())
  const keys = extractKey(lines)
  const numbered = lines.some(line=>number.test(line) && !heading.test(line))
  const entries:Entry[]=[]
  const used = new Set<string>()
  let kind='', block:string[]=[], id='', start=0, answered=false, blank=false
  function flush() {
    if (!block.length) return
    const d=parseBlock(block.join('\n'),origin+'第 '+start+' 行',kind,keys.get(id))
    if (keys.has(id) && used.has(id)) d.problem='题号重复，无法唯一匹配文末答案'
    if (keys.has(id)) used.add(id)
    entries.push(check(d))
    if (entries.length>10000) throw Error('超过 10,000 题，请拆分后导入')
    block=[]; answered=false; id=''
  }
  for (const [i,line] of lines.entries()) {
    if (!line) { blank=true; continue }
    const section = line.match(heading)
    if (section) { flush(); kind=section[1]; continue }
    const num=line.match(number)
    if (num) {
      flush()
      id=num[1]||num[2]||num[3]
      start=i+1
    } else if (numbered && !block.length && !id) continue
    else if (!numbered && block.length && (typePrefix.test(line) ||
        answered && !noteLabel.test(line) && (blank || !block.some(l=>noteLabel.test(l))) ||
        blank && block.some(l=>inline.test(l)) && !markers(line).length && !noteLabel.test(line))) flush()
    const value=num ? line.slice(num[0].length) : line
    if (!block.length && !id) start=i+1
    block.push(value)
    if (answerLabel.test(value)) answered=true
    blank=false
  }
  flush()
  for (const [n,k] of keys) if (!used.has(n)) {
    entries.push(check({...parseBlock('','文末第 '+n+' 题','',k),problem:'文末答案缺少匹配的题号'}))
  }
  return entries
}
