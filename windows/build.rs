//! 把图标、名字和版本号写进 OpenSync.exe，资源管理器和任务栏里就能看到。
fn main() {
    println!("cargo:rerun-if-changed=assets/opensync.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/opensync.ico").set("ProductName", "OpenSync").set("FileDescription", "OpenSync").set("OriginalFilename", "OpenSync.exe").set("LegalCopyright", "Copyright (C) 2026 NotRainYuu, AGPL-3.0");
    // 没装 Windows SDK 时少一个图标，不该让整个程序编译不了
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon in the exe: {e}");
    }
}
