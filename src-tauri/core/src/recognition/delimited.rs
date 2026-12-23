use super::Limit;

fn separator(s: &str) -> Option<char> {
    let mut quoted = false;
    let mut counts: Vec<(char,usize)> = Vec::new();
    for c in s.chars() {
        if c == '"' { quoted = !quoted; }
        if quoted { continue; }
        if matches!(c,','|';'|'\t') {
            if let Some(pair) = counts.iter_mut().find(|p| p.0 == c) { pair.1 += 1; }
            else { counts.push((c,1)); }
        }
        if matches!(c,'\r'|'\n') && !counts.is_empty() { break; }
    }
    counts.into_iter().rev().max_by_key(|p| p.1).map(|p| p.0)
}

pub(crate) fn csv(text: &str) -> Limit<Vec<Vec<String>>> {
    if text.get(..4).is_some_and(|v| v.eq_ignore_ascii_case("sep=")) {
        if let Some(sep @ (','|';'|'\t')) = text[4..].chars().next() {
            let rest = &text[5..];
            if let Some(body) = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix(['\r','\n'])) {
                return parse(body, sep);
            }
        }
    }
    parse(text, separator(text).ok_or("未找到分隔符，请使用逗号、分号或制表符")?)
}

pub(crate) fn parse(text: &str, sep: char) -> Limit<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut chars = text.char_indices().peekable();
    let mut start = 0;
    let mut cells = 0;
    let mut quoted = false;
    let mut end = None;
    let invalid = "引号不匹配，请检查表格";
    loop {
        let next = chars.next();
        if next.is_none() && !quoted && row.is_empty() && start == text.len() { break; }
        let (i,c) = next.unwrap_or((text.len(),'\n'));
        if quoted {
            if next.is_none() { return Err(invalid); }
            if c != '"' { continue; }
            if chars.next_if(|p| p.1 == '"').is_some() { continue; }
            quoted = false;
            end = Some(i);
        } else if c == '"' && i == start {
            quoted = true;
        } else if c == sep || matches!(c, '\n'|'\r') {
            cells += 1;
            if cells > 2_000_000 || row.len() >= 256 { return Err("表格范围过大，请拆分或删掉多余列"); }
            row.push(match end.take() {
                Some(stop) => text[start+1..stop].trim().replace("\"\"", "\""),
                None => text[start..i].trim().to_owned(),
            });
            if c != sep {
                rows.push(std::mem::take(&mut row));
                if c == '\r' { chars.next_if(|p| p.1 == '\n'); }
            }
            if next.is_none() { break; }
            start = chars.peek().map_or(text.len(),|p| p.0);
        } else if end.is_some() && !c.is_whitespace() { return Err(invalid); }
    }
    Ok(rows)
}

#[test]
fn quoted_fields_and_limits() {
    let terminated = csv("题干,答案\r\n甲,\r\n").unwrap();
    assert_eq!(terminated.len(), 2);
    assert_eq!(terminated[1], ["甲",""]);
    assert_eq!(csv("甲,").unwrap()[0], ["甲",""]);
    let rows = csv("sep=;\r\n题干;A;B;解析;答案\r\n\"他说\"\"甲,乙\"\"\";001;=2+1;;A").unwrap();
    assert_eq!(rows[1], ["他说\"甲,乙\"","001","=2+1","","A"]);
    assert_eq!(csv("题干,答案\n\"甲,\n乙\",B").unwrap()[1], ["甲,\n乙","B"]);
    assert!(csv("a,b\n\"甲,乙").is_err());
    assert!(csv("a,b\n\"甲\"乙,B").is_err());
    assert!(csv(&",".repeat(256)).is_err());
}
