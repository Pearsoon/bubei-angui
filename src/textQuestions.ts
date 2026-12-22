import { labels, maxQuestions } from './question'
import { check, markers, norm, type Draft, type Entry } from './recognition'

const number = /^(?:第\s*(\d{1,5})\s*题[.．、:：]?|[（(](\d{1,5})[）)]|(\d{1,5})\s*(?:[、:：)）]|[.．](?!\d)))\s*/
const typePrefix = /^[【\[(（]?(单项选择题?|多项选择题?|单选题?|多选题?|判断题?|是非题)[】\])）:：]\s*/
const heading = /^(?:[一二三四五六七八九十\d]+[、.．]\s*)?[【\[]?(单项选择题|多项选择题|单选题|多选题|判断题|是非题)[】\]]?\s*(?:[（(].*[）)]|[：:]?|共.*)$/
const answerLabel = /(?:[【\[]\s*(?:正确|参考|标准|试题)?答案\s*[】\]]\s*[:：]?|(?:正确|参考|标准|试题)?答案(?:[为是]\s*[:：]|[为是](?=\s*[A-HＡ-Ｈ对错√×])|\s*[:：])|(?:^|\n)(?:答\s*[:：]|(?:正确|参考|标准|试题)?答案(?=\s|$)))\s*/
const noteLabel = /(?:[【\[]\s*(?:答案解析|试题解析|解析|解答|解释|分析)\s*[】\]]\s*[:：]?|(?:答案解析|试题解析|解析|解答|解释|分析)\s*[:：]|(?:^|\n)(?:答案解析|试题解析|解析)(?=\s|$))\s*/
const inline = /[（(]\s*((?:[A-HＡ-Ｈａ-ｈ][\s、,，]*){1,8}|对|错|正确|错误|√|×|✓|✗)\s*[)）]/i
// Normalize the number only; the original units, symbols and punctuation belong to the stem.
const numbering = (line:string) => line.slice(0,40).replace(/[０-９]/g,c=>c.normalize('NFKC')).match(number)
const questionId = (match:RegExpMatchArray) => String(Number(match[1] || match[2] || match[3]))

export function splitChoices(text:string) {
  const found = markers(text)
  if (!found.length) return {choices:[] as string[],stem:text,problem:''}
  const problem = found.length>labels.length ? '最多支持 8 个选项' :
    found.some((o,i)=>o.letter!==labels[i]) ? '选项标号不连续，请核对' :
    found.some(o=>!o.text) ? '选项内容为空，请核对' : ''
  return {stem:text.slice(0,found[0].start).trim(),choices:found.map(o=>o.text),problem}
}

export function parseBlock(body:string, source:string, kind='', key='', choices?:string[]): Draft {
  let text = body.trim()
  const prefix = text.match(typePrefix)
  if (prefix) { kind=prefix[1]; text=text.slice(prefix[0].length) }
  const note = noteLabel.exec(text)
  const main = note ? text.slice(0,note.index) : text
  let explanation = note ? text.slice(note.index+note[0].length).trim() : ''
  const label = answerLabel.exec(main)
  let answer = label ? main.slice(label.index+label[0].length).trim() : ''
  text = label ? main.slice(0,label.index) : main
  // Only a separate answer line can terminate an explanation.
  let noteAnswer=''
  if (note) {
    const pos=explanation.search(/\n(?=[【\[]?(?:(?:正确|参考|标准|试题)?答案|答[:：]))/)
    const last=pos<0 ? '' : explanation.slice(pos+1)
    const end=answerLabel.exec(last)
    if (end && end.index===0) {
      noteAnswer=last.slice(end[0].length).trim()
      answer ||= noteAnswer
      explanation=explanation.slice(0,pos).trim()
    }
  }
  // A parenthesized answer in the stem is not an option marker.
  const blank=text.match(inline)
  let inlineAnswer=''
  const beforeOptions=blank && !markers(text.slice(0,blank.index)).length
  if (blank && beforeOptions) {
    const rest=text.slice(blank.index!+blank[0].length).trimStart()
    const letter=norm(blank[1])
    const optionA=letter==='A' && /[(（]\s*[BＢ]\s*[)）]/i.test(rest)
    const unit=/^[A-H]$/.test(letter) && (/(?:安培|电流单位|单位|电容|法拉|亨利|库仑|安时|伏特)\s*$/.test(text.slice(0,blank.index)) ||
      !choices && !markers(rest).length && (answer || key) && norm(answer || key)!==letter)
    if (!optionA && !unit) {
      inlineAnswer=blank[1]
      answer ||= blank[1]
      text=text.replace(inline,'（　）')
    }
  }
  const parts = choices ? {stem:text,choices,problem:''} : splitChoices(text)
  const stem = parts.stem.trim()
  const draft:Draft={source,kind,stem,choices:parts.choices,answer:answer || key,explanation,problem:parts.problem}
  for (const other of [inlineAnswer,noteAnswer,key]) {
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
    if (head && !/^[0-9０-９]/.test(head)) break
    const tail = [head,...lines.slice(i+1)].join(' ').normalize('NFKC').trim()
    if (!/^\d/.test(tail)) break
    // A single compact value such as "10A" may be the literal text of an option.
    if (/^\d+\s*[A-H]+[。.]?$/i.test(tail) && !/汇总|表/.test(label[0])) break
    const rest = tail.replace(/(\d{1,5})\s*[.、:)]?\s*([A-H](?:\s*[,、;|+\/]?\s*[A-H])*|正确|错误|对|错|√|×|✓|✗)/gi,(_,n,k)=>{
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
  const numbered = lines.some(line=>numbering(line) && !heading.test(line))
  const entries:Entry[]=[]
  const occurrences = new Map<string,number>()
  if (keys.size) for (const line of lines) {
    const n=numbering(line)
    if (!n || heading.test(line)) continue
    const id=questionId(n)
    occurrences.set(id,(occurrences.get(id) || 0)+1)
  }
  let kind='', block:string[]=[], id='', start=0, blank=false
  let answered=false, hasInline=false, hasNote=false, awaitingValue=false
  function startsQuestion(line:string,next?:string) {
    if (typePrefix.test(line)) return !id || answered || hasInline
    if (awaitingValue || answerLabel.exec(line)?.index===0 || noteLabel.exec(line)?.index===0) return false
    if (id) {
      if (!answered || !blank || !/[？?]/.test(line)) return false
      const first = markers(line)[0]
      return first ? first.start > 0 && first.letter === 'A' : !!next && markers(next)[0]?.letter === 'A'
    }
    if (answered) {
      if (blank || !hasNote || /[？?]/.test(line)) return true
      const first=markers(line)[0]
      return first ? first.start>0 : !!next && markers(next)[0]?.letter==='A'
    }
    if (!hasInline || markers(line).length) return false
    return blank || inline.test(line)
  }
  function flush() {
    if (!block.length) return
    // Ignore preambles in numbered documents, but keep any unnumbered questions.
    if (numbered && !id && !answered && !hasInline && !typePrefix.test(block[0]) && !markers(block.join('\n')).length) {
      block=[]
      hasNote=awaitingValue=false
      return
    }
    const ambiguous=keys.has(id) && (!keys.get(id) || occurrences.get(id)!==1)
    const d=parseBlock(block.join('\n'),origin+'第 '+start+' 行',kind,ambiguous ? '' : keys.get(id))
    if (ambiguous) d.problem='题号重复，无法唯一匹配文末答案'
    entries.push(check(d))
    if (entries.length>maxQuestions) throw Error('超过 10,000 题，请拆分后导入')
    block=[]; answered=hasInline=hasNote=awaitingValue=false; id=''
  }
  for (const [i,line] of lines.entries()) {
    if (!line) { blank=true; continue }
    const section = line.match(heading)
    if (section) { flush(); kind=section[1]; continue }
    const num=numbering(line)
    if (num) {
      flush()
      id=questionId(num)
      start=i+1
    } else if (block.length && startsQuestion(line,lines[i+1])) flush()
    const value=num ? line.slice(num[0].length) : line
    if (!block.length && !id) start=i+1
    block.push(value)
    const label=answerLabel.exec(value)
    awaitingValue=!!label && label.index+label[0].length===value.length
    answered ||= !!label
    hasInline ||= inline.test(value)
    hasNote ||= noteLabel.test(value)
    blank=false
  }
  flush()
  for (const [n,k] of keys) if (!occurrences.has(n)) {
    if (entries.length>=maxQuestions) throw Error('超过 10,000 题，请拆分后导入')
    entries.push(check({...parseBlock('','文末第 '+n+' 题','',k),problem:'文末答案缺少匹配的题号'}))
  }
  return entries
}
