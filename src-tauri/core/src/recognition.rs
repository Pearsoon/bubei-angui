//! Header inference for native workbooks and bounded samples from the WebView.
mod answer;
mod block;
pub(crate) mod delimited;
mod markers;
mod table;
mod text;
pub use table::recognize_table;
pub use text::recognize_text;
use serde::{Serialize, Deserialize};
use crate::banks::MAX_QUESTIONS as MAX;
const TOO_MANY: &str = "超过 10,000 题，请拆分后导入";
type Limit<T> = Result<T, &'static str>;

#[derive(Default, Serialize, Deserialize)]
pub struct Draft {
    pub source: String,
    pub kind: String,
    pub stem: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub image: Option<std::sync::Arc<str>>,
    pub choices: Vec<String>,
    pub answer: String,
    pub explanation: String,
}

#[derive(Serialize)]
pub struct Entry {
    pub draft: Draft,
    pub key: Option<i64>,
    pub issue: String,
    pub warning: &'static str,
}

pub fn check_draft(draft: Draft) -> Entry {
    answer::check(draft, &[], String::new())
}

fn width(c: char) -> char {
    match c {
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
        '①'..='⑧' => (b'1' + (c as u32 - '①' as u32) as u8) as char,
        _ => c,
    }
}

fn norm(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.chars().any(|c| c.is_whitespace() || c.is_ascii_lowercase() || width(c) != c) {
        return s.into();
    }
    s.chars().filter(|c| !c.is_whitespace()).map(width).map(|c| c.to_ascii_uppercase()).collect::<String>().into()
}

const LETTERS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

fn column(value: &str) -> &'static str {
    if value.is_empty() || value.len() > 400 || value.encode_utf16().count() > 100 {
        return "";
    }
    let mut name = String::with_capacity(value.len());
    for ch in value.chars() {
        let c = width(ch);
        if !c.is_whitespace() && !matches!(c, '*' | ':' | '\u{feff}') {
            name.push(c.to_ascii_uppercase());
        }
    }
    for (open, close) in [('(', ')'), ('【', '】')] {
        while let Some(start) = name.find(open) {
            let Some(end) = name[start..].find(close) else { break };
            name.replace_range(start..start + end + close.len_utf8(), "");
        }
    }
    let name = name.trim_end_matches(['.', '、']);
    match name {
        "题干" | "试题题干" | "题目题干" | "题目" | "题目名称" | "题目内容" | "试题内容"
        | "题干内容" | "问题" | "问题描述" | "试题" | "内容" | "QUESTION" | "STEM" => "题干",
        "答案" | "试题答案" | "题目答案" | "正确答案" | "标准答案" | "参考答案" | "正确选项"
        | "答案内容" | "ANSWER" | "KEY" => "答案",
        "题型" | "题型名称" | "类型" | "题目类型" | "试题类型" | "TYPE" => "题型",
        "选项" | "参考选项" | "试题选项" | "备选项" | "候选项" | "选项内容" | "全部选项"
        | "答案选项" | "OPTIONS" => "选项",
        "解析" | "答案解析" | "试题解析" | "题目解析" | "解题思路" | "解析内容"
        | "解释" | "EXPLANATION" => "解析",
        _ => {
            let rest = ["选项内容", "选项", "答案", "OPTION"].iter()
                .find_map(|&p| name.strip_prefix(p)).unwrap_or(name);
            let Some(c) = rest.chars().next() else { return "" };
            if !matches!(&rest[c.len_utf8()..], "" | "选项" | "项" | "选项内容" | "内容") {
                return "";
            }
            match c {
                'A'..='H' => LETTERS[(c as u8 - b'A') as usize],
                '1'..='8' => LETTERS[(c as u8 - b'1') as usize],
                _ => "一二三四五六七八".chars().position(|n| n == c).map_or("", |i| LETTERS[i]),
            }
        }
    }
}

pub struct Header {
    pub row: i32,
    pub score: u8,
    pub columns: Vec<&'static str>,
}

// A title such as “题目” alone must not outrank a populated answer table.
// Stop at the first complete header; repeated headers must not drop earlier rows.
pub fn detect_header(rows: &[Vec<String>]) -> Header {
    let mut best = Header { row: -1, score: 0, columns: Vec::new() };
    for (i, row) in rows.iter().take(50).enumerate() {
        let columns: Vec<_> = row.iter().map(|s| column(s)).collect();
        let score = header_score(|name| columns.contains(&name));
        if score > best.score {
            best = Header { row: i as i32, score, columns };
            if score == 10 {
                break;
            }
        }
    }
    best
}

fn header_score(has: impl Fn(&str) -> bool) -> u8 {
    if !has("题干") { return 0; }
    let options = has("选项") || has("A") && has("B");
    5 + 3 * u8::from(has("答案")) + 2 * u8::from(options)
}

// With a manual start row, the preceding row can be a question, not a header.
fn data_rows(rows: &[Vec<String>], header: i32) -> impl Iterator<Item = (usize, &Vec<String>)> {
    let heading = rows.get(header as usize).filter(|r| r.iter().any(|s| column(s) == "题干"));
    rows.iter().enumerate().skip((header + 1) as usize).filter(move |(_, row)| Some(*row) != heading)
}

// Rank sheets by populated fields, not by unused headings in a template.
pub(crate) fn profile_at(rows: &[Vec<String>], at: Option<i32>) -> (Header, Vec<[&str; 2]>) {
    let mut header = match at {
        None => detect_header(rows),
        Some(row) => Header {
            row, score: 0,
            columns: rows.get(row as usize).map(|r| r.iter().map(|s| column(s)).collect()).unwrap_or_default(),
        },
    };
    // Empty cells never count as samples. Borrow at most two distinct values
    // per column and skip the completed prefix, but keep looking for wider rows.
    let mut samples = Vec::new();
    let mut complete = 0;
    for (_, row) in data_rows(rows, header.row) {
        if row.len() <= complete { continue; }
        if samples.len() < row.len() {
            samples.resize(row.len(), ["", ""]);
        }
        for ([first, second], cell) in samples[complete..].iter_mut().zip(&row[complete..]) {
            if !second.is_empty() || cell.is_empty() { continue; }
            if first.is_empty() {
                *first = cell;
            } else if *first != cell {
                *second = cell;
            }
        }
        while complete < samples.len() && !samples[complete][1].is_empty() { complete += 1; }
    }
    header.score = header_score(|name| header.columns.iter().zip(&samples)
        .any(|(&field, pair)| field == name && !pair[0].is_empty()));
    (header, samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotated_answers_and_numbered_notes() {
        let rows = recognize_text("1.甲？\nA.甲\nB.乙\n【答案】B（乙）\n【解析】原因：\n1. 一\n2. 二\n2.乙\n【答案】正确").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].key, rows[1].key), (Some(1), Some(0)));
        assert_eq!(rows[0].draft.explanation, "原因：\n1. 一\n2. 二");
        assert_eq!(rows[1].draft.stem, "乙");
        let rows = recognize_text("1.甲\n答案：对\n解析：说明\n2.缺答案\n3.丙\n答案：错").unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows[1].key.is_none());
        let notes = recognize_text("1.【判断】甲\n【答案】正确\n【解析】说明\n参考答案是：错误。\n2.乙\n答案：对\n解析：说明\n标准答案：错").unwrap();
        assert_eq!(notes[0].key, Some(0));
        assert!(notes[0].draft.explanation.ends_with("错误。"));
        assert!(notes[1].key.is_none());
        assert!(recognize_text("1.甲？\nA.甲\nB.乙\n【答案】B（甲）").unwrap()[0].key.is_none());
    }

    #[test]
    fn question_tags_and_incomplete_questions() {
        for tag in ["[多选题|基础]", "（多选，2分）", "【多项选择·复习】", "多选题："] {
            let rows = recognize_text(&format!("1. {tag}偶数？\nA. 2\nB. 3\nC. 4\n答案：AC\n解析：能被2整除\n2. 缺少答案")).unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].draft.stem, "偶数？");
            assert_eq!(rows[0].key, Some(5));
            assert!(rows[1].key.is_none());
        }
    }

    #[test]
    fn mixed_line_endings_preserve_rows_and_answers() {
        let rows = recognize_text("1. 甲？\r\nA. 是\rB. 否\n答案：B\r2. 乙（对）").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].key, rows[1].key), (Some(1), Some(0)));
        assert_eq!(rows[1].draft.source, "第 5 行");
        let text = format!("{}1.甲\r\n2.乙\r答案表：1.对  \r\n2.错\n", "\n".repeat(100_000));
        let entries = recognize_text(&text).unwrap();
        assert_eq!(entries[0].draft.source, "第 100001 行");
        assert_eq!((entries[0].key, entries[1].key), (Some(0), Some(1)));
    }

    #[test]
    fn parity_with_previous_importer() {
        #[derive(Deserialize,Default)]
        #[serde(default)]
        struct Case {
            text: String, rows: Vec<Vec<String>>, header: i32, columns: Vec<String>,
            expected: Vec<serde_json::Value>,
        }
        for (i,line) in include_str!("recognition/cases.jsonl").lines().enumerate() {
            let case: Case = serde_json::from_str(line).unwrap();
            let entries = if case.rows.is_empty() { recognize_text(&case.text) }
                else { recognize_table("测试", &case.rows, case.header, &case.columns) }.unwrap();
            let actual: Vec<_> = entries.into_iter().map(|e| {
                let d = e.draft;
                if let Some(key) = e.key {
                    serde_json::json!([d.kind,d.stem,d.choices,key,d.explanation,e.warning])
                } else { serde_json::json!([e.issue]) }
            }).collect();
            assert_eq!(actual, case.expected, "case {}", i+1);
        }
    }

    #[test]
    fn headers_keep_positions_and_first_complete_match() {
        let header = ["专业", " 试题题干 *", "", "选项一", "选项ｂ内容", "试题答案（必填）", "解析"]
            .map(String::from).to_vec();
        let result = detect_header(&[vec!["题目".into()], header.clone(), header]);
        assert_eq!((result.row, result.score), (1, 10));
        assert_eq!(result.columns, ["", "题干", "", "A", "B", "答案", "解析"]);
        assert_eq!(column("Ｏｐｔｉｏｎ ③"), "C");
        assert_eq!(column("答案选项"), "选项");
        assert_eq!(column("A.甲"), "");
    }

    #[test]
    fn rank_real_data_and_keep_late_columns() {
        let mut rows = vec![["题干", "A", "B", "答案"].map(String::from).to_vec()];
        rows.push(rows[0].clone());
        assert_eq!(profile_at(&rows, None).0.score, 0);
        rows.pop();
        rows.push(vec!["说明".into()]);
        assert_eq!(profile_at(&rows, None).0.score, 5);
        rows.push(["甲", "1", "2", "A", "", "说明"].map(String::from).to_vec());
        rows.push(["乙", "1", "3", "A"].map(String::from).to_vec());
        let (header, samples) = profile_at(&rows, None);
        assert_eq!(header.score, 10);
        assert_eq!(samples[1], ["1", ""]);
        assert_eq!(samples[2], ["2", "3"]);
        assert_eq!(samples[4], ["", ""]);
        assert_eq!(samples[5], ["说明", ""]);
    }

    #[test]
    fn completed_columns_do_not_hide_late_values() {
        let rows = [
            vec!["甲", "A"], vec!["乙", "B"], vec!["丙", "C"],
            vec!["短行"], vec!["丁", "D", "", "末列"],
        ].map(|row| row.into_iter().map(String::from).collect());
        let (_, samples) = profile_at(&rows, Some(-1));
        assert_eq!(samples, [["甲", "乙"], ["A", "B"], ["", ""], ["末列", ""]]);
    }

    #[test]
    fn sparse_mapping_validates_active_fields() {
        let mut row = vec![String::new(); 256];
        row[250] = "测试".into();
        row[255] = "对".into();
        let rows = [row];
        let mut fields = vec![String::new(); 256];
        fields[250] = "题干".into();
        fields[255] = "答案".into();
        assert_eq!(recognize_table("表", &rows, -1, &fields).unwrap()[0].key, Some(0));
        for bad in ["答案", "未知列", "B"] {
            fields[0] = bad.into();
            assert!(recognize_table("表", &rows, -1, &fields).is_err());
        }
    }

    #[test]
    fn manual_start_keeps_a_repeated_question() {
        let rows = vec![vec!["甲".into(), "对".into()]; 2];
        assert_eq!(profile_at(&rows, Some(0)).1[0], ["甲", ""]);
        let entries = recognize_table("测试", &rows, 0, &["题干".into(), "答案".into()]).unwrap();
        assert_eq!(entries[0].key, Some(0));
    }

    #[test]
    fn no_header_does_not_consume_first_question() {
        let mut rows = vec![vec!["问题是什么？".into(), "B".into()]; 50];
        rows.push(vec!["题干".into(), "答案".into()]);
        assert_eq!(detect_header(&rows).row, -1);
        assert_eq!(detect_header(&rows[1..]).row, 49);
    }
}
