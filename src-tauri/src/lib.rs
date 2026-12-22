mod banks;
mod office;
mod picker;
mod study;

use rusqlite::Connection;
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
        office::read(&name, file).map(InvokeResponseBody::Raw)
    }))
    .await
}

struct Database(Arc<Mutex<Connection>>);

impl Database {
    fn run<T: IpcResponse>(
        &self,
        op: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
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

fn db_error(err: rusqlite::Error) -> &'static str {
    eprintln!("Database: {err}");
    "无法更新学习记录，请重试"
}

#[test]
fn database_tasks_preserve_json_and_release_lock_on_error() {
    let db = Database(Arc::new(Mutex::new(Connection::open_in_memory().unwrap())));
    tauri::async_runtime::block_on(async {
        assert!(db.run(|conn| conn.execute_batch("invalid")).await.is_err());
        let reply = db.run(|conn| conn.execute_batch("CREATE TABLE t(id INTEGER)")).await.unwrap();
        reply.deserialize::<()>().unwrap();
        let reply = db.run(|_| Ok(vec!["题库", "A\"B"])).await.unwrap();
        assert_eq!(reply.deserialize::<Vec<String>>().unwrap(), ["题库", "A\"B"]);
    });
}

#[tauri::command]
async fn overview(db: State<'_, Database>) -> DbReply {
    db.run(move |conn| banks::overview(conn)).await
}

#[tauri::command]
fn save_template(app: tauri::AppHandle) -> Result<String, String> {
    use std::io::{ErrorKind, Write};
    let dir = app.path().download_dir().map_err(|_| "无法定位下载目录")?;
    for i in 0..1000 {
        let suffix = if i == 0 { String::new() } else { format!(" ({i})") };
        let path = dir.join(format!("不背安规-题库模板{suffix}.xlsx"));
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                if file.write_all(include_bytes!("../template.xlsx")).is_err() {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err("模板写入失败".into());
                }
                return Ok(path.display().to_string());
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => break,
        }
    }
    Err("无法保存到下载目录，请检查写入权限".into())
}

#[derive(Default)]
struct Pending(Mutex<Vec<banks::Question>>);

#[tauri::command]
async fn import_bank(
    db: State<'_, Database>,
    pending: State<'_, Pending>,
    title: String,
    rows: Vec<banks::Question>,
    offset: usize,
    complete: bool,
) -> DbReply {
    let rows = {
        let mut batch = pending.0.lock().map_err(|_| "导入失败")?;
        if offset == 0 {
            batch.clear();
        }
        if batch.len() != offset || rows.is_empty() || rows.len() > 1024 || offset + rows.len() > 10_000 {
            batch.clear();
            return Err("题目数量异常，请拆分后导入");
        }
        batch.extend(rows);
        if !complete {
            return Ok(InvokeResponseBody::Json("null".into()));
        }
        std::mem::take(&mut *batch)
    };
    db.run(move |conn| banks::import(conn, &title, &rows)).await
}

#[tauri::command]
async fn bank_titles(db: State<'_, Database>) -> DbReply {
    db.run(move |conn| banks::titles(conn)).await
}

#[tauri::command]
async fn select_bank(db: State<'_, Database>, bank: i64) -> DbReply {
    db.run(move |conn| banks::select(conn, bank)).await
}

#[tauri::command]
async fn remove_bank(db: State<'_, Database>, bank: i64, title: String) -> DbReply {
    db.run(move |conn| banks::remove(conn, bank, &title)).await
}

#[tauri::command]
async fn set_favorite(
    db: State<'_, Database>, bank: i64, mode: String, id: i64, favorite: bool,
) -> DbReply {
    db.run(move |conn| study::set_favorite(conn, bank, &mode, id, favorite)).await
}

#[tauri::command]
async fn answer_sheet(db: State<'_, Database>, bank: i64, mode: String) -> DbReply {
    db.run(move |conn| study::answer_sheet(conn, bank, &mode)).await
}

#[tauri::command]
async fn practice(
    bank: i64,
    db: State<'_, Database>,
    mode: String,
    action: study::Action,
) -> DbReply {
    db.run(move |conn| study::act(conn, bank, &mode, action)).await
}

#[cfg(desktop)]
fn resize(window: &tauri::WebviewWindow, percent: u32, initial: bool) -> tauri::Result<u32> {
    let mut scale = percent.clamp(75, 150);
    let monitor = window.current_monitor()?;
    if let Some(monitor) = &monitor {
        let area = monitor
            .work_area()
            .size
            .to_logical::<f64>(monitor.scale_factor());
        let max_pct = ((area.height - 48.0) / 8.0)
            .min((area.width - 24.0) / 4.0)
            .floor() as u32;
        scale = scale.min(max_pct.max(1));
    }
    window.set_size(tauri::LogicalSize::new(4 * scale, 8 * scale))?;
    if initial {
        window.center()?;
    } else if let Some(monitor) = monitor {
        // Keep the user's placement; only move the window if it no longer fits.
        let area = monitor.work_area();
        let size = window.outer_size()?;
        let pos = window.outer_position()?;
        let mut target = pos;
        let right = area.position.x + area.size.width.saturating_sub(size.width) as i32;
        let bottom = area.position.y + area.size.height.saturating_sub(size.height) as i32;
        target.x = pos.x.clamp(area.position.x, right);
        target.y = pos.y.clamp(area.position.y, bottom);
        if target != pos {
            window.set_position(target)?;
        }
    }
    Ok(scale)
}

#[tauri::command]
fn window_scale(window: tauri::WebviewWindow, percent: u32, initial: bool) -> Result<Option<u32>, String> {
    #[cfg(desktop)]
    return resize(&window, percent, initial)
        .map(Some)
        .map_err(|e| e.to_string());
    #[cfg(mobile)]
    {
        let _ = (window, percent, initial);
        Ok(None)
    }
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
            let mut db = Connection::open(dir.join("study.sqlite3"))?;
            study::migrate(&mut db)?;
            app.manage(Database(Arc::new(Mutex::new(db))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            save_template,
            pick_source,
            import_bank,
            bank_titles,
            select_bank,
            remove_bank,
            set_favorite,
            answer_sheet,
            practice,
            window_scale
        ])
        .run(tauri::generate_context!())
        .expect("应用启动失败");
}
