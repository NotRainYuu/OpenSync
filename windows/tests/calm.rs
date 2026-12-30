//! 对话上方的头像、时间、并排的回答、搜索、侧栏和例子
mod common;

use opensync::core::store::Task;
use opensync::core::*;
use opensync::ui::{App, Page};
use common::*;
use synex_ui::prelude::{Id, Key, Modifiers};

const TALL: (f32, f32) = (1200.0, 1000.0);

fn plate(s: &Stage) -> f32 {
    s.h.ui.rect_of(Id::new("avatar")).unwrap().w
}

#[test]
fn the_avatar_makes_room_when_messages_pass_under_it() {
    let mut s = Stage::new(WIDE, true);
    // 示例对话很长，一打开就停在最下面
    assert!(plate(&s) < 45.0, "{}", plate(&s));
    s.app.store.state.items.truncate(1);
    s.rest();
    assert!(plate(&s) > 55.0, "{}", plate(&s));
    s.idle(30.0);
    assert_eq!(s.idle(60.0), 0);
}

#[test]
fn the_way_down_does_not_cover_the_messages() {
    for size in [WIDE, NARROW, (380.0, 560.0), (1900.0, 1000.0)] {
        let mut s = Stage::new(size, true);
        let first = s.app.store.state.items[0].id.clone();
        s.to(&first);
        let b = s.h.find("滚到底部");
        let field = s.h.find("发消息");
        assert!(b.bottom() < field.y && b.right() <= size.0, "{size:?} {b:?} {field:?}");
        if size.0 >= 1200.0 {
            assert!(b.x > field.right(), "{size:?} {b:?} {field:?}");
        }
        s.click("滚到底部");
        s.run(3.0);
        assert!(!s.has("滚到底部"));
    }
}

#[test]
fn replies_sit_side_by_side_only_when_there_is_room() {
    for (size, beside) in [(WIDE, true), (NARROW, false)] {
        let mut s = Stage::new(size, true);
        let mut it = item("z1", 1798279000000.0, ItemKind::Agent, "要现在订吗？", None);
        it.replies = vec!["就订这家".into(), "再看看别的".into()];
        s.app.store.state.items.push(it);
        s.app.store.arrivals += 1;
        s.run(3.0);
        s.rest();
        let (a, b) = (s.h.find("就订这家"), s.h.find("再看看别的"));
        assert_eq!((a.y - b.y).abs() < 1.0, beside, "{a:?} {b:?}");
        s.click("再看看别的");
        s.run(1.0);
        assert!(s.app.store.state.items.iter().any(|i| i.kind == ItemKind::User && i.text == "再看看别的") || s.app.store.state.run.busy());
    }
}

#[test]
fn searching_finds_old_words_and_goes_there() {
    for size in [WIDE, NARROW] {
        let mut s = Stage::new(size, true);
        s.key(Modifiers::COMMAND, Key::Char('f'));
        s.rest();
        // 光标已经在框里
        s.type_text("牙医 下午");
        s.run(0.6);
        s.rest();
        let Task::Done(l) = &s.app.store.found else { panic!("没搜完") };
        assert_eq!(l.len(), 1, "{l:?}");
        let id = l[0].id.clone();
        // 只有光标在闪
        assert!(s.idle(60.0) <= 130);
        let row = s.h.ui.rect_of(Id::new("found").with(&id)).unwrap();
        s.click_at(center(row));
        s.run(3.0);
        assert!(!s.app.search.open);
        let y = s.h.ui.rect_of(Id::new("search-chat"));
        assert!(y.is_none(), "搜索框还在");
        // 再打开是空的
        s.key(Modifiers::COMMAND, Key::Char('f'));
        s.rest();
        assert!(matches!(s.app.store.found, Task::Idle));
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
        assert!(!s.app.search.open);
        s.idle(30.0);
        assert_eq!(s.idle(60.0), 0);
    }
}

#[test]
fn three_pages_share_one_row_and_the_browser_comes_when_it_is_used() {
    let mut s = Stage::new(TALL, true);
    s.app.store.state.goals.clear();
    s.app.store.state.browser.open = false;
    s.app.store.state.browser.item_id = None;
    s.rest();
    assert!(!s.has("浏览器"));
    s.click("安排");
    s.rest();
    assert!(s.app.page == Page::Upcoming);
    s.click("活动");
    s.rest();
    assert!(s.app.page == Page::Activity);
    // 走开再回来，还是刚才看的那一页
    s.click("对话");
    s.rest();
    s.click("安排");
    s.rest();
    assert!(s.app.page == Page::Activity);
    s.open(Page::Browser);
    assert!(s.has("浏览器"));
}

#[test]
fn the_sidebar_says_what_waits_and_what_comes_next() {
    let mut s = Stage::new(TALL, true);
    let step = s.app.store.state.goals.iter().find_map(|g| g.needs_you()).unwrap().title.clone();
    let goal = s.app.store.state.goals.iter().find(|g| g.needs_you().is_some()).unwrap().title.clone();
    s.click(&format!("{step}，等你 · {goal}"));
    s.rest();
    assert!(s.app.page == Page::Goals);
    // 最矮的窗口里不挤：设置还在窗口里，也不压着上面的几行
    for h in [560.0, 620.0, 700.0] {
        s.h.resize(1000.0, h);
        s.rest();
        let gear = s.h.find("设置");
        assert!(gear.bottom() <= h, "{h} {gear:?}");
        if let Some(p) = s.h.ui.rect_of(Id::new("at-hand")) {
            let last = s.h.ui.rect_of(Id::new("nav").with("连接器")).unwrap();
            assert!(p.y >= last.bottom(), "{h} {p:?} {last:?}");
        }
    }
    s.app.store.state.goals.clear();
    s.app.store.state.reminders.clear();
    s.rest();
    assert!(s.h.ui.rect_of(Id::new("at-hand")).is_none());
}

#[test]
fn an_example_is_sent_for_you() {
    for size in [WIDE, NARROW, (380.0, 560.0)] {
        let mut s = Stage::new(size, true);
        s.app.store.ideas = Task::Done(Default::default());
        s.app.open(Page::Ideas);
        s.rest();
        s.shot(&format!("calm-ideas-{}.png", size.0));
        s.reveal("提醒我一件事，到点会响，关着窗口也行");
        s.click("提醒我一件事，到点会响，关着窗口也行");
        s.run(0.5);
        assert!(s.app.page == Page::Chat);
        assert!(s.app.store.state.items.iter().any(|i| i.kind == ItemKind::User && i.text.starts_with("我想设一个提醒")));
    }
}

#[test]
fn the_ai_part_is_one_line_once_it_works() {
    let mut s = Stage::with(App::preview(true), WIDE);
    s.app.store.state.demo = false;
    s.app.store.state.ai.configured = true;
    s.app.store.state.ai.last_error = None;
    s.open(Page::Settings);
    let key = Id::new("ai-key");
    assert!(s.h.ui.rect_of(key).is_none());
    s.app.open_ai_settings();
    s.rest();
    assert!(s.h.ui.rect_of(key).is_some());
    // 离开再回来，又是一行
    s.open(Page::Chat);
    s.open(Page::Settings);
    assert!(s.h.ui.rect_of(key).is_none());
    // 出了错就在最上面展开
    s.app.store.state.ai.last_error = Some(AiFailure { code: "auth".into(), message: "密钥不对".into() });
    s.rest();
    assert!(s.h.ui.rect_of(key).is_some_and(|r| r.y < 600.0));
}

#[test]
fn a_recommendation_is_one_button_each() {
    let card: Card = serde_json::from_value(serde_json::json!({ "type": "links", "items": [
        { "id": "a", "title": "很长很长的名字".repeat(12), "url": "https://a.example/1", "site": "a.example", "image": "/v1/files/nope", "video": true },
        { "id": "b", "title": "二", "url": "https://b.example/1", "site": "b.example" } ] })).unwrap();
    for size in [WIDE, NARROW, (380.0, 560.0)] {
        let mut s = Stage::new(size, false);
        s.app.store.state.items.push(item("z1", 1798279000000.0, ItemKind::Card, "", Some(card.clone())));
        s.app.store.arrivals += 1;
        s.run(3.0);
        s.rest();
        let r = s.h.find("二，b.example");
        assert!(r.x >= 0.0 && r.right() <= size.0 && r.w > 100.0, "{r:?}");
        s.click("二，b.example");
        assert!(s.h.commands.iter().any(|c| format!("{c:?}").contains("b.example/1")));
        s.rest();
        // 封面一直没来，也不会一直画
        s.idle(30.0);
        assert_eq!(s.idle(60.0), 0);
    }
}
