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
    let mut rest = cleaned.as_ref();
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

fn extract(content: &str) -> (&str, Keys) {
    let mut rest = content;
    while !rest.is_empty() {
        let end = rest.len();
        let (before, line) = rest.rsplit_once(['\n','\r']).unwrap_or(("", rest));
        rest = before;
        let line = line.trim_start().trim_start_matches(['【','[']);
        let Some(name) = ["参考答案","答案汇总","答案表","标准答案","答案"].into_iter().find(|n| line.starts_with(*n)) else { continue };
        let head = line[name.len()..].trim_start_matches(['】',']']).trim_start().trim_start_matches([':', '：']).trim_start();
        if !head.is_empty() && !head.starts_with(|c| width(c).is_ascii_digit()) { break; }
        // Keep head a suffix of the original line, including trailing whitespace.
        let tail = &content[end - head.len()..];
        if let Some(keys) = parse_keys(tail, name.contains(['汇','表'])) {
            if !keys.is_empty() { return (before, keys); }
        }
        break;
    }
    (content, Keys::new())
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

    // A missing answer must not turn the next numbered question into a note.
    fn continues_note<'a>(&self, id: u32, rest: &str, following: impl Iterator<Item=&'a str>) -> bool {
        if self.list_item.is_none() && self.id.is_some_and(|question| id == question + 1) { return false; }
        if typed(rest).is_some() || rest.contains(['？','?']) || inline(rest).is_some() || !markers(rest).is_empty() {
            return false;
        }
        let mut next = following.filter(|s| !s.is_empty()).peekable();
        let sequence = match self.list_item {
            Some(prev) => id == prev + 1,
            None => next.peek().and_then(|s| number(s)).is_some_and(|(n, _)| n == id + 1),
        };
        sequence && !next.take_while(|s| number(s).is_none() && heading(s).is_none())
            .any(|s| note_answer(s, true).is_some() || !markers(s).is_empty())
    }

    fn finish(self, kind: &str, numbered: bool, keys: &mut Keys, out: &mut Vec<Entry>) -> Limit<()> {
        if self.parts.is_empty() { return Ok(()); }
        let stem = self.parts.join("\n");
        if numbered && self.id.is_none() && !self.answered && !self.embedded &&
            typed(self.parts[0]).is_none() && markers(&stem).is_empty() { return Ok(()); }
        if out.len() >= MAX { return Err(TOO_MANY); }
        let mut draft = Draft { source: format!("第 {} 行",self.start), stem, kind: kind.into(), ..Draft::default() };
        let mut issue = "";
        if let Some(id) = self.id {
            if let Some((key, count)) = keys.get_mut(&id) {
                if key.is_empty() || *count != 1 {
                    issue = "题号重复，无法唯一匹配文末答案";
                } else { draft.answer = std::mem::take(key); }
            }
        }
        // A per-question prefix overrides a section heading.
        if typed(&draft.stem).is_some() { draft.kind.clear(); }
        out.push(parse(draft, issue));
        Ok(())
    }
}

pub fn recognize_text(content: &str) -> Limit<Vec<Entry>> {
    // lines() consumes LF and CRLF; legacy Word also uses standalone CR.
    let (content, mut keys) = extract(content);
    let lines = content.lines().flat_map(|s| s.split('\r')).map(str::trim);
    let mut numbered = false;
    for line in lines.clone() {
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
    let mut block = Block::default();
    let mut kind = "";
    let mut blank = false;
    let mut lines = lines.enumerate().peekable();
    while let Some((i,line)) = lines.next() {
        if line.is_empty() { blank = true; continue; }
        if let Some(section) = heading(line) {
            std::mem::take(&mut block).finish(kind, numbered, &mut keys, &mut out)?;
            kind = section;
            continue;
        }
        let num = number(line);
        if no_keys && block.note && block.answered {
            if let Some((id, rest)) = num {
                if block.continues_note(id, rest, lines.clone().map(|(_, line)| line)) {
                    block.list_item = Some(id);
                    block.parts.push(line);
                    continue;
                }
            }
        }
        if num.is_some() || !block.parts.is_empty() && block.starts_next(line, lines.peek().map_or("", |&(_, s)| s), blank) {
            std::mem::take(&mut block).finish(kind, numbered, &mut keys, &mut out)?;
        }
        if block.parts.is_empty() {
            block.id = num.map(|p| p.0);
            block.start = i+1;
        }
        let value = num.map_or(line,|p| p.1);
        block.parts.push(value);
        let answer = label(value,false);
        block.awaiting = answer.is_some_and(|(_,s)| s.is_empty());
        block.answered |= answer.is_some();
        block.embedded |= inline(value).is_some();
        block.note |= label(value,true).is_some();
        blank = false;
    }
    block.finish(kind, numbered, &mut keys, &mut out)?;
    for (id, (answer, count)) in keys {
        if count == 0 {
            if out.len() >= MAX { return Err(TOO_MANY); }
            out.push(parse(Draft { source: format!("文末第 {id} 题"), answer, ..Draft::default() }, "文末答案缺少匹配的题号"));
        }
    }
    Ok(out)
}
