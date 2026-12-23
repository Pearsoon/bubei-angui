use super::width;

pub(super) struct Marker<'a> {
    pub start: usize,
    pub index: usize,
    pub text: &'a str,
}

fn letter(c: char) -> Option<usize> {
    let c = width(c).to_ascii_uppercase();
    ('A'..='I').contains(&c).then(|| (c as u8 - b'A') as usize)
}

pub(super) fn prefix(s: &str) -> Option<(usize, &str)> {
    let mut chars = s.chars();
    let first = chars.next()?;
    let paren = width(first) == '(';
    let index = letter(if paren { chars.next()? } else { first })?;
    let delimiter = width(chars.next()?);
    if delimiter != ')' && (paren || !".、:".contains(delimiter)) { return None; }
    Some((index, chars.as_str().trim_start()))
}

fn separated(s: &str) -> bool {
    s.match_indices([',','，',';','；','|']).any(|(i,c)| {
        let rest = s[i+c.len()..].trim_start();
        let mut chars = rest.chars().map(width);
        matches!(chars.next(), Some('B'..='H')) && matches!(chars.next(), Some('.'|'、'|':'))
    })
}

pub(super) fn markers(s: &str) -> Vec<Marker<'_>> {
    let mut offsets = Vec::new();
    let delimited = separated(s);
    let mut end = 0;
    for (i,c) in s.char_indices() {
        if i < end || (width(c) != '(' && letter(c).is_none()) { continue; }
        let Some((index, rest)) = prefix(&s[i..]) else { continue };
        let mut start = i;
        if let Some(prev) = s[..i].chars().next_back() {
            if !prev.is_whitespace() && !",，;；|？?。:：）)".contains(prev)
                && (delimited || offsets.is_empty() || index != offsets.len() || prev.is_ascii_alphabetic()) {
                continue;
            }
            if width(c) != '(' {
                let before = s[..i].trim_end_matches([' ', '\t','　']);
                if let Some(sep) = before.chars().next_back().filter(|&c| ",，;；|".contains(c)) {
                    start = before.len() - sep.len_utf8();
                }
            }
        }
        end = s.len() - rest.len();
        offsets.push((start, end, index));
    }
    if offsets.is_empty() {
        let mut start = 0;
        for line in s.split('\n') {
            if let Some(c) = line.chars().next() {
                let rest = &line[c.len_utf8()..];
                if let Some(i) = letter(c).filter(|&i| i < 8) {
                    if rest.starts_with([' ','\t','　']) && !rest.trim().is_empty() {
                        if i != offsets.len() { return Vec::new(); }
                        offsets.push((start, start + line.len() - rest.trim_start().len(), i));
                    }
                }
            }
            start += line.len() + 1;
        }
        if offsets.len() < 2 { return Vec::new(); }
    }
    offsets.iter().enumerate().map(|(i,&(start,from,index))| {
        let to = offsets.get(i+1).map_or(s.len(), |p| p.0);
        let text = s[from..to.max(from)].trim().trim_end_matches('|').trim_end();
        Marker { start, index, text }
    }).collect()
}

pub(super) fn split(text: &str) -> (&str, Vec<String>, &'static str) {
    let parts = markers(text);
    let Some(first) = parts.first() else { return (text, Vec::new(), "") };
    let issue = if parts.len() > 8 { "最多支持 8 个选项" }
        else if parts.iter().enumerate().any(|(i,p)| i != p.index) { "选项标号不连续，请核对" }
        else if parts.iter().any(|p| p.text.is_empty()) { "选项内容为空，请核对" }
        else { "" };
    (&text[..first.start], parts.into_iter().map(|p| p.text.to_owned()).collect(), issue)
}
