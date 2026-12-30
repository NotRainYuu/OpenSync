//! 操控这台电脑：连着假的服务器，走真的网络。这里不碰键盘鼠标，也不动任何窗口。
mod common;
#[path = "common/server.rs"]
mod server;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use opensync::core::*;
use opensync::ui::Page;
use opensync::ui::theme::Look;
use common::*;
use serde_json::{Value, json};
use server::*;
use synex_ui::prelude::{Background, Fit, Id, Image, Sense, Ui, WindowCommand};

/// 连上服务器、等着派事情。`allow` 是总开关
fn ready(size: (f32, f32), allow: bool, look: Look, items: Vec<Value>) -> (Stage, Fake) {
    let f = Fake::start();
    let mut s = sample();
    s["demo"] = json!(false);
    s["ai"]["configured"] = json!(true);
    if !items.is_empty() {
        s["items"] = Value::Array(items);
    }
    f.reply("/v1/state", 200, s, 0);
    let (mut s, f) = join_as(size, f, look);
    s.app.store.pc.allow = allow;
    s.app.store.control(false);
    until(&mut s, |_| !f.calls.lock().unwrap().is_empty());
    (s, f)
}
fn plain(allow: bool) -> (Stage, Fake) {
    ready(NARROW, allow, Look::fixed(true), vec![])
}
/// 发一件事，等结果
#[track_caller]
fn ask(s: &mut Stage, f: &Fake, id: &str, op: &str, args: Value) -> Value {
    f.job(id, op, args);
    until(s, |_| f.result(id).is_some());
    f.result(id).unwrap()
}
#[track_caller]
fn code(v: &Value) -> &str {
    v["code"].as_str().unwrap_or_else(|| panic!("应该没做成：{v}"))
}
/// 放测试文件的地方，用完删掉
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Folder {
        let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("pc-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Folder(d)
    }
    fn at(&self, p: &str) -> String {
        self.0.join(p).to_string_lossy().into()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn says_who_it_is_and_whether_it_may() {
    let (mut s, f) = plain(false);
    let me = std::env::var("COMPUTERNAME").unwrap();
    assert_eq!(f.calls.lock().unwrap()[0], format!("name={}&allow=0", client::encode(&me)));
    // 开关没开：只能看有哪些窗口
    for (id, op) in [("a", "look"), ("b", "step"), ("c", "read"), ("d", "run"), ("e", "begin"), ("f", "shot")] {
        assert_eq!(code(&ask(&mut s, &f, id, op, json!({ "path": "桌面", "command": "dir" }))), "off", "{op}");
    }
    let w = ask(&mut s, &f, "w", "windows", json!({}));
    assert!(w["ok"] == true && w["value"]["windows"].is_array() && w["value"]["idle"].is_number() && w["value"]["locked"].is_boolean());
    assert!(s.app.store.pc.doing.is_none(), "没允许就不会亮");
    // 拨开：带着新的开关重连一次
    s.app.store.allow_pc(true);
    until(&mut s, |_| f.calls.lock().unwrap().len() == 2);
    assert!(f.calls.lock().unwrap()[1].ends_with("allow=1"));
    assert_eq!(code(&ask(&mut s, &f, "g", "跳舞", json!({}))), "bad", "不认识的事");
    // 断了自己接上
    f.drop_hands();
    until(&mut s, |_| f.calls.lock().unwrap().len() == 3);
    assert!(ask(&mut s, &f, "h", "windows", json!({}))["ok"] == true);
}

#[test]
fn asking_the_person_at_the_computer() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    static UP: AtomicUsize = AtomicUsize::new(0);
    let (mut s, f) = plain(false);
    s.app.rise = |over| {
        UP.fetch_add(over as usize, SeqCst);
        true
    };
    // 被别的窗口挡着：浮上来，不拿走键盘。你正在别处打字，那一下回车不能算同意
    s.h.window.focused = false;
    f.job("a0", "allow", json!({}));
    until(&mut s, |s| s.app.store.pc.asking);
    s.rest();
    assert_eq!(UP.swap(0, SeqCst), 1);
    assert!(!s.h.commands.contains(&WindowCommand::Show));
    f.line(json!({ "id": "a0", "cancel": true }));
    until(&mut s, |s| !s.app.store.pc.asking);
    // 收在时钟旁边：先出来，把键盘还回去了才弹出那个框
    s.h.window.hidden = true;
    f.job("a1", "allow", json!({}));
    until(&mut s, |s| s.app.store.pc.asking);
    s.h.window.hidden = false;
    s.rest();
    assert!(s.h.commands.contains(&WindowCommand::Show), "弹到前面来");
    assert!(UP.load(SeqCst) >= 2, "出来以后再浮一次");
    s.h.window.focused = true;
    s.shot("pc-ask-narrow-dark.png");
    s.click("不允许");
    until(&mut s, |_| f.result("a1").is_some());
    assert_eq!(f.result("a1").unwrap()["value"], json!({ "allowed": false }));
    assert!(!s.app.store.pc.allow && f.calls.lock().unwrap().len() == 1);
    s.rest();
    f.job("a2", "allow", json!({}));
    until(&mut s, |s| s.app.store.pc.asking);
    s.rest();
    s.click("允许");
    until(&mut s, |s| s.app.store.pc.allow && f.calls.lock().unwrap().len() == 2);
    assert_eq!(f.result("a2").unwrap()["value"], json!({ "allowed": true }));
    // 开着就不再问
    assert_eq!(ask(&mut s, &f, "a3", "allow", json!({}))["value"], json!({ "allowed": true }));
    assert!(!s.app.store.pc.asking);
    // 服务器说不用问了
    s.app.store.allow_pc(false);
    until(&mut s, |_| f.calls.lock().unwrap().len() == 3);
    f.job("a4", "allow", json!({}));
    until(&mut s, |s| s.app.store.pc.asking);
    f.line(json!({ "id": "a4", "cancel": true }));
    until(&mut s, |s| !s.app.store.pc.asking);
    assert!(f.result("a4").is_none(), "不用做的不回话");
}

#[test]
fn pressing_connect_here_is_the_yes() {
    let (mut s, f) = plain(false);
    f.reply("/v1/connectors/pc/connect", 200, json!({ "ok": true }), 300);
    s.app.store.connect("pc", vec!["read".into(), "write".into()], Default::default());
    assert_eq!(ask(&mut s, &f, "a", "allow", json!({}))["value"], json!({ "allowed": true }));
    assert!(!s.app.store.pc.asking, "不再弹一次");
    until(&mut s, |s| s.app.store.pc.allow && !s.app.store.connecting.contains_key("pc"));
    // 那一下只算一次
    s.app.store.allow_pc(false);
    until(&mut s, |_| f.calls.lock().unwrap().last().unwrap().ends_with("allow=0") && f.calls.lock().unwrap().len() == 3);
    f.job("b", "allow", json!({}));
    until(&mut s, |s| s.app.store.pc.asking);
}

#[test]
fn stop_means_stop() {
    let (mut s, f) = plain(true);
    let r = ask(&mut s, &f, "b", "begin", json!({ "title": "整理发票" }));
    assert!(r["ok"] == true, "{r}");
    until(&mut s, |s| s.app.store.pc.doing.as_deref() == Some("整理发票"));
    // 正等着的时候按停：马上停手，告诉服务器
    f.reply("/v1/run/stop", 200, json!({}), 700);
    f.job("w", "step", json!({ "do": "wait", "text": "8000" }));
    std::thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    s.app.store.stop_pc();
    until(&mut s, |_| f.result("w").is_some());
    assert!(start.elapsed() < Duration::from_millis(400), "{:?}", start.elapsed());
    assert_eq!(code(&f.result("w").unwrap()), "stopped");
    f.wait("POST", "/v1/run/stop");
    until(&mut s, |s| s.app.store.pc.doing.is_none());
    // 服务器还没回话，已经在路上的也不做
    assert_eq!(code(&ask(&mut s, &f, "x", "stat", json!({ "path": "桌面" }))), "stopped");
    // 它知道了以后，再来的是新的一轮
    std::thread::sleep(Duration::from_millis(700));
    assert!(ask(&mut s, &f, "y", "stat", json!({ "path": "桌面" }))["ok"] == true);
    // 取消的不回话，后面的照做
    f.job("z", "step", json!({ "do": "wait", "text": 8000 }));
    std::thread::sleep(Duration::from_millis(100));
    f.line(json!({ "id": "z", "cancel": true }));
    assert!(ask(&mut s, &f, "end", "end", json!({}))["ok"] == true);
    until(&mut s, |s| s.app.store.pc.doing.is_none());
    assert!(f.result("z").is_none());
    // 做到一半关了开关
    f.job("q", "step", json!({ "do": "wait", "text": 8000 }));
    std::thread::sleep(Duration::from_millis(100));
    s.app.store.allow_pc(false);
    until(&mut s, |_| f.result("q").is_some());
    assert_eq!(code(&f.result("q").unwrap()), "off");
}

#[test]
fn it_waits_while_you_use_the_computer() {
    let (mut s, f) = plain(true);
    ask(&mut s, &f, "b", "begin", json!({ "title": "办事" }));
    s.app.store.touch_pc();
    // 窗口编号是假的：等你停手以后才会去看，才发现没有
    f.job("a", "step", json!({ "do": "focus", "text": "1.1" }));
    let start = Instant::now();
    until(&mut s, |s| s.app.store.pc.paused);
    assert!(f.result("a").is_none());
    until(&mut s, |_| f.result("a").is_some());
    assert!(start.elapsed() > Duration::from_millis(1500), "停手两秒才接着");
    assert_eq!(code(&f.result("a").unwrap()), "gone");
    until(&mut s, |s| !s.app.store.pc.paused);
}

#[test]
fn files_come_and_go() {
    let (mut s, f) = plain(true);
    let d = Folder::new("files");
    let mut n = 0;
    let mut go = |op: &str, args: Value| {
        n += 1;
        ask(&mut s, &f, &format!("f{n}"), op, args)
    };
    let file = |what: &str, path: &str, more: Value| {
        let mut v = json!({ "do": what, "path": path });
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let a = d.at(r"笔记\清单.txt");
    assert_eq!(go("stat", json!({ "path": a }))["value"]["exists"], false);
    assert_eq!(go("file", file("write", &a, json!({ "text": "牛奶\n鸡蛋" })))["value"]["path"], json!(a));
    assert_eq!(go("file", file("append", &a, json!({ "text": "\n面包" })))["ok"], true);
    let r = go("read", json!({ "path": a }));
    assert_eq!((&r["value"]["name"], &r["value"]["data"]), (&json!("清单.txt"), &json!("54mb5aW2Cum4oeibiwrpnaLljIU=")));
    // 老的那份进了回收站，新的在
    let w = go("file", file("write", &a, json!({ "text": "只要牛奶" })));
    assert!(w["ok"] == true && std::fs::read_to_string(&a).unwrap() == "只要牛奶", "{w}");
    assert_eq!(std::fs::read_dir(d.at("笔记")).unwrap().count(), 1, "旁边没有剩下的临时文件");
    let b = d.at(r"归档\2026\清单.txt");
    assert_eq!(go("file", file("copy", &a, json!({ "to": b })))["ok"], true);
    let again = go("file", file("copy", &a, json!({ "to": b })));
    assert!(code(&again) == "bad" && again["message"].as_str().unwrap().contains("已经有了"), "不覆盖：{again}");
    // 给的是文件夹，就放进去
    assert_eq!(go("file", file("mkdir", &d.at("新的"), json!({})))["ok"], true);
    assert_eq!(go("file", file("move", &a, json!({ "to": d.at("新的") })))["value"]["path"], json!(d.at(r"新的\清单.txt")));
    assert_eq!(go("file", file("move", &d.at("归档"), json!({ "to": d.at("旧的") })))["ok"], true);
    let l = go("list", json!({ "path": d.at("") }));
    let names: Vec<_> = l["value"]["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["新的", "旧的", "笔记"]);
    let r = go("find", json!({ "query": "清单 txt", "in": d.at("") }));
    assert_eq!(r["value"]["items"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(go("find", json!({ "query": "没有这个", "in": d.at("") }))["value"]["items"], json!([]));
    let r = go("file", file("trash", &d.at("旧的"), json!({})));
    assert!(r["ok"] == true && !PathBuf::from(d.at("旧的")).exists(), "{r}");
    // 文件夹不能放进自己里面，程序文件不新建，系统的地方不碰
    // 「不能拿走整个用户文件夹」只在 fence.rs 里判断，不在这里真的试：围栏要是写错了，就真的没了
    assert_eq!(code(&go("file", file("copy", &d.at("新的"), json!({ "to": d.at(r"新的\里面\x") })))), "bad");
    for (what, path, more) in [("write", d.at("a.bat"), json!({ "text": "x" })), ("write", r"C:\Windows\a.txt".into(), json!({ "text": "x" })), ("move", d.at(r"新的\清单.txt"), json!({ "to": d.at("a.vbs") })), ("copy", d.at("新的"), json!({ "to": r"~\AppData\x" }))] {
        assert_eq!(code(&go("file", file(what, &path, more))), "blocked", "{what} {path}");
    }
    for p in [r"~\.ssh\id_rsa", r"~\AppData\Roaming\x", r"\\server\share\a"] {
        assert!(matches!(code(&go("read", json!({ "path": p }))), "blocked" | "never"), "{p}");
    }
}

#[test]
fn commands_run_without_a_window_and_end_in_time() {
    let (mut s, f) = plain(true);
    let d = Folder::new("run");
    let r = ask(&mut s, &f, "r1", "run", json!({ "command": "Write-Output '你好 ✓'; [Console]::Error.WriteLine('错'); (Get-Location).Path; cmd /c exit 3", "cwd": d.at("") }));
    let v = &r["value"];
    let out = v["out"].as_str().unwrap_or_else(|| panic!("{r}"));
    assert!(out.contains("你好 ✓") && out.contains('错') && out.contains("pc-run-"), "{r}");
    assert_eq!((&v["code"], &v["cut"]), (&json!(3), &json!(false)));
    let r = ask(&mut s, &f, "r2", "run", json!({ "command": "Get-Item 没有这个 -ErrorAction Stop" }));
    assert!(r["value"]["code"] == 1 && r["value"]["out"].as_str().unwrap().contains("没有这个"), "{r}");
    // 到时间：它开的程序也一起结束
    let mark = d.at("活着.txt");
    let start = Instant::now();
    f.line(json!({ "id": "r3", "op": "run", "ms": 2500, "args": { "command": format!("'一'; Start-Process powershell -WindowStyle Hidden '-NoProfile -Command \"Start-Sleep 4; Set-Content -LiteralPath ''{mark}'' 1\"'; Start-Sleep 30") } }));
    until(&mut s, |_| f.result("r3").is_some());
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    let r = f.result("r3").unwrap();
    assert!(code(&r) == "bad" && r["message"].as_str().unwrap().contains('一'), "{r}");
    std::thread::sleep(Duration::from_secs(3));
    assert!(!PathBuf::from(&mark).exists(), "它开的程序还在跑");
    for c in ["Start-Process notepad -Verb RunAs", "vssadmin list shadows", "powershell -enc AAAA"] {
        assert_eq!(code(&ask(&mut s, &f, c, "run", json!({ "command": c }))), "blocked", "{c}");
    }
}

/// No rejection：服务器说你点过头，这台电脑上你也确认过，两样都有才放行。命令都只是说一句话
#[test]
fn the_fence_opens_only_for_an_approved_step() {
    let d = Folder::new("放行");
    let (mut s, f) = plain(true);
    let mut n = 0;
    let mut go = |s: &mut Stage, op: &str, args: Value| {
        n += 1;
        ask(s, &f, &format!("m{n}"), op, args)
    };
    let word = |c: &str, force: bool| json!({ "command": format!("Write-Output '{c}'"), "force": force });
    let bat = |force: bool| json!({ "do": "write", "path": d.at("a.bat"), "text": "x", "force": force });
    // 只有服务器这么说，这里没确认过
    assert_eq!(code(&go(&mut s, "run", word("vssadmin", true))), "blocked");
    s.app.store.set_mode("open");
    assert_eq!(f.wait("PATCH", "/v1/prefs")["mode"], "open");
    // 确认过了，可是这一步没问过你
    assert_eq!(code(&go(&mut s, "run", word("vssadmin", false))), "blocked");
    assert_eq!(code(&go(&mut s, "file", bat(false))), "blocked");
    let r = go(&mut s, "run", word("vssadmin", true));
    assert!(r["value"]["out"].as_str().is_some_and(|o| o.contains("vssadmin")), "{r}");
    assert_eq!(go(&mut s, "file", bat(true))["ok"], true);
    // 做完就收回来，下一件照样拦；提到 OpenSync 自己的，怎样都不行
    assert_eq!(code(&go(&mut s, "run", word("vssadmin", false))), "blocked");
    assert_eq!(code(&go(&mut s, "run", word("personalagent", true))), "never");
    // 在别处换成别的档，这里的确认就作废；再换回来也要重新确认
    let prefs = |m: &str| json!({ "type": "prefs", "prefs": { "mode": m, "proactive": "all" } });
    f.push(prefs("auto"));
    until(&mut s, |s| !s.app.store.pc.loose);
    f.push(prefs("open"));
    until(&mut s, |s| s.app.store.state.prefs.mode == "open");
    assert_eq!(code(&go(&mut s, "run", word("vssadmin", true))), "blocked");
}

// ---------- 样子 ----------

/// 真的服务器和这里对得上：问的、做的、回的，两边说的是同一种话。只动自己的临时文件夹
#[test]
fn long_commands_go_on_behind_and_report_back() {
    let (mut s, f) = plain(true);
    f.reply("/v1/pc/done", 200, json!({}), 0);
    // 只看不改的：看它读的是哪里
    assert_eq!(ask(&mut s, &f, "q1", "quiet", json!({ "command": "Get-Process" }))["value"]["ok"], true);
    assert_eq!(ask(&mut s, &f, "q2", "quiet", json!({ "command": r"Get-Content ~\.ssh\id_rsa" }))["value"]["ok"], false);
    // 很快就跑完的，放后台也当场有结果
    let r = ask(&mut s, &f, "t0", "run", json!({ "command": "'快'", "background": true }));
    assert_eq!((&r["value"]["code"], &r["value"]["out"]), (&json!(0), &json!("快")), "{r}");
    let r = ask(&mut s, &f, "t1", "run", json!({ "command": "'头'; Start-Sleep 6; '尾'", "why": "等一下", "background": true }));
    assert_eq!((&r["value"]["running"], &r["value"]["out"]), (&json!(true), &json!("头")), "{r}");
    let r = ask(&mut s, &f, "t2", "run", json!({ "command": "Start-Sleep 60", "background": true }));
    assert_eq!(r["value"]["running"], true, "{r}");
    // 它们跑着，别的照样做
    let r = ask(&mut s, &f, "l1", "task", json!({}));
    assert_eq!(r["value"]["tasks"].as_array().unwrap().len(), 2, "{r}");
    let r = ask(&mut s, &f, "l2", "task", json!({ "id": "t2", "stop": true }));
    assert_eq!(r["value"]["running"], false, "{r}");
    let done = f.wait("POST", "/v1/pc/done");
    let done = if done["id"] == "t1" { done } else { f.wait("POST", "/v1/pc/done") };
    assert_eq!((&done["id"], &done["what"], &done["code"], &done["out"]), (&json!("t1"), &json!("等一下"), &json!(0), &json!("头\n尾")), "{done}");
}

#[test]
fn finding_words_and_changing_one_place() {
    let (mut s, f) = plain(true);
    let d = Folder::new("grep");
    std::fs::create_dir_all(d.at("node_modules")).unwrap();
    std::fs::write(d.at("a.ts"), "one\r\nTwo here\r\nthree\r\n").unwrap();
    std::fs::write(d.at("b.txt"), "two\ntwo\n").unwrap();
    std::fs::write(d.at(".env"), "two=secret").unwrap();
    std::fs::write(d.at("node_modules/c.ts"), "two").unwrap();
    let r = ask(&mut s, &f, "g1", "grep", json!({ "path": d.at(""), "query": "two" }));
    let hits: Vec<_> = r["value"]["hits"].as_array().unwrap().iter().map(|h| (h["line"].as_u64().unwrap(), h["text"].as_str().unwrap().to_string())).collect();
    assert_eq!(hits, [(2, "Two here".into()), (1, "two".into()), (2, "two".into())], "{r}");
    let r = ask(&mut s, &f, "g2", "grep", json!({ "path": d.at(""), "query": "two", "types": "ts, tsx" }));
    assert_eq!(r["value"]["hits"].as_array().unwrap().len(), 1, "{r}");
    let r = ask(&mut s, &f, "e1", "file", json!({ "do": "edit", "path": d.at("a.ts"), "find": "one\nTwo here", "text": "1\n2" }));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(std::fs::read_to_string(d.at("a.ts")).unwrap(), "1\r\n2\r\nthree\r\n");
    for (id, find) in [("e2", "two"), ("e3", "没有的")] {
        let r = ask(&mut s, &f, id, "file", json!({ "do": "edit", "path": d.at("b.txt"), "find": find, "text": "x" }));
        assert_eq!(code(&r), "bad");
    }
    assert_eq!(std::fs::read_to_string(d.at("b.txt")).unwrap(), "two\ntwo\n");
}

#[test]
#[ignore = "要装 Node"]
fn with_the_real_server() {
    use opensync::core::client::{Client, Server};
    struct Node(std::process::Child);
    impl Drop for Node {
        fn drop(&mut self) {
            _ = self.0.kill();
            _ = self.0.wait();
        }
    }
    let d = Folder::new("real");
    std::fs::write(d.at("旧的.txt"), "旧的").unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../server");
    let node = std::process::Command::new("node").args(["../windows/tests/pc-play.mts", &port.to_string(), "files"]).arg(&d.0).current_dir(dir).stdin(std::process::Stdio::null()).spawn();
    let _node = Node(node.expect("要先装 Node"));
    let to = Server { url: format!("http://127.0.0.1:{port}"), token: "uitest".into() };
    let c = Client::new(to.clone());
    let begun = Instant::now();
    while c.call("GET", "/v1/prefs", None).is_err() {
        assert!(begun.elapsed() < Duration::from_secs(15), "服务器没起来");
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut s = Stage::with(opensync::ui::App::with(Store::with_server(to), Look::fixed(true)), WIDE);
    s.app.store.control(false);
    until(&mut s, |s| s.app.store.ready);
    s.app.store.connect("pc", vec!["read".into(), "write".into(), "run".into()], Default::default());
    until(&mut s, |s| s.app.store.connector("pc").is_some_and(|c| c.status == ConnectorStatus::On) && s.app.store.pc.allow);
    s.rest();
    s.click("发消息");
    s.type_text("整理一下");
    s.key(synex_ui::prelude::Modifiers::NONE, synex_ui::prelude::Key::Enter);
    let start = Instant::now();
    let asking = |s: &Stage| s.app.store.state.items.iter().rev().find_map(|i| match &i.card {
        Some(Card::Approval(a)) if a.status == ApprovalStatus::Waiting => Some((i.id.clone(), a.clone())),
        _ => None,
    });
    let mut asked = Vec::new();
    while !s.app.store.state.items.iter().any(|i| i.kind == ItemKind::Agent && !i.text.is_empty()) {
        assert!(start.elapsed() < Duration::from_secs(40), "没做完，问过 {asked:?}");
        if let Some((_, a)) = asking(&s) {
            if asked.last() != Some(&a.title) {
                assert!(!PathBuf::from(d.at("新的.txt")).exists() || !asked.is_empty(), "点头以前什么都没写");
                s.rest();
                s.shot(&format!("pc-real-server-{}.png", asked.len()));
                s.click(&a.confirm);
                asked.push(a.title);
            }
        }
        s.run(0.1);
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("问了 {asked:?}，全部 {:?}", start.elapsed());
    assert_eq!(s.app.store.state.items.last().unwrap().text, "都好了。");
    assert_eq!(asked, ["写一份新的", "在电脑上运行这条命令？"]);
    assert_eq!(std::fs::read_to_string(d.at("分类\\旧的.txt")).unwrap(), "旧的");
}

fn card(id: &str, more: Value) -> Value {
    let mut c = json!({ "type": "pc", "title": "整理简历的格式", "host": "书房的电脑", "app": "Word", "step": "点「居中」", "shot": "/v1/files/page", "status": "working" });
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    json!({ "id": id, "at": 1798278780000.0, "kind": "card", "card": c })
}
fn looks() -> Vec<(&'static str, (f32, f32), Look)> {
    let px = (0..160 * 90).flat_map(|i| {
        let (x, y) = ((i % 160) as f32 / 160.0, (i / 160) as f32 / 90.0);
        [(60.0 + 160.0 * x) as u8, (110.0 + 90.0 * (1.0 - y)) as u8, (170.0 + 60.0 * y) as u8, 255]
    });
    let wall = Look::calm(Background::image(Image::from_rgba(160, 90, px.collect::<Vec<u8>>()).unwrap()));
    vec![
        ("wide-dark", WIDE, Look::fixed(true)),
        ("wide-light", WIDE, Look::fixed(false)),
        ("narrow-dark", NARROW, Look::fixed(true)),
        ("narrow-light", NARROW, Look::fixed(false)),
        ("wall-dark", WIDE, Look::fixed(true).on(wall.clone())),
        ("wall-light", NARROW, Look::fixed(false).on(wall)),
    ]
}

#[test]
fn every_state_of_the_card() {
    let items = vec![card("a", json!({})), card("b", json!({ "shot": null, "app": null, "step": "打开记事本" })), card("c", json!({ "status": "done", "step": null })), card("d", json!({ "status": "stopped", "step": null, "shot": null }))];
    for (name, size, look) in looks() {
        let (mut s, _f) = ready((size.0, 1000.0), true, look, items.clone());
        s.run(0.6);
        s.rest();
        s.shot(&format!("pc-card-{name}.png"));
    }
}

#[test]
fn the_card_can_stop_it() {
    let (mut s, f) = ready(WIDE, true, Look::fixed(true), vec![card("a", json!({}))]);
    s.rest();
    // 在别的电脑上做：告诉服务器停
    s.click("停下");
    f.wait("POST", "/v1/run/stop");
    f.push(json!({ "type": "item", "item": card("a", json!({ "status": "stopped", "step": null })) }));
    until(&mut s, |s| !s.has("停下"));
    s.rest();
    assert!(s.has("停了"));
}

#[test]
fn settings_and_the_question() {
    for (name, size, look) in looks() {
        let (mut s, f) = ready(size, false, look, vec![]);
        s.open(Page::Settings);
        s.reveal("让它操控这台电脑");
        assert!(s.has("让它操控这台电脑"));
        s.shot(&format!("pc-settings-{name}.png"));
        f.job("a", "allow", json!({}));
        until(&mut s, |s| s.app.store.pc.asking);
        s.rest();
        s.shot(&format!("pc-ask-{name}.png"));
    }
    let (mut s, f) = plain(false);
    s.open(Page::Settings);
    s.reveal("让它操控这台电脑");
    s.click("让它操控这台电脑");
    assert!(s.app.store.pc.allow);
    until(&mut s, |_| f.calls.lock().unwrap().last().unwrap().ends_with("allow=1"));
}

/// 轮到你的时候窗口自己到最上面：一件事只叫一次，你正看着就不叫，刚打开时也不叫
#[test]
fn the_window_comes_up_when_it_is_your_turn() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    static UP: AtomicUsize = AtomicUsize::new(0);
    static OVER: AtomicUsize = AtomicUsize::new(0);
    let nod = json!({ "id": "n1", "at": 1798278790000.0, "kind": "card", "card": { "type": "approval", "title": "点「发送」？", "rows": [], "confirm": "发送", "deny": "不用了", "done": "发了", "status": "waiting" } });
    let (mut s, f) = plain(true);
    s.app.rise = |over| {
        UP.fetch_add(1, SeqCst);
        OVER.fetch_add(over as usize, SeqCst);
        true
    };
    let run = |s: &mut Stage, r: Value| {
        let label = r["label"].as_str().map(str::to_string);
        f.push(json!({ "type": "run", "run": r }));
        until(s, |s| s.app.store.state.run.label == label);
        s.rest();
        UP.swap(0, SeqCst)
    };
    let wait = json!({ "state": "waiting", "label": "等你点一下", "waitingItemId": "n1", "yours": true });
    f.push(json!({ "type": "item", "item": nod }));
    // 正看着这个窗口
    assert_eq!(run(&mut s, wait.clone()), 0);
    s.h.window.focused = false;
    s.rest();
    assert_eq!(UP.load(SeqCst), 0, "叫过的不再叫");
    s.open(Page::Upcoming);
    s.h.window.focused = false;
    assert_eq!(run(&mut s, json!({ "state": "tool", "label": "正在点" })), 0, "它自己在做");
    assert_eq!(run(&mut s, wait.clone()), 1);
    assert!(s.app.page == Page::Chat && s.has("点「发送」？"), "翻到要你点的那一条");
    // 没有卡片的：在电脑上等你弄一步，做到一半问了一句
    assert_eq!(run(&mut s, json!({ "state": "tool", "label": "等你输密码", "yours": true })), 1);
    assert_eq!(run(&mut s, json!({ "state": "thinking", "label": "正在想" })), 0);
    assert_eq!(run(&mut s, json!({ "state": "idle", "yours": true })), 1);
    // 你正在改设置，不翻走
    run(&mut s, json!({ "state": "thinking", "label": "正在想" }));
    s.open(Page::Settings);
    assert_eq!(run(&mut s, wait.clone()), 1);
    assert_eq!(s.app.page, Page::Settings);
    // 它在操控电脑的时候，全屏的窗口上面也要放
    assert_eq!(OVER.swap(0, SeqCst), 0);
    run(&mut s, json!({ "state": "thinking", "label": "正在想" }));
    ask(&mut s, &f, "b", "begin", json!({ "title": "办事" }));
    until(&mut s, |s| s.app.store.pc.doing.is_some());
    run(&mut s, wait);
    assert_eq!(OVER.load(SeqCst), 1);
    // 收在时钟旁边：先出来，再放到最上面
    run(&mut s, json!({ "state": "thinking", "label": "正在想" }));
    s.h.window.hidden = true;
    assert!(run(&mut s, json!({ "state": "idle", "yours": true })) >= 1);
    assert!(s.h.commands.iter().any(|c| matches!(c, WindowCommand::Show)));
}

/// 操作时屏幕四边的光和上面的小条
#[test]
fn everyone_can_see_it_working() {
    let f = Fake::start();
    let mut st = sample();
    st["demo"] = json!(false);
    f.reply("/v1/state", 200, st, 0);
    let (mut s, f) = join_as(NARROW, f, Look::fixed(true));
    s.h = synex_ui::testing::Harness::new(NARROW.0, NARROW.1).with_desktop(1280.0, 720.0);
    s.app.store.pc.allow = true;
    s.app.store.control(false);
    until(&mut s, |_| !f.calls.lock().unwrap().is_empty());
    s.rest();
    assert_eq!(s.h.layers(), 0, "没在操作就什么都没有");
    ask(&mut s, &f, "b", "begin", json!({ "title": "办事" }));
    until(&mut s, |s| s.app.store.pc.doing.is_some());
    s.rest();
    let glow = |side: &'static str| (Id::new("pc-glow"), side);
    let top = s.h.layer(glow("top")).unwrap();
    assert!(top.w >= 1279.0 && top.h < 80.0, "{top:?}");
    assert!(s.h.layer(glow("left")).unwrap().w < 90.0, "四条边，中间没有东西");
    assert!(s.idle(5.0) <= 3, "亮着的时候不用一直画");
    let desk = {
        let px = (0..1280 * 720).flat_map(|i| {
            let (x, y) = ((i % 1280) as f32 / 1280.0, (i / 1280) as f32 / 720.0);
            [(200.0 + 40.0 * x) as u8, (215.0 + 20.0 * y) as u8, 235, 255]
        });
        Image::from_rgba(1280, 720, px.collect::<Vec<u8>>()).unwrap()
    };
    for (n, paused, yours) in [("on", false, None), ("paused", true, None), ("yours", false, Some("等你填短信验证码"))] {
        s.app.store.pc.paused = paused;
        s.app.store.state.run = Run { state: Phase::Tool, label: Some(yours.unwrap_or("正在点").into()), yours: yours.is_some(), ..Default::default() };
        s.rest();
        // 拼成整个桌面的样子
        let mut out = desk.pixels().to_vec();
        for side in ["top", "bottom", "left", "right", "pill"] {
            let r = s.h.layer(glow(side)).unwrap();
            let p = s.h.layer_snapshot(glow(side), Some(&desk)).unwrap();
            for y in 0..p.height() as usize {
                for x in 0..p.width() as usize {
                    let (dx, dy) = (r.x as i32 + x as i32, r.y as i32 + y as i32);
                    if (0..1280).contains(&dx) && (0..720).contains(&dy) {
                        let (a, b) = ((y * p.width() as usize + x) * 4, (dy as usize * 1280 + dx as usize) * 4);
                        // 每一层的截图都带着桌面，只要它画上去的
                        let new = &p.pixels()[a..a + 4];
                        if (0..3).any(|i| new[i].abs_diff(desk.pixels()[b + i]) > 1) {
                            out[b..b + 4].copy_from_slice(new);
                        }
                    }
                }
            }
        }
        let whole = Image::from_rgba(1280, 720, out).unwrap();
        let mut h = synex_ui::testing::Harness::new(1280.0, 720.0);
        h.run(0.1, &mut |ui: &mut Ui| {
            let i = whole.clone();
            ui.canvas(1280.0, 720.0, Sense::NONE, move |p, r| p.image(&i, r, 0.0, Fit::Stretch));
        });
        h.save_png(shots(&format!("pc-glow-{n}.png")));
    }
    s.app.store.pc.paused = false;
    s.rest();
    // 点小条上的「停」
    let Stage { h, app } = &mut s;
    h.click_on_layer(glow("pill"), "停下", &mut |ui: &mut Ui| app.show(ui));
    f.wait("POST", "/v1/run/stop");
    until(&mut s, |s| s.app.store.pc.doing.is_none());
    s.rest();
    assert_eq!(s.h.layers(), 0, "做完就收走");
}
