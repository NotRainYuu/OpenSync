//! 全英文的界面：每一页、每个打得开的东西里都不能再有中文。截图给人看。
mod common;

use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use common::*;
use opensync::core::lang;
use opensync::core::store::{PairCode, Task};
use opensync::core::*;
use opensync::ui::{App, Page};
use serde_json::json;
use synex_ui::prelude::{Id, Key, Modifiers};

const NOW: f64 = 1798278780000.0;
const DAY: f64 = 86_400_000.0;
const LOOKS: [(&str, (f32, f32), bool); 4] = [("wide-dark", WIDE, true), ("wide-light", WIDE, false), ("narrow-dark", NARROW, true), ("narrow-light", NARROW, false)];
const TWO: [(&str, (f32, f32), bool); 2] = [LOOKS[0], LOOKS[3]];

/// 语言是整个程序一份的：换语言的那个测试自己跑，别的一起跑
static TURN: RwLock<()> = RwLock::new(());
fn english() -> RwLockReadGuard<'static, ()> {
    let g = TURN.read().unwrap_or_else(|e| e.into_inner());
    lang::set(true);
    g
}
fn alone() -> RwLockWriteGuard<'static, ()> {
    TURN.write().unwrap_or_else(|e| e.into_inner())
}

/// 汉字，还有中文的标点
fn chinese(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\u{3000}'..='\u{303f}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
}

/// 一路上看到的中文，最后一起说
#[derive(Default)]
struct Found(Vec<String>);

impl Found {
    fn look(&mut self, s: &Stage, place: &str) {
        for x in s.h.semantics() {
            for t in [Some(&x.label), x.value.as_ref()].into_iter().flatten() {
                // 选语言的地方，中文的名字就写中文
                if chinese(t) && t != "中文" && !self.0.iter().any(|l| l.ends_with(&format!("「{t}」"))) {
                    self.0.push(format!("{place}：「{t}」"));
                }
            }
        }
    }
    fn shot(&mut self, s: &mut Stage, place: &str) {
        self.look(s, place);
        s.shot(&format!("en-{place}.png"));
    }
}
impl Drop for Found {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(self.0.is_empty(), "还有 {} 处中文：\n{}", self.0.len(), self.0.join("\n"));
        }
    }
}

fn stage(size: (f32, f32), dark: bool) -> Stage {
    let mut s = Stage::new(size, dark);
    let store = &mut s.app.store;
    store.library = Task::Done(entries());
    store.made = Task::Done(made());
    store.ideas = Task::Done(Default::default());
    s
}
fn entries() -> Vec<Entry> {
    let e = |id: &str, title: &str, kind: &str, text: &str, days: f64| Entry { id: id.into(), title: title.into(), kind: kind.into(), text: text.into(), keys: vec!["VPS".into(), "Cloud box".into()], from: "From the chat on Dec 26".into(), at: NOW - days * DAY };
    vec![
        e("p1", "Cloud server", "项目", "A small server for the assistant.\n\n| Part | Now |\n|---|---|\n| System | Ubuntu 26.04 |\n| Memory | 2 GB |\n\n- **Sign-in**: user `ubuntu`, key in the `.ssh` folder", 0.0),
        e("p2", "Mom", "人", "- Birthday March 8\n- Bad knee, so not too much walking", 1.0),
        e("p3", "Moving house", "事情", "1. Pack\n2. Get the deposit back\n3. Change the address", 9.0),
        e("p4", "Bright Smile Dental", "地点", "15 Harbor Street, closed on Tuesdays", 400.0),
        e("p5", "Food", "喜好", "No cilantro", 3.0),
        e("p6", "Router manual", "资料", "Reset: hold the button for 10 seconds", 40.0),
    ]
}
fn made() -> Vec<Made> {
    let m = |id: &str, kind: &str, title: &str, name: &str, days: f64| {
        let link = (kind == "app").then(|| format!("/a/{id}/key"));
        serde_json::from_value(json!({ "id": id, "kind": kind, "title": title, "at": NOW - days * DAY, "link": link, "file": { "id": format!("f-{id}"), "name": name, "mime": "x", "size": 18_400, "url": format!("/v1/files/f-{id}") } })).unwrap()
    };
    vec![
        m("m1", "app", "Tokyo trip and budget", "Tokyo trip and budget.html", 0.0),
        m("m2", "sheet", "December spending", "December spending.xlsx", 1.0),
        m("m3", "pdf", "Notice letter for the landlord with the deposit statement and photos", "Notice.pdf", 2.0),
        m("m4", "word", "Resume", "Resume.docx", 3.0),
        m("m5", "text", "Packing list", "Packing list.txt", 20.0),
        m("m6", "audio", "Bedtime story", "Bedtime story.mp3", 400.0),
        m("m7", "other", "Photos", "Photos.zip", 5.0),
    ]
}
/// 接好了 AI、能说话、有手机、连着通知：设置里的每一项都露出来
fn full(s: &mut Stage) {
    let st = &mut s.app.store;
    st.state.demo = false;
    let ai = &mut st.state.ai;
    (ai.configured, ai.voice, ai.preset, ai.name, ai.model, ai.key_hint) = (true, true, "deepseek".into(), "DeepSeek".into(), "deepseek-flash".into(), "sk-…9f2c".into());
    ai.base_url = "https://api.deepseek.com".into();
    let choice = |id: &str, name: &str, note: Option<&str>| VoiceChoice { id: id.into(), name: name.into(), note: note.map(Into::into) };
    let style = |name: &str, speed: f32, pitch: f32| VoiceStyle { name: name.into(), speed, pitch };
    st.voices = Task::Done(Voices { voices: vec![choice("stella", "Female", None), choice("tide", "Male", None), choice("el:a", "Rachel", Some("Female"))], styles: vec![style("Natural", 1.0, 0.0), style("Gentle", 0.92, -1.0), style("Lively", 1.1, 1.5)], error: None });
    st.devices = vec![Device { id: "d1".into(), name: "iPhone".into(), at: NOW - DAY, current: false }, Device { id: "d2".into(), name: "This window".into(), at: NOW, current: true }];
}
fn row(s: &Stage, start: &str) -> String {
    let all: Vec<_> = s.h.semantics().iter().map(|x| x.label.to_string()).collect();
    all.iter().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("没有「{start}」：{all:?}")).clone()
}
fn close(s: &mut Stage) {
    s.key(Modifiers::NONE, Key::Escape);
    s.rest();
}

// ---------- 每一页 ----------

#[test]
fn every_page() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in LOOKS {
        let mut s = stage(size, dark);
        for (page, file) in [(Page::Chat, "chat"), (Page::Connectors, "connectors"), (Page::Upcoming, "upcoming"), (Page::Goals, "goals"), (Page::Ideas, "ideas"), (Page::Activity, "activity"), (Page::Browser, "browser"), (Page::Memory, "memory"), (Page::Settings, "settings")] {
            s.open(page);
            found.shot(&mut s, &format!("page-{file}-{name}"));
        }
    }
}

/// 设置页很长：用很高的窗口一次拍完
#[test]
fn all_of_the_settings() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in [("wide-dark", (1000.0, 4300.0), true), ("narrow-light", (420.0, 5200.0), false)] {
        let mut s = stage(size, dark);
        s.open(Page::Settings);
        found.shot(&mut s, &format!("settings-new-{name}"));
        full(&mut s);
        // 存好了才收起来
        s.app.store.ai_saved = Task::Done(());
        s.rest();
        found.shot(&mut s, &format!("settings-ready-{name}"));
        s.app.open_ai_settings();
        s.app.store.models = Task::Failed("The key was not accepted.".into());
        s.app.store.ai_test = Task::Done(AiTest { ok: true, message: "It works".into(), ms: Some(1234.0), checks: vec![AiCheck { label: "Answers".into(), ok: true, detail: None }, AiCheck { label: "Sees pictures".into(), ok: false, detail: Some("This model cannot.".into()) }] });
        s.app.store.sample = Task::Failed("No sound came back.".into());
        s.app.store.state.prefs.mode = "open".into();
        s.app.store.state.prefs.mute.clear();
        s.app.store.state.connectors.iter_mut().find(|c| c.id == "notices").unwrap().status = ConnectorStatus::On;
        s.app.look.broken = true;
        s.rest();
        found.shot(&mut s, &format!("settings-ai-{name}"));
        for p in ["off", "all"] {
            s.app.store.state.prefs.proactive = p.into();
            s.rest();
            found.look(&s, &format!("settings-{p}"));
        }
        (s.app.store.ai_test, s.app.store.ai_saved, s.app.store.models) = (Task::Busy, Task::Busy, Task::Busy);
        s.run(0.5);
        found.look(&s, "settings-busy");
    }
}

#[test]
fn what_the_settings_ask() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in [("wide-dark", (1000.0, 4300.0), true), ("narrow-light", (420.0, 5200.0), false)] {
        let mut s = stage(size, dark);
        full(&mut s);
        s.open(Page::Settings);
        for (button, file) in [("Clear chat", "clear"), ("Sign out everywhere", "sign-out"), ("Unpair iPhone", "unpair"), ("No rejection (dangerous)", "no-rejection"), ("Connect to another server", "pair")] {
            s.click(button);
            s.rest();
            found.shot(&mut s, &format!("ask-{file}-{name}"));
            close(&mut s);
        }
        s.click("Open on phone");
        s.rest();
        for (code, file) in [(Task::Busy, "busy"), (Task::Failed("The server did not answer.".into()), "failed"), (Task::Done(PairCode { url: "http://203.0.113.7:8787".into(), code: "482913".into(), qr: vec!["1010".into(), "0101".into(), "1100".into(), "0011".into()] }), "code")] {
            s.app.store.pair_code = code;
            s.run(0.6);
            found.shot(&mut s, &format!("phone-{file}-{name}"));
        }
    }
}

// ---------- 打得开的东西 ----------

#[test]
fn every_connector() {
    let _one = english();
    let mut found = Found::default();
    // 样例里只有一个带着要填的内容，其余的从服务器的名单里来，这里看样子
    for (name, size, dark) in TWO {
        let mut s = stage(size, dark);
        let all: Vec<(String, bool)> = s.app.store.state.connectors.iter().map(|c| (c.id.clone(), c.status == ConnectorStatus::On)).collect();
        for (id, on) in &all {
            if !on {
                s.app.authorize(id, (id == "notion").then_some("save the list to Notion"));
                s.rest();
                found.look(&s, id);
                if ["notion", "telegram", "github", "todoist", "pc"].contains(&id.as_str()) {
                    found.shot(&mut s, &format!("auth-{id}-{name}"));
                }
                close(&mut s);
            }
        }
        s.app.authorize("github", None);
        s.rest();
        let go = s.h.ui.rect_of(Id::new("auth-go")).unwrap();
        s.click_at(center(go));
        s.rest();
        found.shot(&mut s, &format!("auth-missing-{name}"));
        close(&mut s);
        // 点了同意它自己去连的
        let github = s.app.store.state.connectors.iter_mut().find(|c| c.id == "github").unwrap();
        github.setup.as_mut().unwrap().auto = vec!["Open GitHub in its browser and ask you to sign in".into(), "Create the token and save it".into()];
        s.app.authorize("github", None);
        s.rest();
        found.shot(&mut s, &format!("auth-itself-{name}"));
        s.click("Do it myself");
        s.rest();
        found.shot(&mut s, &format!("auth-by-hand-{name}"));
        close(&mut s);
        s.app.authorize("gmail", Some("look at your new mail"));
        s.rest();
        found.shot(&mut s, &format!("auth-more-{name}"));
        close(&mut s);

        s.open(Page::Connectors);
        for id in ["googlecalendar", "grab"] {
            let title = s.app.store.connector(id).unwrap().name.clone();
            let r = row(&s, &format!("{title}, "));
            s.reveal(&r);
            s.click(&r);
            s.rest();
            found.shot(&mut s, &format!("service-{id}-{name}"));
            if id == "googlecalendar" {
                s.click(&format!("Disconnect {title}"));
                s.rest();
                found.shot(&mut s, &format!("leave-{name}"));
                close(&mut s);
            }
            close(&mut s);
        }
        s.reveal("Add your own service");
        s.click("Add your own service");
        s.rest();
        found.shot(&mut s, &format!("add-service-{name}"));
        close(&mut s);
        s.focus(Id::new("find-service"));
        s.type_text("zzz");
        s.rest();
        found.shot(&mut s, &format!("no-service-{name}"));
    }
}

#[test]
fn reminders_and_memory() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in TWO {
        let mut s = stage(size, dark);
        s.open(Page::Upcoming);
        s.app.new_reminder();
        s.rest();
        found.look(&s, "reminder");
        s.click("Save");
        s.rest();
        found.shot(&mut s, &format!("reminder-{name}"));
        close(&mut s);
        for id in ["r2", "r3"] {
            s.app.edit_reminder(id);
            s.rest();
            found.shot(&mut s, &format!("reminder-{id}-{name}"));
            close(&mut s);
        }
        s.open(Page::Memory);
        s.click("Memory");
        s.rest();
        found.shot(&mut s, &format!("memories-{name}"));
        s.click("Edit “No cilantro”");
        s.rest();
        found.shot(&mut s, &format!("memory-edit-{name}"));
        close(&mut s);
        s.click("Delete “No cilantro”");
        s.rest();
        found.shot(&mut s, &format!("memory-delete-{name}"));
        close(&mut s);
        s.click("Made for you");
        s.rest();
        found.shot(&mut s, &format!("made-{name}"));
        s.click("Delete: December spending");
        s.rest();
        found.shot(&mut s, &format!("made-delete-{name}"));
        close(&mut s);
        s.click("Notes");
        s.rest();
        let r = row(&s, "Cloud server, ");
        s.click(&r);
        s.rest();
        found.shot(&mut s, &format!("entry-{name}"));
        s.click("Edit");
        s.rest();
        found.shot(&mut s, &format!("entry-edit-{name}"));
        close(&mut s);
        s.click("New page");
        s.rest();
        found.shot(&mut s, &format!("entry-new-{name}"));
    }
}

/// 每周、每月和每个工作日的提醒怎么写，过了的、看不了的
#[test]
fn when_things_happen() {
    let _one = english();
    let mut found = Found::default();
    let mut s = stage(WIDE, true);
    for (i, repeat) in ["daily", "weekdays", "weekly", "monthly"].iter().enumerate() {
        let mut r = s.app.store.state.reminders[1].clone();
        (r.id, r.text, r.repeat, r.at) = (format!("x{i}"), format!("Repeats {repeat}"), Some(serde_json::from_value(json!(repeat)).unwrap()), NOW + (i as f64 + 3.0) * DAY);
        r.problem = (i == 0).then(|| "Gmail is not connected.".into());
        s.app.store.state.reminders.push(r);
    }
    s.open(Page::Upcoming);
    found.shot(&mut s, "when-wide-dark");
    for text in ["Every day 16:53", "Weekdays 16:53", "Every Thursday 16:53", "Monthly on the 1st, 16:53", "Tomorrow 14:55"] {
        row(&s, text);
    }
}

#[test]
fn ideas_and_nothing_yet() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in TWO {
        let mut s = stage(size, dark);
        s.open(Page::Ideas);
        let idea = |id: &str, title: &str, text: &str, c: Option<&str>| Idea { id: id.into(), title: title.into(), text: text.into(), connector_id: c.map(Into::into) };
        let list = vec![
            idea("a", "Untangle tomorrow morning", "The review runs until 10:45 and the dentist starts at 11:00, 25 minutes away. I can write the message to move one of them.", Some("googlecalendar")),
            idea("b", "Clear out newsletters", "More than 60 this month that you never opened. I list them, you choose.", Some("gmail")),
            idea("c", "Watch a ticket price", "", None),
        ];
        for (ideas, file) in [
            (Task::Done(Ideas { ideas: list.clone(), at: NOW, making: false, error: None }), "list"),
            (Task::Done(Ideas { ideas: list, at: NOW, making: true, error: None }), "more"),
            (Task::Done(Ideas { making: true, ..Default::default() }), "making"),
            (Task::Done(Ideas { error: Some("The AI did not answer.".into()), ..Default::default() }), "failed"),
            (Task::Failed("The server did not answer.".into()), "unread"),
            (Task::Busy, "busy"),
        ] {
            s.app.store.ideas = ideas;
            s.run(0.8);
            found.shot(&mut s, &format!("ideas-{file}-{name}"));
        }
        let st = &mut s.app.store;
        st.state.reminders.clear();
        st.state.activities.clear();
        st.state.memories.clear();
        st.state.goals.clear();
        (st.library, st.made) = (Task::Done(vec![]), Task::Done(vec![]));
        for (page, file) in [(Page::Upcoming, "upcoming"), (Page::Goals, "goals"), (Page::Activity, "activity"), (Page::Memory, "library")] {
            s.open(page);
            found.shot(&mut s, &format!("empty-{file}-{name}"));
        }
        for (tab, file) in [("Memory", "memories"), ("Made for you", "made")] {
            s.click(tab);
            s.rest();
            found.shot(&mut s, &format!("empty-{file}-{name}"));
        }
        s.app.store.made = Task::Failed("The server did not answer.".into());
        s.rest();
        found.look(&s, "made-failed");
    }
}

#[test]
fn searching_and_permissions() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in TWO {
        let mut s = stage(size, dark);
        s.app.open_search();
        s.rest();
        found.shot(&mut s, &format!("search-empty-{name}"));
        s.type_text("dentist");
        s.run(0.6);
        s.rest();
        found.shot(&mut s, &format!("search-{name}"));
        s.type_text(" zzz");
        s.run(0.6);
        s.rest();
        found.look(&s, "search-none");
        // 第一下清掉打的字，第二下才关
        close(&mut s);
        close(&mut s);
        s.click("Permissions");
        s.rest();
        found.shot(&mut s, &format!("permissions-{name}"));
    }
}

#[test]
fn before_it_is_connected() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in TWO {
        for (file, link) in [("starting", Link::Starting), ("connecting", Link::Connecting), ("unpaired", Link::Unpaired("There is no server on this PC.".into())), ("offline", Link::Offline("The server did not answer.".into()))] {
            let mut app = App::preview(dark);
            app.store.ready = false;
            app.store.link = link;
            let mut s = Stage::with(app, size);
            if file == "unpaired" {
                s.click("Connect by hand");
                s.rest();
            }
            found.shot(&mut s, &format!("start-{file}-{name}"));
        }
    }
}

// ---------- 对话 ----------

/// 整段对话、它在忙、断线、一条带着各种东西的回答
#[test]
fn the_chat() {
    let _one = english();
    let mut found = Found::default();
    for (name, size, dark) in TWO {
        let mut s = stage(size, dark);
        if size.0 < 900.0 {
            s.click("Menu");
            s.rest();
            found.shot(&mut s, &format!("menu-{name}"));
            close(&mut s);
        }
        let ids: Vec<String> = s.app.store.state.items.iter().map(|i| i.id.clone()).collect();
        for (n, id) in ids.iter().enumerate().step_by(3) {
            s.to(id);
            found.shot(&mut s, &format!("chat-{n:02}-{name}"));
        }
        s.app.store.state.run = Run { state: Phase::Tool, label: Some("Looking at tomorrow’s events".into()), ..Default::default() };
        s.run(0.6);
        found.shot(&mut s, &format!("busy-{name}"));
        s.app.store.state.run = Run::default();
        s.app.store.link = Link::Offline("The server did not answer.".into());
        s.rest();
        found.shot(&mut s, &format!("offline-{name}"));
        s.app.store.link = Link::Online;
        s.app.store.state.demo = false;
        s.app.store.state.items.clear();
        s.rest();
        found.shot(&mut s, &format!("no-ai-{name}"));
    }
}

// ---------- 换语言 ----------

/// 在设置里点一下，当场就换，翻到的地方不变
#[test]
fn choosing_a_language() {
    let _one = alone();
    lang::set(false);
    let mut s = Stage::new(WIDE, true);
    s.open(Page::Settings);
    s.reveal("语言");
    let at = |s: &Stage| s.h.ui.rect_of(Id::new("language")).unwrap().y;
    let was = at(&s);
    assert!(s.has("外观") && s.has("中文") && s.has("English"));
    s.click("English");
    s.rest();
    assert!(lang::en() && s.has("Appearance") && s.has("Language") && s.has("System") && s.has("中文") && !s.has("外观"));
    assert_eq!(s.app.store.state.prefs.lang.as_deref(), Some("en"));
    assert!((at(&s) - was).abs() < 120.0, "{was} {}", at(&s));
    // 背景和选日期这些是界面库自己的字，也跟着换
    assert!(s.h.semantics().iter().any(|x| x.label.contains("Living scenes")));
    s.shot("en-language-wide-dark.png");
    s.click("中文");
    s.rest();
    assert!(!lang::en() && s.has("外观") && s.has("语言") && !s.has("Appearance"));
    assert_eq!(s.app.store.state.prefs.lang.as_deref(), Some("zh"));
    s.shot("zh-language-wide-dark.png");
}
