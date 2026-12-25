use super::{block::parse, column, markers::{prefix, split}, Draft, Entry, Limit, LETTERS, MAX, TOO_MANY};

pub fn recognize_table(name: &str, rows: &[Vec<String>], header: i32, columns: &[String]) -> Limit<Vec<Entry>> {
    if !(-1..=49).contains(&header) { return Err("请检查起始行"); }
    // At most 13 active fields, even in a wide sparse sheet.
    let mut active = Vec::new();
    for (i, field) in columns.iter().enumerate() {
        let field = field.as_str();
        if field.is_empty() { continue; }
        if !(matches!(field, "题干" | "题型" | "答案" | "选项" | "解析") || LETTERS.contains(&field))
            || active.iter().any(|&(_, name)| name == field) {
            return Err("请检查题干、选项与答案列");
        }
        active.push((i, field));
    }
    let index = |name| active.iter().find(|(_, field)| *field == name).map_or(usize::MAX, |p| p.0);
    let (stem,kind,answer,note,combined) = (index("题干"),index("题型"),index("答案"),index("解析"),index("选项"));
    let options: Vec<_> = LETTERS.iter().enumerate().filter_map(|(n,&letter)| {
        let i = index(letter);
        (i != usize::MAX).then_some((n,i))
    }).collect();
    if stem == usize::MAX || options.len() == 1 || !options.is_empty() && combined != usize::MAX
        || options.iter().enumerate().any(|(j,p)| p.0 != j) {
        return Err("请检查题干、选项与答案列");
    }
    let mut out = Vec::new();
    for (i,row) in super::data_rows(rows, header) {
        let cell = |n: usize| row.get(n).map_or("", String::as_str);
        if !active.iter().any(|&(i, _)| !cell(i).is_empty()) { continue; }
        if cell(answer).len() >= 3 && column(cell(answer)) == "答案" && column(cell(stem)) == "题干"
            && active.iter().all(|&(j, field)| column(cell(j)) == field)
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
            explanation: cell(note).into(), choices, image: None,
        }, problem));
    }
    if out.is_empty() { return Err("没有找到题目，请检查起始行和所选列"); }
    Ok(out)
}
