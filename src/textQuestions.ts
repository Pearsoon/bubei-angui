import { check, labels, markers, norm, type Draft, type Entry } from './recognition'

const number = /^(?:第\s*(\d{1,5})\s*题[.．、:：]?|[（(](\d{1,5})[）)]|(\d{1,5})\s*(?:[、:：)）]|[.．](?!\d)))\s*/
const typePrefix = /^[【\[(（]?(单项选择题?|多项选择题?|单选题?|多选题?|判断题?|是非题)[】\])）:：]\s*/
const heading = /^(?:[一二三四五六七八九十\d]+[、.．]\s*)?[【\[]?(单项选择题|多项选择题|单选题|多选题|判断题|是非题)[】\]]?\s*(?:[（(].*[）)]|[：:]?|共.*)$/
const answerLabel = /(?:[【\[]\s*(?:(?:正确|参考|标准)答案|答案)\s*[】\]]\s*[:：]?|(?:正确答案|参考答案|标准答案|答案|答)\s*[:：]|(?:^|\n)(?:正确答案|参考答案|答案)\s+(?=\S))\s*/i
const noteLabel = /(?:[【\[]\s*(?:答案解析|试题解析|解析|解答|解释|分析)\s*[】\]]\s*[:：]?|(?:答案解析|试题解析|解析|解答|解释|分析)\s*[:：])\s*/
const inline = /[（(]\s*((?:[A-HＡ-Ｈ][\s、,，]*){1,8}|对|错|正确|错误|√|×|✓|✗)\s*[)）]/i
const questionId = (match:RegExpMatchArray) => String(Number(match[1] || match[2] || match[3]))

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
  let inlineAnswer=''
  const beforeOptions=blank && !markers(text.slice(0,blank.index)).length
  if (blank && beforeOptions) {
    const rest=text.slice(blank.index!+blank[0].length).trimStart()
    const letter=norm(blank[1])
    const optionA=letter==='A' && /[(（]\s*[BＢ]\s*[)）]/i.test(rest)
    const unit=/^[A-H]$/.test(letter) && (answer || key) && !markers(rest).length && norm(answer || key)!==letter
    if (!optionA && !unit) {
      inlineAnswer=blank[1]
      answer ||= blank[1]
      text=text.replace(inline,'（　）')
    }
  }
  const parts = splitChoices(text)
  const stem = parts.stem.trim()
  const draft:Draft={source,group:'',kind,stem,choices:parts.choices,answer:answer || key,explanation,problem:parts.problem}
  for (const other of [inlineAnswer,key]) {
    if (!other || norm(other)===norm(draft.answer)) continue
    const a=check(draft).question
    const b=check({...draft,answer:other}).question
    if (!a || !b || a.kind!==b.kind || a.answer!==b.answer) {
      draft.problem='答案不一致：'+draft.answer+' 与 '+other+'，请核对'
      break
    }
  }
  return draft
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
      const id=String(Number(n))
      keys.set(id,keys.has(id) ? '' : k)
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
  const occurrences = new Map<string,number>()
  if (keys.size) for (const line of lines) {
    const n=line.match(number)
    if (!n || heading.test(line)) continue
    const id=questionId(n)
    occurrences.set(id,(occurrences.get(id) || 0)+1)
  }
  let kind='', block:string[]=[], id='', start=0, blank=false
  let answered=false, hasInline=false, hasNote=false
  function startsQuestion(line:string) {
    if (typePrefix.test(line)) return !id || answered || hasInline
    if (id || noteLabel.test(line) || answerLabel.test(line)) return false
    if (answered) return blank || !hasNote
    return blank && hasInline && !markers(line).length
  }
  function flush() {
    if (!block.length) return
    // Ignore preambles in numbered documents, but keep any unnumbered questions.
    if (numbered && !id && !answered && !hasInline && !typePrefix.test(block[0]) && !markers(block.join('\n')).length) {
      block=[]
      hasNote=false
      return
    }
    const ambiguous=keys.has(id) && (!keys.get(id) || occurrences.get(id)!==1)
    const d=parseBlock(block.join('\n'),origin+'第 '+start+' 行',kind,ambiguous ? '' : keys.get(id))
    if (ambiguous) d.problem='题号重复，无法唯一匹配文末答案'
    entries.push(check(d))
    if (entries.length>10000) throw Error('超过 10,000 题，请拆分后导入')
    block=[]; answered=hasInline=hasNote=false; id=''
  }
  for (const [i,line] of lines.entries()) {
    if (!line) { blank=true; continue }
    const section = line.match(heading)
    if (section) { flush(); kind=section[1]; continue }
    const num=line.match(number)
    if (num) {
      flush()
      id=questionId(num)
      start=i+1
    } else if (block.length && startsQuestion(line)) flush()
    const value=num ? line.slice(num[0].length) : line
    if (!block.length && !id) start=i+1
    block.push(value)
    answered ||= answerLabel.test(value)
    hasInline ||= inline.test(value)
    hasNote ||= noteLabel.test(value)
    blank=false
  }
  flush()
  for (const [n,k] of keys) if (!occurrences.has(n)) {
    entries.push(check({...parseBlock('','文末第 '+n+' 题','',k),problem:'文末答案缺少匹配的题号'}))
  }
  return entries
}
