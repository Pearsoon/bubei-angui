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

fn norm(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).map(width).map(|c| c.to_ascii_uppercase()).collect()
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
    // The preview uses the same vocabulary to skip repeated headers.
    for line in include_str!("header-pair.txt").lines() {
        if line.split_ascii_whitespace().any(|word| word == name) {
            return line.split_ascii_whitespace().next().unwrap();
        }
    }
    match name {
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
    // Row indices only: never send duplicate copies of long cell strings.
    pub(crate) samples: Option<Vec<Vec<usize>>>,
}

// A title such as “题目” alone must not outrank a populated answer table.
// Stop at the first complete header; repeated headers must not drop earlier rows.
pub fn detect_header(rows: &[Vec<String>]) -> Header {
    let mut best = Header { row: -1, score: 0, columns: Vec::new(), samples: None };
    for (i, row) in rows.iter().take(50).enumerate() {
        let columns: Vec<_> = row.iter().map(|s| column(s)).collect();
        if !columns.contains(&"题干") {
            // A manually selected header may contain only options and an answer.
            if rows.len() == 1 {
                best.columns = columns;
            }
            continue;
        }
        let options = columns.contains(&"选项") || columns.contains(&"A") && columns.contains(&"B");
        let score = 5 + 3 * u8::from(columns.contains(&"答案")) + 2 * u8::from(options);
        if score > best.score {
            best = Header { row: i as i32, score, columns, samples: None };
            if score == 10 {
                break;
            }
        }
    }
    best
}

// A complete workbook is available locally. Sample even late, sparse columns and
// rank sheets by populated fields, not by unused headings in a template.
#[cfg(test)]
pub(crate) fn profile(rows: &[Vec<String>]) -> Header {
    profile_at(rows, None)
}

pub(crate) fn profile_at(rows: &[Vec<String>], at: Option<i32>) -> Header {
    let mut header = match at {
        None => detect_header(rows),
        Some(row) => Header {
            row, score: 0, samples: None,
            columns: rows.get(row as usize).map(|r| r.iter().map(|s| column(s)).collect()).unwrap_or_default(),
        },
    };
    let mut samples: Vec<Vec<usize>> = Vec::new();
    for (r, row) in rows.iter().enumerate().skip((header.row + 1) as usize) {
        if header.row >= 0 && row == &rows[header.row as usize] {
            continue;
        }
        if samples.len() < row.len() {
            samples.resize_with(row.len(), Vec::new);
        }
        for (i, cell) in row.iter().enumerate() {
            let pair = &mut samples[i];
            if pair.len() < 2 && !cell.is_empty() && (pair.is_empty() || rows[pair[0]][i] != *cell) {
                pair.push(r);
            }
        }
    }
    let filled = |name| header.columns.iter().zip(&samples)
        .any(|(&field, data)| field == name && !data.is_empty());
    let options = filled("选项") || filled("A") && filled("B");
    header.score = if !filled("题干") {
        0
    } else {
        5 + 3 * u8::from(filled("答案")) + 2 * u8::from(options)
    };
    header.samples = Some(samples);
    header
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_line_endings_preserve_rows_and_answers() {
        let rows = recognize_text("1. 甲？\r\nA. 是\rB. 否\n答案：B\r2. 乙（对）").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].key, rows[1].key), (Some(1), Some(0)));
        assert_eq!(rows[1].draft.source, "第 5 行");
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
        assert_eq!(profile(&rows).score, 0);
        rows.pop();
        rows.push(vec!["说明".into()]);
        assert_eq!(profile(&rows).score, 5);
        rows.push(["甲", "1", "2", "A", "", "说明"].map(String::from).to_vec());
        rows.push(["乙", "1", "3", "A"].map(String::from).to_vec());
        let result = profile(&rows);
        assert_eq!(result.score, 10);
        let samples = result.samples.unwrap();
        assert_eq!(samples[1], [2]);
        assert_eq!(samples[2], [2, 3]);
        assert!(samples[4].is_empty());
        assert_eq!(samples[5], [2]);
    }

    #[test]
    fn no_header_does_not_consume_first_question() {
        let mut rows = vec![vec!["问题是什么？".into(), "B".into()]; 50];
        rows.push(vec!["题干".into(), "答案".into()]);
        assert_eq!(detect_header(&rows).row, -1);
        assert_eq!(detect_header(&rows[1..]).row, 49);
    }
}
