use super::{answer::{check, kind_of}, markers::{markers, split}, norm, Draft, Entry};

const TYPES: [&str; 11] = ["单项选择题","多项选择题","单选题","多选题","判断题","是非题","单项选择","多项选择","单选","多选","判断"];

pub(super) fn typed(line: &str) -> Option<(&str, &str)> {
    let mut chars = line.chars();
    let close = match chars.next()? {
        '【' => '】', '[' => ']', '(' => ')', '（' => '）',
        _ => {
            let (name, rest) = line.split_once([':', '：'])?;
            return TYPES.contains(&name.trim()).then_some((name.trim(), rest.trim_start()));
        }
    };
    let (tag, rest) = chars.as_str().split_once(close)?;
    if tag.contains('\n') { return None; }
    let name = tag.trim().split(['·', '|', '，', ',', '、', '/', ' ']).next()?;
    TYPES.contains(&name).then_some((name, rest.trim_start()))
}

pub(super) fn heading(line: &str) -> Option<&'static str> {
    let start = line.trim_start_matches(|c: char| c.is_ascii_digit() || "一二三四五六七八九十".contains(c));
    let value = if start.len() < line.len() {
        start.strip_prefix(['、','.','．'])?.trim_start()
    } else { line };
    let value = value.strip_prefix(['【','[']).unwrap_or(value);
    TYPES[..6].iter().find_map(|&name| {
        let rest = value.strip_prefix(name)?.trim_start_matches(['】',']']).trim();
        (matches!(rest, "" | ":" | "：") || rest.starts_with('共') ||
            rest.starts_with(['（','(']) && rest.ends_with(['）',')'])).then_some(name)
    })
}

// Byte ranges always refer to the original string, never a normalized copy.
pub(super) fn label(s: &str, note: bool) -> Option<(usize, &str)> {
    find_label(s, note, false)
}

fn find_label(s: &str, note: bool, explicit: bool) -> Option<(usize, &str)> {
    let names: &[&str] = if note { &["答案解析","试题解析","解析","解答","解释","分析"] }
        else { &["正确答案","参考答案","标准答案","试题答案","答案","答"] };
    for (i, c) in s.char_indices() {
        if !"【[答正参标试解分".contains(c) { continue; }
        let wrapped = matches!(c,'【'|'[');
        let part = if wrapped { s[i+c.len_utf8()..].trim_start() } else { &s[i..] };
        let Some((name,rest)) = names.iter().find_map(|&n| part.strip_prefix(n).map(|r| (n,r))) else { continue };
        let line = i == 0 || s[..i].ends_with('\n');
        if name == "答" && (!line || wrapped) { continue; }
        let tail = rest.trim_start();
        if wrapped {
            if let Some(after) = tail.strip_prefix(['】',']']) {
                return Some((i, after.trim_start().trim_start_matches([':', '：']).trim_start()));
            }
        } else if let Some(after) = tail.strip_prefix([':', '：']) {
            return Some((i, after.trim_start()));
        } else if explicit {
            continue;
        } else if !note && rest.starts_with(['为','是']) {
            let after = rest[3..].trim_start();
            if let Some(value) = after.strip_prefix([':', '：']) {
                return Some((i, value.trim_start()));
            }
            if after.starts_with(|c: char| matches!(c,'A'..='H'|'Ａ'..='Ｈ'|'对'|'错'|'√'|'×')) {
                return Some((i, after));
            }
        } else if line && name != "答" && (!note || name.ends_with("解析"))
            && (rest.is_empty() || rest.len() != tail.len()) {
            return Some((i, tail));
        }
    }
    None
}

// A conclusion inside a note is not a second answer field.
pub(super) fn note_answer(line: &str, has_answer: bool) -> Option<&str> {
    let (0, answer) = find_label(line, false, has_answer)? else { return None };
    Some(answer)
}

pub(super) fn inline(s: &str) -> Option<(&str,&str,&str)> {
    for (pos, open) in s.match_indices(['（','(']) {
        let tail = &s[pos + open.len()..];
        let Some((end, close)) = tail.char_indices().take(64).find(|(_,c)| matches!(*c,')'|'）')) else { continue };
        let value = tail[..end].trim();
        let key = norm(value);
        let count = key.chars().filter(char::is_ascii_alphabetic).count();
        if matches!(key.as_str(),"对"|"错"|"正确"|"错误"|"√"|"×"|"✓"|"✗")
            || (1..=8).contains(&count) && key.chars().all(|c| matches!(c, 'A'..='H'|','|'、')) {
            return Some((&s[..pos], value, &tail[end+close.len_utf8()..]));
        }
    }
    None
}

pub(super) fn parse(mut d: Draft, mut problem: &str) -> Entry {
    let body = std::mem::take(&mut d.stem);
    let mut text = body.trim();
    if let Some((kind,rest)) = typed(text) {
        let declared = kind_of(&d.kind);
        if !declared.is_empty() && declared != kind_of(kind) {
            problem = "题型列与题干标注不一致，请核对";
        }
        d.kind = kind.into();
        text = rest;
    }
    let mut explanation = "";
    let mut from_note = "";
    if let Some((pos, note)) = label(text, true) {
        text = &text[..pos];
        explanation = note.trim();
        let has_answer = label(text, false).is_some();
        for (i,_) in explanation.match_indices('\n') {
            let next = &explanation[i+1..];
            if next.starts_with(['【','[','答','正','参','标','试']) {
                let line = next.lines().next().unwrap_or("");
                if let Some(answer) = note_answer(line, has_answer) {
                    let offset = line.len() - answer.len();
                    from_note = next[offset..].trim();
                    explanation = explanation[..i].trim();
                    break;
                }
            }
        }
    }
    if d.explanation.is_empty() { d.explanation = explanation.into(); }
    let mut answer = "";
    if let Some((pos,value)) = label(text, false) {
        answer = value.trim();
        text = &text[..pos];
    }
    if answer.is_empty() { answer = from_note; }
    // A plain stem with separate option columns already owns the exact text.
    if !d.choices.is_empty() && text.len() == body.len() && !text.contains(['(', '（']) {
        d.stem = body;
        return check(d, &[], problem.into());
    }
    let mut external = std::mem::take(&mut d.answer);
    let mut embedded = "";
    let replaced;
    if let Some((before,key,after)) = inline(text) {
        let letter = norm(key);
        let other = if answer.is_empty() { external.as_str() } else { answer };
        let option_a = letter == "A" && inline(after).is_some_and(|(_,v,_)| norm(v) == "B");
        let unit = letter.len() == 1 && (["安培","电流单位","单位","电容","法拉","亨利","库仑","安时","伏特"]
            .iter().any(|&word| before.trim_end().ends_with(word)) ||
            d.choices.is_empty() && !other.is_empty() && norm(other) != letter && markers(after).is_empty());
        if !option_a && !unit && markers(before).is_empty() {
            embedded = key;
            replaced = format!("{before}（　）{after}");
            text = &replaced;
        }
    }
    let primary = if answer.is_empty() { embedded } else { answer };
    d.answer = if primary.is_empty() { std::mem::take(&mut external) } else { primary.into() };
    if d.choices.is_empty() {
        let (stem, choices, issue) = split(text);
        d.choices = choices;
        text = stem;
        if problem.is_empty() { problem = issue; }
    }
    d.stem = text.trim().into();
    check(d, &[embedded, from_note, &external], problem.into())
}
