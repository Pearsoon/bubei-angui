use super::{block::{heading, inline, label, note_answer, parse, typed}, markers::markers, width, Draft, Entry, Limit, MAX, TOO_MANY};
use std::collections::BTreeMap;

fn digits(s: &str) -> Option<(u32, &str)> {
    let mut n = 0;
    let mut count = 0;
    let mut rest = s;
    for c in s.chars() {
        let Some(d) = width(c).to_digit(10) else { break };
        count += 1;
        if count > 5 { return None; }
        n = n * 10 + d;
        rest = &rest[c.len_utf8()..];
    }
    (count > 0).then_some((n, rest))
}

fn number(line: &str) -> Option<(u32, &str)> {
    let (id,rest) = if let Some(tail) = line.strip_prefix('第') {
        let (id,tail) = digits(tail.trim_start())?;
        (id, tail.trim_start().strip_prefix('题')?.trim_start_matches(['.','．','、',':','：']))
    } else if let Some(tail) = line.strip_prefix(['(','（']) {
        let (id,tail) = digits(tail)?;
        (id,tail.strip_prefix([')','）'])?)
    } else {
        let (id,tail) = digits(line)?;
        let tail = tail.trim_start();
        let sep = tail.chars().next()?;
        let rest = &tail[sep.len_utf8()..];
        if !".．、:：)）".contains(sep) || (matches!(sep,'.'|'．') && rest.starts_with(|c| width(c).is_ascii_digit())) {
            return None;
        }
        (id,rest)
    };
    Some((id,rest.trim_start()))
}

// Count matches only for IDs that have an answer in the key.
type Keys = BTreeMap<u32, (String, u8)>;

fn parse_keys(raw: &str, explicit: bool) -> Option<Keys> {
    let cleaned = super::norm(raw);
    let mut rest = cleaned.as_str();
    let mut keys = Keys::new();
    while !rest.is_empty() {
        let (id,after) = digits(rest)?;
        let key = after.strip_prefix(['.','、',':',')']).unwrap_or(after);
        let end = if let Some(value) = ["正确","错误","对","错","√","×","✓","✗"].into_iter().find(|v| key.starts_with(*v)) {
            value.len()
        } else {
            let mut end = 0;
            for (i,c) in key.char_indices() {
                if ('A'..='H').contains(&c) { end = i+1; }
                else if end != i || i == 0 || !",、;|+/".contains(c) { break; }
            }
            if end == 0 { return None; }
            end
        };
        let value = &key[..end];
        rest = key[end..].trim_start_matches([',',';','、','。']);
        if !explicit && keys.is_empty() && rest.is_empty() && key == after
            && value.chars().all(|c| ('A'..='H').contains(&c)) {
            return None; // "10A" can be an option literal.
        }
        keys.entry(id).and_modify(|(answer, _)| answer.clear()).or_insert_with(|| (value.into(), 0));
    }
    Some(keys)
}

fn extract(lines: &mut Vec<&str>) -> Keys {
    for i in (0..lines.len()).rev() {
        let line = lines[i].trim_start_matches(['【','[']);
        let Some(name) = ["参考答案","答案汇总","答案表","标准答案","答案"].into_iter().find(|n| line.starts_with(*n)) else { continue };
        let head = line[name.len()..].trim_start_matches(['】',']']).trim_start().trim_start_matches([':', '：']).trim();
        if !head.is_empty() && !head.starts_with(|c| width(c).is_ascii_digit()) { break; }
        let mut tail = head.to_owned();
        for line in &lines[i+1..] { tail.push_str(line); }
        if let Some(keys) = parse_keys(&tail, name.contains(['汇','表'])) {
            if !keys.is_empty() { lines.truncate(i); }
            return keys;
        }
        break;
    }
    Keys::new()
}

#[derive(Default)]
struct Block<'a> {
    id: Option<u32>,
    start: usize,
    parts: Vec<&'a str>,
    answered: bool,
    embedded: bool,
    note: bool,
    awaiting: bool,
    list_item: Option<u32>,
}

impl Block<'_> {
    fn starts_next(&self, line: &str, next: &str, blank: bool) -> bool {
        if typed(line).is_some() { return self.id.is_none() || self.answered || self.embedded; }
        if self.awaiting || matches!(label(line,false),Some((0,_))) || matches!(label(line,true),Some((0,_))) {
            return false;
        }
        let question = line.contains(['？','?']);
        let followed_by_a = || markers(next).first().is_some_and(|m| m.index == 0);
        if self.id.is_some() {
            return self.answered && blank && question && markers(line).first()
                .map_or_else(followed_by_a, |m| m.start > 0 && m.index == 0);
        }
        if self.answered {
            return blank || !self.note || question || markers(line).first().map_or_else(followed_by_a, |m| m.start > 0);
        }
        self.embedded && markers(line).is_empty() && (blank || inline(line).is_some())
    }
}

pub fn recognize_text(content: &str) -> Limit<Vec<Entry>> {
    // lines() consumes LF and CRLF; legacy Word also uses standalone CR.
    let mut lines: Vec<_> = content.lines().flat_map(|s| s.split('\r')).map(str::trim).collect();
    let mut keys = extract(&mut lines);
    let mut numbered = false;
    for &line in &lines {
        if let Some((id,_)) = number(line) {
            if heading(line).is_none() {
                numbered = true;
                if keys.is_empty() { break; }
                if let Some((_, count)) = keys.get_mut(&id) {
                    *count = count.saturating_add(1);
                }
            }
        }
    }
    let no_keys = keys.is_empty();
    let mut out = Vec::new();
    let mut flush = |b: Block<'_>, kind: &str| -> Limit<()> {
        if b.parts.is_empty() { return Ok(()); }
        let stem = b.parts.join("\n");
        if numbered && b.id.is_none() && !b.answered && !b.embedded &&
            typed(b.parts[0]).is_none() && markers(&stem).is_empty() { return Ok(()); }
        if out.len() >= MAX { return Err(TOO_MANY); }
        let mut d = Draft { source: format!("第 {} 行",b.start), stem, kind: kind.into(), ..Draft::default() };
        let mut issue = "";
        if let Some(id) = b.id {
            if let Some((key, count)) = keys.get_mut(&id) {
                if key.is_empty() || *count != 1 {
                    issue = "题号重复，无法唯一匹配文末答案";
                } else { d.answer = std::mem::take(key); }
            }
        }
        // A per-question prefix overrides a section heading.
        if typed(&d.stem).is_some() { d.kind.clear(); }
        out.push(parse(d, issue));
        Ok(())
    };
    let mut b = Block::default();
    let mut kind = "";
    let mut blank = false;
    for (i,&line) in lines.iter().enumerate() {
        if line.is_empty() { blank = true; continue; }
        if let Some(section) = heading(line) {
            flush(std::mem::take(&mut b), kind)?;
            kind = section;
            continue;
        }
        let num = number(line);
        if let Some((id, rest)) = num {
            // Don't start a note list on the expected question number, even if its answer is missing.
            if b.note && b.answered && no_keys && typed(rest).is_none()
                && !rest.contains(['？','?']) && inline(rest).is_none() && markers(rest).is_empty() {
                let mut next = lines[i+1..].iter().copied().filter(|s| !s.is_empty()).peekable();
                let sequence = match b.list_item {
                    Some(prev) => id == prev + 1,
                    None => b.id.is_none_or(|question| id != question + 1)
                        && next.peek().and_then(|s| number(s)).is_some_and(|(n, _)| n == id + 1),
                };
                if sequence && !next.take_while(|s| number(s).is_none() && heading(s).is_none())
                    .any(|s| note_answer(s, true).is_some() || !markers(s).is_empty()) {
                    b.list_item = Some(id);
                    b.parts.push(line);
                    continue;
                }
            }
        }
        if num.is_some() || !b.parts.is_empty() && b.starts_next(line, lines.get(i+1).copied().unwrap_or(""), blank) {
            flush(std::mem::take(&mut b), kind)?;
        }
        if b.parts.is_empty() {
            b.id = num.map(|p| p.0);
            b.start = i+1;
        }
        let value = num.map_or(line,|p| p.1);
        b.parts.push(value);
        let answer = label(value,false);
        b.awaiting = answer.is_some_and(|(_,s)| s.is_empty());
        b.answered |= answer.is_some();
        b.embedded |= inline(value).is_some();
        b.note |= label(value,true).is_some();
        blank = false;
    }
    flush(b, kind)?;
    for (id, (answer, count)) in keys {
        if count == 0 {
            if out.len() >= MAX { return Err(TOO_MANY); }
            out.push(parse(Draft { source: format!("文末第 {id} 题"), answer, ..Draft::default() }, "文末答案缺少匹配的题号"));
        }
    }
    Ok(out)
}
