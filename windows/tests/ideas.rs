//! 点子；它做好的东西：对话里的卡片、资料库里的「做好的东西」。
mod common;
#[path = "common/server.rs"]
mod server;
use std::path::PathBuf;
use std::sync::Mutex;

use opensync::core::store::Task;
use opensync::core::*;
use opensync::ui::Page;
use common::*;
use serde_json::{Value, json};
use server::*;

const NOW: f64 = 1798278780000.0;
const DAY: f64 = 86_400_000.0;
const LOOKS: [(&str, (f32, f32), bool); 4] = [("wide-dark", WIDE, true), ("wide-light", WIDE, false), ("narrow-dark", NARROW, true), ("narrow-light", NARROW, false)];

fn ideas() -> Value {
    json!([
        { "id": "a", "title": "把明天撞上的两件事错开", "text": "产品会开到 10:45，牙医 11:00 开始，路上要 25 分钟。我可以写好改时间的消息，你点头再发。", "say": "帮我把明天撞上的两件事错开", "connectorId": "googlecalendar" },
        { "id": "b", "title": "清一清订阅邮件", "text": "这个月有 60 多封没打开过的广告信，我列出来，你选哪些退订。", "say": "帮我清一清订阅邮件", "connectorId": "gmail" },
        { "id": "c", "title": "做一个东京行程的小工具", "text": "把机票、酒店和每天的安排放在一页里，手机上也能看，没有网也打得开。", "say": "做一个东京行程的小工具" },
        { "id": "d", "title": "盯着 USJ 门票降价", "text": "", "say": "盯着 USJ 门票降价" },
    ])
}
fn batch(making: bool, error: Option<&str>, list: Value) -> Value {
    json!({ "ideas": list, "at": NOW, "making": making, "error": error })
}
fn made(id: &str, kind: &str, title: &str, name: &str, size: u64, days: f64) -> Value {
    let mut m = json!({ "id": id, "kind": kind, "title": title, "at": NOW - days * DAY, "file": { "id": format!("f-{id}"), "name": name, "mime": "application/octet-stream", "size": size, "url": format!("/v1/files/f-{id}") } });
    if kind == "app" {
        m["link"] = json!(format!("/a/{id}/key"));
    }
    m
}
fn all_made() -> Vec<Value> {
    let mut trip = made("m1", "app", "东京行程和记账", "东京行程和记账.html", 18_400, 0.0);
    trip["note"] = json!("手机和电脑都能记，看到的是同一份。");
    vec![
        trip,
        made("m2", "sheet", "12 月开销", "12 月开销.xlsx", 9_300, 0.0),
        made("m3", "pdf", "给房东的退租信，中英文对照，附上押金明细和照片说明", "退租信.pdf", 182_000, 1.0),
        made("m4", "word", "简历", "简历.docx", 41_000, 3.0),
        made("m5", "audio", "睡前故事", "睡前故事.mp3", 3_400_000, 9.0),
        made("m6", "text", "搬家清单", "搬家清单.md", 900, 40.0),
        made("m7", "somethingNew", "以后才有的", "setup.exe", 900, 400.0),
    ]
}
fn read<T: serde::de::DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}
fn row(s: &Stage, start: &str) -> String {
    s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("没有「{start}」"))
}

#[test]
fn the_ideas_page_in_every_state() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        s.open(Page::Ideas);
        s.shot(&format!("ideas-empty-{name}.png"));
        assert!(s.has("替我想几件"));
        s.app.store.ideas = Task::Done(read(batch(false, None, ideas())));
        s.rest();
        s.shot(&format!("ideas-{name}.png"));
        s.app.store.ideas = Task::Done(read(batch(true, None, ideas())));
        s.run(1.0);
        assert!(s.has("正在想"));
        s.shot(&format!("ideas-more-{name}.png"));
        s.app.store.ideas = Task::Done(read(batch(true, None, json!([]))));
        s.run(1.0);
        s.shot(&format!("ideas-making-{name}.png"));
        s.app.store.ideas = Task::Done(read(batch(false, Some("AI 的额度用完了，充值以后再试。"), ideas())));
        s.rest();
        s.shot(&format!("ideas-error-{name}.png"));
        s.app.store.ideas = Task::Failed("服务器是旧的版本，还没有点子。".into());
        s.rest();
        s.shot(&format!("ideas-old-{name}.png"));
    }
}

#[test]
fn pick_one_drop_one_and_ask_for_more() {
    let f = Fake::start();
    f.reply("/v1/ideas", 200, batch(false, None, ideas()), 0);
    let (mut s, f) = join(WIDE, f);
    assert!(!f.got.lock().unwrap().iter().any(|r| r.path == "/v1/ideas"), "没打开就不去取");
    s.open(Page::Ideas);
    until(&mut s, |s| s.has("就做这个：清一清订阅邮件"));
    s.click("不要这条：盯着 USJ 门票降价");
    f.wait("DELETE", "/v1/ideas/d");
    s.rest();
    assert!(!s.has("就做这个：盯着 USJ 门票降价"));

    f.reply("/v1/ideas", 200, batch(true, None, ideas()), 0);
    s.click("换一批");
    f.wait("POST", "/v1/ideas");
    s.run(0.3);
    assert!(s.has("正在想") && s.has("就做这个：清一清订阅邮件"), "想的时候原来的还在");
    f.push(json!({ "type": "ideas", "ideas": [{ "id": "z", "title": "算一算这个月花了多少", "text": "", "say": "x" }], "at": NOW, "making": false }));
    until(&mut s, |s| s.has("就做这个：算一算这个月花了多少"));
    s.rest();
    assert!(s.has("换一批") && !s.has("就做这个：清一清订阅邮件"));

    s.click("就做这个：算一算这个月花了多少");
    f.wait("POST", "/v1/ideas/z/use");
    assert_eq!(s.app.page, Page::Chat);
    f.push(json!({ "type": "item", "item": { "id": "new", "at": NOW, "kind": "user", "text": "算一算这个月花了多少" } }));
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| i.id == "new"));

    // 换一批没成：原来的留着，说一声为什么
    f.reply("/v1/ideas", 200, batch(false, None, ideas()), 0);
    s.open(Page::Ideas);
    until(&mut s, |s| s.has("就做这个：清一清订阅邮件"));
    s.rest();
    f.reply("/v1/ideas", 500, json!({ "error": { "code": "ai", "message": "AI 没有回应。" } }), 0);
    s.click("换一批");
    until(&mut s, |s| matches!(&s.app.store.ideas, Task::Done(i) if i.error.as_deref() == Some("AI 没有回应。") && !i.making));
    s.rest();
    assert!(s.has("就做这个：清一清订阅邮件") && s.has("换一批"));
}

#[test]
fn an_old_server_has_no_ideas_and_nothing_made() {
    let f = Fake::start();
    for p in ["/v1/ideas", "/v1/made"] {
        f.reply(p, 404, json!({ "error": { "code": "not_found", "message": "没有这个地址" } }), 0);
    }
    let (mut s, _f) = join(NARROW, f);
    s.open(Page::Ideas);
    until(&mut s, |s| s.app.store.ideas == Task::Failed("服务器是旧的版本，还没有点子。".into()));
    s.open(Page::Memory);
    s.click("做好的东西");
    until(&mut s, |s| s.app.store.made == Task::Failed("服务器是旧的版本，还没有这一页。".into()));
}

#[test]
fn a_page_of_ideas_costs_nothing() {
    let mut s = Stage::new(WIDE, true);
    s.app.store.ideas = Task::Done(read(batch(false, None, ideas())));
    s.open(Page::Ideas);
    s.idle(30.0);
    assert_eq!(s.idle(60.0), 0);
}

#[test]
fn cards_and_the_list_of_what_it_made() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new((size.0, 1500.0), dark);
        let list: Vec<Made> = all_made().into_iter().map(read).collect();
        s.app.store.state.items = list.iter().map(|m| item(&m.id, NOW, ItemKind::Card, "", Some(Card::Made(MadeCard { made: m.clone() })))).collect();
        s.app.store.deleted.insert("m6".into());
        s.run(1.0);
        s.rest();
        s.shot(&format!("made-cards-{name}.png"));
        assert!(s.has("已经删掉了") && !s.has("打开：搬家清单") && s.has("打开：简历"));
        s.app.store.made = Task::Done(list);
        s.open(Page::Memory);
        s.click("做好的东西");
        s.rest();
        s.shot(&format!("made-list-{name}.png"));
        s.app.store.made = Task::Done(vec![]);
        s.rest();
        s.shot(&format!("made-empty-{name}.png"));
    }
}

static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static SHOWN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[test]
fn open_show_copy_and_delete() {
    let f = Fake::start();
    let folder = std::env::temp_dir().join(format!("agent-made-{}", std::process::id()));
    f.reply("/v1/made", 200, json!({ "made": all_made() }), 0);
    f.reply("/v1/files/f-m2", 200, json!("表格的内容"), 40);
    f.reply("/a/m1/key", 200, json!("网页"), 0);
    let (mut s, f) = join(WIDE, f);
    s.app.store.downloads = Some(folder.clone());
    s.app.open_made = |p| OPENED.lock().unwrap().push(p.into());
    s.app.show_file = |p| SHOWN.lock().unwrap().push(p.into());
    // 已经有一个同名的：不能盖掉
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("12 月开销.xlsx"), "我自己的").unwrap();

    f.push(json!({ "type": "item", "item": { "id": "c2", "at": NOW, "kind": "card", "card": { "type": "made", "made": all_made()[1] } } }));
    until(&mut s, |s| s.app.store.state.items.iter().any(|i| i.id == "c2"));
    s.to("c2");
    assert!(!s.has("在文件夹里看"));
    s.click("打开：12 月开销");
    until(&mut s, |_| !OPENED.lock().unwrap().is_empty());
    let want = folder.join("12 月开销 (2).xlsx");
    assert_eq!(*OPENED.lock().unwrap(), std::slice::from_ref(&want));
    assert_eq!(std::fs::read_to_string(folder.join("12 月开销.xlsx")).unwrap(), "我自己的");
    s.rest();
    s.shot("made-card-downloaded.png");
    s.click("在文件夹里看");
    assert_eq!(*SHOWN.lock().unwrap(), std::slice::from_ref(&want));
    // 再打开就用下载过的
    s.click("打开：12 月开销");
    s.run(0.2);
    assert_eq!(OPENED.lock().unwrap().len(), 2);
    assert_eq!(f.got.lock().unwrap().iter().filter(|r| r.path == "/v1/files/f-m2").count(), 1);
    // 自己删掉了的，不去打开一个没有的文件夹
    std::fs::remove_file(&want).unwrap();
    s.click("在文件夹里看");
    assert_eq!(SHOWN.lock().unwrap().len(), 1);
    // 等提示收起来，它挡着上面
    s.run(8.0);

    s.open(Page::Memory);
    s.click("做好的东西");
    until(&mut s, |s| s.has("打开：东京行程和记账"));
    s.rest();
    // 小工具：在浏览器里打开，先看看还在不在
    s.click("打开：东京行程和记账");
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.path == "/a/m1/key"));
    let url = format!("{}/a/m1/key", f.url);
    until(&mut s, |s| s.h.commands.iter().any(|c| format!("{c:?}").contains(&url)));
    s.click("复制链接：东京行程和记账");
    assert_eq!(s.h.ui.clipboard_text().as_deref(), Some(url.as_str()));
    // 没有了
    f.reply("/v1/files/f-m4", 404, json!({ "error": { "code": "not_found", "message": "没有这个文件" } }), 0);
    s.click("打开：简历");
    until(&mut s, |s| s.app.store.deleted.contains("m4"));
    s.rest();
    assert!(!s.has("打开：简历"));

    s.click("删掉：东京行程和记账");
    s.rest();
    s.shot("made-delete.png");
    assert!(!f.got.lock().unwrap().iter().any(|r| r.method == "DELETE"), "先问一句");
    s.click("删除");
    f.wait("DELETE", "/v1/made/m1");
    f.push(json!({ "type": "madeRemoved", "id": "m1" }));
    until(&mut s, |s| !s.has("打开：东京行程和记账"));
    f.push(json!({ "type": "made", "made": made("m9", "sheet", "新的", "新的.csv", 10, 0.0) }));
    until(&mut s, |s| s.has("打开：新的"));
    let first = row(&s, "打开：");
    assert_eq!(first, "打开：新的", "新的在最前面");
    _ = std::fs::remove_dir_all(folder);
}
