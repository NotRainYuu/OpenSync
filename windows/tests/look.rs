//! 每个页面、每种卡片在深浅色和宽窄窗口下的截图。看图的是人，这里只保证能画出来。
mod common;
use opensync::core::*;
use opensync::ui::Page;
use common::*;
use synex_ui::prelude::{Key, Modifiers};

const LOOKS: [(&str, (f32, f32), bool); 4] = [("wide-dark", WIDE, true), ("wide-light", WIDE, false), ("narrow-dark", NARROW, true), ("narrow-light", NARROW, false)];

#[test]
fn every_page() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        for (page, file) in [(Page::Chat, "chat"), (Page::Connectors, "connectors"), (Page::Upcoming, "upcoming"), (Page::Goals, "goals"), (Page::Ideas, "ideas"), (Page::Activity, "activity"), (Page::Browser, "browser"), (Page::Memory, "memory"), (Page::Settings, "settings")] {
            s.open(page);
            s.shot(&format!("page-{file}-{name}.png"));
        }
    }
}

/// 整段对话，一屏一屏往上
#[test]
fn whole_chat() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        for i in ["i1", "i6", "i8", "i15", "i17", "i21"] {
            s.to(i);
            s.shot(&format!("chat-{i}-{name}.png"));
        }
    }
}

/// 只留一张卡片，把它的每个状态排成一列
fn states(file: &str, cards: Vec<Card>) {
    for (name, size, dark) in [("wide-dark", (900.0, 1500.0), true), ("narrow-light", (420.0, 1500.0), false)] {
        let mut s = Stage::new(size, dark);
        s.app.store.state.items = cards.iter().enumerate().map(|(i, c)| item(&format!("{file}{i}"), 1798278780000.0, ItemKind::Card, "", Some(c.clone()))).collect();
        s.run(1.0);
        s.rest();
        s.shot(&format!("card-{file}-{name}.png"));
    }
}

fn fixture(id: &str) -> Card {
    let s = Store::preview();
    s.state.items.iter().find(|i| i.id == id).unwrap().card.clone().unwrap()
}

macro_rules! with {
    ($id:expr, $kind:ident, |$c:ident| $f:expr) => {{
        let Card::$kind(mut $c) = fixture($id) else { panic!("不是这种卡片") };
        $f;
        Card::$kind($c)
    }};
}

#[test]
fn every_card_state() {
    states(
        "connect",
        vec![
            with!("i27", Connect, |c| c.alternatives = vec!["mailbox".into()]),
            with!("i27", Connect, |c| c.status = ConnectStatus::Connecting),
            with!("i27", Connect, |c| c.status = ConnectStatus::On),
            with!("i27", Connect, |c| c.status = ConnectStatus::Expired),
            with!("i27", Connect, |c| c.status = ConnectStatus::Declined),
            with!("i27", Connect, |c| (c.status, c.error) = (ConnectStatus::Failed, Some("登录页关掉了，还没有同意。再点一次就行。".into()))),
        ],
    );
    states(
        "approval",
        vec![
            with!("i21", Approval, |c| c.status = ApprovalStatus::Waiting),
            with!("i21", Approval, |c| (c.status, c.undo_until) = (ApprovalStatus::Sending, Some(1798278780000.0 + 4000.0))),
            with!("i21", Approval, |c| (c.status, c.error, c.retry) = (ApprovalStatus::Failed, Some("连不上 Gmail，过一会儿再试。".into()), true)),
            with!("i21", Approval, |c| (c.status, c.error) = (ApprovalStatus::Failed, Some("Gmail 没有收下这封信：收件人地址不对。".into()))),
            with!("i21", Approval, |c| c.status = ApprovalStatus::Done),
            with!("i21", Approval, |c| (c.status, c.auto) = (ApprovalStatus::Done, true)),
            with!("i21", Approval, |c| c.status = ApprovalStatus::Denied),
            with!("i15", Approval, |c| (c.status, c.danger) = (ApprovalStatus::Waiting, true)),
        ],
    );
    states(
        "progress",
        vec![
            with!("i4", Progress, |c| {
                c.done = false;
                let n = c.steps.len();
                c.steps[n - 1].state = StepState::Doing;
            }),
            with!("i4", Progress, |c| {
                c.done = false;
                c.stopped = true;
                let n = c.steps.len();
                c.steps[n - 1].state = StepState::Doing;
            }),
            with!("i4", Progress, |c| c.steps[0].state = StepState::Failed),
            fixture("i4"),
        ],
    );
    states("agenda", vec![fixture("i13"), with!("i13", Agenda, |c| c.items.clear())]);
    states("choices", vec![fixture("i6"), with!("i6", Choices, |c| c.picked = Some(c.options[1].id.clone()))]);
    states("basket", vec![fixture("i7"), with!("i7", Basket, |c| c.status = "confirmed".into())]);
    states("handoff", vec![fixture("i8"), with!("i8", Handoff, |c| c.opened = true)]);
    states("sources", vec![fixture("i24")]);
    states(
        "call",
        vec![
            with!("i16", Call, |c| (c.status, c.started_at, c.ended_at, c.result) = (CallStatus::Waiting, None, None, None)),
            with!("i16", Call, |c| {
                (c.status, c.started_at, c.ended_at, c.result) = (CallStatus::Dialing, None, None, None);
                c.lines.clear();
            }),
            with!("i16", Call, |c| (c.status, c.started_at, c.ended_at, c.result) = (CallStatus::Live, Some(1798278780000.0 - 42_000.0), None, None)),
            fixture("i16"),
            with!("i16", Call, |c| (c.status, c.result) = (CallStatus::Failed, None)),
            with!("i16", Call, |c| c.status = CallStatus::Denied),
            // 用你自己的 WhatsApp 打
            with!("w8", Call, |c| (c.status, c.guide) = (CallStatus::Waiting, String::new())),
            fixture("w8"),
            with!("w8", Call, |c| (c.status, c.guide) = (CallStatus::Ended, "在电脑上的 WhatsApp 里点一下挂断".into())),
        ],
    );
}

/// 抽屉、对话框、菜单、开始页，还有忙的时候
#[test]
fn everything_that_opens() {
    for (name, size, dark) in LOOKS {
        let wide = size.0 >= 900.0;
        let mut s = Stage::new(size, dark);
        if !wide {
            s.click("菜单");
            s.rest();
            s.shot(&format!("open-menu-{name}.png"));
            s.key(Modifiers::NONE, Key::Escape);
            s.rest();
        }
        for id in ["gmail", "notion", "telegram", "mailbox"] {
            s.app.authorize(id, (id == "gmail").then_some("看你明天的安排"));
            s.rest();
            s.shot(&format!("open-auth-{id}-{name}.png"));
            s.key(Modifiers::NONE, Key::Escape);
            s.rest();
        }
        s.app.new_reminder();
        s.rest();
        s.shot(&format!("open-reminder-{name}.png"));
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
        s.app.edit_reminder("r3");
        s.rest();
        s.shot(&format!("open-watch-{name}.png"));
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
        s.open(Page::Connectors);
        for (row, file) in [("Google 日历", "service"), ("添加自己的服务", "add-service")] {
            if file == "add-service" {
                s.scroll_all();
            }
            let label = s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with(row)).unwrap();
            s.click(&label);
            s.rest();
            s.shot(&format!("open-{file}-{name}.png"));
            s.key(Modifiers::NONE, Key::Escape);
            s.rest();
        }
        s.open(Page::Memory);
        s.click("一直记着的");
        s.rest();
        s.click("删掉「不吃香菜」");
        s.rest();
        s.shot(&format!("open-delete-{name}.png"));
    }
}

#[test]
fn start_page() {
    for (name, size, dark) in [LOOKS[0], LOOKS[3]] {
        for (file, link) in [
            ("starting", Link::Starting),
            ("unpaired", Link::Unpaired("这台电脑上没有找到服务器。".into())),
            ("offline", Link::Offline("服务器没有回应。".into())),
        ] {
            let mut app = opensync::ui::App::preview(dark);
            app.store.ready = false;
            app.store.link = link;
            let mut s = Stage::with(app, size);
            if file == "unpaired" {
                s.click("手动连接");
                s.rest();
            }
            s.shot(&format!("start-{file}-{name}.png"));
        }
    }
}

/// 最小的窗口里，连接的按钮也要够得着
#[test]
fn the_start_page_scrolls_when_it_is_low() {
    let mut app = opensync::ui::App::preview(true);
    app.store.ready = false;
    app.store.link = Link::Unpaired("这台电脑上没有找到服务器。".into());
    let mut s = Stage::with(app, (380.0, 560.0));
    s.click("手动连接");
    s.app.store.pairing = opensync::core::store::Task::Failed("那边没有回应。看看地址对不对，两台设备在不在同一个网络里。".into());
    s.rest();
    s.scroll_all();
    let b = s.h.ui.rect_of(synex_ui::prelude::Id::new("pair-go")).unwrap();
    assert!(b.bottom() <= 552.0 && b.y > 40.0, "{b:?}");
    s.shot("start-low.png");
}

/// 在想、在查、在写、断线、没接 AI、没有内容
#[test]
fn moods() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        s.app.store.state.run = Run { state: Phase::Tool, label: Some("正在看明天的日程".into()), ..Default::default() };
        s.rest();
        s.shot(&format!("mood-tool-{name}.png"));
        s.app.store.state.run = Run { state: Phase::Writing, label: None, ..Default::default() };
        let mut i = item("new", 1798278780000.0, ItemKind::Agent, "明天三件事，**上午两件会撞上**：会开到 10:45，牙医 11:00 开", None);
        i.streaming = true;
        s.app.store.state.items.push(i);
        s.app.store.arrivals += 1;
        s.run(0.5);
        s.shot(&format!("mood-writing-{name}.png"));
        s.app.store.state.run = Run::default();
        s.app.store.link = Link::Offline("断了".into());
        s.rest();
        s.shot(&format!("mood-offline-{name}.png"));
        s.app.store.link = Link::Online;
        s.app.store.state.demo = false;
        s.app.store.state.items.clear();
        s.rest();
        s.shot(&format!("mood-no-ai-{name}.png"));
        s.app.store.state.reminders.clear();
        s.open(Page::Upcoming);
        s.shot(&format!("mood-empty-{name}.png"));
    }
}

/// 设置页很长，往下翻着拍
#[test]
fn the_rest_of_settings() {
    for (size, dark, name) in [(WIDE, true, "wide-dark"), (NARROW, false, "narrow-light")] {
        let mut s = Stage::new(size, dark);
        s.open(Page::Settings);
        s.h.move_to(synex_ui::prelude::vec2(size.0 * 0.6, 600.0));
        s.shot(&format!("settings-top-{name}.png"));
        for i in 0..12 {
            if i == 2 {
                s.shot(&format!("settings-mid-{name}.png"));
            }
            s.h.event(synex_ui::prelude::Event::Wheel(synex_ui::prelude::vec2(0.0, -300.0)));
            s.run(0.1);
        }
        s.rest();
        s.shot(&format!("settings-end-{name}.png"));
    }
}

/// 设置里的 AI：用账号的三家，和选了一家以后
#[test]
fn signing_in_with_an_account() {
    for (size, dark, name) in [(WIDE, true, "wide-dark"), (NARROW, false, "narrow-light")] {
        let mut s = Stage::new(size, dark);
        s.app.store.state.ai.configured = false;
        s.app.store.state.ai.model.clear();
        s.app.open_ai_settings();
        s.rest();
        s.shot(&format!("account-{name}.png"));
        s.app.store.state.ai.account = Some(opensync::core::model::AiChosen { id: "chatgpt".into(), model: "a".into(), effort: "low".into() });
        s.app.store.state.ai.accounts[0].models = vec![opensync::core::model::AiModel { id: "a".into(), name: "GPT-6.3-Astra".into() }];
        s.app.store.state.ai.account_note = Some("ChatGPT 账号的额度用完了，要等它恢复。先用 DeepSeek 接着聊。".into());
        s.rest();
        s.shot(&format!("account-on-{name}.png"));
    }
}

/// 一条有排版的回答：加粗的重点、每条开头加粗的列表、蓝色的链接、建议回答
#[test]
fn an_answer_with_everything() {
    let text = "你在厦门，附近能送的主要是这几家：\n\n- **海边便利店**：约 20 分钟，饮料和零食都有，满 ฿150 免运费\n- **鲜市超市**：约 35 分钟，水果和生鲜多，[看菜单](https://example.com/menu)\n- **老张面馆**：约 25 分钟，招牌是**牛肉面**\n\n我建议选**海边便利店**，最快，也不用凑单。要是想看实时排队，可以先连上 **Google 地图**，或者看 https://example.com/live 。\n\n1. **先选店**：点下面一个就行\n2. **再核对**：价格和地址我会列给你看";
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        s.app.store.state.items.clear();
        s.app.store.state.items.push(item("q", 1798278770000.0, ItemKind::User, "帮我看看附近能送什么", None));
        let mut i = item("a", 1798278780000.0, ItemKind::Agent, text, None);
        i.replies = vec!["就选海边便利店".into(), "看看老张面馆".into(), "先连上 Google 地图".into()];
        s.app.store.state.items.push(i);
        s.app.store.arrivals += 1;
        s.run(3.0);
        s.rest();
        s.shot(&format!("answer-{name}.png"));
    }
}

/// 推荐的卡片、并排的建议回答、时间、搜索
#[test]
fn links_and_search() {
    use synex_ui::prelude::Image;
    let png = |a: [u8; 3], b: [u8; 3]| {
        let (w, h) = (480u32, 270u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| { let k = (i % w + i / w) as f32 / (w + h) as f32; let m = |n: usize| (a[n] as f32 * (1.0 - k) + b[n] as f32 * k) as u8; [m(0), m(1), m(2), 255] }).collect();
        _ = Image::from_rgba(w, h, px.clone());
        bmp(w, h, &px)
    };
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        for (i, (a, b)) in [([240, 120, 60], [120, 30, 90]), ([40, 120, 200], [20, 200, 160]), ([90, 60, 160], [230, 90, 140])].into_iter().enumerate() {
            s.app.store.put_image(&format!("/v1/files/c{i}"), png(a, b));
        }
        let card: Card = serde_json::from_value(serde_json::json!({ "type": "links", "title": "攒宝石的视频", "items": [
            { "id": "a", "title": "The FASTEST Ways to Farm Gems in Meme Defense | ROBLOX", "url": "https://youtu.be/a", "site": "youtube.com", "note": "5:54，2 天前", "tag": "最全", "video": true, "image": "/v1/files/c0" },
            { "id": "b", "title": "The BEST Way to Get GEMS", "url": "https://youtu.be/b", "site": "youtube.com", "note": "4:18，3 天前", "video": true, "image": "/v1/files/c1" },
            { "id": "c", "title": "Best WAY to farm gems in meme defense", "url": "https://youtu.be/c", "site": "youtube.com", "note": "7:58，1 天前", "video": true, "image": "/v1/files/c2" } ] })).unwrap();
        let stay: Card = serde_json::from_value(serde_json::json!({ "type": "links", "items": [
            { "id": "a", "title": "古城民宿", "url": "https://a.example", "site": "agoda.com", "note": "4.6 分，走路 8 分钟", "price": "฿1,290" },
            { "id": "b", "title": "河边小院", "url": "https://b.example", "site": "booking.com", "note": "4.8 分，有院子", "price": "฿1,850" } ] })).unwrap();
        let at = 1798278780000.0;
        let items = &mut s.app.store.state.items;
        items.push(item("k1", at + 7_300_000.0, ItemKind::User, "给我找几个攒宝石的视频", None));
        items.push(item("k2", at + 7_310_000.0, ItemKind::Card, "", Some(card)));
        let mut a = item("k3", at + 7_320_000.0, ItemKind::Agent, "先看**第一个**，讲得最全，也最新。", None);
        a.replies = vec!["帮我打开第一个".into(), "兑换码还有新的吗".into(), "先不用了".into()];
        items.push(item("k0", at + 7_321_000.0, ItemKind::Card, "", Some(stay)));
        items.push(a);
        s.app.store.arrivals += 1;
        s.run(1.0);
        std::thread::sleep(std::time::Duration::from_millis(150));
        s.run(2.0);
        s.rest();
        s.shot(&format!("links-{name}.png"));
        s.to("k2");
        s.run(1.0);
        s.shot(&format!("links-top-{name}.png"));
        s.app.open_search();
        s.rest();
        s.type_text("牙医");
        s.run(1.0);
        s.rest();
        s.shot(&format!("search-{name}.png"));
    }
}

/// 最简单的图片格式，测试里不用带文件
fn bmp(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let mut b = b"BM".to_vec();
    b.extend((54 + w * h * 4).to_le_bytes());
    b.extend([0; 4]);
    b.extend(54u32.to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    b.extend((-(h as i32)).to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend([0; 24]);
    b.extend(px.chunks(4).flat_map(|p| [p[2], p[1], p[0], 255]));
    b
}

/// 新的侧栏、点子的例子、接好 AI 以后的设置
#[test]
fn the_calm_parts() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        s.app.store.state.demo = false;
        s.app.store.state.ai.configured = true;
        (s.app.store.state.ai.name, s.app.store.state.ai.model) = ("DeepSeek".into(), "deepseek-flash".into());
        s.app.store.state.run = Run { state: Phase::Tool, label: Some("正在看明天的日程".into()), ..Default::default() };
        s.rest();
        s.run(0.5);
        s.shot(&format!("calm-chat-{name}.png"));
        s.app.store.state.run = Run::default();
        s.app.store.ideas = opensync::core::store::Task::Done(Default::default());
        for (page, file) in [(Page::Ideas, "ideas"), (Page::Settings, "settings"), (Page::Upcoming, "upcoming"), (Page::Goals, "goals")] {
            s.open(page);
            s.rest();
            s.shot(&format!("calm-{file}-{name}.png"));
        }
    }
}
