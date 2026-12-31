//! 真的点、真的打字，看数据和界面有没有跟着变。
mod common;
use std::cell::Cell;

use opensync::core::*;
use opensync::core::store::Task;
use opensync::ui::{App, Page};
use common::*;
use synex_ui::prelude::{Event, Id, Key, Modifiers, WindowCommand, vec2};

const NOW: f64 = 1798278780000.0;

fn last(s: &Stage) -> &Item {
    s.app.store.state.items.last().unwrap()
}

#[test]
fn a_reply_flies_out_and_becomes_your_bubble() {
    for size in [WIDE, NARROW] {
        let mut s = Stage::new(size, true);
        let n = s.app.store.state.items.len();
        s.click("帮我看看饮料零食");
        assert_eq!(s.app.store.state.items.len(), n + 1);
        assert_eq!((last(&s).kind, last(&s).text.as_str()), (ItemKind::User, "帮我看看饮料零食"));
        assert!(s.app.store.active_replies().is_none(), "选过以后其余的收起来");
        s.rest();
        assert!(!s.has("帮我看看附近餐厅订位"));
    }
}

#[test]
fn enter_sends_and_shift_enter_makes_a_line() {
    let mut s = Stage::new(NARROW, true);
    s.click("发消息");
    s.type_text("第一行");
    s.key(Modifiers::SHIFT, Key::Enter);
    s.type_text("第二行");
    let tall = s.h.find("发消息").h;
    assert!(tall > 45.0, "两行要长高：{tall}");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(last(&s).text, "第一行\n第二行");
    assert!(s.app.draft().is_empty());
    s.rest();
    assert!(s.h.find("发消息").h < tall);
    // 什么都没写时 Enter 不发
    let n = s.app.store.state.items.len();
    s.click("发消息");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.app.store.state.items.len(), n);
}

thread_local!(static SPOKEN: Cell<u32> = const { Cell::new(0) });

#[test]
fn the_microphone_waits_for_the_field_and_turns_into_send() {
    let mut s = Stage::new(NARROW, true);
    s.app.voice = || SPOKEN.with(|n| n.set(n.get() + 1));
    s.click("语音输入");
    s.run(0.3);
    assert_eq!(SPOKEN.with(Cell::get), 1);
    assert!(s.h.ui.has_focus(Id::new("composer-text")), "要先让输入框得到焦点");
    s.type_text("你好");
    s.rest();
    assert!(s.has("发送") && !s.has("语音输入"));
    s.click("发送");
    assert_eq!(last(&s).text, "你好");
}

#[test]
fn while_it_is_busy_the_button_stops_it() {
    let mut s = Stage::new(NARROW, true);
    s.app.store.state.run.state = Phase::Thinking;
    s.run(1.0);
    assert!(s.has("停止") && s.has("正在输入"));
    s.app.store.state.run = Run::default();
    s.rest();
    assert!(!s.has("停止") && !s.has("正在输入"));
}

#[test]
fn files_can_be_added_dropped_and_removed() {
    let mut s = Stage::new(NARROW, true);
    s.click("添加文件");
    assert!(s.h.file_dialog().is_some());
    s.h.answer_file_dialog(&["C:/nowhere/合同.pdf"]);
    s.run(0.5);
    assert!(s.has("去掉 合同.pdf") && s.has("发送"));
    s.h.event(Event::FileDropped("C:/nowhere/照片.jpg".into()));
    s.run(0.5);
    s.shot("act-files.png");
    s.click("去掉 合同.pdf");
    s.run(0.5);
    assert!(!s.has("去掉 合同.pdf"));
    s.click("发送");
    s.rest();
    assert!(!s.has("去掉 照片.jpg"));
    s.shot("act-files-sent.png");
}

#[test]
fn choices_basket_and_shares_change_the_store() {
    let mut s = Stage::new(NARROW, true);
    s.to("i7");
    s.click("气泡水，多一个");
    s.run(0.6);
    let Card::Basket(b) = s.card("i7").clone() else { panic!() };
    assert_eq!(b.items[1].qty, 4);
    assert!(s.app.store.acting.contains("i7") || b.total() > 0.0);
    // 等着打的电话，关掉一项就不告诉对方
    let Card::Call(mut c) = s.card("i16").clone() else { panic!() };
    (c.status, c.result) = (CallStatus::Waiting, None);
    let (label, id) = (c.shares[0].label.clone(), c.shares[0].id.clone());
    *s.card("i16") = Card::Call(c);
    s.to("i16");
    s.click(&label);
    let Card::Call(c) = s.card("i16").clone() else { panic!() };
    assert!(!c.shares.iter().find(|x| x.id == id).unwrap().on);
}

#[test]
fn connecting_goes_through_the_sheet() {
    let mut s = Stage::new(NARROW, true);
    s.click("连接 Notion");
    s.rest();
    let on = |s: &Stage| s.h.semantics().iter().filter(|x| &*x.label == "连接 Notion").count();
    assert!(on(&s) >= 2, "卡片上一个，抽屉里一个");
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    assert!(s.app.store.connecting.contains_key("notion"));
    // 服务器说连上了：抽屉自己收起来，卡片变成已连接
    s.app.store.connecting.clear();
    s.app.store.state.connectors.iter_mut().find(|c| c.id == "notion").unwrap().status = ConnectorStatus::On;
    let Card::Connect(mut c) = s.card("i27").clone() else { panic!() };
    c.status = ConnectStatus::On;
    *s.card("i27") = Card::Connect(c);
    s.run(3.0);
    assert!(s.has("Notion 已连接") && !s.has("连接 Notion"), "抽屉收起来，按钮变成已连接");
}

#[test]
fn missing_fields_are_pointed_out() {
    let mut s = Stage::new(WIDE, true);
    let c = s.app.store.state.connectors.iter_mut().find(|c| c.id == "telegram").unwrap();
    c.setup = Some(Setup {
        auto: vec![],
        steps: vec!["在 Telegram 里找 @BotFather，发 /newbot".into(), "把它给你的一串字贴在这里".into()],
        link: Some(opensync::core::model::Link { label: "打开 BotFather".into(), url: "https://t.me/BotFather".into() }),
        fields: vec![Field { id: "token".into(), label: "机器人口令".into(), placeholder: "123456:ABC".into(), secret: true, optional: false, value: String::new() }],
    });
    s.app.authorize("telegram", None);
    s.rest();
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    s.run(0.5);
    assert!(!s.app.store.connecting.contains_key("telegram"), "没填就不连");
    s.shot("open-setup-wide-dark.png");
    s.type_text("123:abc");
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    assert!(s.app.store.connecting.contains_key("telegram"));
    s.click("打开 BotFather");
    assert!(s.h.commands.iter().any(|c| format!("{c:?}").contains("BotFather")));
}

#[test]
fn every_page_is_reachable_with_the_keyboard() {
    let mut s = Stage::new(NARROW, true);
    s.tab_to("菜单");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest();
    assert!(s.has("关闭菜单"));
    s.key(Modifiers::NONE, Key::Escape);
    s.rest();
    assert!(!s.has("关闭菜单"), "Esc 关掉菜单");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest();
    s.key(Modifiers::NONE, Key::Down);
    s.key(Modifiers::NONE, Key::Enter);
    s.rest();
    // 第一行是搜索，第二行是「安排」；有目标在等你，就直接到那里
    assert_eq!(s.app.page, Page::Goals);
    s.click("返回对话");
    s.rest();
    assert_eq!(s.app.page, Page::Chat);
    s.click("连接");
    assert_eq!(s.app.page, Page::Connectors);

    // 宽窗口：从头按 Tab，能走到每一个导航、每一条建议回答和输入框
    let mut s = Stage::new(WIDE, true);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..60 {
        s.key(Modifiers::NONE, Key::Tab);
        seen.extend(s.h.ui.focused());
    }
    for p in [Page::Chat, Page::Upcoming, Page::Ideas, Page::Memory, Page::Connectors, Page::Browser, Page::Settings] {
        assert!(seen.contains(&Id::new("nav").with(p.name())), "{p:?}");
    }
    assert!(seen.contains(&Id::new("open-search")) && seen.contains(&Id::new("at-hand").with(0usize)));
    for i in 0..3usize {
        assert!(seen.contains(&Id::new("replies").with("i29").with(("reply", i))), "建议回答 {i}");
    }
    for x in ["连接 Notion", "添加文件", "发消息", "语音输入"] {
        assert!(seen.contains(&s.h.id_of(x).unwrap()), "{x}");
    }
}

#[test]
fn reading_older_messages_is_not_interrupted() {
    let mut s = Stage::new(NARROW, true);
    assert!(!s.has("滚到底部"));
    s.h.move_to(vec2(200.0, 400.0));
    for _ in 0..6 {
        s.h.event(Event::Wheel(vec2(0.0, 120.0)));
        s.run(0.05);
    }
    s.run(1.0);
    assert!(s.has("滚到底部"));
    s.shot("act-scrolled.png");
    let mid = |s: &Stage| s.h.ui.rect_of(Id::new("chat-rows").with("i21").with("bubble")).unwrap().y;
    let before = mid(&s);
    // 来了新消息，也有更早的，看着的地方都不动
    s.app.store.state.items.push(item("x1", NOW, ItemKind::Agent, "新的一条，很长很长。".repeat(12).as_str(), None));
    s.app.store.arrivals += 1;
    for i in 0..20 {
        s.app.store.state.items.insert(0, item(&format!("old{i}"), NOW, ItemKind::Agent, "更早的一条", None));
    }
    s.run(1.0);
    let after = mid(&s);
    assert!((before - after).abs() < 1.5, "{before} {after}");
    s.click("滚到底部");
    s.rest();
    assert!(!s.has("滚到底部"));
    // 在底部时，来了新的自动跟着
    s.app.store.state.items.push(item("x2", NOW, ItemKind::Agent, "再来一条", None));
    s.app.store.arrivals += 1;
    s.rest();
    assert!(!s.has("滚到底部"));
}

#[test]
fn a_bubble_can_be_copied_with_the_right_button() {
    let mut s = Stage::new(NARROW, true);
    let r = s.h.ui.rect_of(Id::new("chat-rows").with("i28").with("bubble")).unwrap();
    s.right_click_at(vec2(r.right() - 5.0, r.y + 5.0));
    s.rest();
    s.shot("act-copy.png");
    s.click("复制");
    let text = s.item("i28").text.clone();
    assert!(!text.is_empty());
    assert_eq!(s.h.ui.clipboard_text().unwrap_or_default(), text);
}

#[test]
fn closing_hides_it_beside_the_clock_and_quit_really_quits() {
    let mut s = Stage::new(NARROW, true);
    s.click("关闭");
    s.run(0.3);
    assert!(s.h.commands.iter().any(|c| matches!(c, WindowCommand::Hide)), "{:?}", s.h.commands);
    assert!(!s.h.commands.contains(&WindowCommand::Close));
    assert_eq!(s.h.tray().unwrap(), ["打开", "---", "退出"]);
    let Stage { h, app } = &mut s;
    h.choose_in_tray("退出", &mut |ui| app.show(ui));
    assert!(s.h.commands.contains(&WindowCommand::Close));
}

#[test]
fn news_becomes_a_system_message_only_when_you_are_away() {
    let mut s = Stage::new(NARROW, true);
    let n = Notice { title: "小满".into(), text: "该出门去看牙医了".into(), error: false, system: true, item_id: Some("i17".into()) };
    s.app.store.notices.push(n.clone());
    s.run(0.2);
    assert!(s.h.notifications.is_empty(), "正看着对话，不用再说一遍");
    s.h.window.focused = false;
    s.app.store.notices.push(n);
    s.app.page = Page::Memory;
    s.run(0.2);
    assert_eq!(s.h.notifications.len(), 1);
    let title = s.h.notifications[0].0.clone();
    let Stage { h, app } = &mut s;
    h.click_notification(&title, &mut |ui| app.show(ui));
    s.rest();
    assert_eq!(s.app.page, Page::Chat);
    // 出错的提示在窗口里
    s.h.window.focused = true;
    s.app.store.notices.push(Notice { title: String::new(), text: "没有存好。看看网络再试。".into(), error: true, system: false, item_id: None });
    s.run(0.8);
    s.shot("act-toast.png");
    assert!(s.h.semantics().iter().any(|x| x.label.contains("没有存好")));
}

#[test]
fn links_open_in_the_browser() {
    let mut s = Stage::new(NARROW, true);
    s.app.store.open_urls.push("https://accounts.example.com/login".into());
    s.run(0.1);
    assert!(s.h.commands.iter().any(|c| format!("{c:?}").contains("accounts.example.com")));
    // 来源、去对方的应用
    s.to("i24");
    s.click("厦门天气预报，weather.com.cn");
    assert!(s.h.commands.iter().any(|c| format!("{c:?}").contains("example.com/a")));
    s.to("i8");
    s.click("打开 Grab");
    assert!(s.h.commands.iter().any(|c| format!("{c:?}").contains("grab")), "{:?}", s.h.commands);
}

#[test]
fn it_rests_when_nothing_happens() {
    for (size, dark) in [(WIDE, true), (NARROW, false)] {
        let mut s = Stage::new(size, dark);
        for page in Page::ALL {
            s.open(page);
            // 离开一页 20 秒后，界面库会画一次，好把那一页占的内存还掉
            assert!(s.idle(30.0) <= 40, "{page:?} {size:?} 停不下来");
            assert_eq!(s.idle(60.0), 0, "{page:?} {size:?} 静止时还在画");
        }
        s.app.open(Page::Chat);
        s.to("i7");
        s.idle(30.0);
        assert_eq!(s.idle(60.0), 0, "停在中间时还在画");
        s.app.authorize("gmail", None);
        s.rest();
        s.idle(30.0);
        assert_eq!(s.idle(60.0), 0, "抽屉开着时还在画");
    }
}

#[test]
fn it_can_be_made_wide_and_narrow() {
    let mut s = Stage::new(WIDE, true);
    s.h.resize(880.0, 800.0);
    s.run(0.12);
    s.shot("act-half.png");
    s.rest();
    assert!(s.has("菜单"));
    s.h.resize(380.0, 700.0);
    s.rest();
    s.shot("act-smallest.png");
    for page in Page::ALL {
        s.open(page);
        s.shot(&format!("smallest-{page:?}.png"));
    }
    s.h.resize(1200.0, 800.0);
    s.rest();
    assert!(!s.has("菜单"));
}

#[test]
fn settings_are_saved_when_you_leave_a_field() {
    let mut s = Stage::new(WIDE, true);
    s.open(Page::Settings);
    s.click("密钥");
    s.type_text("test-key");
    s.run(0.3);
    s.reveal("测试一下");
    s.click("测试一下");
    assert!(s.app.store.ai_test.busy());
    s.app.store.ai_test = Task::Done(AiTest {
        ok: true,
        message: "能用".into(),
        ms: Some(840.0),
        checks: vec![
            AiCheck { label: "密钥对".into(), ok: true, detail: None },
            AiCheck { label: "会用工具".into(), ok: true, detail: Some("连接器能用".into()) },
            AiCheck { label: "看得懂图片".into(), ok: false, detail: Some("这个模型不看图，发图片它看不到".into()) },
        ],
    });
    s.rest();
    s.shot("act-ai-test.png");
    assert!(s.has("能用（0.8 秒）"));
    s.reveal("保存");
    s.click("保存");
    assert!(s.app.store.ai_saved.busy());
    s.app.store.ai_saved = Task::Done(());
    s.run(0.4);
    assert!(s.h.semantics().iter().any(|x| x.label.contains("存好了")));
}

#[test]
fn first_start_without_a_server() {
    let mut app = App::preview(true);
    app.store.ready = false;
    app.store.link = Link::Unpaired("这台电脑上没有找到服务器。".into());
    let mut s = Stage::with(app, NARROW);
    s.click("手动连接");
    s.rest();
    assert!(s.has("地址"));
    s.app.store.pairing = Task::Failed("配对码不对，看看有没有过期。".into());
    s.rest();
    assert!(s.h.semantics().iter().any(|x| &*x.label == "配对码"));
}

#[test]
fn reduced_motion_still_works() {
    let mut s = Stage::new(NARROW, true);
    s.h.ui.set_reduced_motion(true);
    s.rest();
    // 换位置直接到位，不飞也不长
    s.tap("帮我看看饮料零食");
    s.run(0.05);
    s.shot("act-calm-reply.png");
    assert!(s.has("帮我看看饮料零食"));
    s.rest();
    s.tap("菜单");
    s.run(0.05);
    s.shot("act-calm-menu.png");
    assert!(s.app.menu_open && s.has("安排"));
    s.tap("关闭菜单");
    s.rest();
    s.app.store.state.run.state = Phase::Thinking;
    s.run(1.0);
    s.shot("act-calm-thinking.png");
    s.app.store.state.run.state = Phase::Idle;
    s.idle(30.0);
    assert_eq!(s.idle(60.0), 0);
}

#[test]
fn every_page_scrolls_to_its_end() {
    let mut s = Stage::new((380.0, 560.0), true);
    for (page, last) in [(Page::Connectors, "添加自己的服务"), (Page::Settings, "清空对话")] {
        s.open(page);
        let y = |s: &Stage| s.h.ui.rect_of(s.h.id_of(last).unwrap()).unwrap().y;
        assert!(y(&s) > 560.0, "{page:?} 一开始看不到最下面");
        s.scroll_all();
        let r = s.h.find(last);
        assert!(r.bottom() <= 560.0 && r.y > 80.0, "{page:?} {r:?}");
        s.shot(&format!("smallest-{page:?}-end.png"));
    }
    // 小窗口里，抽屉的按钮也够得着
    for id in ["gmail", "github", "mailbox"] {
        s.app.authorize(id, None);
        s.rest();
        s.shot(&format!("smallest-auth-{id}.png"));
        let r = s.h.ui.rect_of(Id::new("auth-go")).unwrap();
        assert!(r.bottom() <= 560.0, "{id} {r:?}");
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
    }
}
