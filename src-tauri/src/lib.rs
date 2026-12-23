#[cfg(desktop)]
mod desktop;
mod picker;

use bubei_core::{Action, ImportBatch, Preferences, Question, Store};
use std::sync::{Arc, Mutex};
use tauri::ipc::{InvokeResponseBody, IpcResponse};
use tauri::{Manager, State};

type DbReply = Result<InvokeResponseBody, &'static str>;

// One blocking task type for every command, regardless of its arguments or result.
async fn run_task(task: Box<dyn FnOnce() -> DbReply + Send>) -> DbReply {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|_| "后台任务未完成，请重试")?
}

#[tauri::command]
async fn pick_source(window: tauri::WebviewWindow) -> DbReply {
    run_task(Box::new(move || {
        let Some((name, file)) = picker::open(window)? else {
            return Ok(InvokeResponseBody::Raw(Vec::new()));
        };
        bubei_core::read_source(&name, file).map(InvokeResponseBody::Raw)
    }))
    .await
}

#[tauri::command]
async fn detect_headers(samples: Vec<Vec<Vec<String>>>) -> DbReply {
    run_task(Box::new(move || {
        let headers: Vec<_> = samples.iter().map(|rows| bubei_core::detect_header(rows)).collect();
        headers.body().map_err(|_| "无法识别表头")
    })).await
}

struct Database(Arc<Mutex<Store>>);

impl Database {
    fn run<T: IpcResponse>(
        &self,
        op: impl FnOnce(&mut Store) -> bubei_core::Result<T> + Send + 'static,
    ) -> impl std::future::Future<Output = DbReply> {
        let connection = Arc::clone(&self.0);
        run_task(Box::new(move || {
            let result = {
                let mut db = connection.lock().map_err(|_| "请重新打开应用")?;
                op(&mut db).map_err(db_error)?
            };
            // Serialize off the UI thread, after releasing the database lock.
            result.body().map_err(|_| "学习记录读取失败，请重试")
        }))
    }
}

fn db_error(err: bubei_core::Error) -> &'static str {
    eprintln!("Database: {err}");
    "无法更新学习记录，请重试"
}

#[test]
fn database_tasks_preserve_json_and_release_lock_on_error() {
    let db = Database(Arc::new(Mutex::new(Store::open(":memory:").unwrap())));
    tauri::async_runtime::block_on(async {
        assert!(db.run(|store| store.select(99)).await.is_err());
        let reply = db.run(|store| store.preferences(None)).await.unwrap();
        assert_eq!(reply.deserialize::<Option<Preferences>>().unwrap(), None);
        let reply = db.run(|_| Ok(vec!["题库", "A\"B"])).await.unwrap();
        assert_eq!(reply.deserialize::<Vec<String>>().unwrap(), ["题库", "A\"B"]);
    });
}

#[tauri::command]
async fn overview(db: State<'_, Database>) -> DbReply {
    db.run(|store| store.overview()).await
}

#[tauri::command]
async fn preferences(db: State<'_, Database>, value: Option<Preferences>) -> DbReply {
    db.run(move |store| store.preferences(value)).await
}

#[derive(Default)]
struct Pending(Mutex<ImportBatch>);

#[tauri::command]
async fn import_bank(
    db: State<'_, Database>,
    pending: State<'_, Pending>,
    title: String,
    rows: Vec<Question>,
    offset: usize,
    complete: bool,
) -> DbReply {
    let ready = pending.0.lock().map_err(|_| "导入失败")?
        .push(&title, rows, offset, complete)?;
    let Some(rows) = ready else {
        return Ok(InvokeResponseBody::Json("null".into()));
    };
    db.run(move |store| store.import(&title, &rows)).await
}

#[tauri::command]
async fn bank_titles(db: State<'_, Database>) -> DbReply {
    db.run(|store| store.titles()).await
}

#[tauri::command]
async fn select_bank(db: State<'_, Database>, bank: i64) -> DbReply {
    db.run(move |store| store.select(bank)).await
}

#[tauri::command]
async fn remove_bank(db: State<'_, Database>, bank: i64, title: String) -> DbReply {
    db.run(move |store| store.remove(bank, &title)).await
}

#[tauri::command]
async fn set_favorite(
    db: State<'_, Database>, bank: i64, mode: String, id: i64, favorite: bool,
) -> DbReply {
    db.run(move |store| store.set_favorite(bank, &mode, id, favorite)).await
}

#[tauri::command]
async fn answer_sheet(db: State<'_, Database>, bank: i64, mode: String) -> DbReply {
    db.run(move |store| store.answer_sheet(bank, &mode).map(tauri::ipc::Response::new)).await
}

#[tauri::command]
async fn practice(
    bank: i64,
    db: State<'_, Database>,
    mode: String,
    action: Action,
) -> DbReply {
    db.run(move |store| store.practice(bank, &mode, action)).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(picker::plugin());
    builder
        .manage(Pending::default())
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            #[cfg(windows)]
            let dir = std::env::current_exe()?
                .parent()
                .filter(|base| base.join("portable.flag").is_file())
                .map(|base| base.join("data"))
                .unwrap_or(dir);
            std::fs::create_dir_all(&dir)?;
            let db = Store::open(dir.join("study.sqlite3"))?;
            app.manage(Database(Arc::new(Mutex::new(db))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            preferences,
            #[cfg(desktop)]
            desktop::save_template,
            pick_source,
            detect_headers,
            import_bank,
            bank_titles,
            select_bank,
            remove_bank,
            set_favorite,
            answer_sheet,
            practice,
            #[cfg(desktop)]
            desktop::window_scale
        ])
        .run(tauri::generate_context!())
        .expect("应用启动失败");
}
