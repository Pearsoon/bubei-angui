use std::fs::File;

type Selection = Result<Option<(String, File)>, &'static str>;
const FAILED: &str = "文件读取失败，请重新选择本地文件";

#[cfg(not(target_os = "android"))]
pub fn open(window: tauri::WebviewWindow) -> Selection {
    let Some(path) = rfd::FileDialog::new()
        .set_parent(&window)
        .add_filter("题库", &["xlsx", "xls", "docx", "doc", "csv", "txt"])
        .pick_file()
    else {
        return Ok(None);
    };
    let name = path.file_name().ok_or(FAILED)?.to_string_lossy().into_owned();
    Ok(Some((name, File::open(path).map_err(|_| FAILED)?)))
}

#[cfg(target_os = "android")]
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri::Manager;
    tauri::plugin::Builder::new("picker")
        .setup(|app, api| {
            app.manage(api.register_android_plugin("app.bubei.angui", "PickerPlugin")?);
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
pub fn open(window: tauri::WebviewWindow) -> Selection {
    use std::os::fd::FromRawFd;
    use tauri::Manager;
    #[derive(serde::Deserialize)]
    struct Picked {
        fd: Option<i32>,
        name: Option<String>,
    }
    let picked: Picked = window
        .state::<tauri::plugin::PluginHandle<tauri::Wry>>()
        .run_mobile_plugin("pick", ())
        .map_err(|_| FAILED)?;
    let Some(fd) = picked.fd.filter(|fd| *fd >= 0) else {
        return Ok(None);
    };
    // PickerPlugin transfers ownership with detachFd; File closes it on every exit.
    let file = unsafe { File::from_raw_fd(fd) };
    Ok(Some((picked.name.ok_or(FAILED)?, file)))
}
