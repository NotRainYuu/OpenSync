//! 连接器、即将发生、活动、记忆。
use serde_json::json;
use synex_ui::prelude::*;

use super::connect::{drawer, point, with_name};
use super::settings::field_label;
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, empty, group, hairline, label, round_button, row, row_button, section};
use super::{App, Page, icons as service};
use crate::core::lang::{en, tr};
use crate::core::store::Task;
use crate::core::system::{clock, day_label, from_local, local};
use crate::core::*;
use crate::core::Repeat;
use crate::tf;

#[derive(Default)]
pub struct Services {
    search: String,
    pub detail: String,
    pub detail_open: bool,
    pub adding: bool,
    /// 名字、网址、口令
    form: (String, String, String),
    /// 问要不要断开或者删掉的是哪一个
    leaving: bool,
    leaving_id: String,
}

/// 正在新建或者改的提醒
#[derive(Default)]
pub struct Editor {
    pub open: bool,
    id: Option<String>,
    text: String,
    date: Option<Date>,
    time: TimeOfDay,
    repeat: usize,
    /// 盯着条件的没有固定时间
    timed: bool,
    tried: bool,
}

#[derive(Default)]
pub struct Notes {
    new: String,
    edit: Option<(String, String)>,
    editing: bool,
}

/// 要你再确认一次的删除
#[derive(Default)]
pub struct Ask {
    pub open: bool,
    what: Option<Doomed>,
}

#[derive(Clone)]
pub enum Doomed {
    Reminder(String, String),
    Memory(String, String),
    Entry(String, String),
    Goal(String, String),
    Made(String, String),
    Device(String, String),
}

const REPEATS: [(&str, &str, Option<Repeat>); 5] = [
    ("不重复", "Once", None),
    ("每天", "Every day", Some(Repeat::Daily)),
    ("工作日", "Weekdays", Some(Repeat::Weekdays)),
    ("每周", "Every week", Some(Repeat::Weekly)),
    ("每月", "Every month", Some(Repeat::Monthly)),
];
const WEEK: [(&str, &str); 7] = [("周日", "Sunday"), ("周一", "Monday"), ("周二", "Tuesday"), ("周三", "Wednesday"), ("周四", "Thursday"), ("周五", "Friday"), ("周六", "Saturday")];

/// 英文的第几天：1st、22nd
fn nth(n: u32) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

/// 什么时候：「明天 14:55」「每天 08:00」「房东 2 天没回邮件」
pub fn when_text(r: &Reminder, now: f64) -> String {
    let (l, at) = (local(r.at), clock(r.at));
    match (r.kind, r.repeat) {
        (ReminderKind::Watch | ReminderKind::Event, _) => r.when.clone().unwrap_or_else(|| tr("有新动静时", "When something new comes in").into()),
        (_, Some(Repeat::Daily)) => tf!("每天 {at}", "Every day {at}"),
        (_, Some(Repeat::Weekdays)) => tf!("工作日 {at}", "Weekdays {at}"),
        (_, Some(Repeat::Weekly)) => {
            let (zh, english) = WEEK[l.weekday as usize % 7];
            tf!("每{} {at}", "Every {} {at}", tr(zh, english))
        }
        (_, Some(Repeat::Monthly)) => {
            let day = r.day.unwrap_or(l.day);
            if en() { format!("Monthly on the {}, {at}", nth(day)) } else { format!("每月 {day} 日 {at}") }
        }
        _ => format!("{} {at}", day_label(r.at, now)),
    }
}

impl App {
    /// 一个页面：标题不动，下面的内容滚动
    pub(super) fn page<R>(&mut self, ui: &mut Ui, title: &str, action: Option<(Icon, &str)>, f: impl FnOnce(&mut App, &mut Ui) -> R) -> bool {
        // 不用标题来认：换了语言，翻到哪里不能变
        let id = Id::new("page").with(self.page as u8);
        let narrow = 1.0 - self.wide;
        let mut hit = false;
        // 高度跟窗口走，不能被内容撑开，否则里面滚不动
        ui.add(Node::new(id, Style::column().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).align(Align::Center).padding((0.0, theme::TITLE_BAR + 4.0, 0.0, 0.0))), |ui| {
            ui.with_scope(id, |ui| {
                column().width(Len::FULL).max_width(theme::COLUMN + 32.0).padding((16.0, 0.0)).shrink(0.0).show(ui, |ui| {
                    if self.page.nav() != Page::Upcoming {
                        hit = self.page_title(ui, title, narrow, action);
                        return;
                    }
                    hit = self.page_title(ui, Page::Upcoming.nav_name(), narrow, action);
                    let mut i = Page::PLANS.iter().position(|p| *p == self.page).unwrap_or(0);
                    row().margin(Edges::new(0.0, 0.0, 0.0, 6.0)).show(ui, |ui| {
                        if Segmented::new(Page::PLANS.map(|p| p.name())).label(tr("看哪一种", "What to show")).fit().id(Id::new("plans-tab")).show(ui, &mut i).changed() {
                            self.open(Page::PLANS[i]);
                        }
                    });
                });
                let content = Style::column().align(Align::Center).padding((16.0, 4.0, 16.0, 40.0));
                ScrollArea::vertical().id(id.with("scroll")).content(|_| content).styled(|s| s.width(Len::FULL).grow(1.0).min_height(0.0)).show(ui, |ui| {
                    column().width(Len::FULL).max_width(theme::COLUMN).gap(8.0).show(ui, |ui| f(self, ui))
                });
            });
        });
        hit
    }

    // ---------- 连接器 ----------

    pub(super) fn connectors_page(&mut self, ui: &mut Ui) {
        self.page(ui, Page::Connectors.name(), None, |app, ui| {
            TextField::new().search().placeholder(tr("搜索", "Search")).id(Id::new("find-service")).styled(|s| s.width(Len::FULL)).show(ui, &mut app.services.search);
            let find = app.services.search.trim().to_lowercase();
            let all: Vec<Connector> = app
                .store
                .state
                .connectors
                .iter()
                .filter(|c| find.is_empty() || [&c.name, &c.blurb, &c.category].iter().any(|s| s.to_lowercase().contains(&find)))
                .cloned()
                .collect();
            let on = |c: &Connector| !c.is_handoff() && c.status == ConnectorStatus::On;
            let mut groups: Vec<(String, Vec<&Connector>)> = Vec::new();
            groups.push((tr("要重新连接", "Needs reconnecting").into(), all.iter().filter(|c| c.status == ConnectorStatus::Expired).collect()));
            groups.push((tr("已连接", "Connected").into(), all.iter().filter(|c| on(c)).collect()));
            for c in all.iter().filter(|c| !on(c) && c.status != ConnectorStatus::Expired) {
                match groups.iter_mut().skip(2).find(|g| g.0 == c.category) {
                    Some(g) => g.1.push(c),
                    None => groups.push((c.category.clone(), vec![c])),
                }
            }
            let any = !all.is_empty();
            for (name, list) in groups.into_iter().filter(|g| !g.1.is_empty()) {
                section(ui, &name);
                group(ui, |ui| {
                    for c in list {
                        app.service_row(ui, c);
                    }
                });
            }
            if !any {
                label(tf!("没有找到「{}」。可以把它的地址加进来。", "Nothing found for “{}”. You can add it by its address.", app.services.search.trim()), theme::TEXT, 400, pal(ui).text_secondary).styled(|s| s.margin((14.0, 14.0))).show(ui);
            }
            ui.space(6.0);
            group(ui, |ui| {
                let c = pal(ui);
                let id = Id::new("add-service");
                let r = row_button(ui, id, tr("添加自己的服务", "Add your own service"), Style::row().gap(12.0).padding((10.0, 9.0)), 14.0, |ui| {
                    ui.canvas(36.0, 36.0, Sense::NONE, move |p, r| {
                        p.rect(r, 8.0, c.bubble_control);
                        p.icon(icons::PLUS, r.centered_square(18.0), c.text);
                    });
                    column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                        label(tr("添加自己的服务", "Add your own service"), theme::TEXT, 500, c.text).show(ui);
                        label(tr("有 MCP 地址的服务都可以加", "Any service with an MCP address works"), theme::SMALL, 400, c.text_secondary).ellipsis().show(ui);
                    });
                });
                if r.clicked() {
                    app.services.adding = true;
                    app.store.service_added = Task::Idle;
                }
            });
        });
        self.service_sheet(ui);
        self.add_service_sheet(ui);
    }

    fn service_row(&mut self, ui: &mut Ui, x: &Connector) {
        let c = pal(ui);
        let busy = self.store.connecting.get(&x.id).is_some_and(|t| t.busy());
        let (state, ink) = match x.status {
            _ if busy => (tr("正在连接", "Connecting"), c.text_secondary),
            _ if x.is_handoff() => (tr("可以用", "Ready"), c.text_secondary),
            ConnectorStatus::On => (tr("已连接", "Connected"), c.text_secondary),
            ConnectorStatus::Expired => (tr("重新连接", "Reconnect"), c.warning),
            _ => (tr("连接", "Connect"), c.text),
        };
        let name = tf!("{}，{}，{state}", "{}, {}, {state}", x.name, x.blurb);
        let resp = row_button(ui, Id::new("service").with(&x.id), &name, Style::row().gap(12.0).padding((10.0, 8.0)), 14.0, |ui| {
            service::show(ui, &x.icon, 36.0);
            column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                label(x.name.as_str(), theme::TEXT, 500, c.text).ellipsis().show(ui);
                label(x.blurb.as_str(), theme::SMALL, 400, c.text_secondary).ellipsis().show(ui);
            });
            if busy {
                Spinner::new().size(13.0).color(c.text_secondary).label(tr("正在连接", "Connecting")).show(ui);
            } else if x.status == ConnectorStatus::On && !x.is_handoff() {
                ui.icon_colored(icons::CHECK, 14.0, c.text_secondary);
            } else if x.status == ConnectorStatus::Expired {
                ui.icon_colored(icons::WARNING, 14.0, c.warning);
            }
            label(state, theme::SMALL, 400, ink).styled(|s| s.shrink(0.0).margin(Edges::new(-5.0, 0.0, 0.0, 0.0))).show(ui);
            ui.icon_colored(icons::CHEVRON_RIGHT, 14.0, c.text_secondary);
        });
        if resp.clicked() {
            if x.status == ConnectorStatus::On {
                self.services.detail = x.id.clone();
                self.services.detail_open = true;
            } else {
                self.authorize(&x.id, None);
            }
        }
    }

    /// 已经连上的：能做什么、权限、什么时候问我、断开
    fn service_sheet(&mut self, ui: &mut Ui) {
        let Some(x) = self.store.connector(&self.services.detail).cloned() else {
            self.services.detail_open = false;
            return;
        };
        let mut open = self.services.detail_open;
        drawer(ui, Id::new("service-sheet"), &mut open, &x.name.clone(), 440.0, |ui| {
            let c = pal(ui);
            column().gap(14.0).show(ui, |ui| {
                row().gap(12.0).show(ui, |ui| {
                    service::show(ui, &x.icon, 44.0);
                    column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                        let state = if x.is_handoff() { tr("可以用，点开就跳到它那里", "Ready. It opens the app for you").to_string() } else { x.account.as_ref().map_or(tr("已连接", "Connected").into(), |a| tf!("已连接 · {a}", "Connected · {a}")) };
                        label(x.blurb.as_str(), theme::TEXT, 500, c.text).show(ui);
                        label(state, theme::SMALL, 400, c.text_secondary).show(ui);
                    });
                });
                if !x.can.is_empty() {
                    column().gap(6.0).show(ui, |ui| {
                        label(tr("能做什么", "What it can do"), theme::SMALL, 500, c.text_secondary).show(ui);
                        for t in &x.can {
                            point(ui, icons::CHECK, t, c.text);
                        }
                        if let Some(n) = &x.cannot {
                            point(ui, icons::CLOSE, n, c.text_secondary);
                        }
                    });
                }
                if x.is_handoff() {
                    return;
                }
                if !x.scopes.is_empty() {
                    column().gap(8.0).show(ui, |ui| {
                        label(tr("你允许它", "You allow it to"), theme::SMALL, 500, c.text_secondary).show(ui);
                        for s in &x.scopes {
                            if s.required {
                                super::connect::required(ui, s);
                                continue;
                            }
                            let key = format!("{}/{}", x.id, s.id);
                            let mut on = self.hoped(ui, &key, x.granted.contains(&s.id));
                            if Switch::new(s.label.as_str()).id(Id::new("grant").with(&key)).show(ui, &mut on).changed() {
                                self.hope(ui, key, on);
                                let list: Vec<&String> = x.scopes.iter().filter(|o| if o.id == s.id { on } else { x.granted.contains(&o.id) }).map(|o| &o.id).collect();
                                self.store.update_connector(&x.id, json!({ "granted": list }));
                            }
                        }
                    });
                    hairline(ui);
                }
                column().gap(12.0).show(ui, |ui| {
                    let key = format!("{}#ask", x.id);
                    let mut on = self.hoped(ui, &key, x.ask == "always");
                    if Switch::new(tr("每次都问我", "Ask me every time")).description(tr("关着时只有改动才问，看东西不问", "When off, it asks before changes, not before reading")).id(Id::new(&key)).show(ui, &mut on).changed() {
                        self.hope(ui, key, on);
                        self.store.update_connector(&x.id, json!({ "ask": if on { "always" } else { "some" } }));
                    }
                    if let Some(e) = &x.event {
                        let key = format!("{}#events", x.id);
                        let mut on = self.hoped(ui, &key, x.events);
                        if Switch::new(tr("有新动静时告诉我", "Tell me what’s new")).description(e.as_str()).id(Id::new(&key)).show(ui, &mut on).changed() {
                            self.hope(ui, key, on);
                            self.store.update_connector(&x.id, json!({ "events": on }));
                        }
                    }
                });
            });
            if x.is_handoff() {
                return;
            }
            ui.dialog_footer(|ui| {
                let text = if x.custom { tr("删掉这个服务", "Delete this service") } else { tr("断开", "Disconnect") };
                if Pill::new(text, Kind::Grey).grow().height(38.0).name(with_name(text, &x.name)).show(ui).clicked() {
                    self.leave(&x.id);
                }
            });
        });
        self.services.detail_open &= open;
    }

    pub(super) fn leave(&mut self, id: &str) {
        self.services.leaving_id = id.into();
        self.services.leaving = true;
    }

    /// 断开或者删掉之前问一次
    pub(super) fn leave_alert(&mut self, ui: &mut Ui) {
        let Some(x) = self.store.connector(&self.services.leaving_id).cloned() else {
            self.services.leaving = false;
            return;
        };
        let text = if x.custom { tr("删掉", "Delete") } else { tr("断开", "Disconnect") };
        let answer = Alert::new(tf!("{}？", "{}?", with_name(text, &x.name)))
            .message(if x.custom { tr("它就用不了这个服务了，要用得重新添加。", "It can no longer use this service. To use it again, you have to add it again.") } else { tr("它就看不到里面的东西了，要用得重新连接。", "It can no longer see what’s in there. To use it again, connect again.") })
            .buttons([tr("先不", "Cancel"), text])
            .danger()
            .id(Id::new("leave-service"))
            .show(ui, &mut self.services.leaving);
        if answer == Some(1) {
            if x.custom { self.store.remove_service(&x.id) } else { self.store.disconnect(&x.id) }
            self.services.detail_open = false;
            self.auth.open &= self.auth.id != x.id;
        }
    }

    fn add_service_sheet(&mut self, ui: &mut Ui) {
        if let Task::Done(id) = self.store.service_added.clone() {
            self.store.service_added = Task::Idle;
            self.services.adding = false;
            self.services.form = Default::default();
            self.authorize(&id, None);
        }
        let mut open = self.services.adding;
        drawer(ui, Id::new("add-service-sheet"), &mut open, tr("添加自己的服务", "Add your own service"), 440.0, |ui| {
            let c = pal(ui);
            let busy = self.store.service_added.busy();
            let f = &mut self.services.form;
            column().gap(12.0).show(ui, |ui| {
                label(tr("填它的 MCP 地址，加好以后和别的连接器一样用。", "Enter its MCP address. Once added, it works like any other connector."), theme::SMALL, 400, c.text_secondary).show(ui);
                TextField::new().label(tr("名字", "Name")).placeholder(tr("例如 公司知识库", "For example: Company wiki")).id(Id::new("own-name")).enabled(!busy).autofocus().show(ui, &mut f.0);
                TextField::new().label(tr("地址", "Address")).placeholder("https://").id(Id::new("own-url")).enabled(!busy).show(ui, &mut f.1);
                TextField::new().label(tr("口令（可以不填）", "Token (optional)")).password().id(Id::new("own-token")).enabled(!busy).show(ui, &mut f.2);
                if let Task::Failed(e) = &self.store.service_added {
                    point(ui, icons::WARNING, e, c.danger);
                }
            });
            ui.dialog_footer(|ui| {
                let f = &self.services.form;
                let ok = !f.0.trim().is_empty() && f.1.trim().starts_with("http");
                if Pill::new(tr("添加", "Add"), Kind::Brick).busy(busy).enabled(ok).grow().height(38.0).show(ui).clicked() {
                    let (n, u, t) = f.clone();
                    self.store.add_service(n.trim(), u.trim(), t.trim());
                }
            });
        });
        self.services.adding &= open;
    }

    // ---------- 即将发生 ----------

    pub(super) fn upcoming_page(&mut self, ui: &mut Ui) {
        let new = self.page(ui, Page::Upcoming.name(), Some((icons::PLUS, tr("新建提醒", "New reminder"))), |app, ui| {
            let now = app.now();
            let mut list: Vec<Reminder> = app.store.state.reminders.iter().filter(|r| !r.done).cloned().collect();
            list.sort_by(|a, b| a.at.total_cmp(&b.at));
            if list.is_empty() {
                if empty(ui, icons::CLOCK, tr("还没有要发生的事", "Nothing coming up"), tr("让它提醒你、每天做一件事，或者盯着什么，都会排在这里。", "Ask it to remind you, do something every day or keep an eye on something. It all lines up here."), Some(tr("新建提醒", "New reminder"))) {
                    app.new_reminder();
                }
                return;
            }
            let place = |r: &Reminder| match r.kind {
                ReminderKind::Watch | ReminderKind::Event => 3,
                _ => match local(r.at).days() - local(now).days() {
                    ..=0 => 0,
                    1 => 1,
                    _ => 2,
                },
            };
            for (i, name) in tr(["今天", "明天", "以后", "正在盯着"], ["Today", "Tomorrow", "Later", "Watching"]).into_iter().enumerate() {
                let here: Vec<&Reminder> = list.iter().filter(|r| place(r) == i).collect();
                if here.is_empty() {
                    continue;
                }
                section(ui, name);
                group(ui, |ui| {
                    for r in here {
                        app.reminder_row(ui, r, now);
                    }
                });
            }
        });
        if new {
            self.new_reminder();
        }
    }

    fn reminder_row(&mut self, ui: &mut Ui, r: &Reminder, now: f64) {
        let c = pal(ui);
        let id = Id::new("reminder").with(&r.id);
        let icon = r.connector_id.as_ref().and_then(|i| self.store.connector(i)).map(|s| s.icon.clone());
        let paused = self.hoped(ui, &format!("pause/{}", r.id), r.paused);
        let kind = match r.kind {
            ReminderKind::Time => icons::BELL,
            ReminderKind::Task => icons::SPARKLES,
            ReminderKind::Watch => icons::EYE,
            ReminderKind::Event => icons::ZAP,
        };
        ui.add(Node::new(id, Style::row().gap(12.0).padding((10.0, 8.0, 6.0, 8.0))), |ui| {
            match icon {
                Some(i) => service::show(ui, &i, 32.0),
                None => _ = ui.canvas(32.0, 32.0, Sense::NONE, move |p, b| {
                    p.circle(b.center(), 16.0, c.bubble_control);
                    p.icon(kind, b.centered_square(16.0), if paused { c.text_secondary } else { c.text });
                }),
            }
            column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                label(r.text.as_str(), theme::TEXT, 500, if paused { c.text_secondary } else { c.text }).show(ui);
                let when = when_text(r, now);
                label(if paused { tf!("已暂停 · {when}", "Paused · {when}") } else { when }, theme::SMALL, 400, c.text_secondary).show(ui);
                if let Some(p) = &r.problem {
                    label(tf!("看不了：{p}", "Can’t check: {p}"), theme::SMALL, 400, c.danger).show(ui);
                }
            });
            row().gap(0.0).shrink(0.0).show(ui, |ui| {
                let (icon, name) = if paused { (icons::PLAY, tr("继续", "Resume")) } else { (icons::PAUSE, tr("暂停", "Pause")) };
                if round_button(ui, id.with("pause"), icon, name, 32.0, 16.0, c.text_secondary).clicked() {
                    self.hope(ui, format!("pause/{}", r.id), !paused);
                    self.store.update_reminder(&r.id, json!({ "paused": !paused }));
                }
                if round_button(ui, id.with("edit"), icons::EDIT, tr("改", "Edit"), 32.0, 16.0, c.text_secondary).clicked() {
                    self.edit_reminder(&r.id);
                }
                if round_button(ui, id.with("delete"), icons::TRASH, tr("删除", "Delete"), 32.0, 16.0, c.text_secondary).clicked() {
                    self.ask = Ask { open: true, what: Some(Doomed::Reminder(r.id.clone(), r.text.clone())) };
                }
            });
        });
    }

    pub fn new_reminder(&mut self) {
        // 默认放在一小时后的整点
        let l = local(self.now() + 3_600_000.0);
        self.editor = Editor { open: true, date: Some(Date::nearest(l.year, l.month, l.day)), time: TimeOfDay::new(l.hour, 0), timed: true, ..Default::default() };
    }

    pub fn edit_reminder(&mut self, id: &str) {
        let Some(r) = self.store.reminder(id) else { return };
        let l = local(r.at);
        self.editor = Editor {
            open: true,
            id: Some(r.id.clone()),
            text: r.text.clone(),
            date: Some(Date::nearest(l.year, l.month, l.day)),
            time: TimeOfDay::new(l.hour, l.minute),
            repeat: REPEATS.iter().position(|x| x.2 == r.repeat).unwrap_or(0),
            timed: !matches!(r.kind, ReminderKind::Watch | ReminderKind::Event),
            tried: false,
        };
    }

    pub(super) fn editor_sheet(&mut self, ui: &mut Ui) {
        let mut open = self.editor.open;
        let title = if self.editor.id.is_some() { tr("改提醒", "Edit reminder") } else { tr("新建提醒", "New reminder") };
        let now = self.now();
        let task = self.editor.id.as_ref().and_then(|i| self.store.reminder(i)).and_then(|r| r.task.clone());
        drawer(ui, Id::new("reminder-sheet"), &mut open, title, 420.0, |ui| {
            let c = pal(ui);
            let e = &mut self.editor;
            let at = e.date.map(|d| from_local(system::Local { year: d.year(), month: d.month(), day: d.day(), hour: e.time.hour(), minute: e.time.minute(), weekday: 0 }));
            let blank = e.text.trim().is_empty();
            let past = e.timed && e.repeat == 0 && at.is_none_or(|a| a < now);
            column().gap(12.0).show(ui, |ui| {
                TextField::new().label(tr("什么事", "What")).placeholder(tr("例如 出门带伞", "For example: Take an umbrella")).id(Id::new("reminder-text")).autofocus().error((e.tried && blank).then_some(tr("写一下是什么事", "Say what it is about"))).show(ui, &mut e.text);
                if let Some(t) = &task {
                    label(tf!("到时候它会做：{t}", "When it’s time, it will: {t}"), theme::SMALL, 400, c.text_secondary).show(ui);
                }
                if e.timed {
                    row().gap(10.0).align(Align::End).wrap().show(ui, |ui| {
                        column().gap(6.0).show(ui, |ui| {
                            field_label(ui, tr("哪天", "Date"));
                            DatePicker::new(tr("哪天", "Date")).clearable(false).id(Id::new("reminder-date")).styled(|s| s.width(190.0)).show(ui, &mut e.date);
                        });
                        column().gap(6.0).show(ui, |ui| {
                            field_label(ui, tr("几点", "Time"));
                            // 浅色时选中的那一行垫一条底，不然看不出选的是哪一行。深色时控件自己有
                            let dark = ui.theme().dark;
                            let band = Node::new(Id::new("reminder-band"), Style::row());
                            ui.add(band.paint(move |p, r| p.rect(Rect::from_center_size(r.center(), vec2(r.w, 38.0)), 13.0, c.bubble_control.fade(1.0 - dark))), |ui| {
                                TimePicker::new().minute_step(1).id(Id::new("reminder-time")).show(ui, &mut e.time);
                            });
                        });
                    });
                    let names = REPEATS.map(|r| tr(r.0, r.1));
                    column().gap(6.0).show(ui, |ui| {
                        field_label(ui, tr("重复", "Repeat"));
                        Select::new(&names).hidden_label(tr("重复", "Repeat")).id(Id::new("reminder-repeat")).styled(|s| s.width(Len::FULL)).show(ui, &mut e.repeat);
                    });
                    if e.tried && past {
                        point(ui, icons::WARNING, tr("这个时间已经过了，换一个。", "That time has passed. Pick another one."), c.danger);
                    }
                } else {
                    label(tr("它盯着一个条件，没有固定的时间。要换条件，在对话里告诉它就行。", "This one watches for something, so it has no set time. To change what it watches, tell it in the chat."), theme::SMALL, 400, c.text_secondary).show(ui);
                }
            });
            ui.dialog_footer(|ui| {
                if Pill::new(tr("保存", "Save"), Kind::Brick).grow().height(38.0).show(ui).clicked() {
                    e.tried = true;
                    if blank || past {
                        return;
                    }
                    let (text, repeat) = (e.text.trim().to_string(), REPEATS[e.repeat].2);
                    match (&e.id, at) {
                        (Some(id), Some(at)) if e.timed => self.store.update_reminder(id, json!({ "text": text, "at": at, "repeat": repeat })),
                        (Some(id), _) => self.store.update_reminder(id, json!({ "text": text })),
                        (None, Some(at)) => self.store.add_reminder(&text, at, repeat),
                        _ => return,
                    }
                    e.open = false;
                }
            });
        });
        self.editor.open &= open;
    }

    // ---------- 活动 ----------

    pub(super) fn activity_page(&mut self, ui: &mut Ui) {
        self.page(ui, Page::Activity.name(), None, |app, ui| {
            let now = app.now();
            let list = app.store.state.activities.clone();
            if list.is_empty() {
                if empty(ui, icons::ACTIVITY, tr("它还没做过什么", "Nothing done yet"), tr("它查了什么、改了什么、打给了谁，都会记在这里，点开能回到对话里那一条。", "What it looked up, what it changed and who it called is listed here. Each entry takes you back to that point in the chat."), Some(tr("去说一句话", "Say something"))) {
                    app.open(Page::Chat);
                }
                return;
            }
            let mut i = 0;
            while i < list.len() {
                let day = local(list[i].at).days();
                let n = list[i..].iter().take_while(|a| local(a.at).days() == day).count();
                section(ui, &day_label(list[i].at, now));
                group(ui, |ui| {
                    for a in &list[i..i + n] {
                        app.activity_row(ui, a);
                    }
                });
                i += n;
            }
        });
    }

    fn activity_row(&mut self, ui: &mut Ui, a: &Activity) {
        let c = pal(ui);
        let icon = a.connector_id.as_ref().and_then(|i| self.store.connector(i)).map(|s| s.icon.clone());
        let kind = match a.kind.as_str() {
            "read" => icons::SEARCH,
            "write" => icons::EDIT,
            "call" => icons::PHONE,
            "perm" => icons::KEY,
            "remind" => icons::BELL,
            _ => icons::WARNING,
        };
        let inside = |ui: &mut Ui| {
            match &icon {
                Some(i) => service::show(ui, i, 32.0),
                None => _ = ui.canvas(32.0, 32.0, Sense::NONE, move |p, b| {
                    p.rect(b, 32.0 * 0.224, c.bubble_control);
                    p.icon(kind, b.centered_square(16.0), c.text);
                }),
            }
            column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                label(a.title.as_str(), theme::TEXT, 400, c.text).show(ui);
                if let Some(d) = &a.detail {
                    label(d.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                }
            });
            label(clock(a.at), theme::SMALL, 400, c.text_secondary).styled(|s| s.shrink(0.0)).show(ui);
        };
        let style = Style::row().gap(12.0).padding((10.0, 8.0));
        let id = Id::new("activity").with(&a.id);
        match &a.item_id {
            Some(to) => {
                let r = row_button(ui, id, &tf!("{}，回到对话里那一条", "{}, go to it in the chat", a.title), style, 14.0, |ui| {
                    inside(ui);
                    ui.icon_colored(icons::CHEVRON_RIGHT, 14.0, c.text_secondary);
                });
                if r.clicked() {
                    self.show_item(to);
                }
            }
            None => ui.add(Node::new(id, style), |ui| {
                inside(ui);
                ui.space(14.0);
            }),
        }
    }

    // ---------- 记忆 ----------

    pub(super) fn memory_list(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        self.own_cards(ui);
        label(tr("短短一句的习惯和喜好，它每次说话前都会看。你随时能改。", "Short notes on your habits and likes. It reads them before every reply, and you can change them any time."), theme::TEXT, 400, c.text_secondary).styled(|s| s.margin(Edges::new(4.0, 0.0, 4.0, 6.0))).show(ui);
        row().gap(8.0).show(ui, |ui| {
            let r = TextField::new().placeholder(tr("加一条，例如 我吃素", "Add one, like “I’m vegetarian”")).id(Id::new("new-memory")).styled(|s| s.grow(1.0)).show(ui, &mut self.notes.new);
            let ok = !self.notes.new.trim().is_empty();
            let add = Pill::new(tr("加上", "Add"), Kind::Brick).height(36.0).enabled(ok).show(ui).clicked();
            if ok && (add || r.submitted) {
                self.store.add_memory(self.notes.new.trim());
                self.notes.new.clear();
            }
        });
        let list = self.store.state.memories.clone();
        if list.is_empty() {
            if empty(ui, icons::BOOKMARK, tr("还没有记住什么", "Nothing remembered yet"), tr("聊天时说到的习惯和喜好它会记下来，下次就不用再说。你也可以自己先写一条。", "It notes the habits and likes you mention, so you don’t have to repeat them. You can also write one yourself."), Some(tr("写一条", "Write one"))) {
                ui.focus(Id::new("new-memory"));
            }
            return;
        }
        ui.space(6.0);
        group(ui, |ui| {
            for m in list.iter().rev() {
                let id = Id::new("memory").with(&m.id);
                ui.add(Node::new(id, Style::row().gap(12.0).padding((14.0, 9.0, 6.0, 9.0))), |ui| {
                    column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                        label(m.text.as_str(), theme::TEXT, 400, c.text).show(ui);
                        label(m.from.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                    });
                    if round_button(ui, id.with("edit"), icons::EDIT, &tf!("改「{}」", "Edit “{}”", m.text), 32.0, 16.0, c.text_secondary).clicked() {
                        self.notes.edit = Some((m.id.clone(), m.text.clone()));
                        self.notes.editing = true;
                    }
                    if round_button(ui, id.with("delete"), icons::TRASH, &tf!("删掉「{}」", "Delete “{}”", m.text), 32.0, 16.0, c.text_secondary).clicked() {
                        self.ask = Ask { open: true, what: Some(Doomed::Memory(m.id.clone(), m.text.clone())) };
                    }
                });
            }
        });
    }
    pub(super) fn memory_sheet(&mut self, ui: &mut Ui) {
        let mut open = self.notes.editing;
        drawer(ui, Id::new("memory-sheet"), &mut open, tr("改这一条", "Edit memory"), 420.0, |ui| {
            let Some((id, text)) = &mut self.notes.edit else { return };
            TextArea::new().id(Id::new("memory-text")).placeholder(tr("记住什么", "What to remember")).rows(2, 6).autofocus().show(ui, text);
            let mut save = false;
            ui.dialog_footer(|ui| save = Pill::new(tr("保存", "Save"), Kind::Brick).enabled(!text.trim().is_empty()).grow().height(38.0).show(ui).clicked());
            if save {
                self.store.update_memory(id, text.trim());
                self.notes.editing = false;
            }
        });
        self.notes.editing &= open;
    }

    pub(super) fn doom(&mut self, what: Doomed) {
        self.ask = Ask { open: true, what: Some(what) };
    }
    /// 删除前问一次
    pub(super) fn ask_alert(&mut self, ui: &mut Ui) {
        let Some(what) = self.ask.what.clone() else { return };
        let (title, text) = match &what {
            Doomed::Reminder(_, t) => (tr("删掉这个提醒？", "Delete this reminder?"), t),
            Doomed::Memory(_, t) => (tr("忘掉这一条？", "Forget this?"), t),
            Doomed::Entry(_, t) => (tr("删掉这一页？", "Delete this page?"), t),
            Doomed::Goal(_, t) => (tr("删掉这个目标？", "Delete this goal?"), t),
            Doomed::Made(_, t) => (tr("删掉它做的这个？", "Delete this?"), t),
            Doomed::Device(_, t) => (tr("取消配对？", "Unpair this device?"), t),
        };
        let (note, go) = match &what {
            Doomed::Device(..) => (tf!("「{text}」要重新配对才能再用。", "“{text}” has to be paired again before it can be used."), tr("取消配对", "Unpair")),
            Doomed::Goal(..) => (tf!("「{text}」的计划和它定的提醒都会删掉，找不回来。", "The plan for “{text}” and its reminders are deleted for good."), tr("删除", "Delete")),
            Doomed::Made(..) => (tf!("「{text}」会从服务器上删掉，链接也马上失效。下载过的那份还在你的电脑里。", "“{text}” is deleted from the server and its link stops working. A copy you downloaded stays on your PC."), tr("删除", "Delete")),
            _ => (tf!("「{text}」删掉以后找不回来。", "“{text}” is deleted for good."), tr("删除", "Delete")),
        };
        let r = Alert::new(title).message(note).buttons([tr("先不", "Cancel"), go]).danger().id(Id::new("ask-delete")).show(ui, &mut self.ask.open);
        if r == Some(1) {
            match what {
                Doomed::Reminder(id, _) => self.store.delete_reminder(&id),
                Doomed::Memory(id, _) => self.store.delete_memory(&id),
                Doomed::Entry(id, _) => self.store.delete_entry(&id),
                Doomed::Goal(id, _) => self.store.delete_goal(&id),
                Doomed::Made(id, _) => self.store.delete_made(&id),
                Doomed::Device(id, _) => self.store.remove_device(&id),
            }
        }
    }

    pub(super) fn ask_device(&mut self, id: &str, name: &str) {
        self.ask = Ask { open: true, what: Some(Doomed::Device(id.into(), name.into())) };
    }
}
