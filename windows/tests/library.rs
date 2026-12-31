//! 资料库、在哪里做事、头像的几种样子、回答里的表格和代码。
mod common;
#[path = "common/server.rs"]
mod server;
use opensync::core::store::Task;
use opensync::core::*;
use opensync::ui::Page;
use common::*;
use serde_json::json;
use server::*;
use synex_ui::prelude::{Id, Key, Modifiers};

const NOW: f64 = 1798278780000.0;
const DAY: f64 = 86_400_000.0;

fn entry(id: &str, title: &str, kind: &str, text: &str, days: f64) -> Entry {
    Entry { id: id.into(), title: title.into(), kind: kind.into(), text: text.into(), keys: vec!["AWS".into(), "主机".into()], from: "12 月 27 日聊天时整理的".into(), at: NOW - days * DAY }
}
const SERVER: &str = "首尔的一台小服务器，用来放个人助理。\n\n| 项目 | 现在 | 备注 |\n|---|---|---|\n| 系统 | Ubuntu 26.04 | |\n| 内存 | 2 GB | 不够再升 |\n| 硬盘 | 30 GB | 够用 |\n\n- **登录**：用 `ubuntu`，密钥在电脑的 `.ssh` 文件夹\n- **入口**：只开了 22，网页要再开 443\n\n```bash\nsudo systemctl status agent\n```";
fn entries() -> Vec<Entry> {
    vec![
        entry("p1", "云服务器", "项目", SERVER, 0.0),
        entry("p2", "粒子重组游戏", "项目", "用户在做的 Roblox 游戏，脚本用 Luau。\n- 12 月 20 日：碰撞改成服务器算", 1.0),
        entry("p3", "妈妈", "人", "- 生日 3 月 8 日\n- 膝盖不好，出门要少走路", 6.0),
        entry("p4", "搬家清单", "事情", "1. 打包\n2. 退押金\n3. 换地址", 9.0),
        entry("p5", "常去的牙医", "地点", "通罗 15 巷，周二休息", 40.0),
    ]
}

#[test]
fn pages_of_the_library() {
    for (name, size, dark) in [("wide-dark", WIDE, true), ("narrow-light", NARROW, false)] {
        let mut s = Stage::new(size, dark);
        s.app.store.library = Task::Done(entries());
        s.open(Page::Memory);
        s.shot(&format!("library-{name}.png"));
        let row = s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with("云服务器")).unwrap();
        s.click(&row);
        s.rest();
        s.shot(&format!("library-open-{name}.png"));
        s.click("改一下");
        s.rest();
        s.shot(&format!("library-edit-{name}.png"));
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
        s.app.store.library = Task::Done(vec![]);
        s.run(0.5);
        s.shot(&format!("library-empty-{name}.png"));
        s.click("一直记着的");
        s.rest();
        s.shot(&format!("library-memories-{name}.png"));
    }
}

#[test]
fn find_write_change_and_delete() {
    let f = Fake::start();
    let list: Vec<_> = entries().iter().map(|e| json!({ "id": e.id, "title": e.title, "kind": e.kind, "text": e.text, "keys": e.keys, "from": e.from, "at": e.at })).collect();
    f.reply("/v1/library", 200, json!({ "pages": list }), 0);
    f.reply("/v1/library/learn", 200, json!({ "changed": 2 }), 0);
    let (mut s, f) = join(WIDE, f);
    s.open(Page::Memory);
    until(&mut s, |s| matches!(&s.app.store.library, Task::Done(l) if l.len() == 5));
    s.rest();
    // 别的叫法也找得到
    s.focus(Id::new("find-entry"));
    s.type_text("押金");
    s.run(0.3);
    let rows = |s: &Stage| s.h.semantics().iter().filter(|x| ["云服务器，", "搬家清单，", "妈妈，"].iter().any(|t| x.label.starts_with(t))).count();
    assert_eq!(rows(&s), 1);
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.key(Modifiers::NONE, Key::Delete);
    s.run(0.3);
    assert_eq!(rows(&s), 3);

    s.click("写一页");
    s.rest();
    s.focus(Id::new("entry-title"));
    s.type_text("家里的网络");
    s.focus(Id::new("entry-text"));
    s.type_text("路由器在客厅");
    s.click("存好");
    let b = f.wait("POST", "/v1/library");
    assert_eq!((&b["title"], &b["text"], &b["kind"]), (&json!("家里的网络"), &json!("路由器在客厅"), &json!("资料")));
    s.rest();

    // 看着的时候它又改了：跟着换
    let open = |s: &mut Stage, t: &str| {
        let row = s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with(t)).unwrap();
        s.click(&row);
        s.rest();
    };
    open(&mut s, "妈妈，");
    f.push(json!({ "type": "page", "page": { "id": "p3", "title": "妈妈", "kind": "人", "text": "生日改成 3 月 9 日", "keys": [], "from": "刚才", "at": NOW } }));
    until(&mut s, |s| s.h.semantics().iter().any(|x| x.label.contains("3 月 9 日")));
    s.click("改一下");
    s.rest();
    s.focus(Id::new("entry-text"));
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.type_text("生日 3 月 8 日");
    s.click("存好");
    assert_eq!(f.wait("PATCH", "/v1/library/p3")["text"], "生日 3 月 8 日");
    s.click("删掉");
    s.rest();
    s.click("删除");
    f.wait("DELETE", "/v1/library/p3");
    f.push(json!({ "type": "pageRemoved", "id": "p3" }));
    until(&mut s, |s| matches!(&s.app.store.library, Task::Done(l) if l.len() == 4));
    s.rest();
    s.click("现在就整理");
    until(&mut s, |s| s.app.store.learning == Task::Done(2));
}

#[test]
fn choose_where_to_work() {
    let (mut s, f) = connected(WIDE);
    assert!(!s.has("在哪里做事"), "服务器就在这台电脑上，没得选");
    f.push(json!({ "type": "pc", "pc": { "name": "PC", "away": true } }));
    until(&mut s, |s| s.app.store.state.pc.away);
    s.rest();
    s.shot("place-wide.png");
    s.click("在哪里做事");
    s.rest();
    s.shot("place-menu.png");
    s.click("这台电脑");
    assert_eq!(f.wait("PATCH", "/v1/prefs")["place"], "pc");
    s.rest();
    assert_eq!(s.app.store.state.prefs.place, "pc");
    s.shot("place-pc.png");
    s.open(Page::Settings);
    s.scroll_all();
    let (mut s, f) = connected(NARROW);
    f.push(json!({ "type": "pc", "pc": { "name": "PC", "away": true } }));
    until(&mut s, |s| s.app.store.state.pc.away);
    s.rest();
    s.shot("place-narrow.png");
}

/// 每种样子各拍一张大的。看图的是人
#[test]
fn the_face_changes_with_the_work() {
    for (name, dark) in [("dark", true), ("light", false)] {
        for (file, state, say) in [
            ("idle", Phase::Idle, ""),
            ("think", Phase::Thinking, "正在想"),
            ("web", Phase::Tool, "正在打开网页"),
            ("pc", Phase::Tool, "正在运行命令"),
            ("write", Phase::Writing, "正在写"),
            ("wait", Phase::Waiting, "等你点一下"),
        ] {
            let mut s = Stage::new(NARROW, dark);
            s.app.store.state.browser.open = true;
            s.app.store.state.run = Run { state, label: Some(say.into()), ..Default::default() };
            s.run(1.6);
            s.shot(&format!("face-{file}-{name}.png"));
        }
    }
    // 换成图片，连着拍几下看动起来的样子
    let (mut s, f) = connected(NARROW);
    f.push(json!({ "type": "persona", "persona": { "name": "小满", "tone": "", "callMe": "", "avatar": "/v1/files/page" } }));
    until(&mut s, |s| s.app.store.state.persona.avatar.is_some());
    s.run(0.5);
    s.rest();
    for (file, state, say) in [("idle", Phase::Idle, ""), ("think", Phase::Thinking, "正在想"), ("tool", Phase::Tool, "正在搜索"), ("write", Phase::Writing, "正在写")] {
        s.app.store.state.run = Run { state, label: Some(say.into()), ..Default::default() };
        s.run(1.0);
        for i in 0..6 {
            s.run(0.21);
            s.shot(&format!("move-{file}-{i}.png"));
        }
    }
    // 办完弹一下，弹完就静下来
    let mut s = Stage::new(NARROW, true);
    s.app.store.state.run = Run { state: Phase::Tool, ..Default::default() };
    s.run(1.0);
    s.app.store.state.run = Run::default();
    s.idle(30.0);
    assert_eq!(s.idle(30.0), 0, "闲着的时候一帧也不画");
    s.app.store.state.run = Run { state: Phase::Waiting, ..Default::default() };
    s.idle(30.0);
    assert_eq!(s.idle(30.0), 0, "等你的时候也不画");
}

const RICH: &str = "**选首尔那台**，离你最近，一个月约 **$25**。\n\n## 三台怎么选\n\n| 地区 | 延迟 | 每月 | 适合 |\n|:--|--:|--:|:--|\n| **首尔** | 30 ms | $25 | 平常用 |\n| 东京 | 95 ms | $27 | 日本网站 |\n| 弗吉尼亚 | 240 ms | $19 | 省钱 |\n\n## 接下来\n\n1. 开 **443** 端口\n2. 装好 Chrome\n   - 要加 `2 GB` 交换空间\n   - 用普通用户运行\n3. 换掉旧钥匙\n\n```bash\nsudo apt update && sudo apt install -y nodejs\nsystemctl status agent\n```\n\n> 停机再开，公网地址会变。";

#[test]
fn rich_answers() {
    for (name, size, dark) in [("wide-dark", WIDE, true), ("narrow-light", NARROW, false)] {
        let mut s = Stage::new(size, dark);
        s.app.store.state.items = vec![
            item("u1", NOW, ItemKind::User, "服务器选哪台好", None),
            item("u2", NOW + 1000.0, ItemKind::User, "顺便告诉我怎么装", None),
            item("a1", NOW + 9000.0, ItemKind::Agent, RICH, None),
            item("a2", NOW + 9500.0, ItemKind::Agent, "要我现在就装吗？", None),
        ];
        s.run(1.0);
        s.rest();
        s.shot(&format!("rich-{name}.png"));
    }
}

#[test]
fn its_own_two_files() {
    for (name, size, dark) in [("wide-dark", WIDE, true), ("narrow-light", NARROW, false)] {
        let mut s = Stage::new(size, dark);
        s.open(Page::Memory);
        s.click("一直记着的");
        s.rest();
        s.shot(&format!("own-cards-{name}.png"));
        s.click("人设，SOUL.md");
        s.rest();
        s.shot(&format!("own-soul-{name}.png"));
        s.click("改一下");
        s.rest();
        s.shot(&format!("own-edit-{name}.png"));
        s.click("不改了");
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
        s.click("记忆，MEMORY.md");
        s.rest();
        s.shot(&format!("own-memory-{name}.png"));
    }
}

#[test]
fn its_files_are_saved_and_follow_along() {
    let f = Fake::start();
    let files = |soul: &str, at: f64, memory: &str| json!({ "soul": { "text": soul, "at": at, "by": "you" }, "memory": { "text": memory, "at": 1 }, "folder": "C:\\data" });
    f.reply("/v1/self", 200, files("# SOUL.md\n\n话少一点。", 0.0, "# MEMORY.md\n\n## 喜好\n- 不吃香菜"), 0);
    f.reply("/v1/self/soul", 200, files("# SOUL.md\n\n话少一点。再幽默一点。", NOW, "# MEMORY.md"), 0);
    f.reply("/v1/self/memory", 200, files("# SOUL.md", NOW, "# MEMORY.md\n\n## 喜好\n- 不吃香菜\n- 爱喝茶"), 0);
    let (mut s, f) = join(WIDE, f);
    s.open(Page::Memory);
    s.click("一直记着的");
    s.click("人设，SOUL.md");
    until(&mut s, |s| matches!(s.app.store.own, Task::Done(_)));
    s.rest();
    s.click("改一下");
    s.key(Modifiers::COMMAND, Key::End);
    s.type_text("再幽默一点。");
    s.click("存好");
    assert_eq!(f.wait("PUT", "/v1/self/soul")["text"], "# SOUL.md\n\n话少一点。再幽默一点。");
    s.key(Modifiers::NONE, Key::Escape);
    s.rest();
    s.click("记忆，MEMORY.md");
    s.rest();
    // 它自己又改了：开着的跟着换
    f.push(json!({ "type": "soul", "soul": { "text": "# SOUL.md\n\n新的", "at": NOW, "by": "it" } }));
    until(&mut s, |s| s.app.store.state.soul.by == "it");
}
