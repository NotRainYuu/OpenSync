//! 同一份代码编译三次：安装程序、便携版、卸载程序。里面带着什么由 `scripts/package.mjs` 用环境变量给。
use std::path::PathBuf;

fn main() {
    for k in ["OPENSYNC_KIND", "OPENSYNC_PAYLOAD", "OPENSYNC_BUILD"] {
        println!("cargo:rerun-if-env-changed={k}");
    }
    println!("cargo:rerun-if-changed=../assets/opensync.ico");
    let kind = std::env::var("OPENSYNC_KIND").unwrap_or_else(|_| "setup".into());
    // 平常编译和测试时里面是空的
    let payload = std::env::var("OPENSYNC_PAYLOAD").map(PathBuf::from).unwrap_or_else(|_| {
        let f = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("empty");
        std::fs::write(&f, []).unwrap();
        f
    });
    println!("cargo:rerun-if-changed={}", payload.display());
    println!("cargo:rustc-env=PAYLOAD={}", payload.display());
    println!("cargo:rustc-env=KIND={kind}");
    println!("cargo:rustc-env=BUILD={}", std::env::var("OPENSYNC_BUILD").unwrap_or_else(|_| "dev".into()));
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let name = match kind.as_str() {
        "portable" => "OpenSync Portable",
        "uninstall" => "OpenSync Uninstall",
        _ => "OpenSync Setup",
    };
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../assets/opensync.ico").set("ProductName", "OpenSync").set("FileDescription", name).set("LegalCopyright", "Copyright (C) 2026 NotRainYuu, AGPL-3.0").set_manifest(MANIFEST);
    r.compile().expect("the Windows SDK is needed for the manifest");
}

/// 不要管理员权限。没有这一段，名字里有 setup 的程序 Windows 会自己去要
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>"#;
