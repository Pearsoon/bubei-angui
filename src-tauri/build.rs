fn main() {
    println!("cargo:rerun-if-env-changed=BUBEI_LINK_MAP");
    if let Ok(path) = std::env::var("BUBEI_LINK_MAP") {
        match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
            Ok("android") => println!("cargo:rustc-link-arg-cdylib=-Wl,-Map={path}"),
            Ok("windows") => println!("cargo:rustc-link-arg-bin=bubei-angui=/MAP:{path}"),
            _ => {}
        }
    }
    // Android API 23+ supports packed relocations; our minimum is API 26.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,--pack-dyn-relocs=android,--icf=safe");
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rustc-link-arg-bin=bubei-angui=/OPT:REF,ICF=5");
    }
    // Older GNU windres cannot read a UTF-8 path in a resource file.
    println!("cargo:rerun-if-env-changed=BUBEI_WIN_ICON");
    let mut attrs = tauri_build::Attributes::new();
    if let Some(icon) = std::env::var_os("BUBEI_WIN_ICON") {
        attrs = attrs.windows_attributes(tauri_build::WindowsAttributes::new().window_icon_path(icon));
    }
    tauri_build::try_build(attrs).expect("Tauri build failed");
}
