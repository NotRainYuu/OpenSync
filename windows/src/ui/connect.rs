//! 授权抽屉：让它能做什么、做不到什么、要填什么，然后连接。
use std::collections::{HashMap, HashSet};

use synex_ui::prelude::*;

use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, label, number, row};
use super::{App, icons as service};
use crate::core::lang::{en, tr};
use crate::core::*;
use crate::tf;

#[derive(Default)]
pub struct Auth {
    pub open: bool,
    pub id: String,
    pub granted: HashSet<String>,
    pub fields: HashMap<String, String>,
    /// 连好以后接着做的事
    then: Option<String>,
    /// 已经连着，这次只是加一种权限
    more: bool,
    /// 点过「连接」，还没有结果
    pub waiting: bool,
    /// 有必填的没填就点了
    missing: bool,
    /// 它会自己连的，你选了自己填
    by_hand: bool,
}

/// 抽屉：宽窗口在中间，窄窗口从下面上来
pub fn drawer<R>(ui: &mut Ui, id: Id, open: &mut bool, title: &str, wide: f32, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    if ui.window_size().x < 640.0 {
        Sheet::new(Edge::Bottom).title(title).id(id).content(|_| Style::column()).show(ui, open, f)
    } else {
        Dialog::new(title).width(wide).id(id).content(|_| Style::column()).show(ui, open, f)
    }
}

/// 一行说明，前面一个图形
pub fn point(ui: &mut Ui, icon: Icon, text: &str, ink: Color) {
    row().align(Align::Start).gap(9.0).show(ui, |ui| {
        ui.canvas(16.0, 21.0, Sense::NONE, move |p, r| p.icon(icon, r.centered_square(15.0), ink));
        label(text, theme::TEXT, 400, ink).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
    });
}

/// 动作和名字连起来：「连接 Gmail」「连接其他邮箱」「Connect other email」
pub fn with_name(verb: &str, name: &str) -> String {
    let name = midway(name);
    if en() || name.starts_with(|c: char| c.is_ascii()) { format!("{verb} {name}") } else { format!("{verb}{name}") }
}

/// 连接器的名字放在英文句子中间：牌子照写，我们自己起的（This PC、Other email）开头换成小写
pub fn midway(name: &str) -> String {
    match name.split_once(' ') {
        Some((first @ ("This" | "Other" | "My" | "More" | "Internet"), rest)) if en() => format!("{} {rest}", first.to_lowercase()),
        _ => name.into(),
    }
}

/// 名字夹在一句话中间：「让 Nova 自己填」「让小满自己填」
pub fn amid(before: &str, name: &str, after: &str) -> String {
    let gap = |c: Option<char>| if c.is_some_and(|c| c.is_ascii()) { " " } else { "" };
    format!("{before}{}{name}{}{after}", gap(name.chars().next()), gap(name.chars().last()))
}

impl App {
    /// 打开授权抽屉
    pub fn authorize(&mut self, id: &str, then: Option<&str>) {
        let Some(c) = self.store.connector(id) else { return };
        // 以前给过的照旧，第一次就都先打开，关哪个由你定
        let before = !c.granted.is_empty();
        // 卡片说缺哪种权限，就先帮你打开
        let need = self.store.state.items.iter().rev().find_map(|i| match &i.card {
            Some(Card::Connect(k)) if k.connector_id == id && k.status != ConnectStatus::On => k.need.clone(),
            _ => None,
        });
        self.auth = Auth {
            open: true,
            id: id.into(),
            granted: c.scopes.iter().filter(|s| s.required || !before || c.granted.contains(&s.id) || Some(&s.kind) == need.as_ref()).map(|s| s.id.clone()).collect(),
            fields: c.setup.iter().flat_map(|s| &s.fields).map(|f| (f.id.clone(), f.value.clone())).collect(),
            then: then.filter(|t| !t.is_empty()).map(Into::into),
            more: c.status == ConnectorStatus::On,
            // 浏览器里正登录着，关掉又打开：连好了照样收起来说一声
            waiting: self.store.connecting.get(id).is_some_and(|t| t.busy()),
            missing: false,
            by_hand: false,
        };
        self.services.detail_open = false;
        // 上一次没连上的原因不留到这一次
        if self.connect_failed(id).is_some() {
            self.store.connecting.remove(id);
        }
    }

    pub(super) fn auth_sheet(&mut self, ui: &mut Ui) {
        let Some(c) = self.store.connector(&self.auth.id).cloned() else { return };
        // 别的设备连到一半的不算，这里照样能点
        let busy = self.store.connecting.get(&c.id).is_some_and(|t| t.busy());
        // 有结果了。连好了就收起来，说一声；没连上就留着，原因写在里面
        if self.auth.waiting && !busy {
            self.auth.waiting = false;
            if self.connect_failed(&c.id).is_none() && std::mem::take(&mut self.auth.open) {
                ui.show_toast(Toast::success(tf!("{} 连好了", "{} is connected", c.name)));
            } else if let Some(f) = self.wrong_field(&c) {
                ui.focus(field_id(&f));
            }
        }
        let verb = if c.status == ConnectorStatus::Expired { tr("重新连接", "Reconnect") } else { tr("连接", "Connect") };
        let mut open = self.auth.open;
        let title = if self.auth.more { tf!("给 {} 加权限", "More permissions for {}", midway(&c.name)) } else { with_name(verb, &c.name) };
        drawer(ui, Id::new("auth-sheet"), &mut open, &title, 440.0, |ui| self.auth_body(ui, &c, busy, verb));
        self.auth.open &= open;
    }

    fn auth_body(&mut self, ui: &mut Ui, x: &Connector, busy: bool, verb: &str) {
        let c = pal(ui);
        column().gap(14.0).show(ui, |ui| {
            row().gap(12.0).show(ui, |ui| {
                service::show(ui, &x.icon, 44.0);
                column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    label(x.name.as_str(), 16.0, 600, c.text).show(ui);
                    label(x.blurb.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                });
            });
            if let Some(t) = &self.auth.then {
                label(tf!("连好我接着{t}。", "Once connected, I’ll {t}."), theme::TEXT, 400, c.text).show(ui);
            }
            if !x.scopes.is_empty() {
                column().gap(2.0).show(ui, |ui| {
                    label(tr("让它能", "Let it"), theme::SMALL, 500, c.text_secondary).show(ui);
                    for s in &x.scopes {
                        self.scope_row(ui, s, busy);
                    }
                });
            }
            if let Some(n) = &x.cannot {
                point(ui, icons::CLOSE, n, c.text_secondary);
            }
            let itself = self.itself(x);
            if let Some(s) = x.setup.as_ref().filter(|_| itself) {
                column().gap(8.0).show(ui, |ui| {
                    label(if en() { format!("After you agree, {} will", self.its_name()) } else { amid("点同意以后，", self.its_name(), "会") }, theme::SMALL, 500, c.text_secondary).show(ui);
                    for (i, t) in s.auto.iter().enumerate() {
                        number(ui, i + 1, t);
                    }
                });
                point(ui, icons::SHIELD, tr("登录密码和验证码还是你自己输。建好的密钥 AI 看不到，只存在你自己的服务器上。", "You still enter passwords and verification codes yourself. The AI never sees the key it creates. It stays on your own server."), c.text_secondary);
            } else if let Some(s) = &x.setup {
                let wrong = self.wrong_field(x).zip(self.connect_failed(&x.id));
                self.setup_form(ui, s, busy, wrong);
            }
            // 说得出是哪一格的，写在那一格下面
            let failed = if self.wrong_field(x).is_some() { None } else { self.connect_failed(&x.id).or_else(|| x.error.clone().filter(|_| !busy)) };
            if let Some(e) = failed {
                let id = ui.make_id("auth-error");
                ui.describe(id, Semantics::new(Role::Alert, e.as_str()));
                ui.add(Node::new(id, Style::column()), |ui| point(ui, icons::WARNING, &e, c.danger));
            }
            // 有要填的，就不一定要登录：Gmail 填应用专用密码就行
            let form = x.setup.as_ref().is_some_and(|s| !s.fields.is_empty()) && !itself;
            let web = busy && self.store.in_browser(&x.id);
            let note = match x.auth.as_str() {
                _ if itself => busy.then(|| tr("正在连。要你输密码的时候，会在对话里说。", "Connecting. It tells you in the chat when it needs your password.").into()),
                "oauth" if web || busy && !form => Some(tr("在浏览器里登录并同意，完成后这里会自己变。", "Sign in and agree in your browser. This updates by itself when you’re done.").into()),
                "oauth" if !form => Some(tf!("会打开 {} 官方的登录页，密码不经过这里。", "Opens the official {} sign-in page. Your password never passes through here.", x.name)),
                _ if web => Some(tr("照着打开的网页做，做完这里会自己变。", "Follow the page that opened. This updates by itself when you’re done.").into()),
                _ if form => Some(tr("填的内容只存在你自己的服务器上。", "What you enter stays on your own server.").into()),
                _ => None,
            };
            if let Some(n) = note {
                label(n, theme::SMALL, 400, c.text_secondary).show(ui);
            }
        });
        ui.dialog_footer(|ui| {
            row().gap(8.0).width(Len::FULL).show(ui, |ui| {
                // 地址填错了连不上的、登录过期了不想再用的，也要能去掉
                let text = if x.custom { tr("删掉", "Delete") } else { tr("断开", "Disconnect") };
                let useless = x.status == ConnectorStatus::Expired || x.custom && x.status != ConnectorStatus::On;
                if useless && !busy && Pill::new(text, Kind::Grey).height(38.0).name(with_name(text, &x.name)).show(ui).clicked() {
                    self.leave(&x.id);
                }
                if busy && Pill::new(tr("取消", "Cancel"), Kind::Grey).height(38.0).show(ui).clicked() {
                    self.store.cancel_connect(&x.id);
                    self.auth.waiting = false;
                }
                let itself = self.itself(x);
                let either = x.setup.as_ref().is_some_and(|s| !s.auto.is_empty()) && !busy;
                if either && Pill::new(if itself { tr("自己填", "Do it myself") } else { tr("让它连", "Let it connect") }, Kind::Grey).height(38.0).id(Id::new("auth-hand")).show(ui).clicked() {
                    self.auth.by_hand = itself;
                    self.auth.missing = false;
                }
                let text = if busy { tr("正在连接", "Connecting").to_string() } else if itself { if en() { "Agree and connect".into() } else { amid("同意，让", self.its_name(), "去连") } } else if self.auth.more { tr("去同意", "Agree").into() } else { with_name(verb, &x.name) };
                if Pill::new(text, Kind::Brick).busy(busy).grow().height(38.0).id(Id::new("auth-go")).show(ui).clicked() {
                    self.go_connect(ui, x);
                }
            });
        });
    }

    /// 服务器说填错了的那一格
    fn wrong_field(&self, x: &Connector) -> Option<String> {
        let (id, f) = self.store.wrong.as_ref()?;
        (id == &x.id && x.setup.iter().flat_map(|s| &s.fields).any(|y| &y.id == f)).then(|| f.clone())
    }

    /// 点了同意，它自己去连；不用你照着步骤做
    fn itself(&self, x: &Connector) -> bool {
        !self.auth.by_hand && x.setup.as_ref().is_some_and(|s| !s.auto.is_empty())
    }
    fn its_name(&self) -> &str {
        match self.store.state.persona.name.as_str() {
            "" => tr("它", "it"),
            n => n,
        }
    }

    fn go_connect(&mut self, ui: &mut Ui, x: &Connector) {
        if self.itself(x) {
            let granted = x.scopes.iter().filter(|s| self.auth.granted.contains(&s.id)).map(|s| s.id.clone()).collect();
            self.store.connect_itself(&x.id, granted);
            // 它做到哪了、什么时候要你输密码，都在对话里
            self.auth.open = false;
            self.open(super::Page::Chat);
            ui.request_repaint();
            return;
        }
        let fields = x.setup.iter().flat_map(|s| &s.fields);
        let empty: Vec<&Field> = fields.filter(|f| !f.optional && self.auth.fields.get(&f.id).is_none_or(|v| v.trim().is_empty())).collect();
        self.auth.missing = !empty.is_empty();
        if let Some(f) = empty.first() {
            ui.focus(field_id(&f.id));
            return;
        }
        let granted = x.scopes.iter().filter(|s| self.auth.granted.contains(&s.id)).map(|s| s.id.clone()).collect();
        let fields = self.auth.fields.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.clone(), v.trim().to_string())).collect();
        self.auth.waiting = true;
        self.store.connect(&x.id, granted, fields);
        ui.request_repaint();
    }

    fn scope_row(&mut self, ui: &mut Ui, s: &Scope, busy: bool) {
        if s.required {
            required(ui, s);
            return;
        }
        let mut on = self.auth.granted.contains(&s.id);
        if Switch::new(s.label.as_str()).id(Id::new("scope").with(&s.id)).enabled(!busy).styled(|s| s.min_height(36.0)).show(ui, &mut on).changed() {
            if on { self.auth.granted.insert(s.id.clone()) } else { self.auth.granted.remove(&s.id) };
        }
    }

    fn setup_form(&mut self, ui: &mut Ui, s: &Setup, busy: bool, wrong: Option<(String, String)>) {
        column().gap(8.0).show(ui, |ui| {
            for (i, t) in s.steps.iter().enumerate() {
                number(ui, i + 1, t);
            }
            if let Some(l) = &s.link {
                row().show(ui, |ui| {
                    if Pill::new(l.label.as_str(), Kind::Grey).icon(icons::EXTERNAL).show(ui).clicked() {
                        ui.open_url(l.url.as_str());
                    }
                });
            }
            for f in &s.fields {
                let v = self.auth.fields.entry(f.id.clone()).or_default();
                let name = if f.optional { tf!("{}（可以不填）", "{} (optional)", f.label) } else { f.label.clone() };
                let bad = self.auth.missing && !f.optional && v.trim().is_empty();
                let why = if bad { Some(tr("这一项要填", "This is required")) } else { wrong.as_ref().filter(|(id, _)| id == &f.id).map(|(_, why)| why.as_str()) };
                let mut t = TextField::new().id(field_id(&f.id)).label(name).placeholder(f.placeholder.as_str()).enabled(!busy).error(why);
                if f.secret {
                    t = t.password();
                }
                let before = v.clone();
                t.show(ui, v);
                // 改了就不再标着
                if *v != before && self.store.wrong.take_if(|(_, x)| *x == f.id).is_some() {
                    self.store.connecting.remove(&self.auth.id);
                }
            }
        });
    }
}

/// 关不掉的权限：写明是必需的，不放一个点了没反应的开关
pub fn required(ui: &mut Ui, s: &Scope) {
    let c = pal(ui);
    let id = ui.make_id(("scope", &s.id));
    ui.describe(id, Semantics::new(Role::Checkbox, tf!("{}，必需", "{}, required", s.label)).toggled(true));
    ui.add(Node::new(id, Style::row().min_height(36.0).gap(10.0)), |ui| {
        label(s.label.as_str(), theme::TEXT, 400, c.text).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
        label(tr("必需", "Required"), theme::SMALL, 400, c.text_secondary).show(ui);
        ui.icon_colored(icons::CHECK, 17.0, c.text_secondary);
    });
}

fn field_id(id: &str) -> Id {
    Id::new("auth-field").with(id)
}
