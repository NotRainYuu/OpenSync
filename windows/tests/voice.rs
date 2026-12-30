//! 语音和视频通话、替你打电话：和假服务器来回说话，还有每种样子的截图。
//! 不碰麦克风、喇叭和摄像头。
mod common;
#[path = "common/server.rs"]
mod server;

use std::time::{Duration, Instant};

use opensync::core::voice::{Call, Deaf, Eye, Mood, Now, Stage as Phase};
use opensync::core::*;
use opensync::ui::Page;
use opensync::ui::theme::Look;
use common::*;
use serde_json::{Value, json};
use server::*;
use synex_ui::prelude::*;

const TALK: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

fn bridge(app: &str, name: &str) -> voice::bridge::Bridge {
    serde_json::from_value(json!({ "item": "w8", "app": app, "name": name })).unwrap()
}
fn on(mood: Mood) -> Now {
    Now { stage: Phase::On, mood, since: Instant::now().checked_sub(Duration::from_secs(83)), ..Default::default() }
}

/// 有桌面可以浮的窗口
fn floating(app: opensync::ui::App, size: (f32, f32)) -> Stage {
    let mut h = synex_ui::testing::Harness::new(size.0, size.1).with_desktop(1280.0, 720.0);
    h.background(app.look.background());
    (h.window.frameless, h.window.focused) = (true, true);
    let mut s = Stage { h, app };
    s.rest();
    s
}
fn save(p: Image, name: &str) {
    let (w, h) = (p.width() as f32, p.height() as f32);
    let mut out = synex_ui::testing::Harness::new(w, h);
    out.step(0.01, &mut |ui: &mut Ui| {
        let p = p.clone();
        ui.canvas(w, h, Sense::NONE, move |g, r| g.image(&p, r, 0.0, Fit::Stretch));
    });
    out.save_png(shots(name));
}

/// 接着 AI、能说话的服务器
fn ready(size: (f32, f32), set: impl FnOnce(&mut Value)) -> (Stage, Fake) {
    let f = Fake::start();
    let mut st = sample();
    st["demo"] = json!(false);
    st["ai"]["voice"] = json!(true);
    set(&mut st);
    f.reply("/v1/state", 200, st, 0);
    let voices = json!([{ "id": "stella", "name": "女声" }, { "id": "tide", "name": "男声" }]);
    let styles = json!([{ "name": "自然", "speed": 1, "pitch": 0 }, { "name": "温和", "speed": 0.92, "pitch": -1 }, { "name": "活泼", "speed": 1.1, "pitch": 1.5 }, { "name": "沉稳", "speed": 0.92, "pitch": -2.5 }, { "name": "少年感", "speed": 1.05, "pitch": 3 }]);
    f.reply("/v1/voices", 200, json!({ "voices": voices, "styles": styles }), 0);
    f.reply("/v1/voice/sample", 200, json!({ "pcm": "AAAA", "rate": 24000 }), 0);
    let (s, f) = join_as(size, f, Look::fixed(true));
    (floating(s.app, size), f)
}
fn talking() -> (Stage, Fake) {
    let (mut s, f) = ready(WIDE, |_| {});
    s.click("和它通话");
    until(&mut s, |s| f.on_phone() && s.app.store.talk.as_ref().is_some_and(|t| t.now().stage == Phase::On));
    s.run(0.6);
    (s, f)
}
fn now(s: &Stage) -> Now {
    s.app.store.talk.as_ref().unwrap().now()
}

#[test]
fn it_looks_right() {
    let states = [
        ("listening", on(Mood::Listening)),
        ("speaking", Now { me: "明天下午有雨，三点以后会小一些。要不要把跑步挪到早上？我可以顺手把提醒也改了。".into(), mine: true, ..on(Mood::Speaking) }),
        ("working", Now { you: "帮我看看明天去清迈的火车还有没有票".into(), label: "在看泰国铁路的时刻表".into(), ..on(Mood::Thinking) }),
        ("camera", Now { you: "你看这个是什么花？".into(), eye: Eye::Camera, muted: true, ..on(Mood::Listening) }),
        ("screen", Now { you: "看我屏幕上这张表".into(), eye: Eye::Screen, ..on(Mood::Hearing) }),
        ("deaf", Now { deaf: Some(Deaf::Silent("耳机 (USB Audio)".into())), ..on(Mood::Listening) }),
        ("lost", Now { stage: Phase::Lost, ..on(Mood::Listening) }),
    ];
    for (look, size, dark) in [("wide-dark", WIDE, true), ("wide-light", WIDE, false), ("narrow-dark", NARROW, true), ("narrow-light", NARROW, false)] {
        for (name, n) in &states {
            let mut s = Stage::new(size, dark);
            s.app.store.state.ai.sees = true;
            s.app.store.talk = Some(Call::still(n.clone(), None));
            s.run(1.2);
            s.shot(&format!("talk-{name}-{look}.png"));
            assert!(s.has("挂断") && s.has("静音") != n.muted, "{name}");
        }
    }
}

/// 开始和挂断时，通话条从输入框后面升起来、收回去
#[test]
fn the_bar_rises_and_goes_back() {
    let mut s = Stage::new(WIDE, true);
    let calm = s.idle(5.0);
    let area = rect(330.0, 560.0, 780.0, 230.0);
    s.app.store.talk = Some(Call::still(Now { me: "好的，我看看。".into(), mine: true, ..on(Mood::Speaking) }, None));
    s.film("talk-rises.png", area, 8, 0.05);
    s.rest();
    let high = s.h.find("挂断").y;
    s.app.store.talk = None;
    s.film("talk-goes.png", area, 8, 0.05);
    s.rest();
    assert!(!s.has("挂断") && high < 720.0);
    s.idle(5.0);
    assert_eq!(s.idle(5.0), calm, "收回去以后和原来一样静");
}

/// 说出来的话，旁边有个小记号
#[test]
fn spoken_words_are_marked() {
    for (look, size, dark) in [("wide-dark", WIDE, true), ("narrow-light", NARROW, false)] {
        let mut s = Stage::new(size, dark);
        for (i, (kind, text)) in [(ItemKind::User, "明天几点出门合适？"), (ItemKind::Agent, "两点半走，路上大概四十分钟。"), (ItemKind::User, "帮我设个提醒")].into_iter().enumerate() {
            s.app.store.state.items.push(Item { voice: true, ..item(&format!("v{i}"), 1798278790000.0, kind, text, None) });
        }
        s.app.store.talk = Some(Call::still(on(Mood::Thinking), None));
        s.run(2.0);
        s.rest();
        s.shot(&format!("talk-marks-{look}.png"));
    }
}

/// 替你打电话：屏幕上的小条、对话里的卡片、装虚拟声卡的说明
#[test]
fn a_bridged_call_looks_right() {
    let desk = |v: u8| Image::from_rgba(1280, 720, [v, v, v, 255].repeat(1280 * 720)).unwrap();
    let calls = [
        ("dialing", "whatsapp", Now { stage: Phase::On, ..Default::default() }, "在电脑上的 WhatsApp 里点语音通话，接通后它来说"),
        ("them", "phone", Now { you: "好的，那我们七点在门口见，要不要帮你带把伞？".into(), ..on(Mood::Hearing) }, ""),
        ("us", "wechat", Now { me: "不用了，谢谢。她说会提前十分钟到，还想问一下附近有没有停车的地方，开车过来方不方便。".into(), mine: true, ..on(Mood::Speaking) }, ""),
        ("taken", "whatsapp", Now { taken: true, ..on(Mood::Listening) }, ""),
        ("over", "whatsapp", Now { stage: Phase::Over, note: Some(("说完了，点一下挂断。".into(), Instant::now())), end: Some(Instant::now()), ..on(Mood::Listening) }, "在电脑上的 WhatsApp 里点一下挂断"),
    ];
    for dark in [true, false] {
        let look = if dark { "dark" } else { "light" };
        for (name, app, n, guide) in &calls {
            let mut s = floating(opensync::ui::App::preview(dark), WIDE);
            let mut b = bridge(app, "小王");
            let Card::Call(x) = s.card("w8") else { panic!() };
            (x.app, x.guide) = (Some(b.app), guide.to_string());
            x.status = match n.stage {
                Phase::Over => CallStatus::Ended,
                _ if n.since.is_some() => CallStatus::Live,
                _ => CallStatus::Dialing,
            };
            b.item = "w8".into();
            s.app.store.bridge = Some(Call::still(n.clone(), Some(b)));
            s.to("w8");
            s.run(0.5);
            let key = Id::new("call-strip");
            // 说完的那句话留几秒就收了，所以这一张要快
            if *name == "over" {
                s.app.store.bridge = Some(Call::still(Now { end: Some(Instant::now()), ..n.clone() }, Some(bridge(app, "小王"))));
                s.run(0.3);
            }
            for (v, on) in [(0, "black"), (255, "white")] {
                let p = s.h.layer_snapshot(key, Some(&desk(v))).unwrap();
                save(p, &format!("strip-{name}-{look}-{on}.png"));
            }
            s.shot(&format!("bridge-{name}-{look}.png"));
            assert!(s.h.layer(key).unwrap().w < 700.0);
        }
    }
}

#[test]
fn it_says_what_is_missing() {
    for (look, size, dark) in [("wide-dark", WIDE, true), ("narrow-light", NARROW, false)] {
        let mut s = Stage::new(size, dark);
        s.click("和它通话");
        s.rest();
        assert!(s.app.store.talk.is_none());
        s.shot(&format!("talk-no-key-{look}.png"));
        s.click("去填密钥");
        s.rest();
        assert_eq!(s.app.page, Page::Settings);

        let mut s = Stage::new(size, dark);
        s.app.store.state.ai.sees = false;
        s.app.store.talk = Some(Call::still(on(Mood::Listening), None));
        s.rest();
        for eye in ["打开摄像头", "共享屏幕"] {
            s.click(eye);
            s.rest();
            assert_eq!(now(&s).eye, Eye::Off, "模型看不了就不打开");
            s.shot(&format!("talk-no-eyes-{look}.png"));
            s.click("先不用");
            s.rest();
        }

        let mut s = Stage::new(size, dark);
        s.app.store.no_cable = true;
        s.rest();
        s.shot(&format!("cable-{look}.png"));
        s.click("打开官网");
        assert!(!s.app.store.no_cable);
    }
}

fn sounds(f: &Fake) -> Vec<Vec<u8>> {
    f.said.lock().unwrap().iter().filter_map(|m| if let Said::Binary(b) = m { Some(b.clone()) } else { None }).collect()
}

#[test]
fn talking_goes_both_ways() {
    let (mut s, f) = talking();
    assert_eq!(*f.rings.lock().unwrap(), ["kind=talk"]);
    assert!(s.has("在听") && !s.has("和它通话") && !s.has("语音输入"));
    // 一直在发：第一个字节是种类，后面 20 毫秒的声音
    until(&mut s, |_| sounds(&f).len() > 20);
    assert!(sounds(&f).iter().all(|b| b.len() == 1 + 640 && b[0] == 0));
    assert_eq!(f.told("video"), [] as [Value; 0], "没点就不给它看");

    f.tell(json!({ "t": "state", "state": "hearing" }));
    until(&mut s, |s| s.has("你在说"));
    f.tell(json!({ "t": "you", "text": "明天下雨吗" }));
    f.tell(json!({ "t": "state", "state": "thinking", "label": "在查天气" }));
    until(&mut s, |s| s.has("在查天气") && now(s).you == "明天下雨吗");
    // 字幕跟着声音走，声音还没到就先不显示
    f.tell(json!({ "t": "state", "state": "speaking" }));
    f.tell(json!({ "t": "me", "text": "下午有雨，", "new": true }));
    f.play(300);
    f.tell(json!({ "t": "me", "text": "带把伞。" }));
    f.play(300);
    until(&mut s, |s| now(s).me == "下午有雨，");
    until(&mut s, |s| now(s).me == "下午有雨，带把伞。");

    // 静音：照样发，发的是零
    s.click("静音");
    assert!(now(&s).muted && s.has("取消静音"));
    // 打的字和说的一样，不另外发一条消息
    s.focus(Id::new("composer-text"));
    s.type_text("顺便看看后天");
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, |_| f.told("text") == [json!({ "t": "text", "text": "顺便看看后天" })]);
    assert!(s.app.draft().is_empty() && !f.got.lock().unwrap().iter().any(|r| r.path == "/v1/messages"));

    // Esc 不挂断，快捷键才挂断
    s.key(Modifiers::NONE, Key::Escape);
    assert!(s.app.store.talk.is_some());
    s.key(TALK, Key::Space);
    assert!(s.app.store.talk.is_none());
    until(&mut s, |_| f.told("bye").len() == 1 && !f.on_phone());
    let n = sounds(&f).len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(sounds(&f).len(), n, "挂断以后一点都不发");
    s.rest();
    assert!(s.has("和它通话") && !s.has("挂断"));
    assert_eq!(f.rings.lock().unwrap().len(), 1);
}

#[test]
fn an_interruption_says_how_much_was_left() {
    let (mut s, f) = talking();
    f.tell(json!({ "t": "me", "text": "这一段很长", "new": true }));
    f.play(3000);
    until(&mut s, |s| now(s).me == "这一段很长");
    let line = |s: &Stage| s.app.store.talk.as_ref().unwrap().level();
    until(&mut s, |s| line(s) > 0.0);
    let loud = line(&s);
    f.tell(json!({ "t": "duck", "on": true }));
    until(&mut s, |s| line(s) < loud * 0.75);
    f.tell(json!({ "t": "duck", "on": false }));
    until(&mut s, |s| line(s) > loud * 0.9);
    f.tell(json!({ "t": "flush" }));
    until(&mut s, |_| !f.told("left").is_empty());
    let left = f.told("left")[0]["ms"].as_u64().unwrap();
    assert!((500..2950).contains(&left), "{left}");
    until(&mut s, |s| line(s) == 0.0);
}

#[test]
fn a_lost_line_comes_back_and_is_told_again_what_it_may_see() {
    let (mut s, f) = talking();
    s.click("共享屏幕");
    s.rest();
    s.click("整个屏幕");
    until(&mut s, |_| f.told("video") == [json!({ "t": "video", "on": "screen" })]);
    assert!(s.has("停止共享屏幕"));
    f.drop_phone();
    until(&mut s, |s| now(s).stage == Phase::Lost);
    until(&mut s, |s| f.on_phone() && now(s).stage == Phase::On);
    until(&mut s, |_| f.told("video").len() == 2);
    assert_eq!(f.told("video")[1]["on"], "screen");
    // 换成摄像头，再关掉
    s.click("打开摄像头");
    s.click("关掉摄像头");
    until(&mut s, |_| f.told("video").iter().map(|v| v["on"].as_str().unwrap().to_string()).collect::<Vec<_>>() == ["screen", "screen", "camera", "off"]);
    // 下一次通话又是关着的
    s.click("挂断");
    until(&mut s, |_| !f.on_phone());
    s.rest();
    s.click("和它通话");
    until(&mut s, |s| f.on_phone() && now(s).stage == Phase::On);
    assert_eq!(now(&s).eye, Eye::Off);
    s.run(0.5);
    assert_eq!(f.told("video").len(), 4);
}

#[test]
fn when_it_ends_it_says_why_and_does_not_call_back() {
    let (mut s, f) = talking();
    f.tell(json!({ "t": "end", "reason": "在另一台设备上接着通话了。" }));
    until(&mut s, |s| s.app.store.talk.is_none());
    s.run(0.6);
    assert!(s.has("在另一台设备上接着通话了。"));
    s.run(2.0);
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(f.rings.lock().unwrap().len(), 1);

    // 服务器不肯接
    let (mut s, f) = ready(WIDE, |_| {});
    f.reply("/v1/voice", 400, json!({ "error": { "code": "bad", "message": "现在不能通话。" } }), 0);
    s.click("和它通话");
    until(&mut s, |s| s.app.store.talk.is_none());
    s.run(0.6);
    assert!(s.has("现在不能通话。"));
}

#[test]
fn away_from_the_chat_the_call_stays_within_reach() {
    let (mut s, f) = talking();
    let key = Id::new("call-strip");
    assert_eq!(s.h.layers(), 0);
    s.open(Page::Settings);
    assert!(s.has("挂断") && s.h.layers() == 0, "别的页面上，小条在窗口里");
    s.shot("talk-strip-in-window.png");
    s.open(Page::Chat);
    // 去了别的程序
    s.h.window.focused = false;
    s.rest();
    assert!(s.h.layer(key).is_some());
    s.click_layer(key, "静音");
    assert!(now(&s).muted);
    s.click_layer(key, "挂断");
    until(&mut s, |_| f.told("bye").len() == 1);
    s.rest();
    assert_eq!(s.h.layers(), 0);
    assert_eq!(s.idle(5.0), 0, "没有通话就一帧也不画");
}

/// 让服务器替你打一通，走一遍：检查、打开、你接过来、说完
#[test]
fn a_call_of_yours_is_bridged() {
    let (mut s, f) = ready(WIDE, |st| {
        let w = st["items"].as_array_mut().unwrap().iter_mut().find(|i| i["id"] == "w8").unwrap();
        w["card"]["guide"] = json!("在电脑上的 WhatsApp 里点语音通话，接通后它来说");
    });
    // 「让它操控这台电脑」没开，这几件照样做
    assert!(!s.app.store.pc.allow);
    s.app.store.control(false);
    until(&mut s, |_| !f.calls.lock().unwrap().is_empty());
    f.job("a", "call_check", json!({}));
    until(&mut s, |_| f.result("a").is_some());
    let r = f.result("a").unwrap();
    assert!(r["ok"] == true && r["value"]["cable"] == "CABLE Input" && r["value"]["apps"]["wechat"].is_boolean() && !r["value"]["build"].as_str().unwrap().is_empty(), "{r}");

    f.job("b", "call_open", json!({ "item": "w8", "app": "whatsapp", "name": "小王", "number": "+66 81 234 5678" }));
    until(&mut s, |_| f.result("b").is_some());
    assert_eq!(f.result("b").unwrap()["ok"], true);
    assert_eq!(*f.rings.lock().unwrap(), ["kind=call&item=w8"]);
    s.rest();
    let key = Id::new("call-strip");
    assert!(s.h.layer(key).is_some(), "屏幕上有小条");
    assert!(s.app.store.talk.is_none());
    s.click("和它通话");
    s.run(0.5);
    assert!(s.app.store.talk.is_none() && s.has("它正在替你打电话，打完再和它说。"));

    s.click_layer(key, "我来说");
    until(&mut s, |_| f.told("take") == [json!({ "t": "take", "on": true })]);
    // 线路断了再接上，也记得是你在说
    f.drop_phone();
    until(&mut s, |_| f.told("take").len() == 2);
    s.rest();
    s.click_layer(key, "让它说");
    until(&mut s, |_| f.told("take").len() == 3);
    assert_eq!(f.told("take")[2]["on"], false);
    s.click_layer(key, "停");
    assert_eq!(f.wait("POST", "/v1/items/w8/action")["type"], "hangup");

    f.tell(json!({ "t": "end", "reason": "说完了，点一下挂断。" }));
    until(&mut s, |s| s.app.store.bridge.as_ref().unwrap().now().stage == Phase::Over);
    s.run(1.0);
    assert!(s.h.layer(key).is_some(), "那句话留一会儿");
    std::thread::sleep(Duration::from_secs(6));
    s.rest();
    assert!(s.app.store.bridge.is_none() && s.h.layers() == 0);

    // 服务器说不用了
    f.job("c", "call_open", json!({ "item": "w8", "app": "wechat", "name": "小王" }));
    until(&mut s, |s| s.app.store.bridge.is_some() && f.result("c").is_some());
    f.job("d", "call_close", json!({ "item": "别的" }));
    until(&mut s, |_| f.result("d").is_some());
    s.rest();
    assert!(s.app.store.bridge.is_some());
    f.job("e", "call_close", json!({ "item": "w8" }));
    until(&mut s, |s| s.app.store.bridge.is_none() && !f.on_phone());
}

#[test]
fn the_voice_is_yours_to_choose() {
    let (mut s, f) = ready((900.0, 2400.0), |_| {});
    s.open(Page::Settings);
    s.shot("talk-settings.png");
    s.click("男声");
    assert_eq!(f.wait("PATCH", "/v1/prefs"), json!({ "voice": "tide", "voiceSpeed": 1.0, "voicePitch": 0.0 }));
    // 现成的样子，点一下就换；试听用的是正在调的，不用先存
    until(&mut s, |s| s.has("活泼"));
    s.rest();
    s.click("试听");
    let v = f.wait("POST", "/v1/voice/sample");
    assert_eq!(v["voice"], "tide");
    s.click("活泼");
    until(&mut s, |s| s.has("活泼"));
    s.rest();
    s.shot("talk-voice.png");
}

#[test]
fn show_it_the_screen_and_just_talk() {
    // 一下就开始：接通，并且给它看整个屏幕
    let (mut s, f) = ready(WIDE, |st| st["ai"]["sees"] = json!(true));
    s.shot("talk-show-button.png");
    s.click("给它看屏幕，边看边说");
    until(&mut s, |s| f.on_phone() && now(s).stage == Phase::On);
    until(&mut s, |_| f.told("video").last() == Some(&json!({ "t": "video", "on": "screen" })));
    s.rest();
    assert_eq!(now(&s).eye, Eye::Screen);
    s.click("停止共享屏幕");
    until(&mut s, |_| f.told("video").last() == Some(&json!({ "t": "video", "on": "off" })));
    // 再开的时候问共享哪个
    s.rest();
    s.click("共享屏幕");
    s.rest();
    s.shot("talk-share-menu.png");
    s.click("整个屏幕");
    until(&mut s, |_| f.told("video").last() == Some(&json!({ "t": "video", "on": "screen" })));
    // 只给它看一个窗口：说清是哪个，断线重连也记得
    let w = voice::Share { hwnd: 1, title: "合同.docx - Word".into(), app: "Word".into() };
    s.app.store.talk.as_ref().unwrap().share(&w);
    let want = json!({ "t": "video", "on": "screen", "title": "合同.docx - Word" });
    until(&mut s, |_| f.told("video").last() == Some(&want));
    s.rest();
    s.shot("talk-share-window.png");
    let n = f.told("video").len();
    f.drop_phone();
    until(&mut s, |_| f.told("video").len() > n);
    assert_eq!(f.told("video").last(), Some(&want));
}

/// 真的服务器和假的 AI，从头走一遍。要有 Node 和 ../server，所以平时不跑
#[test]
#[ignore]
fn with_the_real_server() {
    use opensync::core::client::{Client, Server};
    struct Node(std::process::Child);
    impl Drop for Node {
        fn drop(&mut self) {
            _ = self.0.kill();
            _ = self.0.wait();
        }
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../server");
    let node = std::process::Command::new("node").args(["../windows/tests/voice-play.mts", &port.to_string()]).current_dir(dir).stdin(std::process::Stdio::null()).spawn();
    let _node = Node(node.expect("要先装 Node"));
    let to = Server { url: format!("http://127.0.0.1:{port}"), token: "uitest".into() };
    let c = Client::new(to.clone());
    let begun = Instant::now();
    while c.call("GET", "/v1/prefs", None).is_err() {
        assert!(begun.elapsed() < Duration::from_secs(15), "服务器没起来");
        std::thread::sleep(Duration::from_millis(100));
    }
    let app = opensync::ui::App::with(Store::with_server(to.clone()), Look::fixed(true));
    let mut s = floating(app, WIDE);
    s.app.store.control(false);
    until(&mut s, |s| s.app.store.ready && s.app.store.state.ai.voice);
    s.rest();

    // 说话：打的字算说的，它念出来，字幕跟着走，对话里也有
    s.click("和它通话");
    until(&mut s, |s| s.app.store.talk.as_ref().is_some_and(|t| t.now().stage == Phase::On));
    s.app.store.talk.as_ref().unwrap().text("今天下雨吗");
    until(&mut s, |s| now(s).mood == Mood::Speaking && now(s).me.contains("小雨"));
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| i.voice && i.kind == ItemKind::Agent && i.text.contains("三点以后")));
    s.shot("talk-real-server.png");
    until(&mut s, |s| now(s).me.contains("过一条街就到了"));
    until(&mut s, |s| now(s).mood == Mood::Listening);

    // 另一台设备接过去，这边就挂了，说一声
    let other = Call::talk(Client::new(to), false, std::sync::Arc::new(|_| {}));
    until(&mut s, |s| s.app.store.talk.is_none());
    s.run(0.5);
    assert!(s.has("在另一台设备上接着通话了。"));
    drop(other);

    // 用微信打：连上，点「打开微信」，小条出来，再停下
    s.app.store.connect("mycall", vec!["write".into()], Default::default());
    until(&mut s, |s| s.app.store.connector("mycall").is_some_and(|c| c.status == ConnectorStatus::On));
    s.click("发消息");
    s.type_text("打给小王");
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, |s| s.has("打开微信"));
    s.rest();
    s.click("打开微信");
    until(&mut s, |s| s.app.store.bridge.as_ref().is_some_and(|b| b.now().stage == Phase::On));
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| matches!(&i.card, Some(Card::Call(x)) if x.guide.contains("微信里点语音通话"))));
    s.rest();
    s.shot("bridge-real-server.png");
    s.click_layer(Id::new("call-strip"), "停");
    until(&mut s, |s| s.app.store.bridge.as_ref().is_none_or(|b| b.now().stage == Phase::Over));
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| matches!(&i.card, Some(Card::Call(x)) if x.status == CallStatus::Failed || x.status == CallStatus::Ended)));
}

/// 真的麦克风和喇叭打五秒：服务器放的是静音，收到的只看有没有断，不存。别的程序正在响时不要跑，Windows 会把它们压低
#[test]
#[ignore = "要真的麦克风和喇叭"]
fn a_call_on_real_devices() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let cpu = || unsafe {
        let mut t = [windows_sys::Win32::Foundation::FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
        let [a, b, c, d] = &mut t;
        GetProcessTimes(GetCurrentProcess(), a, b, c, d);
        (t[2].dwLowDateTime as u64 + t[3].dwLowDateTime as u64) / 10_000
    };
    let f = Fake::start();
    let call = Call::talk(opensync::core::client::Client::new(f.server()), true, std::sync::Arc::new(|_| {}));
    let start = Instant::now();
    while sounds(&f).is_empty() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("按下到第一段声音到服务器：{:?}", start.elapsed());
    f.said.lock().unwrap().clear();
    let (from, used) = (Instant::now(), cpu());
    f.tell(json!({ "t": "me", "text": "静音", "new": true }));
    for _ in 0..20 {
        f.frame(2, &[0; 1 + 9600]);
    }
    let (mut n, mut last, mut gap) = (0, Instant::now(), Duration::ZERO);
    while from.elapsed() < Duration::from_secs(5) {
        let now = sounds(&f).len();
        if now != n {
            (n, gap, last) = (now, gap.max(last.elapsed()), Instant::now());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let used = cpu() - used;
    println!("{:?} 里收到 {n} 段，最长隔了 {gap:?}，处理器用了 {used} 毫秒，{:?}", from.elapsed(), call.now().note());
    assert!((235..=265).contains(&n) && gap < Duration::from_millis(80) && call.now().me == "静音");
    drop(call);
    std::thread::sleep(Duration::from_millis(400));
    assert!(!f.on_phone());
}
