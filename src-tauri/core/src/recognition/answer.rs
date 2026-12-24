use super::{markers::markers, norm, Draft, Entry};
use crate::banks::valid_choice;

const SINGLE: &str = "单选题";
const MULTI: &str = "多选题";
const BOOL: &str = "判断题";

pub(super) fn kind_of(value: &str) -> &str {
    let mut kind = norm(value);
    kind.retain(|c| !"【】[]()".contains(c));
    match kind.strip_suffix('题').unwrap_or(&kind) {
        "单选" | "单项选择" | "单项" | "单一选择" | "单选择" => SINGLE,
        "多选" | "多项选择" | "多项" | "多选择" => MULTI,
        "判断" | "是非" | "正误" | "判断正误" => BOOL,
        "选择" => "",
        _ => value,
    }
}

fn token(normalized: &str) -> &str {
    normalized.trim_end_matches(['。','.']).trim_start_matches(['【','(','['])
        .trim_end_matches(['】',')',']'])
}

fn truth(s: &str) -> Option<bool> {
    match token(&norm(s)) {
        "对" | "正确" | "是" | "TRUE" | "T" | "√" | "✔" | "✓" => Some(true),
        "错" | "错误" | "否" | "FALSE" | "F" | "×" | "✗" | "✘" | "X" => Some(false),
        _ => None,
    }
}

fn equivalent(a: &str, b: &str) -> bool {
    let clean = |c: &char| !c.is_whitespace();
    a.chars().filter(clean).map(super::width).eq(b.chars().filter(clean).map(super::width))
}

// Keep the number of letters as well as the mask so repeated answers stay invalid.
fn letters(raw: &str) -> Option<(i64, usize)> {
    let (mut mask, mut count) = (0, 0);
    let mut need_letter = true;
    for c in raw.chars() {
        if ('A'..='H').contains(&c) {
            mask |= 1 << (c as u8 - b'A');
            count += 1;
            need_letter = false;
        } else if !need_letter && ",、;|+/".contains(c) {
            need_letter = true;
        } else {
            return None;
        }
    }
    (!need_letter).then_some((mask, count))
}

fn resolve(original: &str, kind: &str, choices: &[String]) -> Result<(i64, usize), &'static str> {
    if kind == BOOL {
        if let Some(value) = truth(original) {
            let mut matches = choices.iter().enumerate()
                .filter(|(_,s)| truth(s) == Some(value));
            let (i, _) = matches.next().ok_or("判断答案与选项不符")?;
            if matches.next().is_some() { return Err("判断答案匹配多个选项，请核对"); }
            return Ok((1 << i, 1));
        }
    }
    // Verify the option text when a key contains both a letter and a description.
    if let Some((letter, detail)) = original.split_once(['（','(']) {
        if let (Some(c), Some(text)) = (letter.trim().chars().next(), detail.strip_suffix(['）',')'])) {
            let c = super::width(c).to_ascii_uppercase();
            if letter.trim().chars().count() == 1 && ('A'..='H').contains(&c) {
                let i = (c as u8 - b'A') as usize;
                if choices.get(i).is_some_and(|s| equivalent(s, text)) { return Ok((1 << i, 1)); }
                return Err("答案字母与选项文字不一致");
            }
        }
    }
    let mut matched = choices.iter().enumerate()
        .filter_map(|(i, s)| equivalent(s, original).then_some(i));
    if let Some((mask, count)) = letters(token(&norm(original))) {
        if count > 1 && kind != MULTI {
            if let Some(i) = matched.next() {
                let possible_multi = kind.is_empty() && mask < (1 << choices.len())
                    && mask.count_ones() as usize == count;
                if matched.next().is_some() || possible_multi {
                    return Err("答案可能是选项文字或多个字母，请核对");
                }
                return Ok((1 << i, 1));
            }
        }
        return Ok((mask, count));
    }
    let parts = markers(original);
    if parts.first().is_some_and(|p| p.start == 0) {
        let mut mask = 0;
        for p in &parts {
            if !choices.get(p.index).is_some_and(|s| p.text.is_empty() || equivalent(s, p.text)) {
                return Err("答案字母与选项文字不一致");
            }
            mask |= 1 << p.index;
        }
        return Ok((mask, parts.len()));
    }
    if let Some(i) = matched.next() {
        if matched.next().is_none() {
            return Ok((1 << i, 1));
        }
    }
    Err("答案未能匹配选项，请核对")
}

fn solve(draft: &Draft, raw_answer: &str) -> Result<(&'static str, i64), String> {
    if draft.stem.is_empty() { return Err("缺少题干".into()); }
    if raw_answer.trim().is_empty() { return Err("缺少答案".into()); }
    let choice_count = draft.choices.len();
    if !(2..=8).contains(&choice_count) || draft.choices.iter().any(String::is_empty) {
        return Err("请连续填写 2 到 8 个选项".into());
    }
    let (mask, answer_count) = resolve(raw_answer.trim(), &draft.kind, &draft.choices)?;
    let kind = match draft.kind.as_str() {
        "" if answer_count > 1 => MULTI,
        "" | SINGLE => SINGLE,
        MULTI => MULTI,
        BOOL if choice_count == 2 => BOOL,
        BOOL => return Err("判断题应有两个选项".into()),
        other => return Err(format!("未识别的题型：{other}")),
    };
    if mask >= (1 << choice_count) {
        return Err("答案必须使用已有选项的字母".into());
    }
    let value = if kind == MULTI { mask } else { mask.trailing_zeros() as i64 };
    if mask.count_ones() as usize != answer_count || (kind == MULTI) != (answer_count > 1)
        || !valid_choice(kind, choice_count, value) {
        return Err("答案数量与题型不符".into());
    }
    Ok((kind, value))
}

pub(super) fn check(mut draft: Draft, alternate_answers: &[&str], mut issue: String) -> Entry {
    let kind = kind_of(&draft.kind);
    if kind != draft.kind { draft.kind = kind.into(); }
    for c in draft.choices.iter_mut().chain([&mut draft.stem, &mut draft.explanation]) {
        if c.trim().len() != c.len() { *c = c.trim().to_owned(); }
        if c.contains("【图片未读取】") { issue = "图片未能读取，请补充文字或跳过该题".into(); }
    }
    while draft.choices.last().is_some_and(String::is_empty) { draft.choices.pop(); }
    if draft.kind.is_empty() && (draft.choices.is_empty() && truth(&draft.answer).is_some()
        || draft.choices.len() == 2 && draft.choices.iter().any(|s| truth(s) == Some(true))
            && draft.choices.iter().any(|s| truth(s) == Some(false))) {
        draft.kind = BOOL.into();
    }
    if draft.kind == BOOL && draft.choices.is_empty() { draft.choices = vec!["正确".into(), "错误".into()]; }
    let mut key = None;
    let mut warning = "";
    if issue.is_empty() {
        let result = solve(&draft, &draft.answer);
        for &alternate in alternate_answers {
            if !alternate.is_empty() && alternate != draft.answer && norm(alternate) != norm(&draft.answer)
                && (result.is_err() || result != solve(&draft, alternate)) {
                issue = format!("答案不一致：{} 与 {alternate}，请核对", draft.answer);
                break;
            }
        }
        if issue.is_empty() {
            match result {
                Err(err) => issue = err,
                Ok((kind, value)) => {
                    if draft.kind != kind { draft.kind = kind.into(); }
                    key = Some(value);
                    if draft.choices.iter().enumerate().any(|(i,c)| draft.choices[..i].iter().any(|s| equivalent(s,c))) {
                        warning = "选项文字重复，按原答案字母保留";
                    }
                }
            }
        }
    }
    Entry { draft, key, issue, warning }
}
