//! 目标：要分好几步的事。对话里的计划卡片、「目标」页和改计划的抽屉都在这里。
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};

use serde_json::{Value, json};
use synex_ui::prelude::*;

use super::cards::SHUT;
use super::connect::drawer;
use super::library::when;
use super::pages::Doomed;
use super::settings::field_label;
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, check, column, empty, fold, group, label, round_button, row, row_button, section, spin, spring};
use super::{App, Page};
use crate::core::lang::{en, plural, tr};
use crate::core::*;
use crate::tf;

/// 最多多少步，和服务器一样
const MOST: usize = 30;
/// 做完这么多步以后，前面的收成一行
const MANY: usize = 3;

#[derive(Default)]
pub struct Goals {
    new: String,
    /// 你点开或收起过的
    open: HashMap<String, bool>,
    /// 做完的那几步也展开着的
    all: HashSet<String>,
    /// 办完了的那一组展开着
    past: bool,
    editing: bool,
    edit: Edit,
}

/// 正在改的计划
#[derive(Default)]
struct Edit {
    id: String,
    draft: bool,
    title: String,
    aim: String,
    steps: Vec<Line>,
    next: u32,
    /// 打开时就有的那几步。改的时候它自己又加了的，保存时要留着
    known: HashSet<String>,
    focus: Option<u32>,
}

struct Line {
    key: u32,
    /// 新加的没有
    id: Option<String>,
    title: String,
    over: bool,
}

impl Edit {
    fn of(g: &Goal) -> Edit {
        let steps = g.steps.iter().enumerate().map(|(i, s)| Line { key: i as u32, id: Some(s.id.clone()), title: s.title.clone(), over: s.over() }).collect::<Vec<_>>();
        Edit { id: g.id.clone(), draft: g.state == GoalState::Draft, title: g.title.clone(), aim: g.aim.clone().unwrap_or_default(), next: steps.len() as u32, known: g.steps.iter().map(|s| s.id.clone()).collect(), steps, focus: None }
    }
    /// 在第几步后面加一步，光标放进去
    fn add(&mut self, after: usize) {
        let key = self.next;
        self.next += 1;
        self.steps.insert(after.min(self.steps.len()), Line { key, id: None, title: String::new(), over: false });
        self.focus = Some(key);
    }
    fn ok(&self) -> bool {
        !self.title.trim().is_empty() && self.steps.iter().any(|s| !s.title.trim().is_empty())
    }
    fn body(&self, now: Option<&Goal>) -> Value {
        let mine = self.steps.iter().filter(|s| !s.title.trim().is_empty()).map(|s| match &s.id {
            Some(id) => json!({ "id": id, "title": s.title.trim() }),
            None => json!({ "title": s.title.trim() }),
        });
        let its = now.into_iter().flat_map(|g| &g.steps).filter(|s| !self.known.contains(&s.id)).map(|s| json!({ "id": s.id, "title": s.title }));
        json!({ "title": self.title.trim(), "aim": self.aim.trim(), "steps": mine.chain(its).collect::<Vec<_>>() })
    }
}

fn steps(n: usize) -> &'static str {
    plural(n, "step", "steps")
}

/// 名字下面那一行：做到哪了
fn progress(g: &Goal, state: GoalState) -> String {
    let count = tf!("{}/{} 步", "{}/{} steps", g.done(), g.steps.len());
    match state {
        GoalState::Draft => if en() { format!("Plan with {} {}", g.steps.len(), steps(g.steps.len())) } else { format!("计划，共 {} 步", g.steps.len()) },
        GoalState::Active if g.needs_you().is_some() => tf!("{count} · 等你", "{count} · your turn"),
        GoalState::Active if g.steps.iter().any(|s| s.state == GoalStepState::Waiting) && !g.steps.iter().any(|s| s.state == GoalStepState::Doing) => tf!("{count} · 在等", "{count} · waiting"),
        GoalState::Active => tf!("{count} · 在办", "{count} · in progress"),
        GoalState::Paused => tf!("{count} · 先停着", "{count} · paused"),
        GoalState::Done => tf!("{count} · 办完了", "{count} · done"),
    }
}
/// 收起来时说一句现在的情况
fn gist(g: &Goal, state: GoalState) -> String {
    let find = |x| g.steps.iter().find(|s| s.state == x);
    let of = |what: &str, s: &GoalStep| tf!("{what}：{}", "{what}: {}", s.title);
    match state {
        GoalState::Draft => if en() { format!("{} {}, ready when you are", g.steps.len(), steps(g.steps.len())) } else { format!("共 {} 步，等你点开始", g.steps.len()) },
        GoalState::Paused => g.why.as_ref().map_or(tr("先停着", "Paused").into(), |w| tf!("先停着：{w}", "Paused: {w}")),
        GoalState::Done => match g.steps.iter().filter(|s| s.state == GoalStepState::Failed).count() {
            0 => g.aim.clone().unwrap_or_else(|| tf!("{} 步都办完了", "All {} steps are done", g.steps.len())),
            n => if en() { format!("{n} {} failed", steps(n)) } else { format!("有 {n} 步没做成") },
        },
        GoalState::Active => match (g.needs_you(), find(GoalStepState::Doing), find(GoalStepState::Waiting), find(GoalStepState::Todo)) {
            (Some(s), ..) => of(tr("等你", "Your turn"), s),
            (_, Some(s), ..) => of(tr("正在", "Now"), s),
            (_, _, Some(s), _) => s.note.as_ref().map_or_else(|| of(tr("在等", "Waiting"), s), |n| tf!("在等：{n}", "Waiting: {n}")),
            (.., Some(s)) => of(tr("接下来", "Next"), s),
            _ => tr("快办完了", "Almost done").into(),
        },
    }
}

/// 旗子外面一圈：做到了几成
fn ring(ui: &mut Ui, id: Id, g: &Goal, state: GoalState) {
    let c = pal(ui);
    let share = if g.steps.is_empty() { 0.0 } else { g.done() as f32 / g.steps.len() as f32 };
    let k = ui.animate_from(id.with("ring"), share, share, spring(0.6, 0.0)).clamp(0.0, 1.0);
    let quiet = state == GoalState::Paused;
    ui.canvas(36.0, 36.0, Sense::NONE, move |p, r| {
        p.circle(r.center(), 18.0, c.bubble_control);
        if k > 0.0 && state != GoalState::Done {
            p.arc(r.center(), 17.0, 2.0, -PI * 0.5, TAU * k, if quiet { c.text_secondary } else { c.accent_text });
        }
        match state {
            GoalState::Done => check(p, r.centered_square(17.0), 1.0, 1.9, c.success),
            GoalState::Paused => p.icon(icons::PAUSE, r.centered_square(16.0), c.text_secondary),
            _ => p.icon(icons::FLAG, r.centered_square(17.0), c.text),
        }
    });
}

/// 「等你」的小牌子
fn yours(ui: &mut Ui) {
    let c = pal(ui);
    let badge = Node::new(ui.make_id("yours"), Style::row().height(20.0).padding((8.0, 0.0)).shrink(0.0)).paint(move |p, r| p.rect(r, 10.0, c.accent_fill));
    ui.add(badge, |ui| label(tr("等你", "Your turn"), theme::TINY, 600, c.user_text).show(ui));
}

/// 一步：前面的记号、要做什么、下面一句结果或在等什么。`moving`：它这会儿真的在做
fn step(ui: &mut Ui, id: Id, n: usize, s: &GoalStep, goal: GoalState, moving: bool) {
    let c = pal(ui);
    // 停着的时候什么都不等，不用抢眼
    let (draft, live) = (goal == GoalState::Draft, goal == GoalState::Active);
    let (state, you) = (s.state, s.needs_you() && live);
    let k = ui.animate_bool(id.with("done"), state == GoalStepState::Done, spring(0.42, 0.0)).clamp(0.0, 1.0);
    let busy = moving && state == GoalStepState::Doing;
    let say = match state {
        GoalStepState::Todo => tr("还没做", "Not started"),
        GoalStepState::Doing => tr("正在做", "In progress"),
        GoalStepState::Waiting if s.you => tr("等你", "Your turn"),
        GoalStepState::Waiting => tr("在等", "Waiting"),
        GoalStepState::Done => tr("做完了", "Done"),
        GoalStepState::Skipped => tr("不做了", "Dropped"),
        GoalStepState::Failed => tr("没做成", "Failed"),
    };
    let line = id.with("line");
    ui.describe(line, Semantics::new(Role::ListItem, s.title.as_str()).value([Some(say), s.note.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(tr("，", ", "))));
    if busy {
        ui.request_repaint_endless();
    }
    let time = ui.time();
    let mut style = Style::row().align(Align::Start).gap(10.0);
    if you {
        style = style.padding((8.0, 8.0)).margin(Edges::new(-8.0, 0.0, -8.0, 0.0));
    }
    let node = Node::new(line, style).paint(move |p, r| {
        if you {
            p.rect(r, 13.0, c.bubble_control);
        }
    });
    ui.add(node, |ui| {
        ui.canvas(18.0, 21.0, Sense::NONE, move |p, r| {
            let b = r.centered_square(18.0);
            match state {
                _ if draft => {
                    p.circle(b.center(), 9.0, c.bubble_control);
                    p.text_centered(&TextSpec::new(n.to_string(), theme::font(11.0, 600)), b, c.text);
                }
                GoalStepState::Doing if busy => spin(p, b.center(), 16.0, time, c.text),
                GoalStepState::Doing => {
                    let ink = if live { c.accent_text } else { c.text_secondary };
                    p.arc(b.center(), 7.0, 1.6, 0.0, TAU, ink);
                    p.circle(b.center(), 3.0, ink);
                }
                GoalStepState::Todo => p.arc(b.center(), 6.6, 1.4, 0.0, TAU, c.dashed),
                GoalStepState::Waiting => p.icon(if you { icons::USER } else { icons::CLOCK }, b.expand(-1.0), if you { c.accent_text } else { c.text_secondary }),
                GoalStepState::Done => check(p, b.expand(-1.0), k, 1.8, c.success),
                GoalStepState::Skipped => p.icon(icons::MINUS, b.expand(-1.5), c.text_secondary),
                GoalStepState::Failed => p.icon(icons::CLOSE, b.expand(-1.5), c.danger),
            }
        });
        column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
            let quiet = s.over() && !draft;
            let strong = live && state == GoalStepState::Doing || you;
            let mut l = label(s.title.as_str(), theme::TEXT, if strong { 600 } else { 400 }, if quiet { c.text_secondary } else { c.text });
            if state == GoalStepState::Skipped {
                let mut cut = Span::new(0..s.title.len());
                cut.strike = true;
                l = l.spans(vec![cut]);
            }
            l.show(ui);
            if let Some(t) = s.note.as_ref().filter(|t| !t.is_empty()) {
                label(t.as_str(), theme::SMALL, 400, if you { c.text } else { c.text_secondary }).show(ui);
            }
        });
        if you {
            yours(ui);
        }
    });
}

impl App {
    /// 你刚点过「先停着」「继续」的，先按点的显示
    fn goal_state(&mut self, ui: &mut Ui, g: &Goal) -> GoalState {
        let real = match g.state {
            GoalState::Draft => "draft",
            GoalState::Active => "active",
            GoalState::Paused => "paused",
            GoalState::Done => "done",
        };
        match self.hoped_text(ui, &format!("goal/{}", g.id), real).as_str() {
            "active" => GoalState::Active,
            "paused" => GoalState::Paused,
            _ => g.state,
        }
    }
    fn set_goal(&mut self, ui: &mut Ui, id: &str, state: &str) {
        self.hope_text(ui, &format!("goal/{id}"), state);
        self.store.update_goal(id, json!({ "state": state }));
    }

    pub fn edit_goal(&mut self, id: &str) {
        let Some(g) = self.store.goal(id) else { return };
        (self.goals.edit, self.goals.editing) = (Edit::of(g), true);
    }

    /// 全部的步骤。做完的多了就收成一行，点开能看
    fn goal_steps(&mut self, ui: &mut Ui, id: Id, g: &Goal, state: GoalState, wide: f32) {
        let c = pal(ui);
        let draft = state == GoalState::Draft;
        let moving = state == GoalState::Active && self.store.state.run.busy();
        let first = g.steps.iter().take_while(|s| s.over()).count();
        let hide = if !draft && first >= MANY { first } else { 0 };
        let gap = |i: usize| Edges::new(0.0, if i == 0 { 0.0 } else { 10.0 }, 0.0, 0.0);
        column().width(wide).show(ui, |ui| {
            if hide > 0 {
                let open = self.goals.all.contains(&g.id);
                let rid = id.with("all");
                let text = if hide == g.steps.len() { tf!("{hide} 步都做完了", "All {hide} steps are done") } else { tf!("做完了 {hide} 步", "{hide} steps done") };
                let turn = ui.animate_bool(rid.with("turn"), open, spring(0.34, 0.1));
                let name = tf!("{text}，{}", "{text}, {}", if open { tr("收起", "collapse") } else { tr("展开", "expand") });
                let style = Style::row().gap(10.0).padding((6.0, 3.0)).margin(Edges::new(-6.0, -3.0, -6.0, -3.0));
                let r = row_button(ui, rid, &name, style, 10.0, |ui| {
                    ui.canvas(18.0, 21.0, Sense::NONE, move |p, r| check(p, r.centered_square(16.0), 1.0, 1.8, c.success));
                    label(text.as_str(), theme::TEXT, 400, c.text_secondary).styled(|s| s.grow(1.0)).show(ui);
                    ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| p.icon_rotated(icons::CHEVRON_DOWN, r, c.text_secondary, PI * turn));
                });
                if r.clicked() {
                    if open { self.goals.all.remove(&g.id) } else { self.goals.all.insert(g.id.clone()) };
                    ui.request_repaint();
                }
                fold(ui, id.with("first"), open, false, SHUT, wide, |ui| {
                    for (i, s) in g.steps[..hide].iter().enumerate() {
                        Container::new(Style::column().padding(gap(i + 1))).show(ui, |ui| step(ui, id.with(&s.id), i + 1, s, state, moving));
                    }
                });
            }
            for (i, s) in g.steps.iter().enumerate().skip(hide) {
                Container::new(Style::column().padding(gap(i))).show(ui, |ui| step(ui, id.with(&s.id), i + 1, s, state, moving));
            }
        });
    }

    // ---------- 对话里的卡片 ----------

    pub(super) fn plan_card(&mut self, ui: &mut Ui, item: &str, x: &PlanCard, wide: f32) {
        let c = pal(ui);
        let Some(g) = self.store.goal(&x.goal_id).cloned() else {
            row().gap(9.0).show(ui, |ui| {
                ui.icon_colored(icons::FLAG, 16.0, c.text_secondary);
                label(tr("这个计划已经不在了", "This plan is gone"), theme::TEXT, 400, c.text_secondary).show(ui);
            });
            return;
        };
        let id = Id::new("plan").with(item);
        let state = self.goal_state(ui, &g);
        column().width(wide).show(ui, |ui| {
            row().gap(12.0).show(ui, |ui| {
                ring(ui, id, &g, state);
                column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    label(g.title.as_str(), theme::TEXT, 600, c.text).show(ui);
                    label(progress(&g, state), theme::SMALL, 400, c.text_secondary).show(ui);
                });
            });
            if let Some(a) = g.aim.as_ref().filter(|a| !a.is_empty() && state == GoalState::Draft) {
                ui.space(10.0);
                label(tf!("做到：{a}", "Done when: {a}"), theme::SMALL, 400, c.text_secondary).show(ui);
            }
            if let Some(w) = g.why.as_ref().filter(|w| !w.is_empty() && state == GoalState::Paused) {
                ui.space(10.0);
                label(w.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
            }
            ui.space(12.0);
            self.goal_steps(ui, id, &g, state, wide);
            let acting = self.store.acting.contains(item);
            fold(ui, id.with("ask"), state == GoalState::Draft, false, SHUT, wide, |ui| {
                row().gap(8.0).padding((0.0, 14.0, 0.0, 0.0)).show(ui, |ui| {
                    if Pill::new(tr("先不做", "Not now"), Kind::Grey).height(34.0).id(id.with("deny")).show(ui).clicked() {
                        self.store.act(item, CardAction::Deny);
                    }
                    if Pill::new(tr("改一改", "Edit"), Kind::Grey).height(34.0).id(id.with("edit")).name(tf!("改计划：{}", "Edit plan: {}", g.title)).show(ui).clicked() {
                        self.edit_goal(&g.id);
                    }
                    if Pill::new(tr("开始", "Start"), Kind::Brick).grow().height(34.0).busy(acting).id(id.with("main")).show(ui).clicked() {
                        self.store.act(item, CardAction::Approve { body: None, always: false });
                    }
                });
            });
            // 在办的时候不抢眼；停着的时候「继续」要一眼看到
            fold(ui, id.with("tools"), matches!(state, GoalState::Active | GoalState::Paused), false, SHUT, wide, |ui| {
                let paused = state == GoalState::Paused;
                let (kind, high) = if paused { (Kind::Grey, 32.0) } else { (Kind::Quiet, 28.0) };
                let place = if paused { Style::row().gap(8.0).padding((0.0, 12.0, 0.0, 0.0)) } else { Style::row().padding((0.0, 8.0, 0.0, 0.0)).margin(Edges::new(-10.0, 0.0, 0.0, -6.0)) };
                Container::new(place).show(ui, |ui| {
                    if Pill::new(if paused { tr("继续", "Resume") } else { tr("先停着", "Pause") }, kind).height(high).id(id.with("pause")).show(ui).clicked() {
                        self.set_goal(ui, &g.id, if paused { "active" } else { "paused" });
                    }
                    if Pill::new(tr("改一改", "Edit"), kind).height(high).id(id.with("change")).name(tf!("改计划：{}", "Edit plan: {}", g.title)).show(ui).clicked() {
                        self.edit_goal(&g.id);
                    }
                });
            });
        });
    }

    // ---------- 「目标」页 ----------

    pub(super) fn goals_page(&mut self, ui: &mut Ui) {
        self.page(ui, Page::Goals.name(), None, |app, ui| {
            let c = pal(ui);
            row().gap(8.0).show(ui, |ui| {
                let r = TextField::new().placeholder(tr("想办成什么？它先列计划给你看", "What do you want to get done?")).max_length(200).id(Id::new("new-goal")).styled(|s| s.grow(1.0)).show(ui, &mut app.goals.new);
                let ok = !app.goals.new.trim().is_empty();
                let go = Pill::new(tr("列个计划", "Make a plan"), Kind::Brick).height(36.0).enabled(ok).show(ui).clicked();
                if ok && (go || r.submitted) {
                    let text = tf!("帮我列个计划，办成这件事：{}", "Make me a plan to get this done: {}", std::mem::take(&mut app.goals.new).trim());
                    app.store.send(&text, vec![], false);
                    app.open(Page::Chat);
                    app.chat.go_down();
                }
            });
            let mut list: Vec<(Goal, GoalState)> = app.store.state.goals.clone().into_iter().map(|g| (app.goal_state(ui, &g), g)).map(|(s, g)| (g, s)).collect();
            if list.is_empty() {
                empty(ui, icons::FLAG, tr("还没有目标", "No goals yet"), tr("旅行、搬家、办签证，写在上面就行。它先列计划，你点了开始就一步步往前做，过几天也会回来接着办。付款、发送和删除照旧先问你。", "A trip, a move, a visa: write it above. It drafts a plan, works through it once you press Start, and picks it up again days later. It still asks before paying, sending or deleting."), None);
                return;
            }
            list.sort_by(|a, b| b.0.updated.total_cmp(&a.0.updated));
            let alone = list.iter().filter(|(_, s)| *s != GoalState::Done).count() == 1;
            for (name, state) in [(tr("在办", "In progress"), GoalState::Active), (tr("等你开始", "Ready to start"), GoalState::Draft), (tr("先停着", "Paused"), GoalState::Paused)] {
                let here: Vec<&Goal> = list.iter().filter(|(_, s)| *s == state).map(|(g, _)| g).collect();
                if here.is_empty() {
                    continue;
                }
                section(ui, name);
                group(ui, |ui| {
                    for g in here {
                        app.goal_row(ui, g, state, alone);
                    }
                });
            }
            let past: Vec<&Goal> = list.iter().filter(|(_, s)| *s == GoalState::Done).map(|(g, _)| g).collect();
            if past.is_empty() {
                return;
            }
            ui.space(6.0);
            group(ui, |ui| {
                let open = app.goals.past;
                let id = Id::new("goals-past");
                let turn = ui.animate_bool(id.with("turn"), open, spring(0.34, 0.1));
                let text = tf!("办完了 {} 件", "{} done", past.len());
                let r = row_button(ui, id, &tf!("{text}，{}", "{text}, {}", if open { tr("收起", "collapse") } else { tr("展开", "expand") }), Style::row().gap(12.0).padding((14.0, 11.0)), 14.0, |ui| {
                    label(text.as_str(), theme::TEXT, 400, c.text_secondary).styled(|s| s.grow(1.0)).show(ui);
                    ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| p.icon_rotated(icons::CHEVRON_DOWN, r, c.text_secondary, PI * turn));
                });
                if r.clicked() {
                    app.goals.past = !open;
                    ui.request_repaint();
                }
                let wide = ui.rect_of(id).map_or(300.0, |r| r.w);
                fold(ui, id.with("list"), open, false, SHUT, wide, |ui| {
                    for g in past {
                        app.goal_row(ui, g, GoalState::Done, false);
                    }
                });
            });
        });
    }

    fn goal_row(&mut self, ui: &mut Ui, g: &Goal, state: GoalState, alone: bool) {
        let c = pal(ui);
        let id = Id::new("goal").with(&g.id);
        // 只有一件、还没开始、或者在等你的，不用点就看得到
        let open = self.goals.open.get(&g.id).copied().unwrap_or(alone || state == GoalState::Draft || g.needs_you().is_some());
        let turn = ui.animate_bool(id.with("turn"), open, spring(0.34, 0.1));
        let (line, now) = (gist(g, state), self.now());
        let r = row_button(ui, id, &tf!("{}，{line}，{}", "{}, {line}, {}", g.title, if open { tr("收起", "collapse") } else { tr("展开", "expand") }), Style::row().gap(12.0).padding((10.0, 9.0)), 14.0, |ui| {
            ring(ui, id, g, state);
            column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                label(g.title.as_str(), theme::TEXT, 500, c.text).show(ui);
                label(line.as_str(), theme::SMALL, 400, c.text_secondary).ellipsis().show(ui);
            });
            let side = if state == GoalState::Done { when(g.updated, now) } else { format!("{}/{}", g.done(), g.steps.len()) };
            label(side, theme::SMALL, 400, c.text_secondary).styled(|s| s.shrink(0.0)).show(ui);
            ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| p.icon_rotated(icons::CHEVRON_DOWN, r, c.text_secondary, PI * turn));
        });
        if r.clicked() {
            self.goals.open.insert(g.id.clone(), !open);
            ui.request_repaint();
        }
        let wide = ui.rect_of(id).map_or(300.0, |r| r.w);
        // 宽的时候和名字对齐，窄的时候不浪费地方
        let left = if wide > 480.0 { 58.0 } else { 16.0 };
        let inner = (wide - left - 16.0).max(120.0);
        fold(ui, id.with("more"), open, false, SHUT, wide, |ui| {
            Container::new(Style::column().padding(Edges::new(left, 4.0, 16.0, 14.0))).show(ui, |ui| {
                if let Some(a) = g.aim.as_ref().filter(|a| !a.is_empty()) {
                    label(tf!("做到：{a}", "Done when: {a}"), theme::SMALL, 400, c.text_secondary).show(ui);
                    ui.space(10.0);
                }
                self.goal_steps(ui, id.with("steps"), g, state, inner);
                ui.space(14.0);
                row().gap(8.0).wrap().show(ui, |ui| {
                    let main = match state {
                        GoalState::Draft => Some((tr("开始", "Start"), Kind::Brick, "active")),
                        GoalState::Paused => Some((tr("继续", "Resume"), Kind::Brick, "active")),
                        GoalState::Active => Some((tr("先停着", "Pause"), Kind::Grey, "paused")),
                        GoalState::Done => None,
                    };
                    if let Some((text, kind, to)) = main
                        && Pill::new(text, kind).id(id.with("main")).name(tf!("{text}：{}", "{text}: {}", g.title)).show(ui).clicked()
                    {
                        self.set_goal(ui, &g.id, to);
                    }
                    // 办完了的也能改：再加一步，它就接着办
                    if Pill::new(tr("改一改", "Edit"), Kind::Grey).id(id.with("edit")).name(tf!("改计划：{}", "Edit plan: {}", g.title)).show(ui).clicked() {
                        self.edit_goal(&g.id);
                    }
                    // 清空过对话的，那张卡片已经没有了
                    if let Some(i) = g.item_id.as_ref().filter(|i| self.store.state.items.iter().any(|x| x.id == **i))
                        && Pill::new(tr("在对话里看", "See in chat"), Kind::Grey).id(id.with("chat")).name(tf!("在对话里看：{}", "See in chat: {}", g.title)).show(ui).clicked()
                    {
                        self.show_item(i);
                    }
                    if Pill::new(tr("删掉", "Delete"), Kind::Quiet).id(id.with("delete")).name(tf!("删掉目标：{}", "Delete goal: {}", g.title)).show(ui).clicked() {
                        self.doom(Doomed::Goal(g.id.clone(), g.title.clone()));
                    }
                });
            });
        });
    }

    // ---------- 改计划 ----------

    pub(super) fn goal_sheet(&mut self, ui: &mut Ui) {
        // 改着的时候它被删掉了，就没有东西可以存
        let real = self.store.goal(&self.goals.edit.id).cloned();
        let mut open = self.goals.editing && real.is_some();
        // 从手机上点了开始的，这里就不用再开始
        let draft = self.goals.edit.draft && real.as_ref().is_some_and(|g| g.state == GoalState::Draft);
        let mut save = None;
        drawer(ui, Id::new("goal-sheet"), &mut open, tr("改计划", "Edit plan"), 520.0, |ui| {
            let c = pal(ui);
            let e = &mut self.goals.edit;
            column().gap(12.0).show(ui, |ui| {
                TextField::new().label(tr("要办成什么", "What to get done")).placeholder(tr("例如 五月去东京", "Like Tokyo in May")).max_length(60).id(Id::new("goal-title")).styled(|s| s.width(Len::FULL)).show(ui, &mut e.title);
                TextField::new().label(tr("做成什么样算完成", "What counts as done")).placeholder(tr("可以不写", "Optional")).max_length(200).id(Id::new("goal-aim")).styled(|s| s.width(Len::FULL)).show(ui, &mut e.aim);
                field_label(ui, tr("一步步怎么做", "Step by step"));
            });
            ui.space(6.0);
            let (mut add, mut gone, mut swap) = (None, None, None);
            column().width(Len::FULL).gap(6.0).show(ui, |ui| {
                let n = e.steps.len();
                for (i, s) in e.steps.iter_mut().enumerate() {
                    let id = Id::new("goal-step").with(s.key);
                    let over = s.over;
                    ui.add(Node::new(id, Style::row().gap(2.0).width(Len::FULL)), |ui| {
                        ui.canvas(26.0, 24.0, Sense::NONE, move |p, r| {
                            let b = rect(r.x, r.y + 2.0, 20.0, 20.0);
                            if over {
                                return check(p, b.expand(-2.0), 1.0, 1.8, c.success);
                            }
                            p.circle(b.center(), 10.0, c.bubble_control);
                            p.text_centered(&TextSpec::new((i + 1).to_string(), theme::font(11.5, 600)), b, c.text);
                        });
                        let r = TextField::new().placeholder(tr("这一步做什么", "What happens in this step")).max_length(120).id(id.with("text")).styled(|s| s.grow(1.0)).show(ui, &mut s.title);
                        // 回车接着写下一步
                        if r.submitted && !s.title.trim().is_empty() && n < MOST {
                            add = Some(i + 1);
                        }
                        let what = tf!("第 {} 步", "Step {}", i + 1);
                        ui.space(4.0);
                        ui.disabled(i == 0, |ui| {
                            if round_button(ui, id.with("up"), icons::ARROW_UP, &tf!("{what}往上", "{what}, move up"), 30.0, 15.0, c.text_secondary).clicked() {
                                swap = Some((i, i - 1));
                            }
                        });
                        ui.disabled(i + 1 == n, |ui| {
                            if round_button(ui, id.with("down"), icons::ARROW_DOWN, &tf!("{what}往下", "{what}, move down"), 30.0, 15.0, c.text_secondary).clicked() {
                                swap = Some((i, i + 1));
                            }
                        });
                        if round_button(ui, id.with("delete"), icons::TRASH, &tf!("删掉{what}", "{what}, delete"), 30.0, 15.0, c.text_secondary).clicked() {
                            gone = Some(i);
                        }
                    });
                }
            });
            row().margin(Edges::new(0.0, 8.0, 0.0, 0.0)).show(ui, |ui| {
                if Pill::new(tr("加一步", "Add a step"), Kind::Grey).icon(icons::PLUS).enabled(e.steps.len() < MOST).id(Id::new("goal-add")).show(ui).clicked() {
                    add = Some(e.steps.len());
                }
            });
            if let Some((a, b)) = swap {
                e.steps.swap(a, b);
            }
            if let Some(i) = gone {
                e.steps.remove(i);
            }
            if let Some(i) = add {
                e.add(i);
            }
            if swap.is_some() || gone.is_some() || add.is_some() {
                ui.request_repaint();
            }
            // 新的一行画出来以后光标才放得进去
            if let Some(f) = e.focus.map(|k| Id::new("goal-step").with(k).with("text")) {
                if ui.rect_of(f).is_some() {
                    e.focus = None;
                    ui.focus(f);
                    ui.scroll_into_view(f);
                } else {
                    ui.request_repaint();
                }
            }
            let ok = e.ok();
            ui.dialog_footer(|ui| {
                if Pill::new(tr("存好", "Save"), if draft { Kind::Grey } else { Kind::Brick }).enabled(ok).grow().height(38.0).id(Id::new("goal-save")).show(ui).clicked() {
                    save = Some(false);
                }
                if draft && Pill::new(tr("存好并开始", "Save and start"), Kind::Brick).enabled(ok).grow().height(38.0).id(Id::new("goal-go")).show(ui).clicked() {
                    save = Some(true);
                }
            });
        });
        if let Some(go) = save {
            let mut b = self.goals.edit.body(real.as_ref());
            if go {
                b["state"] = json!("active");
            }
            self.store.update_goal(&self.goals.edit.id, b);
            open = false;
        }
        self.goals.editing = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(steps: &[(&str, &str)]) -> Goal {
        let steps: Vec<Value> = steps.iter().map(|(id, state)| json!({ "id": id, "title": format!("做 {id}"), "state": state })).collect();
        serde_json::from_value(json!({ "id": "g", "title": "搬家", "state": "active", "at": 1, "updated": 1, "steps": steps })).unwrap()
    }

    #[test]
    fn steps_it_added_while_you_were_editing_are_kept() {
        let mut e = Edit::of(&goal(&[("a", "done"), ("b", "todo")]));
        e.steps.remove(1);
        e.add(1);
        e.steps[1].title = " 退押金 ".into();
        e.add(2);
        let b = e.body(Some(&goal(&[("a", "done"), ("b", "todo"), ("c", "todo")])));
        assert_eq!(b, json!({ "title": "搬家", "aim": "", "steps": [{ "id": "a", "title": "做 a" }, { "title": "退押金" }, { "id": "c", "title": "做 c" }] }));
    }

    #[test]
    fn one_line_says_where_it_is() {
        let mut g = goal(&[("a", "done"), ("b", "waiting"), ("c", "todo")]);
        assert_eq!((progress(&g, g.state).as_str(), gist(&g, g.state).as_str()), ("1/3 步 · 在等", "在等：做 b"));
        g.steps[1].note = Some("房东回信".into());
        assert_eq!(gist(&g, g.state), "在等：房东回信");
        g.steps[1].you = true;
        assert_eq!((progress(&g, g.state).as_str(), gist(&g, g.state).as_str()), ("1/3 步 · 等你", "等你：做 b"));
        g.why = Some("你按了停止".into());
        assert_eq!(gist(&g, GoalState::Paused), "先停着：你按了停止");
        g.steps[2].state = GoalStepState::Failed;
        assert_eq!(gist(&g, GoalState::Done), "有 1 步没做成");
    }
}
