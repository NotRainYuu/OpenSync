//! 服务器在「云上」、这个程序在电脑上，真的走一遍：浏览器开在这台电脑的后台；写代码交给装好的 OpenCode。
//! 要装 Node、Chrome 和 OpenCode，还要能上网，所以平时不跑：`cargo test --test far_real -- --ignored`
//! 服务器真的在云上时：在那边跑 far-play.mts，文件夹写这台电脑上的 FAR_HOME 里的 proj，用隧道接过来，再设 `FAR_SERVER=http://127.0.0.1:端口`
mod common;
#[path = "common/server.rs"]
mod server;

use std::time::{Duration, Instant};

use opensync::core::client::{Client, Server};
use opensync::core::*;
use opensync::ui::theme::Look;
use common::*;
use synex_ui::prelude::{Key, Modifiers};

struct Node(std::process::Child);
impl Drop for Node {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}
fn wait(s: &mut Stage, long: u64, what: &str, ok: impl Fn(&Stage) -> bool) {
    let begun = Instant::now();
    while !ok(s) {
        let last: Vec<String> = s.app.store.state.items.iter().rev().take(4).map(|i| format!("{:?} {} {:?}", i.kind, i.text, i.card)).collect();
        assert!(begun.elapsed() < Duration::from_secs(long), "等不到：{what}\n{:?}\n{last:#?}", s.app.store.state.run);
        std::thread::sleep(Duration::from_millis(30));
        s.run(0.05);
    }
}
fn say(s: &mut Stage, text: &str) {
    s.click("发消息");
    s.type_text(text);
    s.key(Modifiers::NONE, Key::Enter);
}
fn said(s: &Stage, t: &str) -> bool {
    s.app.store.state.items.iter().any(|i| i.kind == ItemKind::Agent && i.text.contains(t))
}

#[test]
#[ignore = "要装 Node、Chrome 和 OpenCode"]
fn the_cloud_borrows_this_pc() {
    // 不叫这台电脑的名字，服务器就当自己在别处
    unsafe { std::env::set_var("COMPUTERNAME", "FAR-PC") };
    let cloud = std::env::var("FAR_SERVER").ok();
    let home = match std::env::var_os("FAR_HOME") {
        Some(h) if cloud.is_some() => h.into(),
        _ => std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join(format!("agent-far-test-{}", std::process::id())),
    };
    assert!(!home.exists(), "{} 已经有了", home.display());
    let dir = home.join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.js"), "console.log(1)\n").unwrap();
    std::fs::write(dir.join(".env"), "KEY=abc").unwrap();
    std::fs::write(home.join("outside.txt"), "secret").unwrap();

    let mut _node = None;
    let url = cloud.unwrap_or_else(|| {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../server");
        let node = std::process::Command::new("node").args(["../windows/tests/far-play.mts", &port.to_string()]).arg(&dir).current_dir(at).stdin(std::process::Stdio::null()).spawn();
        _node = Some(Node(node.expect("要先装 Node")));
        format!("http://127.0.0.1:{port}")
    });
    let to = Server { url, token: "uitest".into() };
    let c = Client::new(to.clone());
    let begun = Instant::now();
    while c.call("GET", "/v1/prefs", None).is_err() {
        assert!(begun.elapsed() < Duration::from_secs(15), "服务器没起来");
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut s = Stage::with(opensync::ui::App::with(Store::with_server(to), Look::fixed(true)), WIDE);
    s.app.store.control(false);
    wait(&mut s, 15, "连上，知道服务器在别处", |s| s.app.store.ready && s.app.store.state.pc.away && s.app.store.state.pc.name.is_some());

    // 先在服务器那边开
    s.app.store.work_at("cloud");
    wait(&mut s, 5, "记住了", |s| s.app.store.state.prefs.place == "cloud");
    say(&mut s, "看看例子网站");
    wait(&mut s, 60, "云端看到了网页", |s| said(s, "看到了例子网站"));
    assert!(!s.app.store.state.browser.on_pc);
    let before = s.app.store.state.items.len();

    // 换到这台电脑的后台
    s.app.store.work_at("pc");
    wait(&mut s, 5, "记住了", |s| s.app.store.state.prefs.place == "pc");
    say(&mut s, "看看例子网站");
    wait(&mut s, 60, "看到了网页", |s| s.app.store.state.items[before..].iter().any(|i| i.kind == ItemKind::Agent && i.text.contains("看到了例子网站")));
    assert!(s.app.store.state.browser.on_pc);
    s.rest();
    s.shot("far-browser.png");

    // 写代码交给 OpenCode。先连上这台电脑
    s.app.store.connect("pc", vec!["read".into(), "write".into(), "run".into()], Default::default());
    wait(&mut s, 15, "连上这台电脑", |s| s.app.store.connector("pc").is_some_and(|c| c.status == ConnectorStatus::On) && s.app.store.pc.allow);
    say(&mut s, "改代码");
    wait(&mut s, 15, "弹出卡片", |s| s.has("开始"));
    s.rest();
    s.shot("far-code-ask.png");
    s.click("开始");
    wait(&mut s, 80, "OpenCode 做完", |s| said(s, "结果："));
    // 密钥、文件夹外面、没点过头的命令都不行；改代码、点过头的命令可以
    assert!(said(&s, "结果：拒拒行拒过"), "{:#?}", s.app.store.state.items.last());
    assert_eq!(std::fs::read_to_string(dir.join("a.js")).unwrap(), "console.log(2)\n");
    assert!(!dir.join("b.txt").exists());
    s.rest();
    s.shot("far-code-done.png");
    drop(s);
    std::fs::remove_dir_all(&home).unwrap();
}
