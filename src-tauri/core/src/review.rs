//! Staged questions never enter the database until the user confirms the import.
use crate::{banks, recognition::{check_draft, Draft, Entry}, Store};
use serde::{Deserialize, Serialize};

const PAGE_SIZE: usize = 5;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter { All, Issue, Warning }

#[derive(Default)]
pub struct Review {
    entries: Vec<Entry>,
    issues: Vec<usize>,
    warnings: Vec<usize>,
    counts: [usize; 3],
}

#[derive(Serialize)]
pub struct Page<'a> {
    total: usize,
    issues: usize,
    warnings: usize,
    counts: [usize; 3],
    filter: Filter,
    page: usize,
    pages: usize,
    rows: Vec<(usize, &'a Entry)>,
}

fn kind_index(entry: &Entry) -> usize {
    match entry.draft.kind.as_str() {
        "单选题" => 0, "多选题" => 1, _ => 2,
    }
}

impl Review {
    pub fn new(entries: Vec<Entry>) -> Self {
        let mut review = Self { entries, ..Self::default() };
        for (i, entry) in review.entries.iter().enumerate() {
            if entry.key.is_none() {
                review.issues.push(i);
                continue;
            }
            review.counts[kind_index(entry)] += 1;
            if !entry.warning.is_empty() { review.warnings.push(i); }
        }
        review
    }

    // Stable source indices survive filtering and page changes. When the final
    // issue disappears, move to the previous page or back to the full list.
    pub fn page(&self, filter: Filter, page: usize) -> Page<'_> {
        let subset = match filter {
            Filter::All => None,
            Filter::Issue => Some(&self.issues),
            Filter::Warning => Some(&self.warnings),
        };
        let total = self.entries.len();
        let (filter, page, subset) = match subset {
            Some(ids) if ids.is_empty() => (Filter::All, 0, None),
            _ => (filter, page, subset),
        };
        let len = subset.map_or(total, Vec::len);
        let pages = len.div_ceil(PAGE_SIZE);
        let page = page.min(pages.saturating_sub(1));
        let start = page * PAGE_SIZE;
        let rows = (start..len.min(start + PAGE_SIZE)).map(|n| {
            let index = subset.map_or(n, |ids| ids[n]);
            (index, &self.entries[index])
        }).collect();
        Page {
            total, issues: self.issues.len(), warnings: self.warnings.len(),
            counts: self.counts, filter, page, pages, rows,
        }
    }

    pub fn edit(&mut self, index: usize, draft: Draft) -> Result<(), String> {
        let old = self.entries.get_mut(index).ok_or("该题目已失效")?;
        let mut next = check_draft(draft);
        if next.key.is_none() { return Err(next.issue); }
        // Only valid edits reach here. Keep filtered pages in source order.
        if old.key.is_some() {
            self.counts[kind_index(old)] -= 1;
        } else {
            let pos = self.issues.binary_search(&index).map_err(|_| "该题目已失效")?;
            self.issues.remove(pos);
        }
        self.counts[kind_index(&next)] += 1;
        let was_warned = old.key.is_some() && !old.warning.is_empty();
        if was_warned != !next.warning.is_empty() {
            match self.warnings.binary_search(&index) {
                Ok(pos) => { self.warnings.remove(pos); }
                Err(pos) => self.warnings.insert(pos, index),
            }
        }
        next.draft.source = std::mem::take(&mut old.draft.source);
        next.draft.image = old.draft.image.take();
        *old = next;
        Ok(())
    }

    pub fn save(&self, db: &mut Store, title: &str, skip: bool) -> crate::Result<()> {
        if !skip && !self.issues.is_empty() { return Err(crate::Error::InvalidQuery); }
        let rows = self.entries.iter().filter_map(|entry| {
            let draft = &entry.draft;
            Some(banks::Row {
                kind: &draft.kind, stem: &draft.stem, choices: &draft.choices,
                answer: entry.key?, explanation: &draft.explanation, image: draft.image.as_deref(),
            })
        });
        banks::insert(&mut db.conn, title, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recognition::recognize_text;

    fn draft(answer: &str) -> Draft {
        Draft { stem: "修改后".into(), answer: answer.into(), ..Draft::default() }
    }

    #[test]
    fn filtered_pages_edit_original_rows_and_keep_invalid_edits_out() {
        let text: String = (1..=12).map(|i| if i % 2 == 0 {
            format!("{i}. 缺少答案？ A.甲 B.乙\n")
        } else { format!("{i}. 正确（对）\n") }).collect();
        let mut review = Review::new(recognize_text(&text).unwrap());
        let first = review.page(Filter::All, 0);
        assert_eq!((first.rows.len(), first.pages, first.issues), (5,3,6));
        let index = review.page(Filter::Issue, 1).rows[0].0;
        assert_eq!(index, 11);
        assert!(review.edit(index, draft("")).is_err());
        assert_eq!(review.page(Filter::Issue, 1).rows[0].0, 11);
        review.edit(index, draft("错")).unwrap();
        let last = review.page(Filter::Issue, 1);
        assert_eq!((last.page,last.issues,last.counts), (0,5,[0,0,7]));
        for i in (1..10).step_by(2) { review.edit(i, draft("对")).unwrap(); }
        let page = review.page(Filter::Issue, 0);
        assert!(matches!(page.filter, Filter::All));
        assert_eq!(page.counts, [0,0,12]);
        assert_eq!(review.page(Filter::All, usize::MAX).rows[1].1.draft.source, "第 12 行");
    }

    #[test]
    fn edits_match_a_fresh_index() {
        let mut review = Review::new((0..6).map(|_| check_draft(draft(""))).collect());
        // An unresolved picture can invalidate a question after duplicate detection.
        review.entries[4].warning = "选项文字重复";
        for (i, duplicate) in [(4,true), (0,true), (2,true), (2,false), (1,false), (1,true)] {
            let mut edit = draft("错");
            if duplicate {
                edit.answer = "B".into();
                edit.choices = vec!["甲".into(), "甲".into()];
            }
            review.edit(i, edit).unwrap();
            let rebuilt = Review::new(std::mem::take(&mut review.entries));
            assert_eq!(review.counts, rebuilt.counts);
            assert_eq!(review.issues, rebuilt.issues);
            assert_eq!(review.warnings, rebuilt.warnings);
            review = rebuilt;
        }
    }

    #[test]
    fn commit_requires_consent_and_preserves_drafts_on_failure() -> crate::Result<()> {
        let mut db = Store::open(":memory:")?;
        let mut review = Review::new(recognize_text("1. 甲（对）\n2. 乙？ A.甲 B.乙\n3. 丙？ A.甲 B.甲\n答案：B").unwrap());
        assert_eq!(review.page(Filter::Warning, 0).rows[0].0, 2);
        assert!(review.save(&mut db,"甲",false).is_err());
        assert!(db.overview()?.is_empty());
        review.save(&mut db,"甲",true)?;
        assert_eq!(db.overview()?[0].total,2);
        review.edit(1, draft("错")).unwrap();
        assert!(review.save(&mut db,"甲",false).is_err());
        review.save(&mut db,"乙",false)?;
        assert_eq!(db.overview()?[0].total,3);
        let answer: i64 = db.conn.query_row("SELECT answer FROM questions WHERE stem='修改后'",[],|r| r.get(0))?;
        assert_eq!(answer,1);
        assert!(Review::default().save(&mut db,"空",true).is_err());
        assert_eq!(db.overview()?.len(),2);
        Ok(())
    }
}
