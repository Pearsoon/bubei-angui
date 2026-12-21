fn main() {
    // Older GNU windres cannot read a UTF-8 path in a resource file.
    println!("cargo:rerun-if-env-changed=BUBEI_WIN_ICON");
    let mut attrs = tauri_build::Attributes::new();
    if let Some(icon) = std::env::var_os("BUBEI_WIN_ICON") {
        attrs = attrs.windows_attributes(tauri_build::WindowsAttributes::new().window_icon_path(icon));
    }
    tauri_build::try_build(attrs).expect("Tauri build failed");
}
