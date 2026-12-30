//! 连着一个假的服务器，走真的网络：点了以后发出去的是什么，服务器说了什么以后界面变成什么样。
mod common;
#[path = "common/server.rs"]
mod server;

use std::time::{Duration, Instant};

use opensync::core::*;
use opensync::ui::Page;
use common::*;
use serde_json::{Value, json};
use server::*;
use synex_ui::prelude::{Id, Key, Modifiers};

#[test]
fn the_wrong_field_is_marked_until_it_changes() {
    let (mut s, f) = connected(WIDE);
    s.app.authorize("github", None);
    s.rest();
    s.focus(Id::new("auth-field").with("token"));
    s.type_text("abc");
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    f.wait("POST", "/v1/connectors/github/connect");
    until(&mut s, |s| s.app.store.wrong.is_some());
    s.rest();
    s.shot("wrong-field.png");
    let marks = |s: &Stage| s.h.semantics().iter().filter(|x| x.label.contains("不认这个令牌") || x.value.as_ref().is_some_and(|v| v.contains("不认这个令牌"))).count();
    assert_eq!(marks(&s), 1, "原因写在那一格，只写一次");
    // 光标已经在那一格里，直接改就行
    s.type_text("d");
    s.rest();
    assert!(s.app.store.wrong.is_none() && marks(&s) == 0);
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, |s| s.app.store.wrong.is_some());
    assert_eq!(f.wait("POST", "/v1/connectors/github/connect")["fields"]["token"], "abcd", "字接在刚才那一格后面");
}

#[test]
fn a_file_in_the_chat_can_be_opened() {
    use std::sync::Mutex;
    static OPENED: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());
    let (mut s, f) = connected(NARROW);
    s.app.open_file = |p| OPENED.lock().unwrap().push(p.into());
    let name = format!("a/..\\牙医 {}.txt", std::process::id());
    f.push(json!({ "type": "item", "item": { "id": "u9", "at": 1, "kind": "user", "text": "看这个", "files": [{ "id": "f1", "name": name, "mime": "text/plain", "size": 20, "url": "/v1/files/f1" }] } }));
    let label = format!("打开 {name}");
    until(&mut s, |s| s.has(&label));
    s.rest();
    s.click(&label);
    until(&mut s, |_| !OPENED.lock().unwrap().is_empty());
    let p = OPENED.lock().unwrap()[0].clone();
    assert!(p.starts_with(std::env::temp_dir().join("PersonalAgent").join("f1")) && p.parent().unwrap().ends_with("f1"), "{p:?}");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "牙医：明天 11:00");
    assert!(s.app.store.fetching.is_empty());
    _ = std::fs::remove_file(p);
}

#[test]
fn a_message_goes_out_and_the_answer_streams_in() {
    let (mut s, f) = connected(NARROW);
    s.click("帮我看看饮料零食");
    let b = f.wait("POST", "/v1/messages");
    assert_eq!((&b["text"], &b["fromReply"]), (&json!("帮我看看饮料零食"), &json!(true)));
    f.push(json!({ "type": "run", "run": { "state": "thinking" } }));
    until(&mut s, |s| s.has("正在输入"));
    s.run(0.6);
    s.click("停止");
    f.wait("POST", "/v1/run/stop");
    f.push(json!({ "type": "item", "item": { "id": "n1", "at": 1, "kind": "agent", "text": "", "streaming": true } }));
    for part in ["附近", "两家", "还开着：**海边便利店**和鲜市超市。"] {
        f.push(json!({ "type": "delta", "id": "n1", "text": part }));
        s.run(0.05);
    }
    until(&mut s, |s| s.app.store.state.items.last().unwrap().text.ends_with("鲜市超市。"));
    assert!(!s.has("正在输入"), "三个点的气泡变成了正在写的这条");
    f.push(json!({ "type": "item", "item": { "id": "n1", "at": 1, "kind": "agent", "text": "附近两家还开着：**海边便利店**和鲜市超市。", "replies": ["选第一家"] } }));
    f.push(json!({ "type": "run", "run": { "state": "idle" } }));
    until(&mut s, |s| s.has("选第一家"));
    s.rest();
    s.shot("online-answer.png");
}

#[test]
fn an_approval_is_sent_undone_and_finished() {
    let (mut s, f) = connected(NARROW);
    s.to("i21");
    s.click("以后给房东的回信直接发");
    s.focus(Id::new("approval").with("i21").with("body"));
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.type_text("周四在家。");
    s.click("发送");
    let b = f.wait("POST", "/v1/items/i21/action");
    assert_eq!(b, json!({ "type": "approve", "body": "周四在家。", "always": true }));
    let mut i = card("i21");
    i["card"]["status"] = json!("sending");
    i["card"]["undoUntil"] = json!(1798278780000.0f64 + 5000.0);
    f.push(json!({ "type": "item", "item": i }));
    until(&mut s, |s| s.h.semantics().iter().any(|x| x.label.starts_with("撤销")));
    s.run(0.6);
    s.shot("online-undo.png");
    let undo = s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with("撤销")).unwrap();
    s.click(&undo);
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.body == json!({ "type": "undo" })));
    i["card"]["status"] = json!("done");
    f.push(json!({ "type": "item", "item": i }));
    until(&mut s, |s| s.has("已发送"));
    s.rest();
    assert!(!s.has("不发"), "收成一行");
}

#[test]
fn connecting_opens_the_login_page_and_reports_back() {
    let (mut s, f) = connected(WIDE);
    s.click("连接 Notion");
    s.rest();
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    let b = f.wait("POST", "/v1/connectors/notion/connect");
    assert!(!b["granted"].as_array().unwrap().is_empty());
    until(&mut s, |s| s.h.commands.iter().any(|c| format!("{c:?}").contains("login.example.com")));
    let mut c: Value = serde_json::from_str::<Value>(include_str!("../../shared/fixtures/state.json")).unwrap()["connectors"].as_array().unwrap().iter().find(|c| c["id"] == "notion").unwrap().clone();
    c["status"] = json!("connecting");
    f.push(json!({ "type": "connector", "connector": c }));
    until(&mut s, |s| s.has("正在连接 Notion"));
    s.run(0.6);
    s.shot("online-connecting.png");
    c["status"] = json!("on");
    f.push(json!({ "type": "connector", "connector": c }));
    let mut i = card("i27");
    i["card"]["status"] = json!("on");
    f.push(json!({ "type": "item", "item": i }));
    until(&mut s, |s| s.has("Notion 已连接"));
    s.rest();
    assert!(s.h.semantics().iter().any(|x| x.label.contains("Notion 连好了")));
}

/// 已经连着、只给了「看」的服务，再加「改」：状态一直是「已连接」，不能一点就说连好了
#[test]
fn adding_a_permission_waits_for_the_real_result() {
    let (mut s, f) = connected(WIDE);
    let mut c: Value = serde_json::from_str::<Value>(include_str!("../../shared/fixtures/state.json")).unwrap()["connectors"].as_array().unwrap().iter().find(|c| c["id"] == "notion").unwrap().clone();
    (c["status"], c["granted"], c["since"]) = (json!("on"), json!(["read"]), json!(1000));
    f.push(json!({ "type": "connector", "connector": c }));
    let mut i = card("i27");
    i["card"]["need"] = json!("write");
    f.push(json!({ "type": "item", "item": i }));
    until(&mut s, |s| s.has("给 Notion 加权限"));
    s.click("给 Notion 加权限");
    s.rest();
    assert!(s.has("去同意"));
    s.shot("online-more.png");
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    let b = f.wait("POST", "/v1/connectors/notion/connect");
    assert!(b["granted"].as_array().unwrap().contains(&json!("write")), "缺的权限先帮你打开");
    until(&mut s, |s| s.h.commands.iter().any(|c| format!("{c:?}").contains("login.example.com")));
    let done = |s: &Stage| s.h.semantics().iter().any(|x| x.label.contains("连好了"));
    s.run(1.0);
    assert!(!done(&s) && s.has("取消"));
    i["card"]["status"] = json!("connecting");
    f.push(json!({ "type": "item", "item": i }));
    s.run(0.5);
    // 在登录页点了拒绝：留在抽屉里，说原因
    (i["card"]["status"], i["card"]["error"]) = (json!("failed"), json!("你在登录页点了拒绝。"));
    f.push(json!({ "type": "item", "item": i }));
    until(&mut s, |s| s.app.store.connecting.get("notion").is_some_and(|t| !t.busy()));
    s.rest();
    assert!(!done(&s) && s.has("去同意"));
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    (c["granted"], c["since"]) = (json!(["read", "write"]), json!(2000));
    until(&mut s, |_| f.got.lock().unwrap().iter().filter(|r| r.path.ends_with("/connect")).count() == 2);
    f.push(json!({ "type": "connector", "connector": c }));
    until(&mut s, |s| done(s));
}

/// 手机上连到一半就关掉了：这里的按钮不能一直锁着
#[test]
fn a_login_left_by_another_device_does_not_lock_the_card() {
    let (mut s, f) = connected(WIDE);
    let mut i = card("i27");
    i["card"]["status"] = json!("connecting");
    f.push(json!({ "type": "item", "item": i }));
    s.run(1.0);
    assert!(s.has("连接 Notion") && s.has("先不连"));
}

/// 发出去了，只是回执没收到：不能还写着「没发出去」
#[test]
fn a_message_the_server_has_is_not_unsent() {
    let (mut s, f) = connected(WIDE);
    let id = s.app.store.state.items.last().unwrap().id.clone();
    s.app.store.unsent.insert(id.clone());
    f.push(json!({ "type": "reset" }));
    until(&mut s, |s| s.app.store.unsent.is_empty());
}

/// 手机丢了：在设置里取消配对
#[test]
fn a_lost_phone_can_be_removed() {
    let (mut s, f) = connected(WIDE);
    s.open(Page::Settings);
    until(&mut s, |s| s.has("取消配对 旧手机"));
    s.focus(Id::new("device").with("d1"));
    s.key(Modifiers::NONE, Key::Enter);
    s.rest();
    s.shot("online-device.png");
    s.click("取消配对");
    f.wait("DELETE", "/v1/devices/d1");
}

#[test]
fn pages_change_things_on_the_server() {
    let (mut s, f) = connected(WIDE);
    s.open(Page::Upcoming);
    s.click("新建提醒");
    s.rest();
    s.type_text("带伞");
    s.click("保存");
    let b = f.wait("POST", "/v1/reminders");
    assert_eq!(b["text"], "带伞");
    assert!(b["at"].as_f64().unwrap() > 1798278780000.0);
    s.rest();
    s.click("暂停");
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.path.starts_with("/v1/reminders/") && r.body["paused"] == json!(true)));

    s.open(Page::Memory);
    s.click("一直记着的");
    s.rest();
    s.click("加一条，例如 我吃素");
    s.type_text("我吃素");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(f.wait("POST", "/v1/memories")["text"], "我吃素");
    s.click("删掉「不吃香菜」");
    s.rest();
    s.click("删除");
    f.wait("DELETE", "/v1/memories/m3");

    s.open(Page::Settings);
    s.tab_to("它的名字");
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.type_text("小雨");
    s.key(Modifiers::NONE, Key::Tab);
    assert_eq!(f.wait("PATCH", "/v1/persona")["name"], "小雨");
    s.focus(Id::new("phone"));
    s.key(Modifiers::NONE, Key::Enter);
    assert!(s.h.commands.iter().any(|c| format!("{c:?}").contains(&format!("{}/pair", f.url))));
    s.focus(Id::new("grant-back").with("calendar.write"));
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.method == "DELETE" && r.path.contains("grants")));

    s.open(Page::Connectors);
    let row = s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with("Google 日历")).unwrap();
    s.click(&row);
    s.rest();
    s.click("每次都问我");
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.body["ask"] == json!("always")));
}

fn count(f: &Fake, method: &str, path: &str) -> usize {
    f.got.lock().unwrap().iter().filter(|r| r.method == method && r.path == path).count()
}
fn said(s: &Stage, text: &str) -> bool {
    s.h.semantics().iter().any(|x| x.label.contains(text) || x.value.as_ref().is_some_and(|v| v.contains(text)))
}

/// 电脑睡着、网断了的时候到点的提醒，连上以后还要弹出来，对话也不能重来一遍
#[test]
fn a_reminder_that_fires_while_offline_still_arrives() {
    let (mut s, f) = connected(WIDE);
    s.open(Page::Settings);
    assert_eq!(*f.states.lock().unwrap(), 1);
    f.down.store(true, std::sync::atomic::Ordering::Relaxed);
    f.drop_streams();
    until(&mut s, |s| matches!(s.app.store.link, Link::Offline(_)));
    f.push(json!({ "type": "item", "item": { "id": "late", "at": 1, "kind": "agent", "text": "该出门看牙医了" } }));
    f.push(json!({ "type": "notify", "title": "提醒", "body": "该出门看牙医了", "itemId": "late" }));
    f.down.store(false, std::sync::atomic::Ordering::Relaxed);
    until(&mut s, |s| s.app.store.link == Link::Online && s.app.store.state.items.last().unwrap().id == "late");
    until(&mut s, |s| said(s, "该出门看牙医了"));
    assert_eq!(*f.states.lock().unwrap(), 1, "接着听就行，不用重取");
    assert_eq!(s.app.store.state.items.iter().filter(|i| i.id == "late").count(), 1);
}

/// 配对码填错时，原来那个还连着，不能说「连上了」；填对了就换过去，旧的东西一样不留
#[test]
fn pairing_with_another_server_tells_the_truth() {
    let (mut s, f) = connected(WIDE);
    let other = Fake::start();
    other.reply("/v1/pair", 403, json!({ "error": { "code": "code", "message": "配对码不对。" } }), 80);
    s.open(Page::Settings);
    s.focus(Id::new("pair-other"));
    s.key(Modifiers::NONE, Key::Enter);
    s.rest();
    s.app.store.pair(&other.url, "000000");
    s.run(0.05);
    assert!(!said(&s, "连上了"));
    until(&mut s, |s| said(s, "配对码不对"));
    assert!(!said(&s, "连上了") && s.app.store.server_url() == f.url);
    // 填对了，可是那边还没准备好：说清楚，也留一条回这台电脑的路
    other.reply("/v1/pair", 200, json!({ "token": "t" }), 0);
    other.reply("/v1/state", 500, json!({ "error": { "code": "x", "message": "服务器还没准备好。" } }), 0);
    s.app.store.unsent.insert("u1".into());
    s.app.store.pair(&other.url, "123456");
    until(&mut s, |s| !s.app.store.ready && matches!(s.app.store.link, Link::Offline(_)));
    s.rest();
    s.shot("pair-offline.png");
    assert!(s.has("改用这台电脑") && s.has("手动连接") && s.app.store.unsent.is_empty() && !f.streaming_after_push());
    other.say.lock().unwrap().remove("/v1/state");
    until(&mut s, |s| s.app.store.link == Link::Online && s.app.store.ready);
    s.rest();
    assert!(s.app.store.server_url() == other.url && s.app.page == Page::Chat);
}

/// 服务器在别处：配对网页打不开，码和二维码直接写在窗口里
#[test]
fn the_phone_code_is_shown_for_a_server_elsewhere() {
    let (mut s, f) = join(WIDE, Fake::at("127.0.0.2"));
    let qr: Vec<String> = (0..29).map(|y| (0..29).map(|x| if x < 7 && y < 7 || (x * 7 + y * 3) % 5 < 2 { '1' } else { '0' }).collect()).collect();
    f.reply("/v1/pair/code", 200, json!({ "code": "346344", "url": "https://agent.example.com", "qr": qr }), 0);
    s.open(Page::Settings);
    s.focus(Id::new("phone"));
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, |s| s.has("配对二维码"));
    s.rest();
    s.shot("phone-code.png");
    assert!(s.has("https://agent.example.com") && s.has("346 344"));
    assert!(!s.h.commands.iter().any(|c| format!("{c:?}").contains("/pair")), "不打开那个只能在服务器上看的网页");
}

/// 在手机上取消了这台电脑：回到开始页说清楚，对话不留在这里
#[test]
fn a_removed_device_goes_back_to_the_start() {
    let (mut s, f) = connected(WIDE);
    s.open(Page::Settings);
    let no = json!({ "error": { "code": "auth", "message": "这台设备还没配对，或者已经被取消了。" } });
    f.reply("/v1/state", 401, no.clone(), 0);
    f.reply("/v1/events", 401, no, 0);
    f.drop_streams();
    until(&mut s, |s| !s.app.store.ready);
    s.rest();
    s.shot("removed.png");
    assert!(s.has("用这台电脑") && s.has("手动连接") && said(&s, "已经被取消了"));
    assert!(s.app.store.state.items.is_empty() && s.app.store.server_url().is_empty() && s.app.page == Page::Chat);
}

/// 慢的网络上连点几下加号：最后是点出来的那个数，下单也用这个数
#[test]
fn quick_clicks_on_a_quantity_all_count() {
    let (mut s, f) = connected(WIDE);
    let mut i = card("i7");
    let line = i["card"]["items"][0]["id"].as_str().unwrap().to_string();
    let first = i["card"]["items"][0]["qty"].as_i64().unwrap();
    f.reply("/v1/items/i7/action", 200, json!({}), 150);
    let qty = |s: &Stage| match &s.app.store.state.items.iter().find(|i| i.id == "i7").unwrap().card {
        Some(Card::Basket(b)) => b.items[0].qty,
        _ => panic!(),
    };
    for n in 1..=5 {
        let q = qty(&s) + 1;
        s.app.store.act("i7", CardAction::Qty { id: line.clone(), qty: q });
        assert_eq!(qty(&s), first + n);
        s.run(0.02);
        // 服务器回的还是第一下以后的样子
        i["card"]["items"][0]["qty"] = json!(first + 1);
        f.push(json!({ "type": "item", "item": i }));
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(40) {
            s.run(0.01);
        }
        assert_eq!(qty(&s), first + n, "别跳回去");
    }
    s.app.store.act("i7", CardAction::Confirm);
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.body["type"] == "confirm"));
    let sent: Vec<Value> = f.got.lock().unwrap().iter().filter(|r| r.path.ends_with("i7/action")).map(|r| r.body.clone()).collect();
    assert_eq!(sent[sent.len() - 2], json!({ "type": "qty", "id": line, "qty": first + 5 }), "确认之前，最后的数量先到：{sent:?}");
    assert!(sent.len() < 7, "中间的几下并成一次");
}

/// 数量没改成：退回原来的数，后面排着的「确认」也不发
#[test]
fn a_failed_quantity_does_not_order() {
    let (mut s, f) = connected(WIDE);
    let i = card("i7");
    let line = i["card"]["items"][0]["id"].as_str().unwrap().to_string();
    let first = i["card"]["items"][0]["qty"].as_i64().unwrap();
    f.reply("/v1/items/i7/action", 500, json!({ "error": { "code": "x", "message": "这一单改不了了。" } }), 60);
    s.app.store.act("i7", CardAction::Qty { id: line, qty: first + 3 });
    s.app.store.act("i7", CardAction::Confirm);
    until(&mut s, |s| said(s, "这一单改不了了"));
    s.run(0.2);
    match &s.app.store.state.items.iter().find(|i| i.id == "i7").unwrap().card {
        Some(Card::Basket(b)) => assert_eq!(b.items[0].qty, first),
        _ => panic!(),
    }
    assert!(!f.got.lock().unwrap().iter().any(|r| r.body["type"] == "confirm") && s.app.store.acting.is_empty());
}

/// 取更早的对话失败时，不能一帧一次地重试、弹满屏的提示
#[test]
fn older_messages_are_not_asked_for_in_a_loop() {
    let (mut s, f) = connected(WIDE);
    f.reply("/v1/items", 500, json!({ "error": { "code": "x", "message": "取不到。" } }), 0);
    s.app.store.state.has_more = true;
    let asked = || f.got.lock().unwrap().iter().filter(|r| r.path.starts_with("/v1/items?before=")).count();
    s.app.store.load_older();
    until(&mut s, |_| asked() == 1);
    for _ in 0..60 {
        s.app.store.load_older();
        s.run(0.02);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(asked(), 1);
    assert!(!said(&s, "取不到"));
}

/// 自己加的服务地址填错了：没连上也能删掉
#[test]
fn a_service_that_never_connected_can_be_removed() {
    let (mut s, f) = connected(WIDE);
    let mine = json!({ "id": "own1", "name": "公司知识库", "blurb": "自己加的", "icon": "symbol:globe", "category": "own", "can": [], "route": "mcp", "auth": "none", "status": "off", "scopes": [], "granted": [], "ask": "some", "events": false, "custom": true });
    f.reply("/v1/connectors", 200, mine, 0);
    s.open(Page::Connectors);
    s.app.store.add_service("公司知识库", "http://127.0.0.1:9/mcp", "");
    // 回答比推送先到，也要接着打开连接那一步
    until(&mut s, |s| s.has("连接公司知识库") && s.has("删掉公司知识库"));
    s.rest();
    s.shot("own-service.png");
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::SHIFT, Key::Tab);
    s.key(Modifiers::NONE, Key::Enter);
    s.rest();
    assert!(s.has("删掉公司知识库？"));
    s.click("删掉");
    f.wait("DELETE", "/v1/connectors/own1");
    s.rest();
    assert!(!s.has("连接公司知识库"), "抽屉也收起来");
}

/// 测试还没出结果就换了一家：晚到的结果说的是上一家，不能写在这一家下面
#[test]
fn a_late_ai_answer_is_not_shown_for_another_provider() {
    let (mut s, f) = connected(WIDE);
    f.reply("/v1/ai/test", 200, json!({ "ok": true, "message": "能用", "ms": 840, "checks": [] }), 120);
    f.reply("/v1/ai/models", 200, json!({ "models": ["old-model"] }), 120);
    let form = opensync::core::store::AiForm { preset: "deepseek".into(), model: "m".into(), base_url: "https://x".into(), api_key: "k".into(), effort: "low".into() };
    s.app.store.test_ai(&form);
    s.app.store.list_models(&form);
    s.app.store.forget_test();
    s.app.store.forget_models();
    until(&mut s, |_| count(&f, "POST", "/v1/ai/test") == 1 && count(&f, "POST", "/v1/ai/models") == 1);
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(400) {
        s.run(0.02);
        std::thread::sleep(Duration::from_millis(5));
    }
    use opensync::core::store::Task;
    assert!(s.app.store.ai_test == Task::Idle && s.app.store.models == Task::Idle);
}

/// 浏览器里登录着，把抽屉关掉又打开：连好了照样收起来说一声
#[test]
fn a_sheet_opened_again_during_the_login_still_closes() {
    let (mut s, f) = connected(WIDE);
    s.app.authorize("notion", None);
    s.rest();
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    f.wait("POST", "/v1/connectors/notion/connect");
    until(&mut s, |s| s.h.commands.iter().any(|c| format!("{c:?}").contains("login.example.com")));
    s.key(Modifiers::NONE, Key::Escape);
    s.rest();
    assert!(!s.has("取消"));
    s.app.authorize("notion", None);
    s.rest();
    assert!(s.has("取消"));
    let mut c: Value = serde_json::from_str::<Value>(include_str!("../../shared/fixtures/state.json")).unwrap()["connectors"].as_array().unwrap().iter().find(|c| c["id"] == "notion").unwrap().clone();
    c["status"] = json!("on");
    f.push(json!({ "type": "connector", "connector": c }));
    until(&mut s, |s| said(s, "连好了"));
    s.rest();
    assert!(!s.has("连接 Notion"));
}

/// 正文在手机上改过又撤回来：这里没动过就换成新的，写到一半就留着这里的
#[test]
fn a_letter_edited_on_the_phone_is_the_one_shown_here() {
    let (mut s, f) = connected(NARROW);
    s.to("i21");
    let mut i = card("i21");
    i["card"]["body"] = json!("手机上改过：周四下午才在家");
    f.push(json!({ "type": "item", "item": i }));
    until(&mut s, |s| said(s, "周四下午才在家"));
    s.focus(Id::new("approval").with("i21").with("body"));
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.type_text("我在电脑上写的");
    i["card"]["body"] = json!("手机上又改了");
    f.push(json!({ "type": "item", "item": i }));
    s.run(0.4);
    s.click("发送");
    assert_eq!(f.wait("POST", "/v1/items/i21/action")["body"], "我在电脑上写的");
}
