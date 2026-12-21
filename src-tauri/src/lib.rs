mod banks;
mod study;

use rusqlite::Connection;
use std::sync::Mutex;
use tauri::{Manager, State};

struct Database(Mutex<Connection>);
impl Database {
    fn run<T>(&self, op: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T, String> {
        let mut db = self.0.lock().map_err(|_| "请重新打开应用")?;
        op(&mut db).map_err(|e| {
            eprintln!("Database: {e}");
            "无法更新学习记录，请重试".into()
        })
    }
}

#[tauri::command]
fn overview(db: State<Database>) -> Result<Vec<banks::Summary>, String> {
    db.run(|conn| banks::overview(conn))
}

#[tauri::command]
fn save_template(app:tauri::AppHandle) -> Result<String,String> {
    use std::io::{ErrorKind,Write};
    let dir=app.path().download_dir().map_err(|_|"无法定位下载目录")?;
    for i in 0..1000 {
        let suffix=if i==0 { String::new() } else {format!(" ({i})")};
        let path=dir.join(format!("不背安规-题库模板{suffix}.xlsx"));
        match std::fs::File::create_new(&path) {
            Ok(mut file)=>{
                file.write_all(include_bytes!("../template.xlsx")).map_err(|_|"模板写入失败")?;
                return Ok(path.display().to_string())
            },
            Err(e) if e.kind()==ErrorKind::AlreadyExists=>continue,
            Err(_)=>break
        }
    }
    Err("无法保存到下载目录，请检查写入权限".into())
}

#[tauri::command]
fn import_bank(
    db: State<Database>,
    title: String,
    rows: Vec<banks::Question>,
) -> Result<(), String> {
    db.run(|conn| banks::import(conn, &title, &rows))
}

#[tauri::command]
fn select_bank(db: State<Database>, bank: i64) -> Result<(), String> {
    db.run(|conn| banks::select(conn, bank))
}

#[tauri::command]
fn rename_bank(
    db: State<Database>,
    bank: i64,
    title: String,
    new_title: String,
) -> Result<(), String> {
    db.run(|conn| banks::rename(conn, bank, &title, &new_title))
}

#[tauri::command]
fn remove_bank(db: State<Database>, bank: i64, title: String) -> Result<(), String> {
    db.run(|conn| banks::remove(conn, bank, &title))
}

#[tauri::command]
fn set_favorite(
    db: State<Database>, bank: i64, mode: String, id: i64, favorite: bool,
) -> Result<(), String> {
    db.run(|conn| study::set_favorite(conn, bank, &mode, id, favorite))
}

#[tauri::command]
fn answer_sheet(db: State<Database>, bank: i64, mode: String) -> Result<Vec<study::SheetItem>, String> {
    db.run(|conn| study::answer_sheet(conn, bank, &mode))
}

#[tauri::command]
fn practice(
    bank: i64,
    db: State<Database>,
    mode: String,
    action: study::Action,
) -> Result<Option<study::Card>, String> {
    db.run(|conn| study::act(conn, bank, &mode, action))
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
    tauri::Builder::default()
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
            app.manage(Database(Mutex::new(db)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            save_template,
            import_bank,
            select_bank,
            rename_bank,
            remove_bank,
            set_favorite,
            answer_sheet,
            practice,
            window_scale
        ])
        .run(tauri::generate_context!())
        .expect("应用启动失败");
}
