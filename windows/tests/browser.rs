//! 它自己的浏览器：对话里的卡片和实时画面，连着假的服务器走真的网络。
mod common;
#[path = "common/server.rs"]
mod server;

use std::time::{Duration, Instant};

use opensync::core::live::Line;
use opensync::core::*;
use opensync::ui::Page;
use opensync::ui::theme::Look;
use common::*;
use serde_json::{Value, json};
use server::*;
use synex_ui::prelude::{Background, Event, Id, Image, Key, Modifiers, Rect, rect, vec2};

const PLAIN: Modifiers = Modifiers::NONE;
const PATH: &str = "/v1/browser/input";

/// 一张浏览器卡片，`more` 盖在样例上面
fn job(id: &str, more: Value) -> Value {
    let mut c = json!({ "type": "browser", "title": "查去清迈的火车", "site": "dticket.railway.co.th", "url": "https://www.dticket.railway.co.th/", "status": "working", "step": "点「搜索」", "shot": "/v1/files/page" });
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    json!({ "id": id, "at": 1798278780000.0, "kind": "card", "card": c })
}
fn need_code() -> Value {
    json!({ "kind": "code", "title": "填一下验证码", "hint": "已发到 08*-***-4521" })
}
/// 它的浏览器正在办最后那张卡片上的事
fn serve(items: Vec<Value>, browser: Value) -> Fake {
    let f = Fake::start();
    let mut s = sample();
    s["demo"] = json!(false);
    s["ai"]["configured"] = json!(true);
    s["browser"] = json!({ "ready": true, "open": true, "url": "https://www.dticket.railway.co.th/", "title": "订票", "control": "agent" });
    if let Some(last) = items.iter().rev().find(|i| i["kind"] == "card") {
        s["browser"]["itemId"] = last["id"].clone();
    }
    for (k, v) in browser.as_object().unwrap() {
        s["browser"][k] = v.clone();
    }
    if !items.is_empty() {
        s["items"] = Value::Array(items);
    }
    f.reply("/v1/state", 200, s, 0);
    f.reply("/v1/browser/control", 200, json!({ "ready": true, "open": true, "url": "https://www.dticket.railway.co.th/", "title": "订票", "control": "user", "itemId": "b1" }), 0);
    f.first.lock().unwrap().push((2, scene(json!({}))));
    f.first.lock().unwrap().push((1, frame(1280, 800, PAGE)));
    f
}
fn scene(more: Value) -> Vec<u8> {
    let mut s = json!({ "w": 1280, "h": 800, "url": "https://www.dticket.railway.co.th/", "title": "订票", "loading": false, "control": "agent", "tabs": [{ "id": "t1", "title": "订票", "on": true }] });
    for (k, v) in more.as_object().unwrap() {
        s[k] = v.clone();
    }
    s.to_string().into_bytes()
}
/// 打开实时画面，等到有画面
fn watching(f: Fake, size: (f32, f32), look: Look) -> (Stage, Fake) {
    let (mut s, f) = join_as(size, f, look);
    s.app.open(Page::Browser);
    until(&mut s, |s| s.app.store.live.as_ref().is_some_and(|l| l.frame.is_some()));
    s.rest();
    (s, f)
}
/// 深浅色、宽窄，再加一张自选背景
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

// ---------- 卡片 ----------

#[test]
fn every_state_of_the_card() {
    let mut wrong = need_code();
    wrong["error"] = json!("验证码不对，再看一眼。");
    let mut busy = need_code();
    busy["sending"] = json!(true);
    let ask = |b: &Value| json!({ "status": "blocked", "step": null, "block": b });
    let two = |a: Value, b: Value| vec![job("a", a), job("b", b)];
    let sheets = [
        ("work", two(json!({}), json!({ "shot": null, "title": "看 Telegram 消息", "site": "web.telegram.org", "step": "等网页打开" }))),
        ("code", two(ask(&need_code()), ask(&wrong))),
        ("login", two(ask(&busy), ask(&json!({ "kind": "login", "title": "登录一下", "error": "还没有登录好。" })))),
        ("user", two(json!({ "status": "user", "step": null, "block": need_code() }), json!({ "status": "user", "step": null }))),
        ("done", vec![job("a", json!({ "status": "done" })), job("b", json!({ "status": "stopped" })), job("c", json!({ "status": "done", "shot": null })), job("d", json!({ "status": "done" }))]),
    ];
    for (file, items) in &sheets {
        for (name, size, look) in looks() {
            let (mut s, _f) = join_as((size.0, 1080.0), serve(items.clone(), json!({ "itemId": null })), look);
            s.run(0.6);
            s.rest();
            if *file == "done" {
                s.to("d");
                s.click("查去清迈的火车，看大图");
                s.rest();
            }
            s.shot(&format!("browser-{file}-{name}.png"));
        }
    }
}

#[test]
fn every_state_of_the_page() {
    for (name, size, look) in looks() {
        let (mut s, f) = watching(serve(vec![job("b1", json!({}))], json!({})), size, look);
        s.shot(&format!("live-work-{name}.png"));
        f.show(2, &scene(json!({ "title": "输入验证码", "tabs": [{ "id": "t1", "title": "订票", "on": false }, { "id": "t2", "title": "输入验证码", "on": true }], "loading": true })));
        f.show(1, &frame(1280, 800, CODE));
        f.push(json!({ "type": "item", "item": job("b1", json!({ "status": "blocked", "step": null, "block": need_code() })) }));
        until(&mut s, |s| s.has("填进去") && s.app.store.live.as_ref().unwrap().frames > 1);
        s.rest();
        s.shot(&format!("live-code-{name}.png"));
        s.click("接管");
        s.run(0.6);
        s.shot(&format!("live-taken-{name}.png"));
        s.rest();
        s.shot(&format!("live-user-{name}.png"));
    }
}

/// 服务器说卡片变成了这样
fn turn(f: &Fake, id: &str, more: Value) {
    f.push(json!({ "type": "item", "item": job(id, more) }));
}
/// 服务器说现在归谁操作
fn hand(f: &Fake, to: &str, item: Option<&str>) {
    let mut b = json!({ "ready": true, "open": true, "url": "https://www.dticket.railway.co.th/", "title": "订票", "control": to });
    if let Some(i) = item {
        b["itemId"] = json!(i);
    }
    f.push(json!({ "type": "browser", "browser": b }));
}
/// 发到浏览器里的操作，按先后。悬停不算
fn inputs(f: &Fake) -> Vec<Value> {
    let mut held = false;
    let mut all = everything(f);
    all.retain(|e| {
        held = e["t"] == "down" || held && e["t"] != "up";
        held || e["t"] != "move"
    });
    all
}
fn everything(f: &Fake) -> Vec<Value> {
    f.got.lock().unwrap().iter().filter(|r| r.path == PATH).flat_map(|r| r.body["events"].as_array().unwrap().clone()).collect()
}
fn count(f: &Fake, path: &str) -> usize {
    f.got.lock().unwrap().iter().filter(|r| r.path == path).count()
}
/// 画面在窗口里的位置：1280×800 放在中间
fn stage(s: &Stage) -> Rect {
    let r = s.h.ui.rect_of(Id::new("live-stage")).unwrap();
    let k = (r.w / 1280.0).min(r.h / 800.0);
    Rect::from_center_size(center(r), vec2(1280.0 * k, 800.0 * k))
}
/// 已经接管了的实时画面
fn driving() -> (Stage, Fake) {
    let (mut s, f) = watching(serve(vec![job("b1", json!({}))], json!({})), WIDE, Look::fixed(true));
    s.click("接管");
    until(&mut s, |s| s.app.store.state.browser.control == Hand::User);
    s.run(2.5);
    (s, f)
}
fn blocked(more: Value) -> Value {
    let mut b = need_code();
    for (k, v) in more.as_object().unwrap() {
        b[k] = v.clone();
    }
    json!({ "status": "blocked", "step": null, "block": b })
}

/// 填错一次：锁住、清空、光标放回去；再填对
#[test]
fn a_code_is_typed_right_in_the_card() {
    let (mut s, f) = join(WIDE, serve(vec![job("b1", blocked(json!({})))], json!({})));
    let act = "/v1/items/b1/action";
    f.reply(act, 200, json!({ "ok": true }), 60);
    s.click("验证码");
    s.type_text("12 34-56");
    s.key(PLAIN, Key::Enter);
    assert!(s.has("正在填"), "回话之前就锁住");
    assert_eq!(f.wait("POST", act), json!({ "type": "code", "code": "123456" }));
    turn(&f, "b1", blocked(json!({ "sending": true })));
    until(&mut s, |s| matches!(s.app.store.browsing(), Some((_, b)) if b.block.as_ref().unwrap().sending));
    s.type_text("9");
    s.key(PLAIN, Key::Enter);
    s.rest();
    assert!(s.has("正在填"));
    assert_eq!(count(&f, act), 1, "正在填的时候按不动");
    turn(&f, "b1", blocked(json!({ "error": "验证码不对，再看一眼。" })));
    until(&mut s, |s| s.has("验证码不对，再看一眼。"));
    let r = s.h.find("验证码不对，再看一眼。");
    s.film("film-code-shake.png", rect(r.x - 20.0, r.y - 60.0, 380.0, 100.0), 8, 0.05);
    s.rest();
    let field = Id::new("browser-card").with("b1").with("code").with("field");
    assert_eq!(s.h.ui.focused(), Some(field), "光标放回去");
    assert_eq!(s.h.get("验证码").unwrap().value.unwrap_or_default(), "", "清空");
    s.type_text("654321");
    s.key(PLAIN, Key::Enter);
    until(&mut s, |_| count(&f, act) == 2);
    assert_eq!(f.wait("POST", act)["code"], "654321");
    turn(&f, "b1", json!({ "step": "看看订单" }));
    until(&mut s, |s| s.has("看它操作"));
    s.rest();
    assert!(!s.has("填进去"));
    // 又要一个验证码时，里面不是上一个
    turn(&f, "b1", blocked(json!({})));
    until(&mut s, |s| s.has("填进去"));
    s.rest();
    assert_eq!(s.h.get("验证码").unwrap().value.unwrap_or_default(), "");
}

#[test]
fn the_other_buttons_of_a_blocked_card() {
    let login = |id: &str| job(id, json!({ "status": "blocked", "step": null, "block": { "kind": "login", "title": "登录一下" } }));
    let (mut s, f) = join(WIDE, serve(vec![login("b1")], json!({})));
    f.reply("/v1/items/b1/action", 200, json!({ "ok": true }), 0);
    s.click("好了");
    assert_eq!(f.wait("POST", "/v1/items/b1/action"), json!({ "type": "resume" }));
    until(&mut s, |s| !s.app.store.acting.contains("b1"));
    s.rest();
    s.click("先不做");
    until(&mut s, |_| count(&f, "/v1/items/b1/action") == 2);
    assert_eq!(f.wait("POST", "/v1/items/b1/action"), json!({ "type": "skip" }));
    until(&mut s, |s| !s.app.store.acting.contains("b1"));
    // 打开就是接管，画面多大一起说
    s.click("打开浏览器");
    let b = f.wait("POST", "/v1/browser/control");
    assert_eq!(b["to"], "user");
    assert!(b["w"].as_f64().unwrap() > 800.0 && b["h"].as_f64().unwrap() > 400.0, "{b}");
    until(&mut s, |s| s.has("交还给它"));
    s.key(PLAIN, Key::F(6));
    s.app.open(Page::Chat);
    turn(&f, "b1", json!({ "status": "user", "step": null, "block": { "kind": "login", "title": "登录一下" } }));
    until(&mut s, |s| s.has("还差：登录一下"));
    s.rest();
    s.click("交还给它");
    until(&mut s, |_| count(&f, "/v1/browser/control") == 2);
    assert_eq!(f.wait("POST", "/v1/browser/control"), json!({ "to": "agent" }));
}

/// 等你的事自己会变：登录完要在手机上点一下，再要验证码。卡片和画面上都跟着变
#[test]
fn what_it_waits_for_can_change() {
    let ask = |b: Value| json!({ "status": "blocked", "step": null, "block": b });
    let steps = [
        ("login", ask(json!({ "kind": "login", "title": "登录一下", "error": "密码不对。" }))),
        ("phone", ask(json!({ "kind": "confirm", "title": "在手机上点一下确认" }))),
        ("code", ask(need_code())),
        ("sending", blocked(json!({ "sending": true }))),
    ];
    for live in [false, true] {
        let (mut s, f) = join(WIDE, serve(vec![job("b1", steps[0].1.clone())], json!({})));
        if live {
            s.app.open(Page::Browser);
            until(&mut s, |s| s.app.store.live.as_ref().is_some_and(|l| l.frame.is_some()));
        }
        for (name, now) in &steps {
            turn(&f, "b1", now.clone());
            let title = now["block"]["title"].as_str().unwrap();
            until(&mut s, |s| s.has(title) && s.has("正在填") == (*name == "sending"));
            // 网页转圈转好几秒也一直锁着
            s.run(6.0);
            s.shot(&format!("{}-turns-{name}.png", if live { "live" } else { "browser" }));
            assert_eq!(s.has("密码不对。"), *name == "login");
            assert_eq!((s.has("验证码"), s.has("正在填")), (matches!(*name, "code" | "sending"), *name == "sending"));
            assert!(s.app.page == if live { Page::Browser } else { Page::Chat });
        }
    }
}

/// 做到付款这类的一步，弹出卡片等你点头
fn paying() -> Fake {
    let mut a = card("i21");
    a["id"] = json!("p1");
    a["card"]["title"] = json!("点「提交订单」");
    let f = serve(vec![job("b1", json!({ "step": "等你点头" })), a], json!({ "itemId": "b1" }));
    let (status, state, wait) = f.say.lock().unwrap()["/v1/state"].clone();
    let mut state: Value = serde_json::from_str(&state).unwrap();
    state["run"] = json!({ "state": "waiting", "label": "等你点一下", "waitingItemId": "p1" });
    f.reply("/v1/state", status, state, wait);
    f
}

#[test]
fn it_stops_for_your_nod() {
    for (name, size, look) in looks() {
        let (mut s, _f) = watching(paying(), size, look);
        assert!(s.has("等你点头") && !s.has("它在操作"));
        s.shot(&format!("live-nod-{name}.png"));
        s.click("去看看");
        s.rest();
        assert!(s.app.page == Page::Chat);
        s.shot(&format!("browser-nod-{name}.png"));
        s.idle(25.0);
        assert_eq!(s.idle(20.0), 0, "等着的时候不重画");
    }
}

/// 你正在操作时点了同意：说清楚为什么不行，卡片还能点
#[test]
fn a_nod_while_you_drive_is_explained() {
    let f = paying();
    let why = "你正在操作浏览器。先交还给它，再点同意。";
    f.reply("/v1/items/p1/action", 409, json!({ "error": { "code": "control", "message": why } }), 30);
    let (mut s, f) = join(WIDE, f);
    let yes = card("i21")["card"]["confirm"].as_str().unwrap().to_string();
    for n in 1..=2 {
        s.click(&yes);
        until(&mut s, |s| count(&f, "/v1/items/p1/action") == n && !s.app.store.acting.contains("p1"));
        until(&mut s, |s| s.has(why));
        s.rest();
    }
    s.shot("browser-nod-refused.png");
}

/// 卡片从上面挪到最下面：服务器先删旧的，再加一条新的。中间不能空，打了一半的字也还在
#[test]
fn a_card_that_moves_down_does_not_blink() {
    let text = |id: &str, s: &str| json!({ "id": id, "at": 1798278780000.0, "kind": "agent", "text": s });
    let mut items = vec![job("b1", blocked(json!({})))];
    items.extend((0..3).map(|i| text(&format!("t{i}"), "我还在等你的验证码。")));
    let (mut s, f) = join(WIDE, serve(items, json!({ "itemId": "b1" })));
    s.run(0.6);
    s.click("验证码");
    s.type_text("123");
    let before = s.h.find("填一下验证码").y;
    f.push(json!({ "type": "itemRemoved", "id": "b1" }));
    until(&mut s, |s| s.app.store.state.seq > 0 && f.streaming());
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(80) {
        s.run(0.016);
        assert!(s.has("填一下验证码"), "新的来之前，旧的先不去掉");
    }
    turn(&f, "b2", blocked(json!({})));
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| i.id == "b2"));
    let first = s.h.find("填一下验证码").y;
    assert!((first - before).abs() < 40.0, "从原来的地方出发：{before} {first}");
    s.film("film-card-moves.png", rect(280.0, 60.0, 560.0, 700.0), 8, 0.06);
    s.rest();
    assert!(s.h.find("填一下验证码").y > before + 100.0);
    assert_eq!(s.app.store.state.items.last().unwrap().id, "b2");
    assert_eq!(s.h.get("验证码").unwrap().value.unwrap(), "123");
    s.type_text("456");
    assert_eq!(s.h.get("验证码").unwrap().value.unwrap(), "123456", "光标还在里面");
    // 真的删掉的就没有了
    f.push(json!({ "type": "itemRemoved", "id": "b2" }));
    until(&mut s, |s| !s.has("填一下验证码"));
}

// ---------- 实时画面 ----------

/// 画面在中间；没接管时点一下只是接管；接管以后点在网页的哪里算得准
#[test]
fn the_first_click_only_takes_over() {
    let (mut s, f) = watching(serve(vec![job("b1", json!({}))], json!({})), WIDE, Look::fixed(true));
    assert!(s.has("它在操作"));
    let r = stage(&s);
    let at = |x: f32, y: f32| r.min() + vec2(x, y) * (r.w / 1280.0);
    s.click_at(at(1174.0, 270.0));
    until(&mut s, |s| s.app.store.state.browser.control == Hand::User);
    s.rest();
    assert_eq!(count(&f, "/v1/browser/control"), 1);
    assert!(inputs(&f).is_empty(), "这一下不点进网页");
    assert!(s.has("你在操作") && s.has("交还给它"));

    let r = stage(&s);
    let at = |x: f32, y: f32| r.min() + vec2(x, y) * (r.w / 1280.0);
    s.click_at(at(1174.0, 270.0));
    until(&mut s, |_| inputs(&f).len() == 1);
    let near = |e: &Value, x: f64, y: f64| (e["x"].as_f64().unwrap() - x).abs() < 1.0 && (e["y"].as_f64().unwrap() - y).abs() < 1.0;
    let e = &inputs(&f)[0];
    assert!(e["t"] == "click" && near(e, 1174.0, 270.0), "{e}");
    s.right_click_at(at(20.0, 780.0));
    until(&mut s, |_| inputs(&f).len() == 2);
    let e = &inputs(&f)[1];
    assert!(e["b"] == "right" && near(e, 20.0, 780.0), "{e}");
    // 画面外面不算
    s.click_at(vec2(r.x - 12.0, r.y + 60.0));
    // 滚一格是网页里的 100
    s.h.move_to(at(640.0, 400.0));
    s.run(0.05);
    for _ in 0..3 {
        s.h.event(Event::Wheel(vec2(0.0, -60.0)));
        s.run(0.016);
    }
    until(&mut s, |_| inputs(&f).iter().skip(2).map(|e| e["dy"].as_f64().unwrap()).sum::<f64>().round() == 300.0);
    // 拖：按下的位置是开始拖的地方，不是动了几个像素以后
    let n = inputs(&f).len();
    let Stage { h, app } = &mut s;
    h.drag(at(100.0, 100.0), at(500.0, 300.0), &mut |ui| app.show(ui));
    until(&mut s, |_| inputs(&f).last().unwrap()["t"] == "up");
    let all = inputs(&f)[n..].to_vec();
    assert!(all[0]["t"] == "down" && near(&all[0], 100.0, 100.0), "{all:?}");
    assert!(all[1..all.len() - 1].iter().all(|e| e["t"] == "move"));
    assert!(near(all.last().unwrap(), 500.0, 300.0), "{all:?}");
}

/// 鼠标停在哪，网页也知道；连着点两下是双击；Ctrl+C 的字到了这台电脑的剪贴板
#[test]
fn it_feels_like_a_real_browser() {
    let (mut s, f) = driving();
    let r = stage(&s);
    let at = |x: f32, y: f32| r.min() + vec2(x, y) * (r.w / 1280.0);
    s.h.move_to(at(300.0, 200.0));
    until(&mut s, |_| everything(&f).last().is_some_and(|e| e["t"] == "move" && (e["x"].as_f64().unwrap() - 300.0).abs() < 1.0));
    // 停着不动就不再发
    let n = everything(&f).len();
    s.run(0.6);
    assert_eq!(everything(&f).len(), n);
    for _ in 0..2 {
        s.h.press();
        s.run(0.03);
        s.h.release();
        s.run(0.03);
    }
    until(&mut s, |_| inputs(&f).len() == 2);
    let l = inputs(&f);
    assert!(l[0]["n"].is_null() && l[1]["n"] == 2, "{l:?}");
    s.key(Modifiers::COMMAND, Key::Char('c'));
    let start = Instant::now();
    while s.h.ui.clipboard_text().as_deref() != Some("网页里的字") {
        assert!(start.elapsed() < Duration::from_secs(5), "没有复制到");
        s.run(0.05);
    }
}

/// 字母是按键，标点和中文是文字；粘贴用这台电脑的剪贴板；顺序不乱
#[test]
fn typing_goes_to_the_page() {
    let (mut s, f) = driving();
    for t in ["a", "B", "1"] {
        s.type_text(t);
    }
    s.type_text("@");
    s.h.event(Event::ImePreedit { text: "ni hao".into(), cursor: None });
    f.show(2, &scene(json!({ "control": "user", "focus": { "kind": "text" } })));
    until(&mut s, |s| s.app.store.live.as_ref().unwrap().scene.focus.is_some());
    s.h.event(Event::ImePreedit { text: "ni hao".into(), cursor: None });
    s.run(0.05);
    s.shot("live-ime.png");
    s.h.event(Event::ImeCommit("你好".into()));
    s.key(PLAIN, Key::Enter);
    s.key(PLAIN, Key::Tab);
    s.key(PLAIN, Key::Escape);
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.h.ui.copy_text("剪贴板里的字");
    s.key(Modifiers::COMMAND, Key::Char('v'));
    s.key(Modifiers::COMMAND, Key::Char('r'));
    s.key(Modifiers { alt: true, ..PLAIN }, Key::Left);
    let want = json!([
        { "t": "key", "k": "a", "mods": 0 }, { "t": "key", "k": "B", "mods": 0 }, { "t": "key", "k": "1", "mods": 0 }, { "t": "text", "s": "@你好" },
        { "t": "key", "k": "Enter", "mods": 0 }, { "t": "key", "k": "Tab", "mods": 0 }, { "t": "key", "k": "Escape", "mods": 0 }, { "t": "key", "k": "a", "mods": 2 },
        { "t": "text", "s": "剪贴板里的字" }, { "t": "reload" }, { "t": "back" }
    ]);
    until(&mut s, |_| inputs(&f).last().is_some_and(|e| e["t"] == "back"));
    // 分几次发的时候，挨着的文字可能没有连起来
    let mut got: Vec<Value> = Vec::new();
    for e in inputs(&f) {
        match got.last_mut().filter(|l| l["t"] == "text" && e["t"] == "text") {
            Some(l) => l["s"] = json!(format!("{}{}", l["s"].as_str().unwrap(), e["s"].as_str().unwrap())),
            None => got.push(e),
        }
    }
    assert_eq!(Value::Array(got), want);
    assert!(s.app.page == Page::Browser, "Esc 归网页");
}

#[test]
fn the_bar_goes_places() {
    let (mut s, f) = driving();
    f.show(2, &scene(json!({ "control": "user", "tabs": [{ "id": "t1", "title": "订票", "on": true }, { "id": "t2", "title": "新窗口", "on": false }] })));
    until(&mut s, |s| s.has("新窗口"));
    s.rest();
    s.click("新窗口");
    s.click("关掉 新窗口");
    s.click("后退");
    until(&mut s, |_| inputs(&f).len() == 3);
    assert_eq!(inputs(&f), [json!({ "t": "tab", "id": "t2" }), json!({ "t": "close", "id": "t2" }), json!({ "t": "back" })]);
    s.click("网址");
    s.type_text("去清迈的火车");
    s.shot("live-address.png");
    s.key(PLAIN, Key::Enter);
    until(&mut s, |_| inputs(&f).len() == 4);
    assert_eq!(inputs(&f)[3], json!({ "t": "goto", "url": "去清迈的火车" }), "不是网址由服务器去搜");
    s.rest();
    // 改到一半不改了
    s.click("网址");
    s.type_text("abc");
    s.key(PLAIN, Key::Escape);
    s.rest();
    assert!(s.app.page == Page::Browser && s.has("网址"));
    assert_eq!(inputs(&f).len(), 4);
}

#[test]
fn it_reconnects_and_keeps_the_last_picture() {
    let (mut s, f) = watching(serve(vec![job("b1", json!({}))], json!({})), WIDE, Look::fixed(true));
    let n = f.sizes.lock().unwrap().len();
    f.drop_views();
    until(&mut s, |s| s.app.store.live.as_ref().unwrap().line == Line::Lost);
    s.run(0.3);
    assert!(s.has("正在重新连接"));
    assert!(s.app.store.live.as_ref().unwrap().frame.is_some(), "留着最后一张");
    s.shot("live-lost.png");
    until(&mut s, |s| s.app.store.live.as_ref().unwrap().line == Line::Open);
    assert_eq!(f.sizes.lock().unwrap().len(), n + 1);
    s.rest();
    assert!(!s.has("正在重新连接"));
}

/// 刚在别处关掉了：不是断线，不再连，也不会又把它打开
#[test]
fn a_browser_that_was_closed_is_left_closed() {
    let (mut s, f) = watching(serve(vec![job("b1", json!({ "status": "done" }))], json!({ "itemId": null })), WIDE, Look::fixed(true));
    f.reply("/v1/browser/live", 409, json!({ "error": { "code": "closed", "message": "浏览器关了。" } }), 0);
    let tries = || f.got.lock().unwrap().iter().filter(|r| r.path.starts_with("/v1/browser/live")).count();
    f.drop_views();
    until(&mut s, |s| s.has("打开浏览器"));
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(3) {
        s.run(0.1);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(tries(), 1);
    assert!(!s.has("浏览器关了。") && !s.has("正在重新连接"));
    // 又打开了就接着看
    f.say.lock().unwrap().remove("/v1/browser/live");
    hand(&f, "agent", None);
    until(&mut s, |s| s.app.store.live.as_ref().is_some_and(|l| l.frame.is_some()));
}

/// 拉窗口时一直在变，停下来 0.3 秒才说一次
#[test]
fn a_new_size_is_told_once() {
    let (mut s, f) = driving();
    let (n, m) = (f.sizes.lock().unwrap().len(), count(&f, "/v1/browser/control"));
    for i in 1..=20 {
        s.h.resize(1200.0 - 10.0 * i as f32, 800.0);
        s.run(0.03);
    }
    s.run(0.2);
    assert_eq!(f.sizes.lock().unwrap().len(), n);
    s.run(0.3);
    until(&mut s, |_| f.sizes.lock().unwrap().len() > n && count(&f, "/v1/browser/control") > m);
    s.run(1.0);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!((f.sizes.lock().unwrap().len(), count(&f, "/v1/browser/control")), (n + 1, m + 1));
    let r = s.h.ui.rect_of(Id::new("live-stage")).unwrap();
    assert_eq!(f.sizes.lock().unwrap().last().unwrap(), &format!("w={:.0}&h={:.0}&dpr=1", r.w, r.h));
}

#[test]
fn the_page_asks_in_our_own_dialog() {
    let (mut s, f) = driving();
    f.show(2, &scene(json!({ "control": "user", "dialog": { "type": "confirm", "message": "真的要清空吗" } })));
    until(&mut s, |s| s.has("确定"));
    s.rest();
    s.shot("live-dialog.png");
    s.click("确定");
    until(&mut s, |_| inputs(&f).len() == 1);
    s.rest();
    assert_eq!(inputs(&f), [json!({ "t": "dialog", "ok": true })]);
    assert!(!s.has("确定"), "网页还没回话时不再弹一次");
}

/// 弄好以后说一声，1.5 秒后回到对话；又点了画面就不走
#[test]
fn when_the_step_is_done_it_goes_back_to_the_chat() {
    for stay in [false, true] {
        let (mut s, f) = join(WIDE, serve(vec![job("b1", blocked(json!({})))], json!({})));
        f.reply("/v1/items/b1/action", 200, json!({ "ok": true }), 0);
        s.click("打开浏览器");
        until(&mut s, |s| s.has("交还给它") && s.app.store.live.as_ref().unwrap().frame.is_some());
        s.rest();
        s.click("验证码");
        s.type_text("123456");
        s.key(PLAIN, Key::Enter);
        assert_eq!(f.wait("POST", "/v1/items/b1/action")["code"], "123456");
        hand(&f, "agent", Some("b1"));
        turn(&f, "b1", json!({}));
        until(&mut s, |s| s.has("好了，它接着做"));
        s.run(0.5);
        s.shot("live-done.png");
        if stay {
            let r = stage(&s);
            s.click_at(center(r));
        }
        s.run(2.0);
        assert_eq!(s.app.page == Page::Browser, stay);
    }
}

/// 在别处点了「先不做」：不是弄好了，留在这里
#[test]
fn a_step_that_was_given_up_is_not_done() {
    let (mut s, f) = watching(serve(vec![job("b1", blocked(json!({})))], json!({})), WIDE, Look::fixed(true));
    assert!(s.has("填进去"));
    hand(&f, "agent", None);
    turn(&f, "b1", json!({ "status": "stopped", "step": null }));
    until(&mut s, |s| !s.has("填进去"));
    s.run(2.0);
    assert!(!s.has("好了，它接着做") && s.app.page == Page::Browser);
}

/// 只用键盘：从卡片走到画面，接管，打字，出来，交还，回对话
#[test]
fn the_keyboard_is_enough() {
    let (mut s, f) = join(WIDE, serve(vec![job("b1", json!({}))], json!({})));
    s.tab_to("看它操作");
    s.key(PLAIN, Key::Enter);
    until(&mut s, |s| s.app.store.live.as_ref().is_some_and(|l| l.frame.is_some()));
    s.rest();
    s.tab_to("接管");
    s.shot("live-keyboard.png");
    s.key(PLAIN, Key::Enter);
    until(&mut s, |s| s.app.store.state.browser.control == Hand::User);
    s.rest();
    s.type_text("a");
    s.key(PLAIN, Key::Tab);
    until(&mut s, |_| inputs(&f).len() == 2);
    s.key(PLAIN, Key::F(6));
    s.rest();
    assert_eq!(s.h.ui.focused(), s.h.id_of("交还给它"));
    f.reply("/v1/browser/control", 200, json!({ "ready": true, "open": true, "url": "", "title": "", "control": "agent", "itemId": "b1" }), 0);
    s.key(PLAIN, Key::Enter);
    until(&mut s, |s| s.app.store.state.browser.control == Hand::Agent);
    s.rest();
    s.h.ui.clear_focus();
    s.key(PLAIN, Key::Escape);
    s.rest();
    assert!(s.app.page == Page::Chat);
}

/// 不看的时候什么都没有：没有连接，也不重画。看着、画面不动的时候也不重画
#[test]
fn nothing_runs_when_nobody_looks() {
    let mut c = job("b1", json!({ "status": "done" }));
    c["card"]["shot"] = json!("/v1/files/page");
    let (mut s, f) = join(WIDE, serve(vec![c], json!({ "itemId": null })));
    s.run(1.0);
    assert_eq!(s.idle(20.0), 0);
    assert!(f.sizes.lock().unwrap().is_empty());
    s.app.open(Page::Browser);
    until(&mut s, |s| s.app.store.live.as_ref().is_some_and(|l| l.frame.is_some()));
    s.rest();
    // 界面库 20 秒后会收拾一次不用了的输入框
    s.idle(25.0);
    assert_eq!(s.idle(20.0), 0);
    // 读的线程收到下一段就停，连接跟着断
    let gone = || {
        let start = Instant::now();
        while f.watched() {
            assert!(start.elapsed() < Duration::from_secs(3), "还连着");
            f.show(0, &[]);
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    // 窗口收起来也不收画面，再打开接着看
    s.h.window.hidden = true;
    s.run(0.05);
    gone();
    s.h.window.hidden = false;
    s.run(0.05);
    until(&mut s, |_| f.watched());
    s.rest();
    s.open(Page::Chat);
    assert!(s.app.store.live.is_none());
    s.idle(25.0);
    gone();
    assert_eq!(s.idle(20.0), 0);
    assert_eq!(count(&f, "/v1/browser/control"), 0);
}

#[test]
fn pages_without_a_browser_say_why() {
    for (name, browser, demo) in [("demo", json!({}), true), ("no-chrome", json!({ "ready": false, "open": false }), false), ("closed", json!({ "open": false, "url": "" }), false)] {
        for (size, dark, look) in [(WIDE, true, "wide-dark"), (NARROW, false, "narrow-light")] {
            let f = serve(vec![job("b1", json!({ "status": "done" }))], browser.clone());
            if demo {
                let mut v = sample();
                v["browser"]["itemId"] = Value::Null;
                f.reply("/v1/state", 200, v, 0);
            }
            let (mut s, f) = join_as(size, f, Look::fixed(dark));
            s.open(Page::Browser);
            s.shot(&format!("live-{name}-{look}.png"));
            if demo {
                s.open(Page::Settings);
                assert!(!s.has("全部退出"), "演示模式里没有登录可退");
            }
            assert!(f.sizes.lock().unwrap().is_empty(), "不去连");
            if name == "closed" {
                s.click("打开浏览器");
                f.wait("POST", "/v1/browser/control");
            }
        }
    }
}

#[test]
fn signing_out_everywhere_is_asked_twice() {
    let (mut s, f) = join(WIDE, serve(vec![job("b1", json!({ "status": "done" }))], json!({})));
    s.open(Page::Settings);
    s.reveal("全部退出");
    s.click("全部退出");
    s.rest();
    s.shot("live-sign-out.png");
    s.click("先不");
    s.rest();
    assert_eq!(count(&f, "/v1/browser/forget"), 0);
    s.click("全部退出");
    s.rest();
    s.click("退出");
    f.wait("POST", "/v1/browser/forget");
    until(&mut s, |s| s.has("所有网站都退出登录了。"));
}
