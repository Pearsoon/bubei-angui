import { labels, type Kind } from './question'
export interface Question {
  kind: Kind
  stem: string
  choices: string[]
  answer: number
  explanation: string
}
export interface Draft {
  source: string
  kind: string
  stem: string
  choices: string[]
  answer: string
  explanation: string
  problem?: string
}
export interface Entry {
  draft: Draft
  question?: Question
  issue?: string
  warning?: string
}

export const norm = (s:string) => s.normalize('NFKC').trim().toUpperCase().replace(/\s/g,'')
const answerToken = (s:string) => norm(s).replace(/[。.]$/,'').replace(/^[【(\[]|[】)\]]$/g,'')
const yes = (s:string) => /^(对|正确|是|TRUE|T|√|✔|✓)$/.test(answerToken(s))
const no = (s:string) => /^(错|错误|否|FALSE|F|×|✗|✘|X)$/.test(answerToken(s))
const equivalent = (s:string) => s.normalize('NFKC').replace(/\s+/g,'')
export const kindOf = (s:string) => {
  const type = norm(s).replace(/[【】\[\]()]/g,'').replace(/题$/,'')
  if (/^(单选|单项选择|单项|单一选择|单选择)$/.test(type)) return '单选题'
  if (/^(多选|多项选择|多项|多选择)$/.test(type)) return '多选题'
  if (/^(判断|是非|正误|判断正误)$/.test(type)) return '判断题'
  return type === '选择' ? '' : s
}

// Split only on option markers: commas, decimals and punctuation inside choices matter.
export function markers(text:string) {
  const token=/(?:[（(]([A-IＡ-Ｉa-iａ-ｉ])[)）]|([A-IＡ-Ｉa-iａ-ｉ])[.．、:：)）])\s*/g
  // A consistent delimiter in platform exports takes precedence over adjacent free text.
  const delimited=/[,，;；|]\s*[B-HＢ-Ｈ][.．、:：]/.test(text)
  const matches:RegExpMatchArray[]=[]
  for (const m of text.matchAll(token)) {
    const at=m.index!, prev=text[at-1]
    if (at && !/[\s,，;；|？?。:：）)]/.test(prev)) {
      // Adjacent options, such as A.甲B.乙, have no whitespace to split on.
      if (delimited || !matches.length || norm(m[1]||m[2])!==labels[matches.length] || /[A-Za-z]/.test(prev)) continue
    }
    if (at && !m[1]) {
      let boundary = at
      while (boundary && /[ \t　]/.test(text[boundary - 1])) boundary--
      if (boundary && /[,，;；|]/.test(text[boundary - 1])) {
        m.index = boundary - 1
        m[0] = text.slice(m.index, at) + m[0]
      }
    }
    matches.push(m)
  }
  // A space alone is a weak signal. Require consecutive standalone lines from A onwards.
  if (!matches.length) {
    const spaced=[...text.matchAll(/^([A-HＡ-Ｈa-hａ-ｈ])[ \t　]+(?=\S)/gm)]
    if (spaced.length>=2 && spaced.every((m,i)=>norm(m[1])===labels[i])) matches.push(...spaced)
  }
  return matches.map((m,i)=>({
    letter:norm(m[1] || m[2]),
    text:text.slice(m.index!+m[0].length,matches[i+1]?.index ?? text.length).trim().replace(/\|$/,'').trimEnd(),
    start:m.index!,
  }))
}

function answerKey(d:Draft,kind:string,choices:string[]) {
  const original = d.answer.trim()
  if (!original) throw Error('缺少答案')
  const raw = answerToken(original)
  const boolean = kind==='判断题' || !kind && (!choices.length || choices.some(yes) && choices.some(no))
  if (boolean && (yes(raw) || no(raw))) {
    const i = choices.findIndex(yes(raw) ? yes : no)
    if (i<0) throw Error('判断答案与选项不符')
    return labels[i]
  }
  if (/^[A-H](?:[,、;|+\/]?[A-H])*$/.test(raw)) {
    const letters = raw.replace(/[,、;|+\/]/g,'')
    if (letters.length > 1 && kind !== '多选题') {
      const literal = equivalent(original)
      const matching = choices.filter(choice => equivalent(choice) === literal)
      if (matching.length) {
        const validMulti = !kind && new Set(letters).size === letters.length &&
          [...letters].every(letter => labels.indexOf(letter) < choices.length)
        if (matching.length > 1 || validMulti) throw Error('答案可能是选项文字或多个字母，请核对')
        return labels[choices.indexOf(matching[0])]
      }
    }
    return letters
  }
  const parts = markers(original)
  if (parts.length && parts[0].start===0) {
    for (const {letter,text} of parts) {
      const choice = choices[labels.indexOf(letter)]
      if (!choice || text && equivalent(text)!==equivalent(choice)) throw Error('答案字母与选项文字不一致')
    }
    return parts.map(p=>p.letter).join('')
  }
  const index = choices.findIndex(v=>equivalent(v)===equivalent(original))
  if (index>=0 && choices.filter(v=>equivalent(v)===equivalent(original)).length===1) return labels[index]
  throw Error('答案未能匹配选项，请核对')
}

export function check(d:Draft): Entry {
  try {
    if (d.problem) throw Error(d.problem)
    if (!d.stem.trim()) throw Error('缺少题干')
    const choices = d.choices.map(t=>t.trim())
    while (choices.length && !choices.at(-1)) choices.pop()
    let kind = kindOf(d.kind)
    if (!kind && (!choices.length && (yes(d.answer) || no(d.answer)) ||
        choices.length===2 && choices.some(yes) && choices.some(no))) kind='判断题'
    if (kind==='判断题' && !choices.length) choices.push('正确','错误')
    if (!d.answer.trim()) throw Error('缺少答案')
    if (choices.length<2 || choices.length>8 || choices.includes('')) throw Error('请连续填写 2 到 8 个选项')
    const key = answerKey(d,kind,choices)
    if (!kind) kind = key.length>1 ? '多选题' : '单选题'
    if (kind!=='判断题' && kind!=='单选题' && kind!=='多选题') throw Error('未识别的题型：'+kind)
    if (kind==='判断题' && choices.length!==2) throw Error('判断题应有两个选项')
    if ([...key].some(c=>!labels.includes(c) || labels.indexOf(c)>=choices.length)) throw Error('答案必须使用已有选项的字母')
    if (new Set(key).size!==key.length || (kind==='多选题' ? key.length<2 : key.length!==1))
      throw Error('答案数量与题型不符')
    const answer = kind==='多选题' ? [...key].reduce((n,c)=>n | (1<<labels.indexOf(c)),0) : labels.indexOf(key)
    return {
      draft:d, question:{kind,stem:d.stem.trim(),choices,answer,explanation:d.explanation.trim()},
      warning:new Set(choices.map(equivalent)).size<choices.length ? '选项文字重复，按原答案字母保留' : undefined,
    }
  } catch(e) { return {draft:d,issue:(e as Error).message} }
}
