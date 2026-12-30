//! 真的操控窗口：只开自己的小窗口，做完就关。会用到键盘鼠标，所以平时不跑：
//! `cargo test --test pc_real -- --ignored --test-threads=1`。有人在用电脑就自己跳过。
mod common;
#[path = "common/server.rs"]
mod server;

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use opensync::ui::theme::Look;
use common::*;
use serde_json::{Value, json};
use server::*;
use synex_ui::prelude::{Key, Modifiers};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// 上一个测试做完时，最后一次输入是什么时候。之后没变过，就是没有人碰
static OURS: AtomicU32 = AtomicU32::new(0);
fn last_input() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    _ = unsafe { GetLastInputInfo(&mut i) };
    i.dwTime
}
fn nobody() -> bool {
    let t = last_input();
    let free = t == OURS.load(Relaxed) || unsafe { GetTickCount() }.wrapping_sub(t) > 20_000;
    if !free {
        println!("有人在用电脑，跳过。20 秒没人碰键盘鼠标再来。");
    }
    free
}

/// 自己开的程序，用完关掉它和它开的
struct Mine(Child);
impl Drop for Mine {
    fn drop(&mut self) {
        _ = Command::new("taskkill").args(["/PID", &self.0.id().to_string(), "/T", "/F"]).output();
        _ = self.0.wait();
        OURS.store(last_input(), Relaxed);
    }
}

struct Hand {
    s: Stage,
    f: Fake,
    n: usize,
    /// 正在操作哪个窗口
    w: String,
    /// 自己开的那个程序。别的程序的窗口一概不碰
    pid: u32,
}
impl Hand {
    fn new(pid: u32) -> Hand {
        let f = Fake::start();
        let mut st = sample();
        st["demo"] = json!(false);
        f.reply("/v1/state", 200, st, 0);
        let (mut s, f) = join_as(NARROW, f, Look::fixed(true));
        s.app.store.pc.allow = true;
        s.app.store.control(true);
        until(&mut s, |_| !f.calls.lock().unwrap().is_empty());
        Hand { s, f, n: 0, w: String::new(), pid }
    }
    #[track_caller]
    fn ask(&mut self, op: &str, args: Value) -> Value {
        // 没说清楚是哪个窗口的事，可能会落到你自己开着的窗口上，所以一件都不发
        let mine = |id: &str| id.split_once('.').is_none_or(|(_, p)| p == format!("{:x}", self.pid));
        let named = ["ref", "window", "place"].iter().any(|k| args[*k].is_string()) && ["ref", "window"].iter().all(|k| args[*k].as_str().is_none_or(mine));
        assert!(named || args["do"] == "wait" || !matches!(op, "look" | "aim" | "step" | "shot"), "没说是哪个窗口：{op} {args}");
        self.n += 1;
        let id = format!("j{}", self.n);
        let start = Instant::now();
        self.f.job(&id, op, args);
        until(&mut self.s, |_| self.f.result(&id).is_some());
        println!("  {op} {:?}", start.elapsed());
        self.f.result(&id).unwrap()
    }
    #[track_caller]
    fn ok(&mut self, op: &str, args: Value) -> Value {
        let r = self.ask(op, args.clone());
        assert!(r["ok"] == true, "{op} {args} → {r}");
        r["value"].clone()
    }
    #[track_caller]
    fn no(&mut self, op: &str, args: Value) -> (String, String) {
        let r = self.ask(op, args.clone());
        assert!(r["ok"] == false, "{op} {args} 应该没做成：{r}");
        (r["code"].as_str().unwrap().into(), r["message"].as_str().unwrap().into())
    }
    /// 等标题里有这些字的窗口出来
    #[track_caller]
    fn window(&mut self, title: &str) {
        let start = Instant::now();
        loop {
            let all = self.ok("windows", json!({}));
            if let Some(w) = all["windows"].as_array().unwrap().iter().find(|w| w["title"].as_str().unwrap().contains(title) && w["id"].as_str().unwrap().ends_with(&format!(".{:x}", self.pid))) {
                self.w = w["id"].as_str().unwrap().into();
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "窗口没有出来：{title}");
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    #[track_caller]
    fn look(&mut self) -> Vec<Value> {
        self.ok("look", json!({ "window": self.w }))["nodes"].as_array().unwrap().clone()
    }
    #[track_caller]
    fn find(&mut self, role: &str, name: &str) -> Value {
        let all = self.look();
        all.iter().find(|n| n["role"] == role && n["name"].as_str().unwrap().contains(name)).cloned().unwrap_or_else(|| panic!("没有{role}「{name}」：{:#?}", all.iter().map(line).collect::<Vec<_>>()))
    }
    #[track_caller]
    fn id(&mut self, role: &str, name: &str) -> String {
        self.find(role, name)["ref"].as_str().unwrap().into()
    }
    #[track_caller]
    fn step(&mut self, what: &str, id: &str, more: Value) -> Value {
        let mut a = json!({ "do": what, "ref": id });
        for (k, v) in more.as_object().unwrap() {
            a[k] = v.clone();
        }
        self.ask("step", a)
    }
}
fn line(n: &Value) -> String {
    format!("{}{} {} {}{}{}", "  ".repeat(n["depth"].as_u64().unwrap() as usize), n["ref"].as_str().unwrap(), n["role"].as_str().unwrap(), n["name"].as_str().unwrap(), n["value"].as_str().map_or(String::new(), |v| format!(" = {v}")), n["on"].as_bool().map_or("", |on| if on { "（选中）" } else { "（没选）" }))
}
fn good(r: &Value) -> &Value {
    assert!(r["ok"] == true, "{r}");
    r
}
fn cursor() -> POINT {
    let mut p = POINT::default();
    _ = unsafe { GetCursorPos(&mut p) };
    p
}

/// 用系统自带的 C# 编译器做出那个小窗口
fn build() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let exe = dir.join("target").join("pc-test-window.exe");
    let from = dir.join("tests").join("window.cs");
    let new = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if new(&exe) < new(&from) {
        let csc = Path::new(r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe");
        let r = Command::new(csc).args(["/nologo", "/target:winexe", "/codepage:65001", &format!("/out:{}", exe.display()), "/r:System.Windows.Forms.dll,System.Drawing.dll"]).arg(&from).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
    }
    exe
}
fn little(title: &str) -> (Mine, Hand) {
    let w = Mine(Command::new(build()).arg(title).spawn().unwrap());
    let mut h = Hand::new(w.0.id());
    h.window(title);
    h.ok("begin", json!({ "title": "测试" }));
    (w, h)
}

#[test]
#[ignore]
fn without_the_mouse() {
    if !nobody() {
        return;
    }
    let (_w, mut h) = little("小窗口甲");
    let start = Instant::now();
    let all = h.look();
    let again = h.look();
    assert!(all.iter().zip(&again).all(|(a, b)| a["ref"] == b["ref"]), "没变的东西编号不变：{again:#?}");
    println!("看一次 {:?}，{} 个\n{}", start.elapsed(), all.len(), all.iter().take(24).map(line).collect::<Vec<_>>().join("\n"));
    let at = cursor();
    let name = h.id("输入框", "姓名");
    good(&h.step("type", &name, json!({ "text": "王小明" })));
    assert_eq!(h.find("输入框", "姓名")["value"], "王小明");
    assert_eq!(h.id("输入框", "姓名"), name, "再看一次编号不变");
    let save = h.id("按钮", "保存");
    let a = h.ok("aim", json!({ "ref": save }));
    assert!(a["real"] == true && a["node"]["name"] == "保存" && a["window"]["app"].is_string(), "{a}");
    good(&h.step("click", &save, json!({ "place": a["place"] })));
    h.find("文字", "已保存 王小明");
    // 点头以前和以后各问一次，编号要一样，服务器才认得是同一个
    for id in [save.clone(), h.id("列表项", "第 3 项"), h.id("菜单项", "菜单")] {
        for _ in 0..2 {
            assert_eq!(h.ok("aim", json!({ "ref": id }))["node"]["ref"], id);
        }
    }
    let keep = h.id("勾选框", "记住我");
    good(&h.step("click", &keep, json!({})));
    assert_eq!(h.find("勾选框", "记住我")["on"], true);
    // 密码框：看得到有，看不到写了什么，也不写
    let pass = h.find("输入框", "密码");
    assert!(pass["secret"] == true && pass.get("value").is_none(), "{pass}");
    assert!(!format!("{all:?}").contains("hunter2"));
    assert_eq!(h.no("step", json!({ "do": "type", "ref": pass["ref"], "text": "x" })).0, "never");
    let grey = h.id("按钮", "不能点");
    assert_eq!(h.no("step", json!({ "do": "click", "ref": grey })).0, "bad");
    // 长列表里滚到还没露出来的那一项
    let id = h.w.clone();
    good(&h.step("scroll", &id, json!({ "text": "第 80 项" })));
    h.find("列表项", "第 80 项");
    // 弹出对话框：按下去马上回来，后面的窗口先不能动
    let ask = h.id("按钮", "清空");
    let start = Instant::now();
    good(&h.step("click", &ask, json!({})));
    assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
    let (code, why) = h.no("step", json!({ "do": "click", "ref": save }));
    assert!(code == "changed" && why.contains("清空"), "{code} {why}");
    let main = std::mem::take(&mut h.w);
    h.window("清空");
    let yes = h.id("按钮", "确定");
    let a = h.ok("aim", json!({ "ref": yes }));
    assert!(a["around"].as_str().unwrap().contains("找不回来"), "{a}");
    good(&h.step("click", &yes, json!({ "place": a["place"] })));
    // 标题变了，拿着旧的指纹就不动
    h.w = main;
    let old = a["place"].clone();
    assert_eq!(h.no("step", json!({ "do": "click", "ref": save, "place": old })).0, "changed");
    assert_eq!(cursor(), at, "从头到尾没有动过鼠标");
    let shot = h.ok("shot", json!({ "window": h.w, "w": 900 }));
    std::fs::write(shots("pc-real-window.jpg"), decode(shot["jpeg"].as_str().unwrap())).unwrap();
    let id = h.w.clone();
    good(&h.step("close", &id, json!({})));
    assert_eq!(h.no("look", json!({ "window": id })).0, "gone");
}

#[test]
#[ignore]
fn with_the_mouse_and_the_keys() {
    if !nobody() {
        return;
    }
    let (_w, mut h) = little("小窗口乙");
    let tap = h.id("文字", "点我");
    good(&h.step("click", &tap, json!({})));
    let tap = h.id("文字", "点了 1 下 Left");
    good(&h.step("right", &tap, json!({})));
    let tap = h.id("文字", "点了 2 下 Right");
    good(&h.step("double", &tap, json!({})));
    h.find("文字", "双击了");
    // 菜单：打开、点一项、它弹出的对话框也看得到
    let menu = h.id("菜单项", "菜单");
    good(&h.step("click", &menu, json!({})));
    let item = h.id("菜单项", "存一份");
    good(&h.step("click", &item, json!({})));
    let main = h.w.clone();
    h.window("存一份");
    h.find("文字", "存好了");
    let yes = h.id("按钮", "确定");
    good(&h.step("click", &yes, json!({})));
    h.w = main;
    h.find("文字", "存过一份");
}

/// 里面没有控件的窗口：认字，再点那个字
#[test]
#[ignore]
fn a_window_that_draws_itself() {
    if !nobody() {
        return;
    }
    let (_w, mut h) = little("画出来的窗口");
    let r = h.ok("look", json!({ "window": h.w }));
    println!("{}", r["nodes"].as_array().unwrap().iter().map(line).collect::<Vec<_>>().join("\n"));
    assert_eq!(r["kind"], "ocr");
    h.find("文字", "Settings");
    h.find("文字", "1280");
    let go = h.id("文字", "开始游戏");
    let a = h.ok("aim", json!({ "ref": go }));
    assert!(a["real"] == false && a["around"].as_str().unwrap().contains("金币"), "{a}");
    good(&h.step("click", &go, json!({ "place": a["place"] })));
    h.find("文字", "第一关");
    assert_eq!(h.no("step", json!({ "do": "click", "ref": go })).0, "gone", "那行字不在了就不点");
    assert_eq!(h.no("step", json!({ "do": "type", "ref": go, "text": "x" })).0, "bad");
}

#[test]
#[ignore]
fn typing_with_keys() {
    if !nobody() {
        return;
    }
    let (_w, mut h) = little("小窗口丙");
    let note = h.look().into_iter().find(|n| n["name"] == "正文").unwrap()["ref"].as_str().unwrap().to_string();
    good(&h.step("type", &note, json!({ "text": "第一行\n第二行 😀 “好”" })));
    let v = h.look().into_iter().find(|n| n["name"] == "正文").unwrap()["value"].as_str().unwrap().to_string();
    assert_eq!(v, "第一行 第二行 😀 “好”");
    // 再写一次是换掉，不是接着写
    good(&h.step("type", &note, json!({ "text": "新的" })));
    assert_eq!(h.look().into_iter().find(|n| n["name"] == "正文").unwrap()["value"], "新的");
    // 你复制的东西不贴
    let (code, why) = h.no("step", json!({ "do": "press", "ref": note, "text": "Ctrl+V" }));
    assert!(code == "blocked" && why.contains("剪贴板"), "{why}");
    // 没说是哪个：光标在的地方
    let a = h.ok("aim", json!({ "window": h.w }));
    assert!(a["node"]["name"] == "正文" && a["window"]["title"] == "小窗口丙", "{a}");
    good(&h.step("press", "", json!({ "ref": null, "text": "Ctrl+A", "place": a["place"] })));
    good(&h.step("press", "", json!({ "ref": null, "text": "Delete", "place": a["place"] })));
    assert!(h.look().into_iter().find(|n| n["name"] == "正文").unwrap().get("value").is_none());
    // 写完按回车
    let name = h.id("输入框", "姓名");
    good(&h.step("type", &name, json!({ "text": "李雷", "enter": true })));
    h.find("文字", "回车 李雷");
    // 打到一半光标被抢走：马上停，后面的字不会打进别的格子
    let r = h.step("type", &note, json!({ "text": format!("抢{}", "字".repeat(300)) }));
    let other = h.find("输入框", "别的");
    let n = other["value"].as_str().unwrap_or("").chars().count();
    println!("抢走以后：{r}，漏过去 {n} 个字");
    if r["ok"] == false {
        assert!(r["code"] == "changed" && n <= 12, "{r}");
    } else {
        assert_eq!(n, 0);
    }
    unsafe {
        for k in [VK_CONTROL, VK_SHIFT, VK_MENU] {
            assert!(GetAsyncKeyState(k.0 as i32) >= 0, "没有键还按着");
        }
    }
}

#[test]
#[ignore]
fn escape_stops_it() {
    if !nobody() {
        return;
    }
    let (_w, mut h) = little("小窗口丁");
    let w = h.w.clone();
    good(&h.step("focus", &w, json!({})));
    h.f.job("long", "step", json!({ "do": "wait", "text": "8000" }));
    std::thread::sleep(Duration::from_millis(300));
    let press = |f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_ESCAPE, wScan: 1, dwFlags: f, time: 0, dwExtraInfo: 0 } } };
    let start = Instant::now();
    unsafe { SendInput(&[press(KEYBD_EVENT_FLAGS(0)), press(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    until(&mut h.s, |_| h.f.result("long").is_some());
    println!("按 Esc 到停下 {:?}", start.elapsed());
    assert_eq!(h.f.result("long").unwrap()["code"], "stopped");
    assert!(start.elapsed() < Duration::from_millis(300));
    assert_eq!(h.f.wait("POST", "/v1/run/stop")["by"], "esc");
    until(&mut h.s, |s| s.app.store.pc.doing.is_none());
    std::thread::sleep(Duration::from_millis(300));
    assert!(!h.look().iter().any(|n| n["name"] == "收到 Esc"), "这一下 Esc 不传给别的窗口");
    // 收着的窗口看不到，放到前面就行
    let hwnd = isize::from_str_radix(w.split('.').next().unwrap(), 16).unwrap();
    _ = unsafe { windows::Win32::UI::WindowsAndMessaging::ShowWindow(windows::Win32::Foundation::HWND(hwnd as _), windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE) };
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(h.no("look", json!({ "window": w })).0, "bad");
    good(&h.step("focus", &w, json!({})));
    h.find("按钮", "保存");
}

/// 浏览器内核的窗口，网页、Electron 程序都是这样。用一份临时的用户数据，不碰你自己的浏览器
#[test]
#[ignore]
fn a_web_page() {
    if !nobody() {
        return;
    }
    let edge = [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe"].into_iter().find(|p| Path::new(p).exists()).expect("装着 Edge 或 Chrome");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = dir.join("target").join("pc-edge");
    // 路径里有汉字，不转一下它就当作没说
    let path: String = dir.join("tests").join("window.html").display().to_string().bytes().map(|b| if b == b'\\' { "/".into() } else if b.is_ascii_alphanumeric() || b":.-_".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let page = format!("file:///{path}#900");
    let w = Mine(Command::new(edge).args([&format!("--user-data-dir={}", data.display()), "--no-first-run", "--no-default-browser-check", "--disable-sync", "--window-size=700,760", "--window-position=240,120", &format!("--app={page}")]).spawn().unwrap());
    let mut h = Hand::new(w.0.id());
    h.window("测试网页");
    h.ok("begin", json!({ "title": "测试" }));
    // 开出来就被别的窗口整个盖住的，浏览器不画它：说清楚，不能当成空的网页
    let r = h.ask("look", json!({ "window": h.w }));
    println!("放到前面以前：{}", r["message"].as_str().unwrap_or("看得到"));
    assert!(r["ok"] == true || r["message"].as_str().unwrap().contains("focus"), "{r}");
    let front = h.w.clone();
    good(&h.step("focus", &front, json!({})));
    let start = Instant::now();
    let all = h.look();
    println!("第一次看 {:?}，{} 个\n{}", start.elapsed(), all.len(), all.iter().take(40).map(line).collect::<Vec<_>>().join("\n"));
    assert!(start.elapsed() < Duration::from_millis(2500));
    // 电脑很忙的时候，网页自己还没打开完
    while !h.look().iter().any(|n| n["name"] == "姓名") {
        assert!(start.elapsed() < Duration::from_secs(10), "网页没有打开");
    }
    let start = Instant::now();
    h.look();
    let took = start.elapsed();
    println!("再看一次 {took:?}");
    assert!(took < Duration::from_secs(2));
    // 从列表里弹出来的菜单，在列表的范围外面，也要看得到
    let acct = h.find("按钮", "个人账号");
    assert!(acct["open"].is_null() && acct["on"].is_null(), "收着的不是「没选」：{acct}");
    good(&h.step("click", acct["ref"].as_str().unwrap(), json!({})));
    let all = h.look();
    println!("打开菜单\n{}", all.iter().take(24).map(line).collect::<Vec<_>>().join("\n"));
    h.find("链接", "账号安全");
    h.find("链接", "退出登录");
    assert_eq!(h.find("按钮", "个人账号")["open"], true);
    // 整个表单都能点的，里面的字不会被收成一整块
    h.find("文字", "手机号填错了，再填一次");
    assert!(!all.iter().any(|n| n["role"] == "可点的"), "表单只是个框");
    let from = h.find("下拉框", "出发地");
    assert!(from["on"].is_null(), "{from}");
    let refs: Vec<&str> = all.iter().map(|n| n["ref"].as_str().unwrap()).collect();
    assert_eq!(refs.iter().collect::<std::collections::HashSet<_>>().len(), refs.len(), "同一个东西只说一遍");
    good(&h.step("click", acct["ref"].as_str().unwrap(), json!({})));
    // 勾选框只点一次：网页过一会儿才改过来，等不及再点一下就又去掉了
    let keep = h.id("勾选框", "记住我");
    good(&h.step("click", &keep, json!({})));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(h.find("勾选框", "记住我")["on"], true);
    h.find("文字", "点了 1 次");
    // 只有表情的也写得进去
    let face = h.id("输入框", "表情");
    good(&h.step("type", &face, json!({ "text": "👍", "enter": true })));
    assert_eq!(h.find("输入框", "表情")["value"], "👍");
    // 一打字下面就出结果的搜索框，光标会算在第一条结果上：整句都打得进去，回车也按在它上面
    for (name, id) in [("快速切换", "jump"), ("去哪里", "jump2")] {
        let jump = h.look().into_iter().find(|n| n["name"] == name).unwrap()["ref"].as_str().unwrap().to_string();
        good(&h.step("type", &jump, json!({ "text": "general chat for everyone in this place", "enter": true })));
        h.find("文字", &format!("{id} 去了：general chat for everyone in this place"));
    }
    let name = h.id("输入框", "姓名");
    good(&h.step("type", &name, json!({ "text": "韩梅梅" })));
    let note = h.id("输入框", "备注");
    good(&h.step("type", &note, json!({ "text": "靠窗\n下铺" })));
    let go = h.id("按钮", "查票");
    good(&h.step("click", &go, json!({})));
    h.find("文字", "查了：韩梅梅，备注：靠窗");
    assert!(!format!("{:?}", h.look()).contains("hunter2"));
    // 只认真的点的菜单：第一次没反应，再点就真的点
    let menu = h.look().into_iter().find(|n| n["role"] == "按钮" && n["name"].as_str().unwrap().contains("没有名字")).unwrap()["ref"].as_str().unwrap().to_string();
    good(&h.step("click", &menu, json!({})));
    if !h.look().iter().any(|n| n["name"].as_str().unwrap().contains("菜单打开了")) {
        good(&h.step("click", &menu, json!({})));
    }
    h.find("文字", "菜单打开了");
    let start = Instant::now();
    let r = h.ok("look", json!({ "window": h.w, "find": "最下面" }));
    println!("找最下面的按钮 {:?} {r}", start.elapsed());
    let far = r["nodes"][0]["ref"].as_str().unwrap().to_string();
    good(&h.step("double", &far, json!({})));
    let r = h.ok("look", json!({ "window": h.w, "find": "点到最下面了" }));
    assert_eq!(r["nodes"].as_array().unwrap().len(), 1, "滚过去点到了：{r}");
    let shot = h.ok("shot", json!({ "window": h.w }));
    std::fs::write(shots("pc-real-web.jpg"), decode(shot["jpeg"].as_str().unwrap())).unwrap();
    let id = h.w.clone();
    good(&h.step("close", &id, json!({})));
    drop(w);
    std::thread::sleep(Duration::from_millis(500));
    _ = std::fs::remove_dir_all(data);
}

/// 登记应用时要填的那个地址：网页的格子里可以填，地址栏里不行，别的地址哪里都不行
#[test]
#[ignore]
fn the_way_back_goes_only_into_a_page() {
    if !nobody() {
        return;
    }
    let edge = [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe"].into_iter().find(|p| Path::new(p).exists()).expect("装着 Edge 或 Chrome");
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("pc-edge-back");
    let page = "data:text/html,<meta charset=utf-8><title>way back</title><label>URI 1 <input></label>";
    let w = Mine(Command::new(edge).args([&format!("--user-data-dir={}", data.display()), "--no-first-run", "--no-default-browser-check", "--disable-sync", "--window-size=900,600", "--window-position=240,120", page]).spawn().unwrap());
    let mut h = Hand::new(w.0.id());
    h.window("way back");
    h.ok("begin", json!({ "title": "测试" }));
    let front = h.w.clone();
    good(&h.step("focus", &front, json!({})));
    let start = Instant::now();
    while !h.look().iter().any(|n| n["name"] == "URI 1") {
        assert!(start.elapsed() < Duration::from_secs(10), "网页没有打开");
    }
    let back = format!("{}/oauth/callback", h.f.url);
    let field = h.id("输入框", "URI 1");
    for bad in [format!("{}/pair", h.f.url), format!("{back}?code=1")] {
        assert_eq!(h.step("type", &field, json!({ "text": bad }))["ok"], false, "{bad}");
    }
    assert_eq!(h.step("type", &field, json!({ "text": back, "enter": true }))["ok"], false, "不按回车");
    good(&h.step("type", &field, json!({ "text": back })));
    assert_eq!(h.find("输入框", "URI 1")["value"], json!(back));
    let bar = h.look().into_iter().find(|n| n["role"] == "输入框" && n["name"] != "URI 1").expect("有地址栏")["ref"].as_str().unwrap().to_string();
    let r = h.step("type", &bar, json!({ "text": back }));
    assert!(r["ok"] == false && r["message"].as_str().unwrap().contains("自己的服务器"), "地址栏里不行：{r}");
    let id = h.w.clone();
    good(&h.step("close", &id, json!({})));
    drop(w);
    std::thread::sleep(Duration::from_millis(500));
    _ = std::fs::remove_dir_all(data);
}

/// 轮到你：自己的窗口浮到那个窗口上面，但是不抢键盘；接着做的时候自己让开，不会挡着点不到
#[test]
#[ignore]
fn comes_up_without_the_keyboard_and_steps_aside() {
    use opensync::core::system::rise;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    if !nobody() {
        return;
    }
    let (_w, mut h) = little("小窗口辛");
    let tap = h.id("文字", "点我");
    good(&h.step("click", &tap, json!({})));
    let front = unsafe { GetForegroundWindow() };
    // 和真的程序一样，窗口在一条一直收消息的线程上，浮上来也由那条线程叫
    let (say, hear) = std::sync::mpsc::channel::<u8>();
    let (tell, told) = std::sync::mpsc::channel::<isize>();
    let below = front.0 as isize;
    let ui = std::thread::spawn(move || unsafe {
        let w = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("自己的窗口"), WS_OVERLAPPEDWINDOW, 180, 140, 560, 520, None, None, None, None).unwrap();
        _ = SetWindowPos(w, Some(HWND(below as _)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        _ = tell.send(w.0 as isize);
        loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            match hear.recv_timeout(Duration::from_millis(5)) {
                Ok(small) => {
                    if small == 1 {
                        _ = ShowWindow(w, SW_SHOWMINNOACTIVE);
                    }
                    // 收在时钟旁边的：显示出来会拿走键盘，先还回去，再浮上来
                    if small == 2 {
                        _ = ShowWindow(w, SW_HIDE);
                        let before = opensync::core::system::in_use();
                        _ = ShowWindow(w, SW_SHOW);
                        _ = SetForegroundWindow(w);
                        opensync::core::system::give_back(before);
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    _ = tell.send(rise(true) as isize);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
        _ = DestroyWindow(w);
    });
    let mine = HWND(told.recv().unwrap() as _);
    // 从上往下数，先碰到谁
    let over = || {
        let mut at = unsafe { GetTopWindow(None) };
        while let Ok(x) = at {
            if x == mine || x == front {
                return x == mine;
            }
            at = unsafe { GetWindow(x, GW_HWNDNEXT) };
        }
        panic!("都没找到");
    };
    assert!(!over());
    for small in [0, 1, 2] {
        say.send(small).unwrap();
        assert_eq!(told.recv().unwrap(), 1);
        assert!(over() && unsafe { !IsIconic(mine).as_bool() }, "浮上来了，缩小的也出来了");
        assert_eq!(unsafe { GetForegroundWindow() }, front, "键盘还在原来的窗口");
        assert_eq!(unsafe { GetWindowLongW(mine, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0, 0, "不是一直置顶");
    }
    let tap = h.id("文字", "点了 1 下");
    good(&h.step("click", &tap, json!({})));
    h.find("文字", "点了 2 下");
    assert!(!over(), "接着做的时候让开了");
    drop(say);
    ui.join().unwrap();
}

/// 从头到尾都是真的，只有 AI 是假的：真的服务器派事情，真的程序去点真的窗口，该问的都问
#[test]
#[ignore]
fn with_the_real_server() {
    use opensync::core::client::{Client, Server};
    use opensync::core::*;
    if !nobody() {
        return;
    }
    let title = "小窗口戊";
    let _w = Mine(Command::new(build()).arg(title).spawn().unwrap());
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server");
    let node = Command::new("node").args(["../windows/tests/pc-play.mts", &port.to_string(), "window", title]).current_dir(dir).stdin(std::process::Stdio::null()).spawn();
    let _node = Mine(node.expect("要先装 Node"));
    let to = Server { url: format!("http://127.0.0.1:{port}"), token: "uitest".into() };
    let c = Client::new(to.clone());
    let begun = Instant::now();
    while c.call("GET", "/v1/prefs", None).is_err() {
        assert!(begun.elapsed() < Duration::from_secs(15), "服务器没起来");
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut s = Stage::with(opensync::ui::App::with(Store::with_server(to), Look::fixed(true)), WIDE);
    s.app.store.control(true);
    until(&mut s, |s| s.app.store.ready);
    // 坐在电脑前点「连接」就是同意
    s.app.store.connect("pc", vec!["read".into(), "write".into(), "run".into()], Default::default());
    until(&mut s, |s| s.app.store.connector("pc").is_some_and(|c| c.status == ConnectorStatus::On) && s.app.store.pc.allow);
    s.rest();
    s.click("发消息");
    s.type_text("写上名字，再清空");
    s.key(Modifiers::NONE, Key::Enter);
    let start = Instant::now();
    // 点「清空」要问，问的时候前面几步已经做完
    until(&mut s, |s| s.has("点「清空」？"));
    println!("到第一次问 {:?}", start.elapsed());
    s.rest();
    s.shot("pc-real-server-ask.png");
    s.click("清空");
    // 弹出来的「确定」也要问，卡片上写着窗口里的话
    until(&mut s, |s| s.has("点「确定」？"));
    let card = s.app.store.state.items.iter().rev().find_map(|i| match &i.card {
        Some(Card::Approval(a)) => Some(format!("{a:?}")),
        _ => None,
    });
    assert!(card.as_ref().is_some_and(|c| c.contains("找不回来")), "{card:?}");
    s.rest();
    s.click("确定");
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| i.kind == ItemKind::Agent && !i.text.is_empty()));
    let said = s.app.store.state.items.last().unwrap().text.clone();
    assert_eq!(said, "清空了。");
    println!("全部 {:?}", start.elapsed());
    s.rest();
    s.shot("pc-real-server.png");
}

/// 找装着的程序，只列名字，不打开
#[test]
#[ignore]
fn finding_an_app() {
    let mut h = Hand::new(0);
    for name in ["记事本", "notepad", "计算器"] {
        let start = Instant::now();
        let r = h.ok("find_app", json!({ "name": name }));
        println!("找{name} {:?} {r}", start.elapsed());
        assert!(!r["apps"].as_array().unwrap().is_empty());
    }
    let start = Instant::now();
    let r = h.ok("windows", json!({}));
    println!("开着 {} 个窗口，列出来 {:?}", r["windows"].as_array().unwrap().len(), start.elapsed());
}

fn decode(s: &str) -> Vec<u8> {
    let v = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    } as u32;
    let b: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    b.chunks(4).flat_map(|c| {
        let n = c.iter().fold(0, |n, x| n << 6 | v(*x)) << (6 * (4 - c.len()));
        [(n >> 16) as u8, (n >> 8) as u8, n as u8].into_iter().take(c.len() - 1)
    }).collect()
}
