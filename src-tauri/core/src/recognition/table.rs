use super::{block::parse, column, markers::{prefix, split}, Draft, Entry, Limit, LETTERS, MAX, TOO_MANY};

pub fn recognize_table(name: &str, rows: &[Vec<String>], header: i32, columns: &[String]) -> Limit<Vec<Entry>> {
    if !(-1..=49).contains(&header) { return Err("请检查起始行"); }
    let index = |name| columns.iter().position(|c| c == name).unwrap_or(usize::MAX);
    let (stem,kind,answer,note,combined) = (index("题干"),index("题型"),index("答案"),index("解析"),index("选项"));
    let options: Vec<_> = LETTERS.iter().enumerate().filter_map(|(n,&letter)| {
        let i = index(letter);
        (i != usize::MAX).then_some((n,i))
    }).collect();
    if stem == usize::MAX || options.len() == 1 || !options.is_empty() && combined != usize::MAX
        || options.iter().enumerate().any(|(j,p)| p.0 != j)
        || columns.iter().enumerate().any(|(j,c)| !c.is_empty() && columns[..j].contains(c)) {
        return Err("请检查题干、选项与答案列");
    }
    let mut out = Vec::new();
    for (i,row) in rows.iter().enumerate().skip((header+1) as usize) {
        if !row.iter().zip(columns).any(|(v,c)| !v.is_empty() && !c.is_empty()) { continue; }
        let cell = |n: usize| row.get(n).map_or("", String::as_str);
        if rows.get(header as usize) == Some(row) { continue; }
        if cell(answer).len() >= 3 && column(cell(answer)) == "答案" && column(cell(stem)) == "题干"
            && columns.iter().enumerate().all(|(j, field)| field.is_empty() || column(cell(j)) == field.as_str())
        { continue; }
        if out.len() >= MAX { return Err(TOO_MANY); }
        let mut problem = "";
        let mut choices = Vec::with_capacity(options.len());
        let all = cell(combined);
        if !all.is_empty() {
            let (before,parts,issue) = split(all);
            problem = issue;
            choices = parts;
            if choices.is_empty() {
                choices = all.split(['\n','|',';','；']).map(|s| s.trim().to_owned()).collect();
            } else if !before.trim().is_empty() { problem = "选项前有未识别的文字"; }
        } else {
            for &(letter,col) in &options {
                let mut value = cell(col);
                if let Some((n,rest)) = prefix(value) {
                    if n == letter { value = rest; }
                    else if n < 8 { problem = "选项标号与所在列不符，请核对"; }
                }
                choices.push(value.into());
            }
        }
        if choices.iter().all(String::is_empty) { choices.clear(); }
        out.push(parse(Draft {
            source: format!("{name} · 第 {} 行", i+1),
            stem: cell(stem).into(), kind: cell(kind).into(), answer: cell(answer).into(),
            explanation: cell(note).into(), choices,
        }, problem));
    }
    if out.is_empty() { return Err("没有找到题目，请检查起始行和所选列"); }
    Ok(out)
}
