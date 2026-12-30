//! 目标：对话里的计划卡片、「目标」页、改计划。
mod common;
#[path = "common/server.rs"]
mod server;
use opensync::core::*;
use opensync::ui::Page;
use common::*;
use serde_json::{Value, json};
use server::*;
use synex_ui::prelude::{Id, Key, Modifiers, Rect};

const NOW: f64 = 1798278780000.0;
const LOOKS: [(&str, (f32, f32), bool); 4] = [("wide-dark", WIDE, true), ("wide-light", WIDE, false), ("narrow-dark", NARROW, true), ("narrow-light", NARROW, false)];

fn goal(v: Value) -> Goal {
    serde_json::from_value(v).unwrap()
}
/// 每种样子的计划各一个
fn every_state() -> Vec<Goal> {
    let sample = Store::preview().state.goals;
    let mut stopped = sample[0].clone();
    (stopped.id, stopped.state, stopped.why) = ("stopped".into(), GoalState::Paused, Some("你按了停止".into()));
    let long = goal(json!({ "id": "long", "title": "搬到通罗的新公寓，把旧房子退掉，押金拿回来", "aim": "月底前住进去", "state": "active", "at": 1, "updated": 5, "steps": [
        { "id": "a", "title": "看房", "state": "done", "note": "定了 1204 房" }, { "id": "b", "title": "签合同", "state": "done" }, { "id": "c", "title": "找搬家公司", "state": "done", "note": "周六上午 9 点" },
        { "id": "d", "title": "买新沙发", "state": "skipped", "note": "你说先不买" }, { "id": "e", "title": "打包", "state": "doing" },
        { "id": "f", "title": "问网络公司能不能移机", "state": "failed", "note": "电话一直占线，明天再打" }, { "id": "g", "title": "退押金", "state": "todo" }] }));
    let mut over = sample[3].clone();
    over.steps.push(over.steps[0].clone());
    over.steps[2].id = "s3".into();
    vec![sample[0].clone(), sample[1].clone(), stopped, long, over]
}
fn plan(id: &str) -> Card {
    Card::Plan(PlanCard { goal_id: id.into() })
}
/// 只有这些卡片的对话
fn only(size: (f32, f32), dark: bool, goals: Vec<Goal>) -> Stage {
    let mut s = Stage::new(size, dark);
    s.app.store.state.items = goals.iter().map(|g| item(&format!("card-{}", g.id), NOW, ItemKind::Card, "", Some(plan(&g.id)))).collect();
    s.app.store.state.goals = goals;
    s.run(1.0);
    s.rest();
    s
}
fn label(s: &Stage, start: &str) -> String {
    s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("没有「{start}」"))
}
fn rect(s: &Stage, start: &str) -> Rect {
    s.h.find(&label(s, start))
}
#[track_caller]
fn sent(s: &mut Stage, f: &Fake, method: &str, path: &str, want: impl Fn(&Value) -> bool) {
    until(s, |_| f.got.lock().unwrap().iter().any(|r| r.method == method && r.path == path && want(&r.body)));
}

#[test]
fn the_card_in_every_state() {
    for (name, size, dark) in [("wide-dark", (900.0, 1900.0), true), ("wide-light", (900.0, 1900.0), false), ("narrow-light", (420.0, 1900.0), false), ("narrow-dark", (420.0, 1900.0), true)] {
        let mut goals = every_state();
        goals.push(goal(json!({ "id": "gone", "title": "x", "state": "draft", "at": 1, "updated": 1, "steps": [] })));
        let mut s = only(size, dark, goals);
        s.app.store.state.goals.pop();
        s.rest();
        s.shot(&format!("goal-cards-{name}.png"));
        assert!(s.has("这个计划已经不在了"));
        // 做完的多了收成一行，点开看得到
        assert!(!s.has("签合同"));
        s.click("做完了 4 步，展开");
        s.rest();
        assert!(s.has("签合同") && s.has("买新沙发"));
        s.shot(&format!("goal-cards-open-{name}.png"));
    }
}

#[test]
fn the_page_and_the_drawer() {
    for (name, size, dark) in LOOKS {
        let mut s = Stage::new(size, dark);
        s.open(Page::Goals);
        s.shot(&format!("goals-{name}.png"));
        s.scroll_all();
        s.click("办完了 1 件，展开");
        s.rest();
        s.scroll_all();
        s.shot(&format!("goals-end-{name}.png"));
        let l = label(&s, "给妈妈订生日花，");
        s.click(&l);
        s.scroll_all();
        s.shot(&format!("goals-past-{name}.png"));
        assert!(s.has("改计划：给妈妈订生日花") && !s.has("先停着：给妈妈订生日花"));
        s.app.edit_goal("g1");
        s.rest();
        s.shot(&format!("goals-edit-{name}.png"));
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
        s.app.edit_goal("g2");
        s.rest();
        s.shot(&format!("goals-edit-draft-{name}.png"));
        s.key(Modifiers::NONE, Key::Escape);
        s.rest();
        s.app.store.state.goals.clear();
        s.rest();
        s.shot(&format!("goals-empty-{name}.png"));
        assert!(s.has("还没有目标"));
    }
    // 最小的窗口里，存的按钮也够得着
    let mut s = Stage::new((380.0, 560.0), true);
    s.click("菜单");
    s.rest();
    s.shot("goals-smallest-menu.png");
    assert!(s.h.find("设置").bottom() <= 560.0);
    s.key(Modifiers::NONE, Key::Escape);
    s.app.edit_goal("g1");
    s.rest();
    s.shot("goals-smallest-edit.png");
    let save = s.h.ui.rect_of(Id::new("goal-save")).unwrap();
    assert!(save.bottom() <= 560.0);
    s.scroll_all();
    assert!(s.h.find("加一步").bottom() <= save.y);
    // 加了很多步，新的那一行总是看得到
    for i in 0..5 {
        s.click("加一步");
        s.type_text(&format!("新的 {i}"));
        s.rest();
        let r = s.h.ui.rect_of(s.h.ui.focused().unwrap()).unwrap();
        assert!(r.y > 60.0 && r.bottom() <= save.y, "{i} {r:?} {save:?}");
        s.scroll_all();
    }
    s.shot("goals-smallest-edit-long.png");
}

#[test]
fn the_page_puts_what_moves_first() {
    let mut s = Stage::new((1200.0, 1600.0), true);
    let mut older = s.app.store.state.goals[0].clone();
    (older.id, older.title, older.updated) = ("g0".into(), "学做菜".into(), 1.0);
    s.app.store.state.goals.insert(0, older);
    s.open(Page::Goals);
    let y: Vec<f32> = ["1 月去东京 5 天，", "学做菜，", "把旧相机卖掉，", "换一家牙科诊所，", "办完了 1 件"].iter().map(|t| rect(&s, t).y).collect();
    assert!(y.windows(2).all(|w| w[0] < w[1]), "{y:?}");
    assert!(!s.h.semantics().iter().any(|x| x.label.starts_with("给妈妈订生日花")), "办完的先收着");
    // 等你的、等你开始的不用点就看得到步骤，停着的收着
    assert!(s.has("选酒店") && s.has("写好商品说明") && !s.has("打电话问洗牙多少钱"));
    let l = label(&s, "换一家牙科诊所，");
    assert_eq!(l, "换一家牙科诊所，先停着：你按了停止，展开");
    s.click(&l);
    s.rest();
    assert!(s.has("打电话问洗牙多少钱"));
    s.click("在对话里看：把旧相机卖掉");
    s.run(3.2);
    assert_eq!(s.app.page, Page::Chat);
    assert!(s.has("改计划：把旧相机卖掉"));
}

#[test]
fn start_or_not_from_the_chat() {
    let (mut s, f) = connected(WIDE);
    s.to("w10");
    s.click("开始");
    let b = f.wait("POST", "/v1/items/w10/action");
    assert_eq!(b["type"], "approve");
    let mut g = sample()["goals"][1].clone();
    g["state"] = json!("active");
    f.push(json!({ "type": "goal", "goal": g }));
    until(&mut s, |s| s.app.store.goal("g2").unwrap().state == GoalState::Active);
    s.rest();
    assert!(!s.has("先不做") && s.has("先停着"));

    let (mut s, f) = connected(WIDE);
    s.to("w10");
    s.click("先不做");
    assert_eq!(f.wait("POST", "/v1/items/w10/action")["type"], "deny");
    f.push(json!({ "type": "goalRemoved", "id": "g2" }));
    until(&mut s, |s| s.app.store.goal("g2").is_none());
    s.rest();
    assert!(s.has("这个计划已经不在了"));
}

#[test]
fn stop_and_go_on() {
    let (mut s, f) = connected((1200.0, 1600.0));
    s.open(Page::Goals);
    s.click("先停着：1 月去东京 5 天");
    // 不等回话就先变
    s.rest();
    assert!(s.has("继续：1 月去东京 5 天"));
    sent(&mut s, &f, "PATCH", "/v1/goals/g1", |b| *b == json!({ "state": "paused" }));
    s.click("开始：把旧相机卖掉");
    sent(&mut s, &f, "PATCH", "/v1/goals/g2", |b| *b == json!({ "state": "active" }));
    let l = label(&s, "换一家牙科诊所，");
    s.click(&l);
    s.rest();
    s.click("继续：换一家牙科诊所");
    sent(&mut s, &f, "PATCH", "/v1/goals/g3", |b| *b == json!({ "state": "active" }));
    s.rest();
    s.click("删掉目标：换一家牙科诊所");
    s.rest();
    s.shot("goals-delete.png");
    assert!(!f.got.lock().unwrap().iter().any(|r| r.method == "DELETE"), "先问一句");
    s.click("删除");
    f.wait("DELETE", "/v1/goals/g3");
}

#[test]
fn change_the_plan_and_save_it_once() {
    let (mut s, f) = connected(WIDE);
    s.to("w10");
    s.click("改计划：把旧相机卖掉");
    s.rest();
    s.focus(Id::new("goal-title"));
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.type_text("卖掉旧相机");
    s.focus(Id::new("goal-aim"));
    s.type_text("至少 8,000 泰铢");
    s.click("第 3 步往上");
    s.click("删掉第 1 步");
    // 回车接着写下一步，光标已经在里面
    s.focus(Id::new("goal-step").with(1u32).with("text"));
    s.key(Modifiers::NONE, Key::Enter);
    s.run(0.2);
    s.type_text("寄出去");
    s.click("加一步");
    s.run(0.2);
    s.shot("goals-edited.png");
    s.click("存好");
    let b = f.wait("PATCH", "/v1/goals/g2");
    assert_eq!(b, json!({ "title": "卖掉旧相机", "aim": "至少 8,000 泰铢", "steps": [{ "id": "s3", "title": "发到二手网站，有人问就告诉你" }, { "id": "s2", "title": "写好商品说明" }, { "title": "寄出去" }] }));
    s.rest();
    assert!(!s.has("存好"));
    assert_eq!(f.got.lock().unwrap().iter().filter(|r| r.method == "PATCH").count(), 1);

    s.click("改计划：把旧相机卖掉");
    s.rest();
    s.click("存好并开始");
    sent(&mut s, &f, "PATCH", "/v1/goals/g2", |b| b["state"] == "active" && b["steps"].as_array().unwrap().len() == 3);

    // 改着的时候它没了，抽屉自己收起来
    s.rest();
    s.app.edit_goal("g1");
    s.rest();
    assert!(s.has("存好"));
    f.push(json!({ "type": "goalRemoved", "id": "g1" }));
    until(&mut s, |s| s.app.store.goal("g1").is_none());
    s.rest();
    assert!(!s.has("存好"));
}

#[test]
fn a_new_goal_starts_in_the_chat() {
    let (mut s, f) = connected(NARROW);
    s.open(Page::Goals);
    s.focus(Id::new("new-goal"));
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.app.page, Page::Goals, "没写就不发");
    s.type_text("三月前考过日语 N3");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(f.wait("POST", "/v1/messages")["text"], "帮我列个计划，办成这件事：三月前考过日语 N3");
    s.rest();
    assert_eq!(s.app.page, Page::Chat);
    assert!(s.has("帮我列个计划，办成这件事：三月前考过日语 N3"));
}

#[test]
fn a_goal_that_waits_costs_nothing() {
    // 有一步写着「正在做」，但它这会儿没在跑：不能一直重画
    for page in [Page::Chat, Page::Goals] {
        let mut s = only(WIDE, true, every_state());
        s.open(page);
        s.idle(30.0);
        assert_eq!(s.idle(60.0), 0, "{page:?}");
    }
}
