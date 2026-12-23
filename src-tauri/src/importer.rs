use super::{run_task, Arc, DbReply, InvokeResponseBody, IpcResponse, Mutex, State};
use bubei_core::{recognition::{check_draft, Draft}, Opened, Source, Word};

#[derive(Default)]
pub struct Session(Arc<Mutex<Option<Source>>>);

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
        let reply = (name, source.preview()).body().map_err(|_| RETRY)?;
        *slot.lock().map_err(|_| RETRY)? = Some(source);
        Ok(reply)
    })).await
}

impl Session {
    fn with(&self, op: impl FnOnce(&Source) -> DbReply + Send + 'static) -> impl std::future::Future<Output = DbReply> {
        let slot = Arc::clone(&self.0);
        run_task(Box::new(move || {
            let guard = slot.lock().map_err(|_| RETRY)?;
            op(guard.as_ref().ok_or(RETRY)?)
        }))
    }
}

#[tauri::command]
pub async fn map_columns(session: State<'_, Session>, sheet: usize, row: i32) -> DbReply {
    session.with(move |source| source.mapping(sheet,row)?.body().map_err(|_| RETRY)).await
}

#[tauri::command]
pub async fn recognize(session: State<'_, Session>, sheet: i32, row: i32, columns: Vec<String>) -> DbReply {
    session.with(move |source| {
        let entries = source.recognize(sheet, row, &columns)?;
        match entries.body().map_err(|_| RETRY)? {
            InvokeResponseBody::Json(data) => Ok(InvokeResponseBody::Raw(data.into_bytes())),
            other => Ok(other),
        }
    }).await
}

#[tauri::command]
pub fn check_edit(draft: Draft) -> DbReply {
    check_draft(draft).body().map_err(|_| RETRY)
}

#[tauri::command]
pub fn close_source(session: State<'_, Session>) {
    if let Ok(mut slot) = session.0.lock() { *slot = None; }
}
