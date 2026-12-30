//! 对话里的卡片（浏览器的在 `browser.rs`）。都是它的气泡的样子：同样的底色、圆角和左边距。
use std::f32::consts::TAU;

use synex_ui::prelude::*;

use super::chat::Shape;
use super::connect::with_name;
use super::theme::{self, PAD, Pal, pal};
use super::widgets::{Kind, Pill, check, column, fold, hairline, label, row, spring};
use super::{App, icons as service};
use crate::core::lang::{en, plural, tr};
use crate::core::store::Task;
use crate::core::system::clock;
use crate::core::*;
use crate::tf;

/// 收起来、收成一行用的弹簧
pub(super) const SHUT: Spring = spring(0.42, 0.0);

/// 一行结论：前面一个勾或别的图形
fn outcome(ui: &mut Ui, id: Id, text: &str, mark: Mark, note: Option<&str>) {
    let c = pal(ui);
    ui.describe(id, Semantics::new(Role::Alert, text));
    let k = ui.animate_from(id.with("draw"), 0.0, 1.0, spring(0.5, 0.0));
    ui.add(Node::new(id, Style::row().gap(8.0).min_height(21.0)), |ui| {
        ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| match mark {
            Mark::Done => check(p, r, k, 1.9, c.success),
            Mark::Stopped => p.icon(icons::STOP, r, c.text_secondary),
            Mark::No => p.icon(icons::CLOSE, r.expand(-1.0), c.text_secondary),
            Mark::Bad => p.icon(icons::WARNING, r, c.danger),
        });
        column().min_width(0.0).grow(1.0).show(ui, |ui| {
            label(text, theme::TEXT, 400, c.text).show(ui);
            if let Some(n) = note {
                label(n, theme::TINY, 400, c.text_secondary).show(ui);
            }
        });
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Done,
    Stopped,
    No,
    Bad,
}

/// 钱：整数不带小数
fn money(currency: &str, v: f64) -> String {
    if v.fract().abs() < 0.005 { format!("{currency}{v:.0}") } else { format!("{currency}{v:.2}") }
}

pub(super) fn timer(ms: f64) -> String {
    let s = (ms / 1000.0).max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn title(ui: &mut Ui, text: &str) {
    let c = pal(ui);
    label(text, theme::TEXT, 600, c.text).show(ui);
}

pub(super) fn reason(ui: &mut Ui, text: &str) {
    let c = pal(ui);
    let id = ui.make_id("reason");
    ui.describe(id, Semantics::new(Role::Alert, text));
    ui.add(Node::new(id, Style::row().align(Align::Start).gap(7.0)), |ui| {
        ui.canvas(15.0, 19.0, Sense::NONE, move |p, r| p.icon(icons::WARNING, r.centered_square(15.0), c.danger));
        label(text, theme::SMALL, 400, c.danger).styled(|s| s.min_width(0.0).grow(1.0)).show(ui);
    });
}

impl App {
    pub(super) fn card(&mut self, ui: &mut Ui, it: &Item, shape: Shape, max: f32) {
        let Some(card) = it.card.clone() else { return };
        // 里面能用的宽度。内容少的卡片窄一些，和截图里一样
        let wide = match &card {
            Card::Connect(_) => 240.0f32,
            Card::Progress(_) | Card::Reminder(_) => 320.0,
            Card::Handoff(_) | Card::Basket(_) | Card::Call(_) | Card::Choices(_) | Card::Browser(_) | Card::Pc(_) | Card::Made(_) => 360.0,
            Card::Plan(_) => 400.0,
            Card::Links(x) if x.items.iter().any(|i| i.image.is_some()) => if x.items.len() == 1 { 300.0 } else { 668.0 },
            _ => 420.0,
        }
        .min(max)
            - PAD * 2.0;
        let style = Style::column().padding(PAD).max_width(max);
        self.bubble(ui, it, shape, style, false, |app, ui| match card {
            Card::Connect(x) => app.connect_card(ui, &it.id, &x, wide),
            Card::Approval(x) => app.approval_card(ui, &it.id, &x, wide),
            Card::Progress(x) => app.progress_card(ui, &it.id, &x, wide),
            Card::Agenda(x) => agenda_card(ui, &x, wide),
            Card::Choices(x) => app.choices_card(ui, &it.id, &x, wide),
            Card::Basket(x) => app.basket_card(ui, &it.id, &x, wide),
            Card::Handoff(x) => app.handoff_card(ui, &it.id, &x, wide),
            Card::Reminder(x) => app.reminder_card(ui, &x, wide),
            Card::Plan(x) => app.plan_card(ui, &it.id, &x, wide),
            Card::Sources(x) => sources_card(ui, &x, wide),
            Card::Links(x) => app.links_card(ui, app.chat.first_id(&it.id).to_string().as_str(), &x, wide),
            Card::Call(x) => app.call_card(ui, &it.id, &x, wide),
            Card::Browser(x) => app.browser_card(ui, &it.id, &x, wide),
            Card::Pc(x) => app.pc_card(ui, &it.id, &x, wide),
            Card::Made(x) => app.made_card(ui, &it.id, &x.made, wide),
            Card::Unknown => {}
        });
    }

    // ---------- 连接 ----------

    fn connect_card(&mut self, ui: &mut Ui, item: &str, x: &ConnectCard, wide: f32) {
        let c = pal(ui);
        let id = Id::new("connect-card").with(item);
        let service = self.store.connector(&x.connector_id).cloned();
        let (name, icon) = service.as_ref().map_or((x.connector_id.clone(), "symbol:plug".into()), |s| (s.name.clone(), s.icon.clone()));
        let busy = matches!(self.store.connecting.get(&x.connector_id), Some(t) if t.busy());
        let status = match x.status {
            ConnectStatus::On => ConnectStatus::On,
            _ if busy => ConnectStatus::Connecting,
            // 别的设备连到一半，或者上次没走完：不能锁在这里，照样能点
            ConnectStatus::Connecting => ConnectStatus::Idle,
            s => s,
        };
        // 服务连着，只是没给这张卡片要的那种权限
        let more = status != ConnectStatus::On && service.as_ref().is_some_and(|s| s.status == ConnectorStatus::On);
        column().width(wide).show(ui, |ui| {
            row().gap(12.0).show(ui, |ui| {
                // 连上的那一下，图标轻轻弹一下
                let on = status == ConnectStatus::On;
                let was: Option<bool> = ui.state(id);
                let pop = id.with("pop");
                let scale = 1.0 + ui.animate(pop, 0.0, Spring::new(0.34, 0.42));
                if was == Some(false) && on {
                    ui.impulse(pop, 2.1);
                    ui.request_repaint();
                }
                ui.set_state(id, Some(on));
                let node = ui.make_id("pop-icon");
                ui.add(Node::new(node, Style::row()).scale(scale), |ui| service::show(ui, &icon, 40.0));
                column().gap(1.0).min_width(0.0).show(ui, |ui| {
                    label(name.as_str(), theme::TEXT, 500, c.text).ellipsis().show(ui);
                    label(if more { tr("还没允许它改动", "It cannot make changes yet") } else { tr("连接器", "Connector") }, theme::SMALL, 400, c.text_secondary).show(ui);
                });
            });
            let failed = status == ConnectStatus::Failed || (status == ConnectStatus::Expired && x.error.is_some());
            if failed {
                ui.space(10.0);
                reason(ui, x.error.as_deref().unwrap_or(tr("没有连上。", "It did not connect.")));
            }
            ui.space(12.0);
            let pill = match status {
                ConnectStatus::Idle if more => Pill::new(tr("加权限", "Add access"), Kind::Grey),
                ConnectStatus::Idle | ConnectStatus::Declined => Pill::new(tr("连接", "Connect"), Kind::Grey),
                ConnectStatus::Connecting => Pill::new(tr("正在连接", "Connecting"), Kind::Grey).busy(true),
                ConnectStatus::On => Pill::new(tr("已连接", "Connected"), Kind::Done).icon(icons::CHECK),
                ConnectStatus::Expired => Pill::new(tr("重新连接", "Reconnect"), Kind::Grey),
                ConnectStatus::Failed => Pill::new(tr("再试一次", "Try again"), Kind::Grey),
            };
            let say = match status {
                ConnectStatus::Idle if more => tf!("给 {name} 加权限", "Add access to {name}"),
                ConnectStatus::Connecting => with_name(tr("正在连接", "Connecting"), &name),
                ConnectStatus::On => tf!("{name} 已连接", "{name} is connected"),
                ConnectStatus::Expired => with_name(tr("重新连接", "Reconnect"), &name),
                _ => with_name(tr("连接", "Connect"), &name),
            };
            if pill.wide().id(id.with("button")).name(say).show(ui).clicked() {
                self.authorize(&x.connector_id, Some(&x.then));
            }
            // 不显眼的两条：先不连，或者换一个
            let asking = matches!(status, ConnectStatus::Idle | ConnectStatus::Failed | ConnectStatus::Expired);
            fold(ui, id.with("more"), asking, false, SHUT, wide, |ui| {
                let row = Style::column().align(Align::Center).padding((0.0, 4.0, 0.0, 0.0)).margin(Edges::new(0.0, 0.0, 0.0, -6.0));
                Container::new(row).show(ui, |ui| {
                    for a in &x.alternatives {
                        let Some(o) = self.store.connector(a).cloned() else { continue };
                        if Pill::new(with_name(tr("改用", "Use"), &o.name), Kind::Quiet).height(28.0).show(ui).clicked() {
                            self.authorize(&o.id, Some(&x.then));
                        }
                    }
                    if Pill::new(tr("先不连", "Not now"), Kind::Quiet).height(28.0).show(ui).clicked() {
                        self.store.act(item, CardAction::Declined);
                    }
                });
            });
        });
    }

    // ---------- 确认 ----------

    fn approval_card(&mut self, ui: &mut Ui, item: &str, x: &ApprovalCard, wide: f32) {
        let c = pal(ui);
        let id = Id::new("approval").with(item);
        let icon = x.connector_id.as_ref().and_then(|i| self.store.connector(i)).map(|s| s.icon.clone());
        let over = matches!(x.status, ApprovalStatus::Done | ApprovalStatus::Denied);
        let again = x.status == ApprovalStatus::Failed && x.retry;
        fold(ui, id.with("full"), !over, false, SHUT, wide, |ui| {
            column().gap(11.0).show(ui, |ui| {
                row().gap(9.0).show(ui, |ui| {
                    if let Some(i) = &icon {
                        service::show(ui, i, 22.0);
                    }
                    title(ui, &x.title);
                });
                if !x.rows.is_empty() {
                    column().gap(6.0).show(ui, |ui| {
                        for (i, r) in x.rows.iter().enumerate() {
                            ui.push_id(i, |ui| value_row(ui, r, &c));
                        }
                    });
                }
                if let Some(body) = &x.body {
                    let open = x.editable && (x.status == ApprovalStatus::Waiting || again);
                    if open {
                        let e = self.chat.edits.entry(item.to_string()).or_insert_with(|| super::chat::BodyEdit::new(body));
                        e.follow(body);
                        let text = &mut e.text;
                        TextArea::new().id(id.with("body")).placeholder(tr("正文", "Text")).rows(2, 9).radius(12.0).font(theme::font(14.0, 400)).show(ui, text);
                    } else {
                        // 发出去的是哪一份，服务器说了算：也可能是在手机上改了发的
                        let shown = body.clone();
                        let node = ui.make_id("body");
                        ui.add(Node::new(node, Style::column().padding((12.0, 10.0))).paint(move |p, r| p.rect(r, 12.0, c.bubble_control)), |ui| {
                            label(shown, 14.0, 400, c.text).show(ui);
                        });
                    }
                }
                if x.status == ApprovalStatus::Failed {
                    reason(ui, x.error.as_deref().unwrap_or(tr("没有做成。", "It did not work.")));
                }
                if let Some(a) = &x.always
                    && (x.status == ApprovalStatus::Waiting || again)
                {
                    let mut on = self.chat.always.contains(item);
                    if Checkbox::new(a.as_str()).id(id.with("always")).show(ui, &mut on).changed() {
                        if on { self.chat.always.insert(item.into()) } else { self.chat.always.remove(item) };
                    }
                }
                // 不能照原样再做的，只留原因，接下来听它怎么说
                if x.status != ApprovalStatus::Failed || again {
                    self.approval_buttons(ui, id, item, x, wide);
                }
            });
        });
        fold(ui, id.with("line"), over, true, SHUT, wide, |ui| match x.status {
            ApprovalStatus::Denied => outcome(ui, id.with("no"), &tf!("你选了「{}」", "You chose “{}”", x.deny), Mark::No, Some(&x.title)),
            _ => outcome(ui, id.with("yes"), &x.done, Mark::Done, x.auto.then_some(tr("按你的设置自动完成", "Done automatically, as you set it"))),
        });
    }

    fn approval_buttons(&mut self, ui: &mut Ui, id: Id, item: &str, x: &ApprovalCard, wide: f32) {
        let c = pal(ui);
        let main = if x.danger { Kind::Danger } else { Kind::Brick };
        let left = x.undo_until.map_or(0.0, |t| ((t - self.server_now()) / 1000.0) as f32);
        // 第一次看到时还剩多少，当作一整圈
        let total: f32 = if x.status == ApprovalStatus::Sending { ui.with_state(id.with("ring"), |t: &mut f32| { *t = t.max(left); *t }) } else { 1.0 };
        let approve = |app: &mut App| {
            let body = x.body.as_ref().filter(|_| x.editable).map(|b| app.chat.edits.get(item).map_or(b, |e| &e.text).clone());
            let always = app.chat.always.contains(item);
            app.store.act(item, CardAction::Approve { body, always });
        };
        let acting = self.store.acting.contains(item);
        // 一人一半放不下的话，左边只占它要的，时间这些得看全
        let long = Pill::natural(ui, &x.confirm, 34.0) > (wide - 8.0) * 0.5;
        row().gap(8.0).show(ui, |ui| match x.status {
            ApprovalStatus::Sending if left > 0.0 => {
                ui.request_repaint();
                label(tr("现在还能撤销", "You can still undo this"), theme::SMALL, 400, c.text_secondary).styled(|s| s.grow(1.0)).show(ui);
                if Pill::new(tr("撤销", "Undo"), Kind::Grey).ring(Some(left / total.max(0.1))).id(id.with("main")).name(tf!("撤销，还剩 {} 秒", "Undo, {} seconds left", left.ceil())).show(ui).clicked() {
                    self.store.act(item, CardAction::Undo);
                }
            }
            ApprovalStatus::Sending => {
                ui.spacer();
                Pill::new(tr("正在处理", "Working on it"), Kind::Grey).busy(true).id(id.with("main")).show(ui);
            }
            ApprovalStatus::Failed => {
                if Pill::new(x.deny.as_str(), Kind::Grey).grow().height(34.0).id(id.with("deny")).show(ui).clicked() {
                    self.store.act(item, CardAction::Deny);
                }
                if Pill::new(tr("再试一次", "Try again"), main).grow().height(34.0).busy(acting).id(id.with("main")).show(ui).clicked() {
                    approve(self);
                }
            }
            _ => {
                let deny = Pill::new(x.deny.as_str(), Kind::Grey).height(34.0).id(id.with("deny"));
                if if long { deny.least(76.0) } else { deny.grow() }.show(ui).clicked() {
                    self.store.act(item, CardAction::Deny);
                }
                if Pill::new(x.confirm.as_str(), main).grow().height(34.0).busy(acting).id(id.with("main")).show(ui).clicked() {
                    approve(self);
                }
            }
        });
    }

    // ---------- 进度 ----------

    fn progress_card(&mut self, ui: &mut Ui, item: &str, x: &ProgressCard, wide: f32) {
        let c = pal(ui);
        let id = Id::new("progress").with(item);
        let over = x.done || x.stopped;
        let done = x.steps.iter().filter(|s| s.state == StepState::Done).count();
        let bad = x.steps.iter().filter(|s| s.state == StepState::Failed).count();
        let open = !over || self.chat.open.contains(item);
        let line = if x.stopped {
            if en() { format!("Stopped after {done} {}", plural(done, "step", "steps")) } else { format!("停下了，做完 {done} 步") }
        } else if bad > 0 {
            if en() { format!("{} {}, {bad} failed", x.steps.len(), plural(x.steps.len(), "step", "steps")) } else { format!("做了 {} 步，{bad} 步没成", x.steps.len()) }
        } else {
            if en() { format!("{done} {} done", plural(done, "step", "steps")) } else { format!("做了 {done} 步") }
        };
        fold(ui, id.with("head"), over, true, SHUT, wide, |ui| {
            let rid = id.with("toggle");
            let stopped = x.stopped;
            let name = tf!("{line}，{}", "{line}, {}", if open { tr("收起", "collapse") } else { tr("展开", "expand") });
            let turn = ui.animate_bool(rid.with("turn"), open, spring(0.34, 0.1));
            let resp = super::widgets::row_button(ui, rid, &name, Style::row().gap(8.0).padding((6.0, 3.0)).margin(Edges::new(-6.0, -3.0, -6.0, -3.0)), 10.0, |ui| {
                ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| {
                    if stopped {
                        p.icon(icons::STOP, r, c.text_secondary);
                    } else if bad > 0 {
                        p.icon(icons::WARNING, r, c.warning);
                    } else {
                        check(p, r, 1.0, 1.9, c.success);
                    }
                });
                label(line.as_str(), theme::TEXT, 400, c.text).styled(|s| s.grow(1.0)).show(ui);
                ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| p.icon_rotated(icons::CHEVRON_DOWN, r, c.text_secondary, std::f32::consts::PI * turn));
            });
            if resp.clicked() {
                if open { self.chat.open.remove(item) } else { self.chat.open.insert(item.into()) };
                ui.request_repaint();
            }
        });
        fold(ui, id.with("steps"), open, false, SHUT, wide, |ui| {
            column().gap(9.0).padding((0.0, if over { 10.0 } else { 0.0 }, 0.0, 0.0)).show(ui, |ui| {
                for s in &x.steps {
                    let icon = s.connector_id.as_ref().and_then(|i| self.store.connector(i)).map(|c| c.icon.clone());
                    let sid = id.with(s.id.as_str());
                    fold(ui, sid, true, self.chat.far() < 40.0, spring(0.35, 0.0), wide, |ui| step(ui, sid, s, icon, x.stopped));
                }
            });
        });
    }

    // ---------- 几选一 ----------

    fn choices_card(&mut self, ui: &mut Ui, item: &str, x: &ChoicesCard, wide: f32) {
        let c = pal(ui);
        let id = Id::new("choices").with(item);
        column().width(wide).show(ui, |ui| {
            title(ui, &x.title);
            for o in &x.options {
                let oid = id.with(o.id.as_str());
                let picked = x.picked.as_deref() == Some(&o.id);
                fold(ui, oid.with("fold"), x.picked.is_none() || picked, false, spring(0.42, 0.12), wide, |ui| {
                    let open = x.picked.is_none();
                    let resp = ui.interact(oid, if open { Sense::CLICK } else { Sense::HOVER });
                    let what = tf!("{}，{}", "{}, {}", o.title, o.meta.join(tr("，", ", ")));
                    ui.describe(oid, Semantics::new(Role::Radio, what).toggled(picked));
                    if resp.hovered && open {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    let m = PressMotion::new(ui, &resp);
                    let v = ui.animate_bool(oid.with("on"), picked, spring(0.4, 0.2));
                    let focus = resp.focus_visible;
                    let style = Style::row().gap(10.0).padding((12.0, 10.0)).margin(Edges::new(0.0, 8.0, 0.0, 0.0));
                    let node = Node::new(oid, style).scale(if open { m.scale } else { 1.0 }).paint(move |p, r| {
                        p.rect(r, 13.0, c.bubble_control);
                        p.rect(r, 13.0, c.text.with_alpha((0.05 * m.hover + 0.04 * m.press) * open as u8 as f32));
                        if focus {
                            focus_ring(p, r, 13.0, c.accent_text);
                        }
                    });
                    ui.add(node, |ui| {
                        column().gap(2.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                            // 名字要看得全：同一家的两个分店，差别常在最后几个字
                            row().gap(8.0).align(Align::Start).show(ui, |ui| {
                                label(o.title.as_str(), theme::TEXT, 500, c.text).styled(|s| s.min_width(0.0).shrink(1.0)).show(ui);
                                if let Some(t) = &o.tag {
                                    tag(ui, t);
                                }
                            });
                            if !o.meta.is_empty() {
                                label(o.meta.join(" · "), theme::SMALL, 400, c.text_secondary).show(ui);
                            }
                        });
                        ui.canvas(20.0, 20.0, Sense::NONE, move |p, r| {
                            let k = v.clamp(0.0, 1.1);
                            p.stroke(r.expand(-1.0), 10.0, 1.4, c.dashed.fade(1.0 - k.min(1.0)));
                            p.circle(r.center(), 10.0 * k, c.accent);
                            check(p, r.expand(-4.0), (k - 0.3) / 0.7, 1.9, c.user_text);
                        });
                    });
                    if resp.clicked() {
                        self.store.act(item, CardAction::Pick { id: o.id.clone() });
                    }
                });
            }
        });
    }

    // ---------- 购物清单 ----------

    fn basket_card(&mut self, ui: &mut Ui, item: &str, x: &BasketCard, wide: f32) {
        let c = pal(ui);
        let id = Id::new("basket").with(item);
        let edit = x.editing();
        column().width(wide).gap(10.0).show(ui, |ui| {
            title(ui, &x.title);
            for l in &x.items {
                let lid = id.with(l.id.as_str());
                let on = ui.animate_bool(lid, l.qty > 0, Spring::SMOOTH).clamp(0.0, 1.0);
                if !edit && l.qty == 0 {
                    continue;
                }
                ui.add(Node::new(lid, Style::row().gap(10.0).min_height(36.0)), |ui| {
                    let fade = 0.45 + 0.55 * on;
                    ui.add(Node::new(lid.with("words"), Style::column().grow(1.0).min_width(0.0)).opacity(fade), |ui| {
                        label(l.name.as_str(), theme::TEXT, 400, c.text).show(ui);
                        let price = money(&x.currency, l.price);
                        let note = l.note.as_ref().map_or(price.clone(), |n| format!("{price} · {n}"));
                        label(note, theme::SMALL, 400, c.text_secondary).show(ui);
                    });
                    if edit { self.stepper(ui, lid, item, l) } else { label(format!("×{}", l.qty), theme::TEXT, 400, c.text_secondary).show(ui) }
                });
            }
            hairline(ui);
            let line = |ui: &mut Ui, name: &str, v: f64, strong: bool| {
                row().show(ui, |ui| {
                    let ink = if strong { c.text } else { c.text_secondary };
                    let (size, weight) = if strong { (theme::TEXT, 600) } else { (theme::SMALL, 400) };
                    label(name, size, weight, ink).styled(|s| s.grow(1.0)).show(ui);
                    let decimals = if v.fract().abs() < 0.005 { 0 } else { 2 };
                    CountUp::new(v).from(v).duration(0.4).decimals(decimals).prefix(x.currency.as_str()).font(theme::font(size, weight)).tone(Tone::Custom(ink)).id(id.with(("sum", name))).show(ui);
                });
            };
            if x.fee > 0.0 {
                line(ui, tr("配送费", "Delivery"), x.fee, false);
            }
            line(ui, tr("总价", "Total"), x.total(), true);
            let any = x.items.iter().any(|i| i.qty > 0);
            let pill = if edit { Pill::new(x.confirm.as_str(), Kind::Brick).enabled(any).busy(self.store.acting.contains(item)) } else { Pill::new(tr("清单定好了", "List confirmed"), Kind::Done).icon(icons::CHECK) };
            if pill.wide().height(34.0).id(id.with("main")).show(ui).clicked() {
                self.store.act(item, CardAction::Confirm);
            }
        });
    }

    fn stepper(&mut self, ui: &mut Ui, id: Id, item: &str, l: &BasketItem) {
        let c = pal(ui);
        ui.add(Node::new(id.with("stepper"), Style::row().height(32.0).padding((2.0, 0.0))).paint(move |p, r| p.rect(r, 16.0, c.bubble_control)), |ui| {
            let mut by = |ui: &mut Ui, icon: Icon, name: String, d: i64, on: bool| {
                let bid = id.with(d);
                ui.disabled(!on, |ui| {
                    let r = super::widgets::round_button(ui, bid, icon, &name, 28.0, 14.0, c.text);
                    if r.clicked() {
                        self.store.act(item, CardAction::Qty { id: l.id.clone(), qty: l.qty + d });
                    }
                });
            };
            by(ui, icons::MINUS, tf!("{}，少一个", "{}, one less", l.name), -1, l.qty > 0);
            row().width(22.0).justify(Justify::Center).show(ui, |ui| {
                CountUp::new(l.qty as f64).from(l.qty as f64).duration(0.25).font(theme::font(theme::TEXT, 500)).tone(Tone::Custom(c.text)).id(id.with("qty")).show(ui);
            });
            by(ui, icons::PLUS, tf!("{}，多一个", "{}, one more", l.name), 1, l.qty < 99);
        });
    }

    // ---------- 去对方的应用 ----------

    fn handoff_card(&mut self, ui: &mut Ui, item: &str, x: &HandoffCard, wide: f32) {
        let c = pal(ui);
        let service = self.store.connector(&x.connector_id).cloned();
        let icon = service.as_ref().map_or("symbol:globe".to_string(), |s| s.icon.clone());
        column().width(wide).gap(12.0).show(ui, |ui| {
            row().gap(12.0).align(Align::Start).show(ui, |ui| {
                service::show(ui, &icon, 40.0);
                column().gap(2.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    label(x.title.as_str(), theme::TEXT, 500, c.text).show(ui);
                    label(x.note.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                });
            });
            let id = Id::new("handoff").with(item);
            if Pill::new(x.button.as_str(), Kind::Brick).wide().height(34.0).id(id).show(ui).clicked() {
                // Windows 上大多没有这些 App，网址打不开的就用网页
                let web = [Some(&x.url), x.fallback_url.as_ref()].into_iter().flatten().find(|u| u.starts_with("http"));
                match web {
                    Some(u) => {
                        ui.open_url(u.as_str());
                        self.store.act(item, CardAction::Opened);
                    }
                    None => _ = ui.show_toast(Toast::warning(if en() { format!("{} does not open on this PC. Try your phone.", service.map_or("It".into(), |s| s.name)) } else { format!("{}，用手机试试。", with_name("这台电脑上打不开", &service.map_or("它".into(), |s| s.name))) })),
                }
            }
            if x.opened {
                row().gap(6.0).justify(Justify::Center).show(ui, |ui| {
                    ui.canvas(13.0, 13.0, Sense::NONE, move |p, r| check(p, r, 1.0, 1.6, c.text_secondary));
                    label(tr("已经打开过，可以再开一次", "Opened before. You can open it again"), theme::TINY, 400, c.text_secondary).show(ui);
                });
            }
        });
    }

    // ---------- 提醒 ----------

    fn reminder_card(&mut self, ui: &mut Ui, x: &ReminderCard, wide: f32) {
        let c = pal(ui);
        let Some(r) = self.store.reminder(&x.reminder_id).cloned() else {
            row().gap(9.0).show(ui, |ui| {
                ui.icon_colored(icons::BELL, 16.0, c.text_secondary);
                label(tr("这个提醒已经删掉了", "This reminder was deleted"), theme::TEXT, 400, c.text_secondary).show(ui);
            });
            return;
        };
        let when = super::pages::when_text(&r, self.now());
        let (icon, note) = match (r.done, r.paused) {
            (true, _) => (icons::CHECK, tf!("已完成 · {when}", "Done · {when}")),
            (_, true) => (icons::PAUSE, tf!("已暂停 · {when}", "Paused · {when}")),
            _ => (icons::BELL, when),
        };
        let quiet = r.done || r.paused;
        row().gap(12.0).width(wide).show(ui, |ui| {
            ui.canvas(36.0, 36.0, Sense::NONE, move |p, b| {
                p.circle(b.center(), 18.0, c.bubble_control);
                p.icon(icon, b.centered_square(18.0), if quiet { c.text_secondary } else { c.text });
            });
            column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                let mut l = label(r.text.as_str(), theme::TEXT, 500, if quiet { c.text_secondary } else { c.text });
                if r.done {
                    let mut s = Span::new(0..r.text.len());
                    s.strike = true;
                    l = l.spans(vec![s]);
                }
                l.show(ui);
                label(note, theme::SMALL, 400, c.text_secondary).show(ui);
            });
            if !r.done && Pill::new(tr("改", "Edit"), Kind::Grey).name(tf!("改提醒：{}", "Edit reminder: {}", r.text)).show(ui).clicked() {
                self.edit_reminder(&r.id);
            }
        });
    }

    // ---------- 电话 ----------

    fn call_card(&mut self, ui: &mut Ui, item: &str, x: &CallCard, wide: f32) {
        let c = pal(ui);
        let id = Id::new("call").with(item);
        let (dialing, live) = (x.status == CallStatus::Dialing, x.status == CallStatus::Live);
        let moving = dialing || live;
        column().width(wide).show(ui, |ui| {
            row().gap(12.0).show(ui, |ui| {
                self.call_mark(ui, id, dialing, live);
                column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    row().gap(8.0).show(ui, |ui| {
                        label(x.name.as_str(), theme::TEXT, 500, c.text).ellipsis().show(ui);
                        if x.simulated {
                            tag(ui, tr("模拟通话", "Simulated"));
                        }
                    });
                    row().gap(5.0).show(ui, |ui| {
                        if let Some(a) = x.app {
                            service::show(ui, a.icon(), 15.0);
                        }
                        let from = x.app.map(CallApp::title).into_iter().chain([x.number.as_str()]).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                        label(from, theme::SMALL, 400, c.text_secondary).ellipsis().styled(|s| s.min_width(0.0).shrink(1.0)).show(ui);
                    });
                });
                if moving {
                    let t = x.started_at.map(|s| self.server_now() - s);
                    let text = if dialing { if x.app.is_some() { tr("等接通", "Ringing") } else { tr("正在拨", "Dialing") }.to_string() } else { timer(t.unwrap_or(0.0)) };
                    ui.request_repaint_after(0.25);
                    label(text, theme::SMALL, 500, c.text_secondary).show(ui);
                } else if let (Some(a), Some(b)) = (x.started_at, x.ended_at) {
                    label(timer(b - a), theme::SMALL, 400, c.text_secondary).show(ui);
                }
            });
            let waiting = x.status == CallStatus::Waiting;
            ui.space(10.0);
            label(x.purpose.as_str(), theme::TEXT, 400, if waiting || moving { c.text } else { c.text_secondary }).show(ui);

            // 现在要你做的一步
            let guide = Id::new("call-guide").with(item);
            let said = if x.guide.is_empty() { ui.state::<String>(guide) } else { x.guide.clone() };
            ui.set_state(guide, said.clone());
            fold(ui, id.with("guide"), !x.guide.is_empty(), false, SHUT, wide, |ui| {
                ui.space(10.0);
                let id = ui.make_id("box");
                ui.describe(id, Semantics::new(Role::Alert, said.as_str()));
                ui.add(Node::new(id, Style::row().gap(9.0).padding((12.0, 10.0))).paint(move |p, r| p.rect(r, 13.0, c.bubble_control)), |ui| {
                    ui.icon_colored(icons::MOUSE, 16.0, c.accent_text);
                    label(said, theme::TEXT, 500, c.text).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
                });
            });

            // 拨之前：先说清会告诉对方什么
            fold(ui, id.with("ask"), waiting, false, SHUT, wide, |ui| {
                column().gap(10.0).padding((0.0, 12.0, 0.0, 0.0)).show(ui, |ui| {
                    if !x.shares.is_empty() {
                        label(tr("会告诉对方", "It will tell them"), theme::SMALL, 400, c.text_secondary).show(ui);
                        for s in &x.shares {
                            let mut on = s.on;
                            if Switch::new(s.label.as_str()).description(s.value.as_str()).id(id.with(("share", &s.id))).show(ui, &mut on).changed() {
                                self.store.act(item, CardAction::Share { id: s.id.clone(), on });
                            }
                        }
                    }
                    row().gap(8.0).padding((0.0, 4.0, 0.0, 0.0)).show(ui, |ui| {
                        if Pill::new(tr("不打", "Not now"), Kind::Grey).grow().height(34.0).show(ui).clicked() {
                            self.store.act(item, CardAction::Deny);
                        }
                        // 用你自己的号码时只是打开那个 App，拨打由你点
                        let go = x.app.map_or(tr("拨打", "Call").into(), |a| with_name(tr("打开", "Open"), a.title()));
                        if Pill::new(go, Kind::Brick).icon(icons::PHONE).grow().height(34.0).busy(self.store.acting.contains(item)).show(ui).clicked() {
                            self.store.act(item, CardAction::Call);
                        }
                    });
                });
            });

            let ended = x.status == CallStatus::Ended;
            let failed = x.status == CallStatus::Failed;
            if ended || failed || x.status == CallStatus::Denied {
                ui.space(10.0);
                let (text, mark) = match x.status {
                    CallStatus::Denied => (tr("你选了「不打」", "You chose “Not now”").to_string(), Mark::No),
                    CallStatus::Failed => (x.result.clone().unwrap_or_else(|| tr("没有打通，过一会儿再试。", "The call did not go through. Try again later.").into()), Mark::Bad),
                    _ if x.cut => (x.result.clone().unwrap_or_else(|| tr("你中途挂断了", "You hung up").into()), Mark::Stopped),
                    _ => (x.result.clone().unwrap_or_else(|| tr("打完了", "Call finished").into()), Mark::Done),
                };
                outcome(ui, id.with("result"), &text, mark, (x.cut && x.result.is_some()).then_some(tr("你中途挂断了", "You hung up")));
            }

            // 实时文字；打完以后收起来，点开能看
            let open = moving || ((ended || failed) && self.chat.open.contains(item));
            if (ended || failed) && !x.lines.is_empty() {
                row().margin(Edges::new(-10.0, 6.0, 0.0, -6.0)).show(ui, |ui| {
                    let text = if open { tr("收起全文", "Hide transcript") } else { tr("看全文", "Show transcript") };
                    if Pill::new(text, Kind::Quiet).height(28.0).id(id.with("all")).show(ui).clicked() {
                        if open { self.chat.open.remove(item) } else { self.chat.open.insert(item.into()) };
                        ui.request_repaint();
                    }
                });
            }
            fold(ui, id.with("lines"), open && !x.lines.is_empty(), false, SHUT, wide, |ui| {
                column().padding((0.0, 10.0, 0.0, 0.0)).show(ui, |ui| {
                    for (i, l) in x.lines.iter().enumerate() {
                        // 新的一句从下面推上来
                        fold(ui, id.with(("line", i)), true, live, spring(0.4, 0.12), wide, |ui| call_line(ui, l, &x.name, &c));
                    }
                });
            });
            if moving {
                row().gap(8.0).padding((0.0, 12.0, 0.0, 0.0)).show(ui, |ui| {
                    self.take_over_call(ui, id, item, 34.0);
                    if Pill::new(tr("挂断", "Hang up"), Kind::Danger).icon(service::PHONE_DOWN).grow().height(34.0).id(id.with("hang")).show(ui).clicked() {
                        self.store.act(item, CardAction::Hangup);
                    }
                });
            }
        });
    }

    /// 电话的圆：拨号时圆环向外扩散，接通后变成波形
    fn call_mark(&mut self, ui: &mut Ui, id: Id, dialing: bool, live: bool) {
        let c = pal(ui);
        let ring = ui.animate_bool(id.with("ring"), dialing, Spring::SMOOTH).clamp(0.0, 1.0);
        let wave = ui.animate_bool(id.with("wave"), live, spring(0.45, 0.1)).clamp(0.0, 1.0);
        let still = ui.reduced_motion();
        if (ring > 0.0 || wave > 0.0) && !still {
            ui.request_repaint_endless();
        }
        let time = ui.time();
        ui.canvas(40.0, 40.0, Sense::NONE, move |p, r| {
            let at = r.center();
            if ring > 0.0 && !still {
                for i in 0..3 {
                    let k = (time / 1.8 + i as f64 / 3.0).fract() as f32;
                    p.arc(at, 20.0 + 14.0 * k, 1.5, 0.0, TAU, c.accent_edge.fade(ring * (1.0 - k)));
                }
            }
            p.circle(at, 20.0, c.bubble_control.lerp(c.accent, ring.max(wave)));
            p.icon(icons::PHONE, r.centered_square(18.0 * (1.0 - 0.4 * wave)), c.text.lerp(c.user_text, ring).fade(1.0 - wave));
            if wave > 0.0 {
                for i in 0..5 {
                    let x = at.x + (i as f32 - 2.0) * 4.6;
                    let t = time as f32;
                    let a = ((t * 7.3 + i as f32 * 1.7).sin() * (t * 3.1 + i as f32 * 0.9).cos()).abs();
                    let h = if still { 9.0 } else { 4.0 + 13.0 * a };
                    p.rect(Rect::from_center_size(vec2(x, at.y), vec2(2.6, h * wave)), 1.3, c.user_text.fade(wave));
                }
            }
        });
    }

    /// 这次连接失败的原因
    pub(super) fn connect_failed(&self, id: &str) -> Option<String> {
        match self.store.connecting.get(id) {
            Some(Task::Failed(e)) => Some(e.clone()),
            _ => None,
        }
    }
}

fn value_row(ui: &mut Ui, r: &Row, c: &Pal) {
    row().align(Align::Start).gap(12.0).show(ui, |ui| {
        label(r.label.as_str(), theme::SMALL, 400, c.text_secondary).styled(|s| s.min_width(tr(40.0, 50.0)).shrink(0.0).margin(Edges::new(0.0, 1.5, 0.0, 0.0))).show(ui);
        let (text, spans) = match &r.was {
            // 旧值划掉，箭头，新值
            Some(w) => {
                let mut old = Span::new(0..w.len());
                (old.strike, old.color) = (true, Some(c.text_secondary));
                let mut arrow = Span::new(w.len()..w.len() + "  →  ".len());
                arrow.color = Some(c.text_secondary);
                (format!("{w}  →  {}", r.value), vec![old, arrow])
            }
            None => (r.value.clone(), vec![]),
        };
        label(text, theme::TEXT, 400, c.text).spans(spans).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
    });
}

/// 小标签
pub fn tag(ui: &mut Ui, text: &str) {
    let c = pal(ui);
    let id = ui.make_id(("tag", text));
    let style = Style::row().height(20.0).padding((7.0, 0.0)).shrink(0.0);
    ui.add(Node::new(id, style).paint(move |p, r| p.stroke(r, 10.0, 1.0, c.dashed)), |ui| label(text, 11.5, 500, c.text_secondary).ellipsis().show(ui));
}

fn step(ui: &mut Ui, id: Id, s: &Step, icon: Option<String>, stopped: bool) {
    let c = pal(ui);
    let busy = s.state == StepState::Doing && !stopped;
    let k = ui.animate_bool(id.with("done"), s.state == StepState::Done, spring(0.42, 0.0)).clamp(0.0, 1.0);
    let say = match s.state {
        StepState::Doing if stopped => tr("没做完", "Not finished"),
        StepState::Doing => tr("正在做", "In progress"),
        StepState::Done => tr("做完了", "Done"),
        StepState::Failed => tr("没成", "Failed"),
    };
    let line = id.with("line");
    ui.describe(line, Semantics::new(Role::ListItem, s.label.as_str()).value(say));
    let (time, state) = (ui.time(), s.state);
    if busy {
        ui.request_repaint_endless();
    }
    ui.add(Node::new(line, Style::row().gap(9.0).min_height(21.0)), |ui| {
        ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| match state {
            StepState::Failed => p.icon(icons::CLOSE, r.expand(-1.0), c.danger),
            _ if busy => super::widgets::spin(p, r.center(), 15.0, time, c.text),
            StepState::Doing => p.arc(r.center(), 5.5, 1.5, 0.0, TAU, c.dashed),
            _ => check(p, r, k, 1.8, c.success),
        });
        if let Some(i) = icon {
            service::show(ui, &i, 17.0);
        }
        let ink = if state == StepState::Done { c.text_secondary } else { c.text };
        label(s.label.as_str(), theme::TEXT, 400, ink).styled(|s| s.min_width(0.0).grow(1.0)).show(ui);
    });
}

fn call_line(ui: &mut Ui, l: &CallLine, name: &str, c: &Pal) {
    let me = l.who == "ai";
    column().gap(1.0).padding((0.0, 0.0, 0.0, 9.0)).show(ui, |ui| {
        label(if me { tr("我", "Me") } else { name }, theme::TINY, 500, if me { c.accent_text } else { c.text_secondary }).show(ui);
        label(l.text.as_str(), 14.0, 400, c.text).show(ui);
    });
}

/// 日程左边写钟点的那一列有多宽
fn hours() -> f32 {
    tr(44.0, 50.0)
}
fn agenda_card(ui: &mut Ui, x: &AgendaCard, wide: f32) {
    let c = pal(ui);
    column().width(wide).show(ui, |ui| {
        title(ui, &x.title);
        ui.space(12.0);
        if x.items.is_empty() {
            label(tr("这一天没有安排。", "Nothing planned for this day."), theme::TEXT, 400, c.text_secondary).show(ui);
        }
        let last = x.items.len().saturating_sub(1);
        for (i, e) in x.items.iter().enumerate() {
            ui.push_id(e.id.as_str(), |ui| {
                if e.clash && i > 0 {
                    clash(ui);
                }
                let first = i == 0;
                let end = i == last;
                row().align(Align::Stretch).gap(12.0).show(ui, |ui| {
                    column().width(hours()).shrink(0.0).align(Align::End).show(ui, |ui| {
                        let start = if e.all_day { tr("全天", "All day").to_string() } else { clock(e.start) };
                        label(start, 14.0, 500, c.text).show(ui);
                        if !e.all_day {
                            label(clock(e.end), theme::TINY, 400, c.text_secondary).show(ui);
                        }
                    });
                    // 中间的细线和点
                    let warn = e.clash || x.items.get(i + 1).is_some_and(|n| n.clash);
                    let id = ui.make_id("line");
                    ui.leaf(Node::new(id, Style::column().width(9.0).shrink(0.0)).paint(move |p, r| {
                        let (x, y) = (r.center().x, r.y + 10.0);
                        let top = if first { y } else { r.y };
                        let bottom = if end { y } else { r.bottom() };
                        p.rect(rect(x - 0.75, top, 1.5, bottom - top), 0.0, c.dashed.fade(0.8));
                        p.circle(vec2(x, y), 4.5, if warn { c.warning } else { c.text });
                        p.circle(vec2(x, y), 2.4, c.bubble);
                    }));
                    column().gap(1.0).grow(1.0).min_width(0.0).padding((0.0, 0.0, 0.0, if end { 0.0 } else { 14.0 })).show(ui, |ui| {
                        label(e.title.as_str(), theme::TEXT, 500, c.text).show(ui);
                        if let Some(n) = &e.note {
                            label(n.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                        }
                    });
                });
            });
        }
    });
}

/// 两件事之间：撞上了
fn clash(ui: &mut Ui) {
    let c = pal(ui);
    let id = ui.make_id("clash");
    ui.describe(id, Semantics::new(Role::Alert, tr("和上一件撞上了", "Clashes with the one before")));
    ui.add(Node::new(id, Style::row().gap(12.0).height(30.0).margin(Edges::new(0.0, -8.0, 0.0, 4.0))), |ui| {
        ui.space(hours());
        ui.canvas(9.0, 30.0, Sense::NONE, move |p, r| {
            // 线在这里折了一下
            let x = r.center().x;
            let pts = [vec2(x, r.y), vec2(x, r.y + 7.0), vec2(x - 3.5, r.y + 11.0), vec2(x + 3.5, r.y + 18.0), vec2(x, r.y + 22.0), vec2(x, r.bottom())];
            p.polyline(&pts, 1.6, c.warning);
        });
        row().gap(5.0).show(ui, |ui| {
            ui.icon_colored(icons::WARNING, 14.0, c.warning);
            label(tr("撞上了", "Clash"), theme::SMALL, 500, c.warning).show(ui);
        });
    });
}

fn sources_card(ui: &mut Ui, x: &SourcesCard, wide: f32) {
    let c = pal(ui);
    row().wrap().gap(7.0).max_width(wide).show(ui, |ui| {
        for (i, s) in x.items.iter().enumerate() {
            let id = ui.make_id(("source", i));
            let resp = ui.interact(id, Sense::CLICK);
            ui.describe(id, Semantics::new(Role::Link, tf!("{}，{}", "{}, {}", s.title, s.site)));
            if resp.hovered {
                ui.set_cursor(CursorIcon::Pointer);
            }
            let m = PressMotion::new(ui, &resp);
            let focus = resp.focus_visible;
            let node = Node::new(id, Style::row().height(30.0).gap(6.0).padding((11.0, 0.0)).max_width(220.0)).scale(m.scale).paint(move |p, r| {
                p.rect(r, 15.0, c.bubble_control);
                p.rect(r, 15.0, c.text.with_alpha(0.07 * m.hover));
                if focus {
                    focus_ring(p, r, 15.0, c.accent_text);
                }
            });
            ui.add(node, |ui| {
                ui.icon_colored(icons::GLOBE, 13.0, c.text_secondary);
                label(s.site.as_str(), theme::SMALL, 400, c.text).ellipsis().show(ui);
            });
            let resp = resp.tooltip(ui, s.title.as_str());
            if resp.clicked() {
                ui.open_url(s.url.as_str());
            }
        }
    });
}
