//! 验证码它自己拿；电脑上的通知；早上第一条消息；用密码连 Gmail；短信验证码。通知都是编的。
mod common;
#[path = "common/server.rs"]
mod server;
use std::sync::Mutex;
use std::time::Duration;

use opensync::core::pc::notices::{Center, Notice as Toast, Source};
use opensync::core::store::Task;
use opensync::core::*;
use opensync::ui::Page;
use common::*;
use serde_json::{Value, json};
use server::*;
use synex_ui::prelude::{Id, Key, Modifiers};

const NOW: f64 = 1798278780000.0;
const LOOKS: [(&str, (f32, f32), bool); 4] = [("wide-dark", WIDE, true), ("wide-light", WIDE, false), ("narrow-dark", NARROW, true), ("narrow-light", NARROW, false)];

/// 停在验证码上的浏览器卡片
fn blocked(id: &str, auto: Value, sending: bool) -> Value {
    json!({ "id": id, "at": NOW, "kind": "card", "card": { "type": "browser", "title": "看 X 的订阅", "site": "x.com", "url": "https://x.com/", "status": "blocked",
        "block": { "kind": "code", "title": "填一下验证码", "hint": "验证码已发到 a****@example.com", "sending": sending, "auto": auto } } })
}
fn auto(state: &str) -> Value {
    json!({ "state": state, "from": "Gmail、电脑通知", "text": (state == "found").then_some("SRT：รหัสยืนยันของคุณคือ ••••••，5 分钟内有效，不要告诉任何人") })
}
const ACT: &str = "/v1/items/b1/action";

#[test]
fn the_code_it_gets_by_itself_in_every_state() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new((size.0, 1500.0), dark);
        let mut old = blocked("old", Value::Null, false);
        old["card"]["block"].as_object_mut().unwrap().remove("auto");
        s.app.store.state.items = ["ask", "looking", "found", "none"].iter().map(|x| blocked(x, auto(x), false)).chain([old]).map(|v| serde_json::from_value(v).unwrap()).collect();
        s.run(1.0);
        s.rest();
        s.shot(&format!("code-auto-{name}.png"));
        for t in ["让小满自己填", "就用这个", "再等一次", "正在等验证码"] {
            assert!(s.has(t), "{t}");
        }
        // 自己填的框，每一张上都在
        assert_eq!(s.h.semantics().iter().filter(|x| x.label == "填进去").count(), 5);
        s.idle(30.0);
        assert_eq!(s.idle(60.0), 0, "等的时候不一直重画");
    }
}

#[test]
fn let_it_fill_the_code() {
    let (mut s, f) = connected(WIDE);
    let put = |f: &Fake, a: Value, sending: bool| f.push(json!({ "type": "item", "item": blocked("b1", a, sending) }));
    put(&f, auto("ask"), false);
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| i.id == "b1"));
    s.to("b1");
    s.click("x.com 以后都这样");
    s.click("让小满自己填");
    assert_eq!(f.wait("POST", ACT), json!({ "type": "autocode", "always": true }));
    put(&f, auto("looking"), false);
    until(&mut s, |s| s.has("正在等验证码"));
    s.rest();
    assert!(!s.has("让小满自己填"));
    // 等的时候自己填也行
    s.focus(Id::new("browser-card").with("b1").with("code").with("field"));
    s.type_text("123456");
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.path == ACT && r.body == json!({ "type": "code", "code": "123456" })));
    put(&f, auto("found"), false);
    until(&mut s, |s| s.has("就用这个"));
    s.rest();
    s.click("就用这个");
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.path == ACT && r.body == json!({ "type": "autocode" })));
    put(&f, auto("none"), false);
    until(&mut s, |s| s.has("再等一次"));
    s.rest();
    // 正在填：另一条路收起来
    put(&f, auto("found"), true);
    s.run(1.0);
    until(&mut s, |s| !s.has("再等一次") && !s.has("就用这个"));
}

#[test]
fn the_same_choice_over_the_live_picture() {
    for (name, size, dark) in LOOKS {
        let f = Fake::start();
        let mut v = sample();
        v["demo"] = json!(false);
        v["browser"] = json!({ "ready": true, "open": true, "url": "https://x.com/", "title": "X", "control": "agent", "itemId": "b1" });
        v["items"] = json!([blocked("b1", auto("ask"), false)]);
        f.reply("/v1/state", 200, v, 0);
        f.first.lock().unwrap().push((1, frame(1280, 800, PAGE)));
        let (mut s, f) = join_as(size, f, opensync::ui::theme::Look::fixed(dark));
        s.app.open(Page::Browser);
        until(&mut s, |s| s.app.store.live.as_ref().is_some_and(|l| l.frame.is_some()));
        s.rest();
        s.shot(&format!("code-auto-live-{name}.png"));
        s.click("让小满自己填");
        assert_eq!(f.wait("POST", ACT), json!({ "type": "autocode" }));
    }
}

// ---------- 电脑上的通知 ----------

static CENTER: Mutex<Vec<u32>> = Mutex::new(Vec::new());
struct Pretend;
impl Center for Pretend {
    fn ids(&mut self) -> Option<Vec<u32>> {
        Some(CENTER.lock().unwrap().clone())
    }
    fn read(&mut self, id: u32) -> Option<Toast> {
        Some(Toast { id: id.to_string(), app: "聊天".into(), title: "阿明".into(), text: format!("第 {id} 句"), at: id as f64 })
    }
}

#[test]
fn notices_are_sent_only_while_connected() {
    let posts = |f: &Fake| f.got.lock().unwrap().iter().filter(|r| r.path == "/v1/pc/notices").map(|r| r.body.clone()).collect::<Vec<_>>();
    let set = |f: &Fake, status: &str| {
        let mut c = sample()["connectors"].as_array().unwrap().iter().find(|c| c["id"] == "notices").unwrap().clone();
        c["status"] = json!(status);
        f.push(json!({ "type": "connector", "connector": c }));
    };
    let f = Fake::start();
    let mut v = sample();
    v["demo"] = json!(false);
    for c in v["connectors"].as_array_mut().unwrap() {
        if c["id"] == "notices" {
            c["status"] = json!("off");
        }
    }
    f.reply("/v1/state", 200, v, 0);
    let (mut s, f) = join(WIDE, f);
    *CENTER.lock().unwrap() = vec![1, 2];
    s.app.store.toasts = Some(Source { open: || Box::new(Pretend), every: Duration::from_millis(30) });
    s.app.store.control(false);
    s.run(0.2);
    std::thread::sleep(Duration::from_millis(150));
    assert!(posts(&f).is_empty(), "没有连就不看");

    set(&f, "on");
    until(&mut s, |_| !posts(&f).is_empty());
    let b = &posts(&f)[0];
    assert_eq!((b["first"].as_bool(), b["add"].as_array().unwrap().len(), &b["gone"]), (Some(true), 2, &json!([])));
    assert!(b["name"].is_string() && b["idle"].is_u64());
    assert_eq!(b["add"][0], json!({ "id": "1", "app": "聊天", "title": "阿明", "text": "第 1 句", "at": 1.0 }));
    // 没有变化就不说话
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(posts(&f).len(), 1);
    // 服务器那边没收下：下次接着交
    f.reply("/v1/pc/notices", 500, json!({}), 0);
    *CENTER.lock().unwrap() = vec![2, 3];
    until(&mut s, |_| posts(&f).len() > 3);
    f.reply("/v1/pc/notices", 200, json!({}), 0);
    // 电脑很忙的时候，路上可能还有一次没交到的
    let calm = |f: &Fake| (0..20).any(|_| {
        let n = posts(f).len();
        std::thread::sleep(Duration::from_millis(200));
        posts(f).len() == n
    });
    assert!(calm(&f), "交到了就不再重复");
    let n = posts(&f).len();
    let b = posts(&f).pop().unwrap();
    assert_eq!((b["first"].as_bool(), &b["add"][0]["id"], &b["gone"]), (Some(false), &json!("3"), &json!(["1"])));
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(posts(&f).len(), n, "交到了就不再重复");

    // 断开：马上不看
    set(&f, "off");
    until(&mut s, |s| s.app.store.connector("notices").unwrap().status == ConnectorStatus::Off);
    std::thread::sleep(Duration::from_millis(60));
    *CENTER.lock().unwrap() = vec![7, 8, 9];
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(posts(&f).len(), n);
    // 问让不让读：只回让不让，不用总开关
    f.job("j1", "notices", json!({}));
    until(&mut s, |_| f.result("j1").is_some());
    let r = f.result("j1").unwrap();
    assert!(r["ok"] == true && r["value"]["allowed"].is_boolean(), "{r}");
}

// ---------- 设置和连接 ----------

#[test]
fn the_morning_message_and_programs_it_does_not_read() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new((size.0, 3600.0), dark);
        s.open(Page::Settings);
        s.shot(&format!("settings-all-{name}.png"));
        assert!(s.has("重新看 Discord 的通知") && s.has("收回：x.com 的验证码自己去拿"));
        // 老的服务器没有早上那一条；没连「电脑通知」、也没有不看的，就不提
        (s.app.store.state.prefs.morning, s.app.store.state.prefs.mute) = (None, vec![]);
        s.app.store.state.connectors.iter_mut().filter(|c| c.id == "notices").for_each(|c| c.status = ConnectorStatus::Off);
        s.rest();
        assert!(!s.has("早上第一条消息") && !s.has("重新看 Discord 的通知"));
    }
    let (mut s, f) = connected((1200.0, 3600.0));
    s.open(Page::Settings);
    let sent = |s: &mut Stage, want: Value| until(s, |_| f.got.lock().unwrap().iter().any(|r| r.method == "PATCH" && r.path == "/v1/prefs" && r.body == want));
    s.click("早上第一条消息");
    sent(&mut s, json!({ "morning": "" }));
    s.rest();
    let mut p = sample()["prefs"].clone();
    p["morning"] = json!("");
    f.push(json!({ "type": "prefs", "prefs": p }));
    until(&mut s, |s| s.app.store.state.prefs.morning.as_deref() == Some(""));
    s.rest();
    assert!(!s.has("早上第一条消息几点"));
    s.click("早上第一条消息");
    sent(&mut s, json!({ "morning": "08:10" }));
    s.rest();
    assert!(s.has("早上第一条消息几点"));
    s.click("重新看 Discord 的通知");
    sent(&mut s, json!({ "mute": [] }));
    s.rest();
    assert!(!s.has("重新看 Discord 的通知"));
    s.click("收回：x.com 的验证码自己去拿");
    f.wait("DELETE", "/v1/grants/code%3Ax.com");
}

#[test]
fn gmail_with_a_password_needs_no_browser() {
    let f = Fake::start();
    let mut v = sample();
    let gmail = v["connectors"].as_array_mut().unwrap().iter_mut().find(|c| c["id"] == "gmail").unwrap();
    (gmail["status"], gmail["granted"]) = (json!("off"), json!([]));
    gmail["setup"] = json!({ "steps": ["打开 Google 账号的两步验证", "生成一个应用专用密码，填在这里"], "fields": [
        { "id": "user", "label": "邮箱", "placeholder": "you@gmail.com", "secret": false, "value": "", "optional": false },
        { "id": "pass", "label": "应用专用密码", "placeholder": "16 个字母", "secret": true, "value": "", "optional": false }] });
    let mut on = gmail.clone();
    (on["status"], on["granted"], on["since"]) = (json!("on"), json!(["read", "write"]), json!(NOW));
    f.reply("/v1/state", 200, v, 0);
    f.reply("/v1/connectors/gmail/connect", 200, json!({ "ok": true, "status": "on" }), 150);
    let (mut s, f) = join(WIDE, f);
    let login = |s: &Stage| s.h.commands.iter().any(|c| format!("{c:?}").contains("OpenUrl"));
    s.app.authorize("gmail", None);
    s.rest();
    s.shot("connect-gmail-password.png");
    s.focus(Id::new("auth-field").with("user"));
    s.type_text("me@example.com");
    s.focus(Id::new("auth-field").with("pass"));
    s.type_text("abcdabcdabcdabcd");
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    s.run(0.05);
    assert!(s.has("正在连接"));
    s.shot("connect-gmail-busy.png");
    f.wait("POST", "/v1/connectors/gmail/connect");
    f.push(json!({ "type": "connector", "connector": on }));
    until(&mut s, |s| !s.app.store.connecting.contains_key("gmail") && s.app.store.connector("gmail").unwrap().status == ConnectorStatus::On);
    s.rest();
    assert!(!login(&s), "不用打开登录页");
    assert!(!s.has("连接 Gmail") && !s.has("正在连接"), "连好就收起来");
}

/// 点一下「同意」就去连，不用照着步骤做；想自己填也行
#[test]
fn one_click_lets_it_connect_by_itself() {
    for (size, name) in [(WIDE, "wide"), (NARROW, "narrow")] {
        let f = Fake::start();
        let mut v = sample();
        let gmail = v["connectors"].as_array_mut().unwrap().iter_mut().find(|c| c["id"] == "gmail").unwrap();
        (gmail["status"], gmail["granted"]) = (json!("off"), json!([]));
        gmail["setup"] = json!({ "steps": ["打开应用专用密码页", "复制 16 个字母"], "auto": ["打开 Google 的「应用专用密码」页", "建一个只给它用的密码，填回来连上", "不想用了，在 Google 账号里删掉这个密码，它就连不上了"], "fields": [
            { "id": "email", "label": "Gmail 地址", "placeholder": "name@gmail.com", "secret": false, "value": "", "optional": false }] });
        let with = |status: &str, error: Value| {
            let mut c = gmail.clone();
            (c["status"], c["error"]) = (json!(status), error);
            json!({ "type": "connector", "connector": c })
        };
        let (mut going, failed) = (with("connecting", Value::Null), with("off", json!("你的账号没开两步验证")));
        going["connector"]["linking"] = json!(true);
        f.reply("/v1/state", 200, v, 0);
        f.reply("/v1/connectors/gmail/connect", 200, json!({ "ok": true, "status": "connecting" }), 0);
        let (mut s, f) = join(size, f);
        s.app.authorize("gmail", Some("看你的邮件"));
        s.rest();
        s.shot(&format!("connect-itself-{name}.png"));
        assert!(!s.has("Gmail 地址") && s.has("自己填"), "不摆出一堆要你填的");
        s.focus(Id::new("auth-hand"));
        s.key(Modifiers::NONE, Key::Enter);
        s.rest();
        assert!(s.has("Gmail 地址") && s.has("让它连"));
        s.focus(Id::new("auth-hand"));
        s.key(Modifiers::NONE, Key::Enter);
        s.rest();
        s.focus(Id::new("auth-go"));
        s.key(Modifiers::NONE, Key::Enter);
        let body = f.wait("POST", "/v1/connectors/gmail/connect");
        assert!(format!("{body:?}").contains("auto"));
        s.rest();
        assert!(!s.has("自己填"), "收起来，回到对话里看它做");
        f.push(going);
        until(&mut s, |s| s.app.store.connector("gmail").unwrap().status == ConnectorStatus::Connecting);
        assert!(s.app.store.connecting.get("gmail").is_some_and(|t| t.busy()));
        f.push(failed);
        until(&mut s, |s| matches!(s.app.store.connecting.get("gmail"), Some(Task::Failed(_))));
        s.app.authorize("gmail", None);
        s.rest();
        s.shot(&format!("connect-itself-failed-{name}.png"));
        assert!(s.has("你的账号没开两步验证"));
    }
}

#[test]
fn text_messages_wait_for_the_first_one() {
    let (mut s, f) = connected(WIDE);
    let set = |status: &str| {
        let mut c = sample()["connectors"].as_array().unwrap().iter().find(|c| c["id"] == "sms").unwrap().clone();
        (c["status"], c["since"]) = (json!(status), if status == "on" { json!(NOW) } else { Value::Null });
        json!({ "type": "connector", "connector": c })
    };
    f.push(set("off"));
    until(&mut s, |s| s.app.store.connector("sms").unwrap().status == ConnectorStatus::Off);
    s.app.authorize("sms", None);
    s.rest();
    s.shot("connect-sms.png");
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, |s| s.h.commands.iter().any(|c| format!("{c:?}").contains("login.example.com")));
    f.push(set("connecting"));
    until(&mut s, |s| s.app.store.connector("sms").unwrap().status == ConnectorStatus::Connecting);
    s.run(1.0);
    s.shot("connect-sms-waiting.png");
    assert!(s.has("正在连接") && s.app.store.connecting.get("sms") == Some(&Task::Busy) && s.app.store.in_browser("sms"));
    f.push(set("on"));
    until(&mut s, |s| s.app.store.connecting.is_empty());
    s.rest();
    assert!(!s.has("正在连接"));
}
