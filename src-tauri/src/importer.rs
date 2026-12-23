use super::{run_task, Arc, Database, DbReply, InvokeResponseBody, IpcResponse, Mutex, State};
use bubei_core::{recognition::Draft, Filter, Opened, Review, Source, Word};

#[derive(Default)]
struct Staged {
    revision: u32,
    source: Option<Source>,
    review: Review,
}

impl Staged {
    fn replace(&mut self, source: Option<Source>, review: Review) {
        self.revision = self.revision.wrapping_add(1);
        self.source = source;
        self.review = review;
    }

    fn page(&self, filter: Filter, page: usize) -> DbReply {
        (self.revision, self.review.page(filter, page)).body().map_err(|_| RETRY)
    }
}

#[derive(Default)]
pub struct Session(Arc<Mutex<Staged>>);

const RETRY: &str = "请重新选择题库";

#[tauri::command]
pub async fn open_source(
    window: tauri::WebviewWindow, session: State<'_, Session>,
    paste: Option<String>, word: Option<Word>,
) -> DbReply {
    let slot = Arc::clone(&session.0);
    run_task(Box::new(move || {
        let (name, source) = if let Some(text) = paste {
            ("粘贴题库".to_owned(), Source::pasted(text)?)
        } else if let Some(doc) = word {
            (String::new(), Source::word(doc)?)
        } else {
            let Some((name, file)) = super::picker::open(window)? else {
                return Ok(InvokeResponseBody::Json("null".into()));
            };
            match bubei_core::read_source(&name, file)? {
                Opened::Word(bytes) => return Ok(InvokeResponseBody::Raw(bytes)),
                Opened::Ready(data) => (name, data),
            }
        };
        let (view, entries) = source.initial()?;
        let review = Review::new(entries.unwrap_or_default());
        let mut staged = slot.lock().map_err(|_| RETRY)?;
        let revision = staged.revision.wrapping_add(1);
        let reply = encoded((name, view, revision, review.page(Filter::All, 0)))?;
        let keep = source.has_tables();
        staged.replace(keep.then_some(source), review);
        Ok(reply)
    })).await
}

// Every mutating request returns a new revision. A delayed request from an
// earlier mapping, edit or component cannot save or clear another preview.
impl Session {
    fn with(&self, revision: u32, op: impl FnOnce(&mut Staged) -> DbReply + Send + 'static)
        -> impl std::future::Future<Output = DbReply> {
        let slot = Arc::clone(&self.0);
        run_task(Box::new(move || {
            let mut staged = slot.lock().map_err(|_| RETRY)?;
            if staged.revision != revision { return Err(RETRY); }
            op(&mut staged)
        }))
    }
}

#[tauri::command]
pub async fn map_columns(session: State<'_, Session>, revision: u32, sheet: usize, row: i32) -> DbReply {
    session.with(revision, move |s| {
        s.source.as_ref().ok_or(RETRY)?.mapping(sheet,row)?.body().map_err(|_| RETRY)
    }).await
}

#[tauri::command]
pub async fn recognize(
    session: State<'_, Session>, revision: u32, sheet: i32, row: i32, columns: Vec<String>,
) -> DbReply {
    session.with(revision, move |s| {
        let entries = s.source.as_ref().ok_or(RETRY)?.recognize(sheet, row, &columns)?;
        if entries.is_empty() { return Err("没有读到题目文字，扫描件请先转成文字"); }
        s.review = Review::new(entries);
        s.revision = s.revision.wrapping_add(1);
        s.page(Filter::All, 0)
    }).await
}

fn encoded(value: impl IpcResponse) -> DbReply {
    match value.body().map_err(|_| RETRY)? {
        InvokeResponseBody::Json(data) => Ok(InvokeResponseBody::Raw(data.into_bytes())),
        other => Ok(other),
    }
}

#[tauri::command]
pub async fn preview_page(session: State<'_, Session>, revision: u32, filter: Filter, page: usize) -> DbReply {
    session.with(revision, move |s| s.page(filter, page)).await
}

#[tauri::command]
pub async fn edit_entry(
    session: State<'_, Session>, revision: u32, filter: Filter, page: usize, index: usize, draft: Draft,
) -> DbReply {
    session.with(revision, move |s| {
        if let Err(issue) = s.review.edit(index, draft) {
            return issue.body().map_err(|_| RETRY);
        }
        s.revision = s.revision.wrapping_add(1);
        s.page(filter, page)
    }).await
}

#[tauri::command]
pub async fn import_bank(
    db: State<'_, Database>, session: State<'_, Session>, revision: u32, title: String, skip: bool,
) -> DbReply {
    let connection = Arc::clone(&db.0);
    session.with(revision, move |s| {
        {
            let mut store = connection.lock().map_err(|_| RETRY)?;
            s.review.save(&mut store, &title, skip).map_err(super::db_error)?;
        }
        s.replace(None, Review::default());
        Ok(InvokeResponseBody::Json("null".into()))
    }).await
}

#[tauri::command]
pub async fn close_source(session: State<'_, Session>, revision: u32) -> DbReply {
    session.with(revision, |s| {
        s.replace(None, Review::default());
        Ok(InvokeResponseBody::Json("null".into()))
    }).await
}

#[test]
fn stale_requests_cannot_clear_newer_edits() {
    let session = Session::default();
    tauri::async_runtime::block_on(async {
        session.with(0, |s| {
            s.replace(None, Review::default());
            s.page(Filter::All, 0)
        }).await.unwrap();
        assert!(session.with(0, |_| panic!("stale request executed")).await.is_err());
    });
}
