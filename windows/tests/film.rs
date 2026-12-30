//! 标志动作和几个会变形的地方，拍成一格一格的。
mod common;
use opensync::core::*;
use common::*;
use synex_ui::prelude::rect;

#[test]
fn a_reply_becomes_your_bubble() {
    for (name, dark) in [("dark", true), ("light", false)] {
        let mut s = Stage::new(NARROW, dark);
        s.tap("帮我看看附近餐厅订位");
        s.film(&format!("film-reply-{name}.png"), rect(0.0, 540.0, 420.0, 220.0), 6, 0.067);
    }
    // 回答还没来，先是三个点，再长成文字
    let mut s = Stage::new(NARROW, true);
    s.app.store.state.run.state = Phase::Thinking;
    s.run(0.8);
    let mut i = item("new", 1798278780000.0, ItemKind::Agent, "附近四家店都能送，", None);
    i.streaming = true;
    s.app.store.state.items.push(i);
    s.app.store.arrivals += 1;
    s.app.store.state.run.state = Phase::Writing;
    s.film("film-dots.png", rect(0.0, 560.0, 420.0, 200.0), 8, 0.05);
    s.item("new").text.push_str("最快的是海边便利店，大约二十分钟，还不收配送费。");
    s.film("film-stream.png", rect(0.0, 560.0, 420.0, 200.0), 8, 0.05);
}

#[test]
fn the_first_message_flies_from_the_welcome() {
    let mut s = Stage::new((900.0, 700.0), true);
    s.app.store.state.items.clear();
    s.rest();
    s.tap("每天早上 8 点告诉我天气");
    let top = |s: &Stage| {
        let id = s.app.store.state.items[0].id.clone();
        s.h.ui.rect_of(synex_ui::prelude::Id::new("chat-rows").with(&id).with("bubble")).unwrap_or_else(|| panic!("{id}")).y
    };
    // 欢迎那一行没了，又来了三个点：第一条的位置不能动（上面有一行时间）
    s.run(0.016);
    let from = top(&s);
    assert!(from > 110.0 && from < 150.0, "{from}");
    for i in 0..30 {
        s.run(0.016);
        if i == 9 {
            s.app.store.state.run.state = Phase::Thinking;
        }
        assert!((top(&s) - from).abs() < 1.0, "{i}: {}", top(&s));
    }
    s.app.store.state.run.state = Phase::Idle;
    s.app.store.state.items.clear();
    s.rest();
    s.tap("每天早上 8 点告诉我天气");
    s.app.store.state.run.state = Phase::Thinking;
    s.film("film-first.png", rect(250.0, 0.0, 650.0, 260.0), 10, 0.05);
}

#[test]
fn the_circle_grows_into_the_menu() {
    for (name, dark) in [("dark", true), ("light", false)] {
        let mut s = Stage::new(NARROW, dark);
        s.tap("菜单");
        s.film(&format!("film-menu-{name}.png"), rect(0.0, 30.0, 270.0, 310.0), 7, 0.05);
        s.rest();
        s.tap("关闭菜单");
        s.film(&format!("film-menu-close-{name}.png"), rect(0.0, 30.0, 270.0, 310.0), 7, 0.05);
    }
}

#[test]
fn the_connect_button_changes_its_words() {
    let mut s = Stage::new(NARROW, true);
    let set = |s: &mut Stage, to: ConnectStatus| {
        let Card::Connect(c) = s.card("i27") else { panic!() };
        c.status = to;
    };
    let area = |s: &Stage| {
        let r = s.h.find("Notion");
        rect(10.0, r.y - 20.0, 260.0, 160.0)
    };
    let a = area(&s);
    set(&mut s, ConnectStatus::Connecting);
    s.film("film-connect-1.png", a, 10, 0.034);
    s.rest();
    let a = area(&s);
    set(&mut s, ConnectStatus::On);
    s.film("film-connect-2.png", a, 10, 0.034);
}

#[test]
fn sending_and_status() {
    let mut s = Stage::new(NARROW, true);
    s.click("发消息");
    *s.app.draft() = "给我点个食物".into();
    s.film("film-mic.png", rect(300.0, 780.0, 120.0, 70.0), 8, 0.034);
    s.rest();
    s.tap("发送");
    s.film("film-send.png", rect(0.0, 560.0, 420.0, 300.0), 6, 0.067);
    s.app.store.state.run = Run { state: Phase::Tool, label: Some("正在看明天的日程".into()), ..Default::default() };
    s.film("film-status.png", rect(90.0, 36.0, 240.0, 100.0), 8, 0.05);
    let Card::Approval(mut a) = s.card("i21").clone() else { panic!() };
    s.app.store.state.run = Run::default();
    s.to("i21");
    a.status = ApprovalStatus::Done;
    *s.card("i21") = Card::Approval(a);
    s.film("film-done.png", rect(0.0, 120.0, 420.0, 420.0), 6, 0.08);
    s.to("i6");
    let Card::Choices(c) = s.card("i6") else { panic!() };
    c.picked = Some(c.options[1].id.clone());
    s.film("film-choice.png", rect(0.0, 120.0, 420.0, 300.0), 6, 0.08);
}

fn bubble(s: &Stage, item: &str) -> synex_ui::prelude::Rect {
    s.h.ui.rect_of(synex_ui::prelude::Id::new("chat-rows").with(item).with("bubble")).unwrap()
}

/// 收成一行时只有高度在变，不会先变窄再变宽
#[test]
fn closing_a_card_only_changes_its_height() {
    let mut s = Stage::new(NARROW, true);
    s.to("i21");
    let Card::Approval(mut a) = s.card("i21").clone() else { panic!() };
    let from = bubble(&s, "i21");
    a.status = ApprovalStatus::Done;
    *s.card("i21") = Card::Approval(a);
    let mut last = from.h;
    for _ in 0..60 {
        s.run(0.016);
        let r = bubble(&s, "i21");
        assert!((r.w - from.w).abs() < 1.5, "{} -> {}", from.w, r.w);
        last = r.h;
    }
    assert!(last < 80.0, "{last}");
}

/// 三个字三个字地来：每一帧露出来的字都完整地在气泡里，气泡一直匀着长，不是一跳一停
#[test]
fn the_bubble_is_never_narrower_than_its_words() {
    use synex_ui::prelude::*;
    let mut s = Stage::new(NARROW, true);
    s.app.store.state.run.state = Phase::Writing;
    let mut i = item("new", 1798278780000.0, ItemKind::Agent, "附近四家", None);
    i.streaming = true;
    s.app.store.state.items.push(i);
    s.app.store.arrivals += 1;
    s.run(0.25);
    let pad = opensync::ui::theme::PAD * 2.0;
    let mut steps = vec![];
    let mut last = bubble(&s, "new").w;
    for part in ["店都能", "送，最", "快的是", "海边便", "利店，"] {
        s.item("new").text.push_str(part);
        for _ in 0..6 {
            s.run(0.0166);
            let n = s.app.written("new").unwrap_or(f32::MAX) as usize;
            let seen: String = s.item("new").text.chars().take(n).collect();
            let need = s.h.ui.layout_text(&TextSpec::new(seen.as_str(), opensync::ui::theme::font(15.0, 400)), None).size.x + pad;
            let w = bubble(&s, "new").w;
            assert!(w + 0.5 >= need, "「{seen}」要 {need}，只有 {w}");
            steps.push(w - last);
            last = w;
        }
    }
    assert!(steps[6..].iter().all(|d| (-0.5..15.0).contains(d)), "{steps:?}");
    assert!(steps[6..].iter().filter(|d| **d < 0.5).count() <= 3, "停住了：{steps:?}");
    s.run(0.4);
    let all = s.item("new").text.chars().count();
    assert!(s.app.written("new").is_none_or(|n| n as usize == all));
    s.film("film-words.png", rect(0.0, 640.0, 420.0, 100.0), 4, 0.034);
}

/// 改到很远的一天，按钮上的时间也要看得全
#[test]
fn a_long_answer_gets_the_wider_button() {
    let mut s = Stage::new((380.0, 700.0), true);
    let Card::Approval(a) = s.card("i21") else { panic!() };
    (a.deny, a.confirm) = ("不改".into(), "改到 12 月 30 日 15:30".into());
    s.to("i21");
    let (no, yes) = (s.h.find("不改"), s.h.find("改到 12 月 30 日 15:30"));
    assert!(yes.w > 200.0 && no.w >= 70.0 && yes.w > no.w, "{no:?} {yes:?}");
    s.shot("long-confirm.png");
}
