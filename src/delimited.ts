// Preserve literal cells (including leading zeros, formulas and option punctuation).
// Infer the delimiter on the first row with separators, outside quoted cells.
function delimiter(text:string) {
  let quoted=false
  const counts=new Map<string,number>()
  for (const c of text) {
    if (c==='"') quoted=!quoted
    if (quoted) continue
    if (c===',' || c===';' || c==='\t') counts.set(c,(counts.get(c) || 0)+1)
    if ((c==='\n' || c==='\r') && counts.size) break
  }
  return [...counts].sort((a,b)=>b[1]-a[1])[0]?.[0]
}

export function delimited(text:string, sep=delimiter(text)) {
  if (!sep) throw Error('未找到分隔符，请使用逗号、分号或制表符')
  const rows:string[][]=[]
  let row:string[]=[], start=0, quoted=false, end=-1, cells=0
  const invalid=()=>Error('第 '+(rows.length+1)+' 行引号不匹配，请检查表格')
  for (let i=0;i<=text.length;i++) {
    const c=text[i]
    if (quoted) {
      if (c!=='"') continue
      if (text[i+1]==='"') { i++; continue }
      quoted=false
      end=i
    } else if (c==='"' && i===start) {
      quoted=true
    } else if (c===sep || c==='\n' || c==='\r' || i===text.length) {
      if (++cells>2000000 || row.length>=256) throw Error('表格范围过大，请拆分或删掉多余列')
      const value=end<0 ? text.slice(start,i) : text.slice(start+1,end).replace(/""/g,'"')
      row.push(value.trim())
      if (c!==sep) {
        rows.push(row)
        row=[]
        if (c==='\r' && text[i+1]==='\n') i++
      }
      start=i+1
      end=-1
    } else if (end>=0 && !/\s/.test(c)) throw invalid()
  }
  if (quoted) throw invalid()
  return rows
}
