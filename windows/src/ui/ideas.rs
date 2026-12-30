//! 点子：它看着你连的东西想出来的、现在就能替你做的几件事。
use synex_ui::prelude::*;

use super::cards::reason;
use super::icons::BULB;
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, empty, label, round_button, row};
use super::{App, Page, icons as service};
use crate::core::Idea;
use crate::core::lang::{en, tr};
use crate::core::store::Task;
use crate::tf;

type Starter = (Icon, &'static str, &'static str, &'static str);
/// 图标、名字、说明、点了替你说什么
const STARTERS: [Starter; 6] = [
    (icons::CLOCK, "每天早上一条消息", "天气、今天的安排、要留意的事", "每天早上 8 点，把天气、我今天的安排和要留意的事一起发给我"),
    (icons::EYE, "盯着价格", "机票、酒店、想买的东西，便宜了告诉你", "我想让你盯着一样东西的价格，便宜了告诉我。先问我盯什么、低到多少说一声"),
    (icons::FLAG, "安排一次短途旅行", "先列计划，再一步步去办", "帮我安排一次周末两天的短途旅行，先问我想去哪里、预算多少，再列计划"),
    (icons::SPARKLES, "做一个记账小工具", "点开就能用，手机上也能记", "做一个记账的小工具：记金额、分类和日期，能看这个月一共花了多少"),
    (icons::GLOBE, "找几家附近好吃的", "带图片、评分和距离", "帮我找几家附近好吃的店，要评分高的。先问我在哪里、想吃什么"),
    (icons::BELL, "提醒我一件事", "到点会响，关着窗口也行", "我想设一个提醒，问我是什么事、几点"),
];
const ENGLISH: [Starter; 6] = [
    (icons::CLOCK, "A message every morning", "Weather, today’s plans, what to watch out for", "Every morning at 8, send me the weather, my plans for the day and anything I should watch out for"),
    (icons::EYE, "Watch a price", "Flights, hotels, things you want. It tells you when they get cheaper", "I want you to watch the price of something and tell me when it drops. First ask me what to watch and at what price to tell me"),
    (icons::FLAG, "Plan a short trip", "A plan first, then one step after another", "Help me plan a two-day weekend trip. First ask where I want to go and my budget, then make a plan"),
    (icons::SPARKLES, "Make a spending tracker", "Opens with one click and works on your phone too", "Make a mini app for tracking my spending: amount, category and date, with the total for this month"),
    (icons::GLOBE, "Find good food nearby", "With pictures, ratings and distance", "Find me some good places to eat nearby with high ratings. First ask where I am and what I feel like eating"),
    (icons::BELL, "Remind me of something", "It rings on time, even with the window closed", "I want to set a reminder. Ask me what it is about and when"),
];

impl App {
    pub(super) fn ideas_page(&mut self, ui: &mut Ui) {
        // 每次进来都看一眼有没有新的；看着的时候有变化会自己来
        if !std::mem::replace(&mut self.ideas_asked, true) {
            self.store.ask_ideas();
        }
        self.page(ui, Page::Ideas.name(), None, |app, ui| {
            let c = pal(ui);
            let (list, making, error) = match &app.store.ideas {
                Task::Done(i) => (i.ideas.clone(), i.making, i.error.clone()),
                Task::Failed(e) => {
                    let e = e.clone();
                    if empty(ui, icons::WARNING, tr("没读出来", "Could not load this"), &e, Some(tr("再试一次", "Try again"))) {
                        app.store.ask_ideas();
                    }
                    return;
                }
                _ => {
                    waiting(ui, tr("正在读", "Loading"));
                    return;
                }
            };
            if list.is_empty() {
                if making {
                    waiting(ui, tr("正在想，大约要一分钟", "Thinking. This takes about a minute"));
                } else if let Some(e) = &error {
                    if empty(ui, icons::WARNING, tr("没想出来", "No ideas this time"), e, Some(tr("再试一次", "Try again"))) {
                        app.store.more_ideas();
                    }
                } else {
                    row().wrap().gap(10.0).margin(Edges::new(4.0, 0.0, 0.0, 6.0)).show(ui, |ui| {
                        label(tr("它能看着你连的服务和最近在忙的事，替你想几件现在就能做的。也可以先试试下面这些。", "It can look at your connected services and what you’re busy with, and suggest things it can do right now. Or start with one of these."), theme::TEXT, 400, c.text_secondary).styled(|s| s.grow(1.0).min_width(200.0).shrink(1.0)).show(ui);
                        if Pill::new(tr("替我想几件", "Suggest some"), Kind::Brick).height(34.0).id(Id::new("more-ideas")).show(ui).clicked() {
                            app.store.more_ideas();
                        }
                    });
                    app.starters(ui);
                }
                return;
            }
            row().wrap().gap(10.0).margin(Edges::new(4.0, 0.0, 0.0, 6.0)).show(ui, |ui| {
                label(tr("看着你连的服务和最近在忙的事想出来的。点一下，它就去做。", "Based on your connected services and what you’re busy with. Pick one and it gets started."), theme::TEXT, 400, c.text_secondary).styled(|s| s.grow(1.0).min_width(200.0).shrink(1.0)).show(ui);
                let pill = Pill::new(if making { tr("正在想", "Thinking") } else { tr("换一批", "New ideas") }, Kind::Grey).busy(making).height(34.0).id(Id::new("more-ideas"));
                if if making { pill } else { pill.icon(icons::REFRESH) }.show(ui).clicked() {
                    app.store.more_ideas();
                }
            });
            if let Some(e) = error.filter(|_| !making) {
                row().padding((4.0, 0.0, 4.0, 4.0)).show(ui, |ui| reason(ui, &e));
            }
            for i in &list {
                app.idea(ui, i);
            }
        });
    }

    /// 还没有点子时，先给几个例子。点了就当你说的发出去
    fn starters(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let room = ui.rect_of(Id::new("starters")).map_or((ui.window_size().x - 32.0 - theme::SIDEBAR * self.wide).min(theme::COLUMN), |r| r.w);
        let two = room > 560.0;
        let wide = if two { ((room - 10.0) * 0.5).floor() } else { room };
        let mut say = None;
        column().id(Id::new("starters")).width(Len::FULL).gap(10.0).show(ui, |ui| {
            for line in (if en() { ENGLISH } else { STARTERS }).chunks(if two { 2 } else { 1 }) {
                row().gap(10.0).align(Align::Stretch).show(ui, |ui| {
                    for (icon, title, text, words) in line {
                        let id = Id::new("starter").with(*title);
                        let style = Style::row().align(Align::Start).gap(12.0).padding(14.0).width(wide).shrink(0.0);
                        let resp = ui.interact(id, Sense::CLICK);
                        ui.describe(id, Semantics::new(Role::Button, tf!("{title}，{text}", "{title}, {text}")));
                        if resp.hovered {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        let m = PressMotion::new(ui, &resp);
                        let focus = resp.focus_visible;
                        let icon = *icon;
                        ui.add(Node::new(id, style).scale(m.scale).paint(move |p, r| {
                            p.rect(r, 18.0, c.bubble);
                            p.rect(r, 18.0, c.text.with_alpha(0.05 * m.hover));
                            if focus {
                                focus_ring(p, r, 18.0, c.accent_text);
                            }
                        }), |ui| {
                            ui.canvas(36.0, 36.0, Sense::NONE, move |p, r| {
                                p.rect(r, 10.0, c.accent_fill);
                                p.icon(icon, r.centered_square(18.0), c.user_text);
                            });
                            column().gap(2.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                                label(*title, theme::TEXT, 500, c.text).show(ui);
                                label(*text, theme::SMALL, 400, c.text_secondary).show(ui);
                            });
                        });
                        if resp.clicked() {
                            say = Some(*words);
                        }
                    }
                });
            }
        });
        if let Some(w) = say {
            self.store.send(w, vec![], false);
            self.open(Page::Chat);
            self.chat.go_down();
        }
    }

    fn idea(&mut self, ui: &mut Ui, x: &Idea) {
        let c = pal(ui);
        let id = Id::new("idea").with(&x.id);
        let icon = x.connector_id.as_ref().and_then(|i| self.store.connector(i)).map(|s| s.icon.clone());
        let style = Style::row().align(Align::Start).width(Len::FULL).gap(12.0).padding((14.0, 13.0, 8.0, 14.0));
        ui.add(Node::new(id, style).paint(move |p, r| p.rect(r, 18.0, c.bubble)), |ui| {
            match &icon {
                Some(i) => service::show(ui, i, 36.0),
                None => _ = ui.canvas(36.0, 36.0, Sense::NONE, move |p, r| {
                    p.rect(r, r.w * 0.224, c.bubble_control);
                    p.icon(BULB, r.centered_square(18.0), c.text);
                }),
            };
            column().gap(2.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                label(x.title.as_str(), theme::TEXT, 500, c.text).show(ui);
                if !x.text.is_empty() {
                    label(x.text.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                }
                ui.space(8.0);
                row().show(ui, |ui| {
                    if Pill::new(tr("就做这个", "Do this"), Kind::Grey).id(id.with("use")).name(tf!("就做这个：{}", "Do this: {}", x.title)).show(ui).clicked() {
                        self.store.use_idea(&x.id);
                        self.open(Page::Chat);
                        self.chat.go_down();
                    }
                });
            });
            if round_button(ui, id.with("drop"), icons::CLOSE, &tf!("不要这条：{}", "Dismiss: {}", x.title), 30.0, 13.0, c.text_secondary).clicked() {
                self.store.drop_idea(&x.id);
            }
        });
    }
}

fn waiting(ui: &mut Ui, text: &str) {
    let c = pal(ui);
    column().align(Align::Center).gap(12.0).padding((0.0, 56.0)).show(ui, |ui| {
        Spinner::new().size(20.0).color(c.text_secondary).label(text).show(ui);
        label(text, theme::TEXT, 400, c.text_secondary).show(ui);
    });
}
