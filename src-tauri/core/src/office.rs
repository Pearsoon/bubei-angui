use calamine::{Data, DataRef, Reader, Xls, Xlsx};
use std::io::{Cursor, Read};
use std::sync::Arc;

const LIMIT: usize = 10 * 1024 * 1024;
const IMAGE_LIMIT: usize = 16 * 1024 * 1024; // Includes base64 overhead.
const INVALID: &str = "文档格式异常或已加密";
const CHECK_FORMAT: &str = "部分数字按原始值读取，请核对前导零、百分比和日期等格式。";
const TOO_LARGE: &str = "表格范围过大，请去掉空白行列或拆分工作表";
type Result<T> = std::result::Result<T, &'static str>;

use crate::recognition::{self, delimited, Entry};
use serde::{Deserialize, Serialize};

#[derive(Default)]
pub struct Source {
    text: String,
    tables: Vec<Table>,
    notice: &'static str,
    images: Vec<Arc<str>>,
}

struct Table {
    name: String,
    rows: Vec<Vec<String>>,
}

pub enum Opened {
    Ready(Source),
    Word(Vec<u8>),
}

// The WebView's DOM restores Word numbering. Paragraph spans precede each
// table and one trailing span preserves the original order of non-bank tables.
#[derive(Deserialize)]
pub struct Word {
    paragraphs: Vec<String>,
    tables: Vec<Vec<Vec<String>>>,
    images: Vec<Arc<str>>,
}

#[derive(Serialize)]
pub struct Preview<'a> {
    text: bool,
    tables: Vec<Sheet<'a>>,
    notice: &'static str,
}

#[derive(Serialize)]
struct Sheet<'a> {
    name: &'a str,
    starts: Vec<String>,
    header: Mapping<'a>,
}

#[derive(Serialize)]
pub struct Mapping<'a> {
    headings: Vec<&'a str>,
    row: i32,
    score: u8,
    columns: Vec<&'static str>,
    samples: Vec<Vec<&'a str>>,
}

// Send only a short, UTF-8 safe hint for mapping; recognition still sees the full cell.
fn hint(cell: &str) -> &str {
    cell.char_indices().nth(80).map_or(cell, |(end, _)| &cell[..end])
}

impl Table {
    fn mapping(&self, at: Option<i32>) -> Mapping<'_> {
        let (header, samples) = recognition::profile_at(&self.rows, at);
        let samples = samples.into_iter()
            .map(|pair| pair.into_iter().filter(|s| !s.is_empty()).map(hint).collect())
            .collect();
        let headings = self.rows.get(header.row as usize).into_iter().flatten().map(|s| hint(s)).collect();
        Mapping { headings, row: header.row, score: header.score, columns: header.columns, samples }
    }
}

impl Source {
    pub fn has_tables(&self) -> bool {
        !self.tables.is_empty()
    }

    fn table(name: &str, rows: Vec<Vec<String>>) -> Self {
        Self { tables: vec![Table { name: name.into(), rows }], ..Self::default() }
    }

    pub fn pasted(text: String) -> Result<Self> {
        if text.encode_utf16().count() > 8_000_000 { return Err("内容过长，请拆分后识别"); }
        if text.contains('\t') {
            match delimited::parse(&text, '\t') {
                Ok(rows) => {
                    let mut filled = rows.iter().filter(|r| r.iter().any(|v| !v.is_empty())).peekable();
                    let width = filled.peek().map_or(0, |r| r.len());
                    let rectangular = width >= 3 && filled.clone().nth(1).is_some() && filled.all(|r| {
                        r.len() == width && r.iter().filter(|v| !v.is_empty()).count() >= 2 &&
                        !r.iter().any(|s| ["答案","解析"].iter().any(|&key| s.split_once(key)
                            .is_some_and(|(_,tail)| tail.trim_start().starts_with([':', '：','】',']']))))
                    });
                    if rectangular || recognition::detect_header(&rows).row >= 0 {
                        return Ok(Self::table("表格", rows));
                    }
                }
                Err(err) if text.split('\n').next().unwrap_or("").contains('\t') => return Err(err),
                Err(_) => {}
            }
        }
        Ok(Self { text, ..Self::default() })
    }

    pub fn word(word: Word) -> Result<Self> {
        if word.paragraphs.len() != word.tables.len()+1 { return Err(INVALID); }
        let mut source = Self::default();
        let mut lines = word.paragraphs.into_iter();
        let mut text = Vec::with_capacity(lines.len());
        for rows in word.tables {
            text.push(lines.next().unwrap());
            if recognition::detect_header(&rows).row >= 0 {
                source.tables.push(Table { name: format!("表格 {}",source.tables.len()+1), rows });
            } else {
                text.extend(rows.into_iter().map(|r| r.join(" ")));
            }
        }
        text.extend(lines);
        source.text = text.join("\n");
        if word.images.iter().map(|s| s.len()).sum::<usize>() > IMAGE_LIMIT {
            return Err("题图过大，请拆分文件");
        }
        source.images = word.images;
        Ok(source)
    }

    pub fn preview(&self) -> Preview<'_> {
        Preview {
            text: !self.text.trim().is_empty(), notice: self.notice,
            tables: self.tables.iter().map(|table| Sheet {
                name: &table.name, header: table.mapping(None),
                starts: table.rows.iter().take(51).map(|row| {
                    let mut label = String::new();
                    for cell in row.iter().filter(|s| !s.is_empty()) {
                        if !label.is_empty() { label.push(' '); }
                        label.extend(cell.chars().take(32 - label.chars().count()));
                        if label.chars().count() == 32 { break; }
                    }
                    label
                }).collect(),
            }).collect(),
        }
    }

    // No second WebView request when there is only one possible selection.
    pub fn initial(&self) -> Result<(Preview<'_>, Option<Vec<Entry>>)> {
        let view = self.preview();
        let entries = match view.tables.as_slice() {
            [] if view.text => Some(self.recognize(-1, -1, &[])?),
            [only] if !view.text && only.header.score > 0 &&
                self.tables[0].rows.len() <= crate::banks::MAX_QUESTIONS + 1 => {
                let header = &only.header;
                let columns: Vec<String> = header.columns.iter().zip(&header.samples)
                    .map(|(&name, values)| if values.is_empty() { String::new() } else { name.into() })
                    .collect();
                // An ambiguous mapping still goes through the manual column UI.
                self.recognize(0, header.row, &columns).ok()
            }
            _ => None,
        };
        Ok((view, entries))
    }

    pub fn mapping(&self, sheet: usize, row: i32) -> Result<Mapping<'_>> {
        let table = self.tables.get(sheet).ok_or(INVALID)?;
        if !(-1..=49).contains(&row) { return Err(INVALID); }
        Ok(table.mapping(Some(row)))
    }

    pub fn recognize(&self, sheet: i32, row: i32, columns: &[String]) -> Result<Vec<Entry>> {
        let mut entries = if sheet == -1 {
            recognition::recognize_text(&self.text)?
        } else {
            let table = self.tables.get(sheet as usize).ok_or(INVALID)?;
            recognition::recognize_table(&table.name, &table.rows, row, columns)?
        };
        if entries.is_empty() { return Err("没有读到题目文字，扫描件请先转成文字"); }
        // Resolve picture references only after splitting questions, never parse image bytes as text.
        if !self.images.is_empty() { self.attach_images(&mut entries)?; }
        Ok(entries)
    }

    fn attach_images(&self, entries: &mut [Entry]) -> Result<()> {
        let mut remaining = IMAGE_LIMIT;
        for entry in entries {
            let d = &mut entry.draft;
            if let Some((before, tail)) = d.stem.split_once('\x1a') {
                let (id, after) = tail.split_once('\x1a').ok_or(INVALID)?;
                if let Some(image) = id.parse::<usize>().ok().and_then(|i| self.images.get(i))
                    .filter(|s| s.starts_with("data:image/png;base64,") || s.starts_with("data:image/jpeg;base64,")) {
                    remaining = remaining.checked_sub(image.len()).ok_or("题图过大，请拆分文件")?;
                    d.image = Some(image.clone());
                }
                d.stem.replace_range(before.len()..d.stem.len() - after.len(), "");
                d.stem.truncate(d.stem.trim_end().len());
                d.stem.drain(..d.stem.len() - d.stem.trim_start().len());
                if d.image.is_none() || d.stem.is_empty() {
                    if d.image.is_none() { d.stem.push_str("【图片未读取】"); }
                    entry.key = None;
                    entry.issue = "请核对题干和图片".into();
                }
            }
            for field in d.choices.iter_mut().chain([&mut d.stem, &mut d.answer, &mut d.explanation]) {
                if field.contains('\x1a') {
                    *field = field.split('\x1a').step_by(2).collect::<Vec<_>>().join("【图片未读取】");
                    entry.key = None;
                    entry.issue = "每题仅支持一张题干配图，请核对或跳过".into();
                }
            }
        }
        Ok(())
    }
}

fn decode(bytes: Vec<u8>) -> String {
    if let Some((encoding, offset)) = encoding_rs::Encoding::for_bom(&bytes) {
        return encoding.decode_without_bom_handling(&bytes[offset..]).0.into_owned();
    }
    String::from_utf8(bytes).unwrap_or_else(|err|
        encoding_rs::GB18030.decode_without_bom_handling(err.as_bytes()).0.into_owned())
}

pub fn read(name: &str, reader: impl Read) -> Result<Opened> {
    let mut bytes = Vec::new();
    reader.take(LIMIT as u64 + 1).read_to_end(&mut bytes).map_err(|_| "文件读取失败")?;
    if bytes.is_empty() { return Err("文件为空"); }
    if bytes.len() > LIMIT { return Err("文件超过 10 MB，请拆分后导入"); }
    let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    if ext == "txt" { return Source::pasted(decode(bytes)).map(Opened::Ready); }
    if ext == "csv" {
        return Ok(Opened::Ready(Source::table("CSV", delimited::csv(&decode(bytes))?)));
    }
    if bytes.starts_with(b"PK") {
        if let Some(packet) = word_packet(name, &bytes)? { return Ok(Opened::Word(packet)); }
    }
    let mut source = Source::default();
    match ext.as_str() {
        "doc" | "docx" => {
            let raw = legacy_text(&bytes).map_err(|_| "无法读取该 Word 文件，请另存为 .docx 或复制正文粘贴识别")?;
            let mut field = None;
            for c in raw.chars() {
                match c {
                    '\u{13}' => field = Some(source.text.len()),
                    '\u{14}' => if let Some(start) = field.take() { source.text.truncate(start); },
                    '\u{15}' => field = None,
                    '\u{7}' | '\u{b}' | '\u{c}' => source.text.push('\n'),
                    '\u{1}' | '\u{8}' => source.text.push_str("【图片未读取】"),
                    _ => source.text.push(c),
                }
            }
        }
        "xls" | "xlsx" if bytes.starts_with(b"PK") => source.tables = xlsx(&bytes, &mut source.notice)?,
        "xls" | "xlsx" => source.tables = xls(&bytes, &mut source.notice)?,
        _ => return Err("请选择 Excel、Word、CSV 或 TXT 文件"),
    }
    Ok(Opened::Ready(source))
}

// All ZIP inputs share the size budget, including XLSX and ignored DOCX files.
fn word_packet(name: &str, bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    let word = archive.index_for_name_raw(b"word/document.xml").is_some();
    let mut remaining = 80 * 1024 * 1024u64;
    let mut media = 0;
    let mut out = Vec::new();
    if word {
        out.push(0); // DOCX packet; other replies start with JSON '['.
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    for i in 0..archive.len() {
        let file = archive.by_index_raw(i).map_err(|_| INVALID)?;
        remaining = remaining.checked_sub(file.size()).ok_or("文档解压后过大，请拆分文件")?;
        if !word { continue; }
        let path = file.name().map_err(|_| INVALID)?;
        if path.starts_with("word/media/") && !file.is_dir() {
            media += file.size();
            if media > LIMIT as u64 { return Err("题图超过 10 MB，请拆分文件"); }
        } else if !matches!(path.as_ref(), "word/document.xml" | "word/numbering.xml" | "word/_rels/document.xml.rels") {
            continue;
        }
        out.extend_from_slice(&(path.len() as u32).to_le_bytes());
        out.extend_from_slice(path.as_bytes());
        drop(file);
        let file = archive.by_index(i).map_err(|_| INVALID)?;
        let offset = out.len();
        let size = file.size();
        out.extend_from_slice(&(size as u32).to_le_bytes());
        file.take(size+1).read_to_end(&mut out).map_err(|_| INVALID)?;
        if out.len() - offset - 4 != size as usize { return Err(INVALID); }
    }
    Ok(word.then_some(out))
}

// Count the bounding rectangle, including sparse rows, before growing output.
fn area(row: usize, width: usize, budget: usize) -> Result<usize> {
    if width == 0 || width > 256 || row >= budget / width {
        return Err(TOO_LARGE);
    }
    Ok((row + 1) * width)
}

fn xls(bytes: &[u8], notice: &mut &'static str) -> Result<Vec<Table>> {
    let mut book = Xls::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    let mut tables = Vec::new();
    let mut budget = 2_000_000;
    for name in book.sheet_names() {
        let range = book.worksheet_range(&name).map_err(|_| INVALID)?;
        let Some((last, col)) = range.end() else {
            continue;
        };
        budget -= area(last as usize, col as usize + 1, budget)?;
        let (top, left) = range.start().ok_or(INVALID)?;
        let mut rows = Vec::with_capacity(last as usize + 1);
        rows.resize_with(top as usize, Vec::new);
        for values in range.rows() {
            let mut row = Vec::with_capacity(values.iter().rposition(|v| !matches!(v, Data::Empty))
                .map_or(0, |i| left as usize + i + 1));
            for (i, value) in values.iter().enumerate() {
                if matches!(value, Data::Empty) { continue; }
                // XLS exposes typed values but not the original numeric format mask.
                if matches!(value, Data::Int(_) | Data::Float(_) | Data::DateTime(_)) {
                    *notice = CHECK_FORMAT;
                }
                row.resize_with(left as usize + i, String::new);
                row.push(display(value, "", notice));
            }
            rows.push(row);
        }
        tables.push(Table { name, rows });
    }
    Ok(tables)
}

fn xlsx(bytes: &[u8], notice: &mut &'static str) -> Result<Vec<Table>> {
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    let mut tables = Vec::new();
    let mut budget = 2_000_000;
    for name in book.sheet_names() {
        let mut reader = book.worksheet_cells_reader(&name).map_err(|_| INVALID)?;
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut width = 0;
        while let Some((cell, id)) = reader.next_cell_with_style_id().map_err(|_| INVALID)? {
            if matches!(cell.get_value(), DataRef::Empty) {
                continue;
            }
            let (r, c) = cell.get_position();
            let (r, c) = (r as usize, c as usize);
            width = width.max(c + 1);
            area(r.max(rows.len().saturating_sub(1)), width, budget)?;
            if r >= rows.len() {
                rows.resize_with(r + 1, Vec::new);
            }
            let row = &mut rows[r];
            if c >= row.len() {
                row.resize_with(c + 1, String::new);
            }
            let fmt = reader
                .styles()
                .get(id)
                .and_then(|s| s.number_format.as_ref())
                .map_or("", |n| n.format_code.as_str());
            row[c] = match cell.get_value() {
                DataRef::SharedString(s) => s.trim().to_owned(),
                DataRef::String(s) => s.trim().to_owned(),
                value => display(&Data::from(value.clone()), fmt, notice),
            };
        }
        if rows.is_empty() {
            continue;
        }
        budget -= rows.len() * width;
        // Missing trailing cells stay implicit, including on very sparse sheets.
        tables.push(Table { name, rows });
    }
    Ok(tables)
}

// Preserve common quiz codes (001), fixed decimals and percentages.
fn display(value: &Data, fmt: &str, notice: &mut &'static str) -> String {
    match value {
        Data::String(s) => s.trim().to_owned(),
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Data::Error(_) | Data::Empty => String::new(),
        Data::DateTime(date) if fmt.eq_ignore_ascii_case("yyyy-mm-dd") => {
            let (y, m, d, ..) = date.to_ymd_hms_milli();
            format!("{y:04}-{m:02}-{d:02}")
        }
        Data::DateTime(date) => {
            *notice = CHECK_FORMAT;
            date.to_string()
        }
        Data::Float(n) if !fmt.is_empty() && !fmt.eq_ignore_ascii_case("general") => {
            let pattern = fmt.strip_suffix('%').unwrap_or(fmt);
            let (whole, decimal) = pattern.split_once('.').unwrap_or((pattern, ""));
            if whole.is_empty()
                || pattern.len() > 24
                || !whole.bytes().chain(decimal.bytes()).all(|c| c == b'0')
            {
                *notice = CHECK_FORMAT;
                return n.to_string();
            }
            let percent = pattern != fmt;
            let n = if percent { n * 100.0 } else { *n };
            let width = pattern.len() + usize::from(n.is_sign_negative());
            let precision = decimal.len();
            let mut s = format!("{n:0width$.precision$}");
            if percent {
                s.push('%');
            }
            s
        }
        Data::Int(n) => n.to_string(),
        Data::Float(n) => n.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
    }
}

fn read_u16(bytes: &[u8], at: usize) -> Result<u16> {
    let data = bytes.get(at..at + 2).ok_or(INVALID)?;
    Ok(u16::from_le_bytes([data[0], data[1]]))
}

fn read_u32(bytes: &[u8], at: usize) -> Result<usize> {
    let data = bytes.get(at..at + 4).ok_or(INVALID)?;
    Ok(u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize)
}

// Word 97–2003: follow the main story's piece table, ignoring deleted text.
fn legacy_text(bytes: &[u8]) -> Result<String> {
    // Match Calamine's CompoundFile<&mut Cursor<&[u8]>> for XLS and XLSX.
    let mut reader = Cursor::new(bytes);
    let mut doc = cfb::CompoundFile::open(&mut reader).map_err(|_| INVALID)?;
    let mut stream = |name: &str| -> Result<Vec<u8>> {
        let mut input = doc.open_stream(name).map_err(|_| INVALID)?;
        if input.len() > bytes.len() as u64 {
            return Err(INVALID);
        }
        let mut data = Vec::with_capacity(input.len() as usize);
        input.read_to_end(&mut data).map_err(|_| INVALID)?;
        Ok(data)
    };
    let word = stream("WordDocument")?;
    let flags = read_u16(&word, 10)?;
    if read_u16(&word, 0)? != 0xa5ec || flags & 0x0100 != 0 || read_u16(&word, 2)? < 0xc1 {
        return Err(INVALID);
    }
    let table = stream(if flags & 0x200 != 0 { "1Table" } else { "0Table" })?;
    let total = read_u32(&word, 76)?;
    if total > 8_000_000 {
        return Err(INVALID);
    }
    let offset = read_u32(&word, 418)?;
    let size = read_u32(&word, 422)?;
    decode_pieces(&word, &table, offset, size, total)
}

fn decode_pieces(word: &[u8], table: &[u8], offset: usize, size: usize, total: usize) -> Result<String> {
    let mut clx = table
        .get(offset..)
        .and_then(|s| s.get(..size))
        .ok_or(INVALID)?;
    while clx.first() == Some(&1) {
        clx = clx.get(3 + read_u16(clx, 1)? as usize..).ok_or(INVALID)?;
    }
    if clx.first() != Some(&2) {
        return Err(INVALID);
    }
    let len = read_u32(clx, 1)?;
    let plc = clx[5..].get(..len).ok_or(INVALID)?;
    if len < 16 || (len - 4) % 12 != 0 {
        return Err(INVALID);
    }
    let count = (len - 4) / 12;
    let mut pos = 0;
    let mut text = String::new();
    for i in 0..count {
        if pos == total {
            break;
        }
        let end = read_u32(plc, 4 * i + 4)?.min(total);
        if read_u32(plc, 4 * i)? != pos || end <= pos {
            return Err(INVALID);
        }
        let fc = read_u32(plc, (count + 1) * 4 + i * 8 + 2)?;
        let compressed = fc & 0x40000000 != 0;
        let start = (fc & 0x3fffffff) / if compressed { 2 } else { 1 };
        let size = (end - pos) * if compressed { 1 } else { 2 };
        let part = word.get(start..start + size).ok_or(INVALID)?;
        let encoding = if compressed {
            encoding_rs::WINDOWS_1252
        } else {
            encoding_rs::UTF_16LE
        };
        text.push_str(&encoding.decode_without_bom_handling(part).0);
        pos = end;
    }
    if pos != total {
        return Err(INVALID);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn bounded_stream_and_file_types() {
        assert_eq!(read("a.xls", &[][..]).err(), Some("文件为空"));
        assert!(read("a.txt", std::io::repeat(1)).is_err());
        for bytes in [&b"1.\xbc\xd7(\xb6\xd4)"[..], &b"\xff\xfe1\0.\0\x32\x75(\0\xf9\x5b)\0"[..]] {
            let Opened::Ready(s) = read("a.txt", bytes).unwrap() else { panic!() };
            assert_eq!(s.recognize(-1,-1,&[]).unwrap()[0].key, Some(0));
        }
        assert!(read("a.XLSX", &b"invalid"[..]).is_err());
        let Opened::Ready(s) = read("a.txt", "单选题".as_bytes()).unwrap() else { panic!() };
        assert_eq!(s.initial().err(), Some("没有读到题目文字，扫描件请先转成文字"));
    }

    #[test]
    fn docx_packet_only_contains_recognition_inputs() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for path in ["word/styles.xml", "word/document.xml", "word/media/p.png"] {
            zip.start_file(path, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"x").unwrap();
        }
        let data = zip.finish().unwrap().into_inner();
        let Opened::Word(packet) = read("q.docx", &data[..]).unwrap() else { panic!() };
        let mut expected = vec![0];
        for field in ["q.docx", "word/document.xml", "x", "word/media/p.png", "x"] {
            expected.extend_from_slice(&(field.len() as u32).to_le_bytes());
            expected.extend_from_slice(field.as_bytes());
        }
        assert_eq!(packet, expected);
    }

    #[test]
    fn word_images_follow_the_question_through_edits_and_practice() {
        use crate::{Action, Review, Store};
        let image = "data:image/png;base64,AA==";
        let source = Source::word(Word {
            paragraphs: vec!["1.【判断】示意图\n\x1a0\x1a\n答案：对\n2.缺图【图片未读取】\n答案：错\n3.坏图\x1a1\x1a\n答案：对\n4.两张图\x1a0\x1a\x1a0\x1a\n答案：对".into()],
            tables: vec![], images: vec![image.into(), "data:image/svg+xml;base64,AA==".into()],
        }).unwrap();
        let entries = source.initial().unwrap().1.unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].draft.stem, "示意图");
        assert!(Arc::ptr_eq(entries[0].draft.image.as_ref().unwrap(), &source.images[0]));
        assert!(entries[1..].iter().all(|e| e.key.is_none()));
        let mut review = Review::new(entries);
        assert!(review.edit(0, recognition::Draft::default()).is_err());
        review.edit(0, recognition::Draft { stem:"修改后".into(), answer:"对".into(), ..Default::default() }).unwrap();
        let mut db = Store::open(":memory:").unwrap();
        review.save(&mut db, "图示", true).unwrap();
        let card = db.practice(1, "ordered", Action::Open).unwrap().unwrap();
        assert_eq!(serde_json::to_value(card).unwrap()["image"], image);
    }

    #[test]
    fn mapping_limits_long_cells_without_truncating_questions() {
        let stem = "电💡".repeat(100);
        let source = Source::pasted(format!("题干\t答案\n{stem}\t对")).unwrap();
        let (view, entries) = source.initial().unwrap();
        assert_eq!(view.tables[0].header.samples[0][0].chars().count(), 80);
        assert_eq!(entries.unwrap()[0].draft.stem, stem);
    }

    #[test]
    fn initial_preview_respects_sparse_and_ambiguous_mappings() {
        let source = Source::pasted("题目\t空列\t选项\t答案\n甲\t\tA.甲 B.乙\tB".into()).unwrap();
        let (view, entries) = source.initial().unwrap();
        let samples = &view.tables[0].header.samples;
        assert_eq!(samples[0], ["甲"]);
        assert!(samples[1].is_empty());
        assert_eq!(samples[3], ["B"]);
        assert_eq!(entries.unwrap()[0].key, Some(1));
        let source = Source::pasted("题目\t答案\t正确答案\n甲\t对\t错".into()).unwrap();
        assert!(source.initial().unwrap().1.is_none());
        let source = Source::pasted("1. 乙（对）".into()).unwrap();
        assert_eq!(source.initial().unwrap().1.unwrap()[0].key, Some(0));
    }

    #[test]
    fn distinguish_pasted_tables_from_prose() {
        let table = Source::pasted("甲题\t甲\t乙\tB\n乙题\t丙\t丁\tA".into()).unwrap();
        assert_eq!(table.preview().tables[0].header.row, -1);
        let text = Source::pasted("1. 甲题\tA.甲\tB.乙\t答案：B\n2. 乙题\tA.丙\tB.丁\t答案：A".into()).unwrap();
        assert!(text.preview().tables.is_empty());
        assert_eq!(text.recognize(-1,-1,&[]).unwrap().len(),2);
    }

    #[test]
    fn limit_sparse_rows_and_preserve_common_formats() {
        assert_eq!(area(9999, 200, 2_000_000), Ok(2_000_000));
        assert!(area(10000, 200, 2_000_000).is_err());
        assert!(area(0, 257, 2_000_000).is_err());
        let mut notice = "";
        assert_eq!(display(&Data::Float(1.0), "000", &mut notice), "001");
        assert_eq!(display(&Data::Float(0.5), "0%", &mut notice), "50%");
        assert_eq!(display(&Data::Float(1.0), "0.00", &mut notice), "1.00");
        assert_eq!(notice, "");
        assert_eq!(display(&Data::Float(1.0), "0.0E+00", &mut notice), "1");
        assert_eq!(notice, CHECK_FORMAT);
    }

    // A compressed western piece followed by UTF-16 Chinese text.
    fn doc(encrypted: bool, offset: u32) -> Vec<u8> {
        let mut word = vec![0; 524];
        word[..4].copy_from_slice(&[0xec, 0xa5, 0xc1, 0]);
        word[11] = if encrypted { 3 } else { 2 };
        word[76] = 4;
        word[422] = 33;
        word[512..514].copy_from_slice(b"A.");
        word[516..518].copy_from_slice(&('答' as u16).to_le_bytes());
        word[518..520].copy_from_slice(&('案' as u16).to_le_bytes());
        word[520..524].copy_from_slice(b"junk");
        let mut table = vec![0; 33];
        table[0] = 2;
        table[1] = 28;
        table[9] = 2;
        table[13] = 6;
        table[19..23].copy_from_slice(&0x40000400u32.to_le_bytes());
        table[27..31].copy_from_slice(&offset.to_le_bytes());
        let mut doc = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        doc.create_stream("WordDocument")
            .unwrap()
            .write_all(&word)
            .unwrap();
        doc.create_stream("1Table")
            .unwrap()
            .write_all(&table)
            .unwrap();
        doc.into_inner().into_inner()
    }

    #[test]
    fn only_read_active_word_pieces_and_reject_invalid_files() {
        let Opened::Ready(s) = read("a.doc", &doc(false, 516)[..]).unwrap() else { panic!() };
        assert_eq!(s.text, "A.答案");
        assert!(legacy_text(&doc(true, 516)).is_err());
        assert!(legacy_text(&doc(false, 4096)).is_err());
        assert!(read("a.xlsx", &b"PK\x03\x04"[..]).is_err());
        assert!(read("a.xls", &b"truncated"[..]).is_err());
    }
}
