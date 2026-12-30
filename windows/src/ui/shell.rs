//! 窗口的骨架：标题栏、聊天上方的头像和名字、宽窗口的侧栏、窄窗口的菜单。
use synex_ui::prelude::*;

use super::theme::{self, INSET, SIDEBAR, TITLE_BAR, pal};
use super::widgets::{column, dot, label, round_button, row, row_button, spring};
use super::{App, Page};
use crate::core::lang::tr;
use crate::core::system::{clock, day_label};
use crate::core::{GoalState, Link, Phase, ReminderKind};
use crate::tf;

fn find() -> &'static str {
    tr("搜以前的对话", "Search past chats")
}
/// 点了去哪
enum To {
    Page(Page),
    Item(String),
}

/// 菜单圆按钮、头像
const CIRCLE: f32 = 40.0;
const AVATAR: f32 = 60.0;
/// 有对话滑到下面时缩成这么大，名字收起来
const SMALL: f32 = 40.0;
const ROW: f32 = 44.0;

/// 头像从哪里开始。宽窗口里正中间没有别的东西，可以伸进标题栏那一条
fn top(wide: f32) -> f32 {
    TITLE_BAR + 4.0 + (12.0 - TITLE_BAR - 4.0) * wide
}
/// 对话上方浮着的头像和名字占到哪里
pub fn head(wide: f32) -> f32 {
    top(wide) + AVATAR + 20.0
}
/// 头像现在多大，名字露出多少
#[derive(Clone, Copy, Default)]
pub struct Face {
    size: f32,
    pill: f32,
}
impl Face {
    /// 对话要让到哪里才看得清
    pub fn clear(self, wide: f32) -> f32 {
        top(wide) + self.size + 8.0 + 20.0 * self.pill
    }
}

impl App {
    /// 它现在在做什么；空闲时没有
    pub fn status(&self) -> Option<String> {
        let run = &self.store.state.run;
        let own = run.label.clone().filter(|l| !l.is_empty());
        match run.state {
            Phase::Idle => None,
            Phase::Thinking => Some(own.unwrap_or_else(|| tr("正在想", "Thinking").into())),
            Phase::Tool => Some(own.unwrap_or_else(|| tr("正在查", "Looking it up").into())),
            Phase::Writing => Some(own.unwrap_or_else(|| tr("正在写", "Writing").into())),
            Phase::Waiting => Some(own.unwrap_or_else(|| tr("等你点一下", "Waiting for your tap").into())),
        }
    }

    /// 上面压着对话时头像变小；在办事、鼠标停在上面时名字照样在
    pub(super) fn face(&mut self, ui: &mut Ui) -> Face {
        let id = Id::new("name-plate");
        let over = self.chat.under(head(self.wide));
        let near = ui.pointer().is_some_and(|p| ui.rect_of(id).is_some_and(|r| r.contains(p))) || ui.has_focus(id);
        let size = ui.animate(id.with("size"), if over { SMALL } else { AVATAR }, spring(0.42, 0.1));
        let pill = ui.animate_bool(id.with("shown"), !over || near || self.store.state.run.busy(), spring(0.36, 0.0)).clamp(0.0, 1.0);
        Face { size, pill }
    }

    pub(super) fn title_bar(&mut self, ui: &mut Ui) {
        let style = Style::row().absolute(Some(0.0), Some(0.0), Some(0.0), None).height(TITLE_BAR);
        // 标题栏自己会浮起一层，这里不能再浮，不然会盖住伸进来的头像和侧栏
        let node = Node::new(Id::new("title-place"), style);
        // 三个按钮直接在图片上时，按它们那一角的明暗选深浅；蒙了一层的页面和纯色背景跟着主题走
        let corner = if self.veiled() || !theme::has_picture() { Rect::default() } else { rect(ui.window_size().x - 138.0, 0.0, 138.0, TITLE_BAR) };
        ui.add(node, |ui| {
            ui.on_wallpaper(corner, |ui| {
                // 它自己那层磨砂不要，下面的内容由 frost 淡出
                ui.with_theme(
                    |t| (t.glass_panel, t.separator) = (Glass::solid(Color::TRANSPARENT), Color::TRANSPARENT),
                    |ui| _ = TitleBar::new("").glass().button_labels(tr(["最小化", "最大化", "还原", "关闭"], ["Minimize", "Maximize", "Restore", "Close"])).styled(|_| Style::row().height(TITLE_BAR).width(Len::FULL)).show(ui),
                );
            });
        });
    }

    /// 对话以外的页面有很多小字：后面有图片时先蒙上一层，糊掉、压到接近窗口的底色
    pub(super) fn veil(&mut self, ui: &mut Ui) {
        let Some(k) = ui.presence(Id::new("veil"), self.veiled(), Spring::SMOOTH) else { return };
        let glass = Glass { blur: 30.0, tint: pal(ui).background.with_alpha(0.74), legibility: 1.0, ..flat() };
        let place = Style::row().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
        ui.leaf(Node::new(Id::new("veil"), place).inert(true).glass(glass, 0.0, GlassState { amount: k.clamp(0.0, 1.0), touch: None }));
    }
    fn veiled(&self) -> bool {
        theme::has_picture() && (self.page != Page::Chat || !self.store.ready)
    }

    // ---------- 宽窗口：侧栏 ----------

    /// 浮在左边的一整块玻璃，四周留空
    pub(super) fn sidebar(&mut self, ui: &mut Ui, k: f32) {
        if k <= 0.001 {
            return;
        }
        let c = pal(ui);
        let id = Id::new("sidebar");
        let glass = theme::sheet(c.composer, 0.62, ui.theme().dark);
        ui.add(Node::new(id, Style::column().width(SIDEBAR * k).height(Len::FULL).shrink(0.0)).inert(k < 0.6), |ui| {
            // 里面的宽度不变，窗口变窄时整块往左滑走
            let pane = Style::column().absolute(None, Some(INSET), Some(0.0), Some(INSET)).width(SIDEBAR - INSET).padding(10.0).gap(3.0);
            ui.add(Node::new(id.with("pane"), pane).raised().glass(glass, 20.0, GlassState::default()), |ui| {
                let tabs = self.tabs();
                for p in &tabs {
                    self.nav_row(ui, *p);
                }
                ui.spacer();
                self.at_hand(ui, tabs.len());
                row().gap(10.0).margin(Edges::new(0.0, 7.0, 0.0, 0.0)).show(ui, |ui| {
                    self.gear(ui);
                    self.link_line(ui);
                });
            });
        });
    }

    /// 浏览器没在用就不占地方，设置里也能打开
    fn tabs(&self) -> Vec<Page> {
        let used = self.page == Page::Browser || self.store.state.browser.open || self.browser_note().is_some();
        Page::TABS.into_iter().filter(|p| *p != Page::Browser || used).collect()
    }

    /// 侧栏下半截：它正在做什么，什么在等你，下一件事几点
    fn at_hand(&mut self, ui: &mut Ui, tabs: usize) {
        let c = pal(ui);
        let s = &self.store.state;
        let now = self.now();
        // 图标，第一行，第二行，是不是在等你，点了去哪
        let mut list: Vec<(Icon, String, String, bool, To)> = Vec::new();
        let waiting = s.run.waiting_item_id.clone().filter(|_| s.run.state == Phase::Waiting);
        if let Some(t) = self.status() {
            let to = waiting.clone().map_or(To::Page(Page::Chat), To::Item);
            list.push((if waiting.is_some() { icons::BELL } else { icons::SPARKLES }, t, if waiting.is_some() { tr("等你", "Waiting for you") } else { tr("正在做", "Working on it") }.into(), waiting.is_some(), to));
        }
        for g in &s.goals {
            if let Some(x) = g.needs_you() {
                list.push((icons::FLAG, x.title.clone(), tf!("等你 · {}", "Waiting for you · {}", g.title), true, To::Page(Page::Goals)));
            }
        }
        if let Some(g) = s.goals.iter().find(|g| g.state == GoalState::Active && g.needs_you().is_none()) {
            let done = g.steps.iter().filter(|s| s.over()).count();
            list.push((icons::FLAG, g.title.clone(), tf!("在办 · {done}/{}", "In progress · {done}/{}", g.steps.len()), false, To::Page(Page::Goals)));
        }
        let next = s.reminders.iter().filter(|r| !r.done && !r.paused && r.at > now && matches!(r.kind, ReminderKind::Time | ReminderKind::Task)).min_by(|a, b| a.at.total_cmp(&b.at));
        if let Some(r) = next {
            list.push((icons::CLOCK, r.text.clone(), format!("{} {}", day_label(r.at, now), clock(r.at)), false, To::Page(Page::Upcoming)));
        }
        // 窗口矮就少放几条，不挤上面的
        let room = ui.window_size().y - INSET * 2.0 - 20.0 - 45.0 * tabs as f32 - 70.0;
        list.truncate((room / 53.0).floor().clamp(0.0, 4.0) as usize);
        if list.is_empty() {
            return;
        }
        let mut go = None;
        let id = Id::new("at-hand");
        ui.add(Node::new(id, Style::column().padding(4.0)).paint(move |p, r| p.rect(r, 15.0, c.text.with_alpha(0.055))), |ui| {
            for (i, (icon, text, note, hot, to)) in list.into_iter().enumerate() {
                let ink = if hot { c.accent_text } else { c.text_secondary };
                let r = row_button(ui, id.with(i), &tf!("{text}，{note}", "{text}, {note}"), Style::row().gap(11.0).padding((9.0, 7.0)), 12.0, |ui| {
                    ui.icon_colored(icon, 16.0, ink);
                    column().grow(1.0).min_width(0.0).show(ui, |ui| {
                        label(text, theme::SMALL, 500, c.text).ellipsis().show(ui);
                        label(note, theme::TINY, 400, ink).ellipsis().show(ui);
                    });
                });
                if r.clicked() {
                    go = Some(to);
                }
            }
        });
        match go {
            Some(To::Page(p)) => self.open(p),
            Some(To::Item(i)) => self.show_item(&i),
            None => {}
        }
    }

    /// 微光走到了哪里；不忙时没有
    pub(super) fn glint(&self, ui: &mut Ui) -> Option<f32> {
        if !self.store.state.run.busy() || ui.reduced_motion() {
            return None;
        }
        ui.request_repaint_endless();
        Some((ui.time() / 2.4).fract() as f32)
    }

    /// 侧栏里能点的一项共用的部分：返回按的动作、选中了多少、有没有键盘焦点
    fn nav(&mut self, ui: &mut Ui, page: Page) -> (Id, PressMotion, f32, bool) {
        let id = Id::new("nav").with(page.name());
        let on = self.page.nav() == page;
        let resp = ui.interact(id, Sense::CLICK);
        ui.describe(id, Semantics::new(Role::Tab, page.nav_name()).toggled(on).value(self.note_for(page)));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let v = ui.animate_bool(id.with("on"), on, Spring::SMOOTH).clamp(0.0, 1.0);
        if resp.clicked() {
            self.open(self.landing(page));
        }
        (id, m, v, resp.focus_visible)
    }

    /// 点「安排」去哪一页：有事在等你就去目标，不然是上次看的
    fn landing(&self, page: Page) -> Page {
        match page {
            Page::Upcoming if self.store.state.goals.iter().any(|g| g.needs_you().is_some()) => Page::Goals,
            Page::Upcoming => self.plans,
            _ => page,
        }
    }

    fn nav_row(&mut self, ui: &mut Ui, page: Page) {
        let c = pal(ui);
        let (id, m, v, focus) = self.nav(ui, page);
        let news = page == Page::Connectors && self.store.needs_attention();
        let node = Node::new(id, Style::row().height(42.0).padding((13.0, 0.0)).gap(13.0)).paint(move |p, r| {
            p.rect(r, 13.0, c.text.with_alpha(0.12 * v + 0.06 * m.hover * (1.0 - v) + 0.04 * m.press));
            if news {
                p.circle(vec2(r.right() - 17.0, r.center().y), 4.0, c.unread);
            }
            if focus {
                focus_ring(p, r.expand(-3.0), 13.0, c.accent_text);
            }
        });
        ui.add(node, |ui| {
            ui.icon_colored(page.icon(), 19.0, c.text);
            label(page.nav_name(), theme::TEXT, if self.page.nav() == page { 500 } else { 400 }, c.text).styled(|s| s.grow(1.0)).show(ui);
            self.nav_note(ui, page);
        });
    }

    /// 右边的小字，和是不是在等你
    fn page_note(&self, page: Page) -> Option<(&'static str, bool)> {
        match page {
            Page::Browser => self.browser_note(),
            Page::Upcoming => self.store.state.goals.iter().any(|g| g.needs_you().is_some()).then_some((tr("等你", "Your turn"), true)),
            _ => None,
        }
    }
    fn note_for(&self, page: Page) -> &'static str {
        self.page_note(page).map_or("", |n| n.0)
    }
    /// 「浏览器」「目标」右边的小字：它在操作，或者停下来等你
    fn nav_note(&mut self, ui: &mut Ui, page: Page) {
        let c = pal(ui);
        let Some((text, wait)) = self.page_note(page) else { return };
        if wait {
            // 实色的底，后面是什么背景都看得清
            let badge = Node::new(ui.make_id("wait"), Style::row().height(20.0).padding((8.0, 0.0))).paint(move |p, r| p.rect(r, 10.0, c.accent_fill));
            ui.add(badge, |ui| label(text, theme::TINY, 600, c.user_text).show(ui));
        } else {
            // 选中的那一行底色深一些，灰字会看不清
            label(text, theme::TINY, 400, if self.page.nav() == page { c.text } else { c.text_secondary }).show(ui);
        }
    }

    /// 左下角的圆：设置
    fn gear(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let (id, m, v, focus) = self.nav(ui, Page::Settings);
        ui.leaf(Node::new(id, Style::row().size(CIRCLE, CIRCLE).shrink(0.0)).scale(m.scale).paint(move |p, r| {
            p.circle(r.center(), r.w * 0.5, c.text.with_alpha(0.07 + 0.08 * v + 0.05 * m.hover + 0.04 * m.press));
            p.icon(Page::Settings.icon(), r.centered_square(20.0), c.text);
            if focus {
                focus_ring(p, r.expand(-3.0), r.w * 0.5, c.accent_text);
            }
        }));
    }

    /// 设置旁边：连着哪里
    fn link_line(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let (text, color) = match &self.store.link {
            Link::Online if self.store.state.demo => (tr("演示模式", "Demo mode"), c.text_secondary),
            Link::Online => (tr("已连接服务器", "Connected to server"), c.success),
            Link::Offline(_) => (tr("断线了，正在重新连", "Offline, reconnecting"), c.warning),
            _ => (tr("正在连接服务器", "Connecting to server"), c.text_secondary),
        };
        row().gap(8.0).grow(1.0).min_width(0.0).show(ui, |ui| {
            ui.canvas(7.0, 7.0, Sense::NONE, move |p, r| p.circle(r.center(), 3.5, color));
            label(text, theme::TINY, 400, c.text_secondary).ellipsis().styled(|s| s.grow(1.0)).show(ui);
        });
    }

    // ---------- 对话上方 ----------

    /// 头像和名字一直在对话正上方；窄窗口里两边还有菜单和「连接」。`k`：1 是宽窗口
    pub(super) fn header(&mut self, ui: &mut Ui, k: f32) {
        let y = top(k);
        let place = Style::row().absolute(Some(0.0), Some(0.0), Some(0.0), None).height(head(k));
        ui.add(Node::new(Id::new("header"), place).raised(), |ui| {
            if self.page == Page::Chat {
                let face = self.face;
                self.name_plate(ui, y, ui.window_size().x - SIDEBAR * k, face);
                if k >= 0.5 {
                    self.search_button(ui, k);
                }
            }
            if k >= 0.999 {
                return;
            }
            let side = Style::row().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
            ui.add(Node::new(Id::new("header-sides"), side).opacity(1.0 - k).inert(k > 0.5).offset(vec2(0.0, -14.0 * k)), |ui| {
                if self.page == Page::Chat {
                    self.connect_capsule(ui, TITLE_BAR + 4.0);
                }
                // 菜单按钮在所有页面都在同一处；菜单打开时它在上一层
                if self.menu_amount(ui) <= 0.0 {
                    self.menu_node(ui, 0.0, TITLE_BAR + 4.0);
                }
            });
        });
    }

    /// `w`：这一栏有多宽
    fn name_plate(&mut self, ui: &mut Ui, y: f32, w: f32, face: Face) {
        let c = pal(ui);
        let id = Id::new("name-plate");
        let status = self.status();
        let name = self.store.display_name().to_string();
        let shown = status.clone().unwrap_or_else(|| name.clone());
        let room = (w - 2.0 * (16.0 + 72.0)).clamp(80.0, 320.0);
        // 真的放不下才截短；变宽的路上由药丸的边裁掉，不然每一帧截的地方都不一样
        let fit = |ui: &mut Ui, s: &str| {
            let spec = TextSpec::new(s, theme::font(14.0, 500));
            let want = ui.layout_text(&spec, None).size.x.ceil() + 24.0;
            if want > room { (spec.ellipsis(), room) } else { (spec, want) }
        };
        let (spec, want) = fit(ui, &shown);
        let wide = ui.animate(id.with("w"), want, spring(0.42, 0.16));
        let light = self.glint(ui);

        // 换字：旧的往上走，新的从下面来
        let sid = id.with("text");
        let mut s: (String, String, f32) = ui.state(sid);
        if s.0 != shown {
            let before = std::mem::replace(&mut s.0, shown.clone());
            if !before.is_empty() {
                s.1 = before;
                s.2 += 1.0;
            }
            ui.set_state(sid, s.clone());
        }
        let turn = ui.animate(sid, s.2, spring(0.36, 0.0));
        let f = if s.2 == 0.0 { 1.0 } else { (turn - s.2 + 1.0).clamp(0.0, 1.0) };

        let resp = ui.interact(id, Sense::CLICK);
        ui.describe(id, Semantics::new(Role::Button, name.as_str()).value(status.unwrap_or_default()));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let focus = resp.focus_visible;
        let glass = theme::glass(c.name_pill, 0.62, ui.theme().dark);
        let place = Style::column().absolute(Some(0.0), Some(y), Some(0.0), None).align(Align::Center);
        ui.add(Node::new(id.with("place"), place), |ui| {
            ui.add(Node::new(id, Style::column().align(Align::Center)).scale(m.scale), |ui| {
                self.avatar(ui, Id::new("avatar"), face.size);
                if face.pill <= 0.01 {
                    return;
                }
                let pill = Style::row().size(wide.max(44.0), 29.0).margin(Edges::new(0.0, -7.0, 0.0, 0.0));
                let (before, was) = fit(ui, &s.1);
                let node = Node::new(id.with("pill"), pill).raised().opacity(face.pill).scale(0.8 + 0.2 * face.pill).origin(0.5, 0.0).glass(m.light(glass), 14.5, GlassState { amount: face.pill, touch: None }).paint(move |p, r| {
                    // 新的旧的各按自己最后的宽度排，字不会跟着边走
                    let room = |w: f32, y: f32| Rect::from_center_size(r.center() + vec2(0.0, y), vec2(w - 22.0, r.h));
                    p.with_clip(r, 14.5, |p| {
                        if f < 1.0 {
                            p.with_opacity((1.0 - f * 1.6).max(0.0), |p| shimmer(p, &before, room(was, -14.0 * f), c.text, c.text, None));
                        }
                        p.with_opacity((f * 1.6 - 0.6).clamp(0.0, 1.0), |p| {
                            let base = if light.is_some() { c.text_secondary } else { c.text };
                            shimmer(p, &spec, room(want, 14.0 * (1.0 - f)), base, c.text, light);
                        });
                    });
                    if focus {
                        focus_ring(p, r, 14.5, c.accent_text);
                    }
                });
                ui.leaf(node);
            });
        });
        let resp = resp.tooltip(ui, tr("名字、头像和性格", "Name, picture and personality"));
        if resp.clicked() {
            self.open(Page::Settings);
        }
    }

    /// 宽窗口右上角的放大镜。窄窗口在菜单里
    fn search_button(&mut self, ui: &mut Ui, k: f32) {
        let c = pal(ui);
        let id = Id::new("open-search");
        let resp = ui.interact(id, Sense::CLICK);
        ui.describe(id, Semantics::new(Role::Button, find()));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let glass = theme::glass(c.glass_button, 0.60, ui.theme().dark);
        let focus = resp.focus_visible;
        let r = 18.0;
        let place = Style::row().absolute(None, Some(TITLE_BAR + 6.0), Some(14.0), None).size(r * 2.0, r * 2.0);
        ui.leaf(Node::new(id, place).opacity(k).scale(m.scale).glass(m.light(glass), r, m.glass_state(&resp)).paint(move |p, b| {
            p.icon(icons::SEARCH, b.centered_square(17.0), c.text);
            if focus {
                focus_ring(p, b, r, c.accent_text);
            }
        }));
        if resp.tooltip(ui, tr("搜以前的对话（Ctrl+F）", "Search past chats (Ctrl+F)")).clicked() {
            self.open_search();
        }
    }

    fn connect_capsule(&mut self, ui: &mut Ui, y: f32) {
        let c = pal(ui);
        let id = Id::new("open-connectors");
        let resp = ui.interact(id, Sense::CLICK);
        let news = self.store.needs_attention();
        ui.describe(id, Semantics::new(Role::Button, tr("连接", "Connect")).value(if news { tr("有连接过期了", "A connection has expired") } else { "" }));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let lit = ui.animate_bool(id.with("news"), news, spring(0.4, 0.3)).clamp(0.0, 1.2);
        let glass = theme::glass(c.glass_button, 0.60, ui.theme().dark);
        let focus = resp.focus_visible;
        let r = CIRCLE * 0.5;
        let place = Style::row().absolute(None, Some(y), Some(16.0), None).size(tr(60.0, 82.0), CIRCLE);
        ui.leaf(Node::new(id, place).scale(m.scale).glass(m.light(glass), r, m.glass_state(&resp)).paint(move |p, b| {
            p.text_centered(&TextSpec::new(tr("连接", "Connect"), theme::font(theme::TEXT, 400)), b, c.text);
            if lit > 0.0 {
                dot(p, vec2(b.right() - 6.0, b.y + 4.5), lit, &c);
            }
            if focus {
                focus_ring(p, b, r, c.accent_text);
            }
        }));
        if resp.clicked() {
            self.open(Page::Connectors);
        }
    }

    // ---------- 菜单 ----------

    fn menu_amount(&mut self, ui: &mut Ui) -> f32 {
        ui.presence(Id::new("menu").with("open"), self.menu_open, spring(0.42, 0.2)).unwrap_or(0.0)
    }

    /// 打开时浮在最上面的那一层
    pub(super) fn menu_layer(&mut self, ui: &mut Ui) {
        let k = self.menu_amount(ui);
        if k <= 0.0 {
            return;
        }
        let id = Id::new("menu-layer");
        let resp = ui.interact(id, if self.menu_open { Sense::TAP } else { Sense::NONE });
        let shade = pal(ui).background;
        let mut node = Node::new(id, Style::column()).overlay(Placement::Fill).paint(move |p, r| p.rect(r, 0.0, shade.with_alpha(0.45 * k.clamp(0.0, 1.0))));
        if self.menu_open {
            node = node.modal().dismissable();
            if ui.escape_pressed(id) || resp.clicked() {
                self.close_menu(ui);
            }
        }
        ui.add(node, |ui| self.menu_node(ui, k, TITLE_BAR + 4.0));
        // 用键盘打开的，焦点落在第一行；那一行要先出现
        let first = Id::new("menu-row").with(find());
        if self.menu_keys && ui.rect_of(first).is_some() {
            self.menu_keys = false;
            ui.focus(first);
        }
        if self.menu_open && ui.window_size().x >= theme::WIDE {
            self.menu_open = false;
        }
    }

    fn close_menu(&mut self, ui: &mut Ui) {
        self.menu_open = false;
        ui.focus(Id::new("menu-button"));
    }

    /// 同一块玻璃：`k` 为 0 是圆按钮，为 1 是菜单面板
    fn menu_node(&mut self, ui: &mut Ui, k: f32, y: f32) {
        let c = pal(ui);
        let id = Id::new("menu-glass");
        let back = self.page != Page::Chat && k <= 0.0;
        let full = vec2(236.0, CIRCLE + 12.0 + self.menu().len() as f32 * ROW + 10.0);
        let k1 = k.max(0.0);
        let size = Vec2::splat(CIRCLE).lerp(full, k1);
        let radius = CIRCLE * 0.5 + 4.0 * k.clamp(0.0, 1.0);
        let button = Id::new("menu-button");
        let resp = ui.interact(button, Sense::CLICK);
        let name = if back { tr("返回对话", "Back to chat") } else if self.menu_open { tr("关闭菜单", "Close menu") } else { tr("菜单", "Menu") };
        ui.describe(button, Semantics::new(Role::Button, name).expanded(self.menu_open));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let dark = ui.theme().dark;
        let glass = theme::glass(c.glass_button, 0.60 + 0.12 * k.clamp(0.0, 1.0), dark);
        let blur = 7.0 + 17.0 * k.clamp(0.0, 1.0);
        let place = Style::column().absolute(Some(16.0), Some(y), None, None).size(size.x, size.y);
        let scale = 1.0 + (m.scale - 1.0) * (1.0 - k.clamp(0.0, 1.0));
        let node = Node::new(id, place).scale(scale).glass(Glass { blur, ..m.light(glass) }, radius, GlassState::default()).clip(radius);
        let arrow = ui.animate_bool(id.with("back"), back, spring(0.36, 0.12));
        ui.add(node, |ui| {
            let focus = resp.focus_visible;
            let cross = k.clamp(0.0, 1.05);
            ui.leaf(Node::new(button, Style::row().size(CIRCLE, CIRCLE).shrink(0.0)).paint(move |p, r| {
                bars(p, r.center(), cross, arrow, c.text);
                if focus {
                    focus_ring(p, r.expand(-5.0), CIRCLE * 0.5, c.accent_text);
                }
            }));
            if k > 0.0 {
                let seen = ((k - 0.3) / 0.6).clamp(0.0, 1.0);
                let list = Style::column().absolute(Some(0.0), Some(CIRCLE + 4.0), None, None).width(full.x).padding((8.0, 0.0));
                ui.add(Node::new(id.with("list"), list).opacity(seen).inert(!self.menu_open), |ui| {
                    for (i, p) in self.menu().into_iter().enumerate() {
                        self.menu_row(ui, p, (1.0 - k).max(0.0) * (8.0 + 5.0 * i as f32));
                    }
                });
            }
        });
        if resp.clicked() {
            if back {
                self.open(Page::Chat);
            } else if self.menu_open {
                self.close_menu(ui);
            } else {
                self.menu_open = true;
                self.menu_keys = resp.focus_visible;
                ui.request_repaint();
            }
        }
    }

    /// 窄窗口的菜单里有哪些。空的是「搜以前的对话」
    fn menu(&self) -> Vec<Option<Page>> {
        std::iter::once(None).chain(self.tabs().into_iter().filter(|p| *p != Page::Chat).chain([Page::Settings]).map(Some)).collect()
    }

    fn menu_row(&mut self, ui: &mut Ui, page: Option<Page>, dy: f32) {
        let c = pal(ui);
        let name = |p: Option<Page>| p.map_or(find(), Page::nav_name);
        let id = Id::new("menu-row").with(name(page));
        let resp = ui.interact(id, Sense::CLICK);
        ui.describe(id, Semantics::new(Role::MenuItem, name(page)).value(page.map_or("", |p| self.note_for(p))));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        // 上下键在几行之间走
        if resp.focused {
            let all = self.menu();
            let i = all.iter().position(|p| *p == page).unwrap_or(0);
            let n = all.len();
            let to = if ui.consume_key(Modifiers::NONE, Key::Down) { Some((i + 1) % n) } else if ui.consume_key(Modifiers::NONE, Key::Up) { Some((i + n - 1) % n) } else { None };
            if let Some(t) = to {
                ui.focus(Id::new("menu-row").with(name(all[t])));
            }
        }
        let m = PressMotion::new(ui, &resp);
        let news = page == Some(Page::Connectors) && self.store.needs_attention();
        let focus = resp.focus_visible;
        let node = Node::new(id, Style::row().height(ROW).padding((13.0, 0.0)).gap(13.0)).offset(vec2(0.0, -dy)).paint(move |p, r| {
            p.rect(r, 13.0, c.text.with_alpha(0.07 * m.hover + 0.05 * m.press));
            if news {
                p.circle(vec2(r.right() - 16.0, r.center().y), 4.0, c.unread);
            }
            if focus {
                focus_ring(p, r.expand(-3.0), 13.0, c.accent_text);
            }
        });
        ui.add(node, |ui| {
            ui.icon_colored(page.map_or(icons::SEARCH, Page::icon), 19.0, c.text);
            label(name(page), 16.0, 400, c.text).styled(|s| s.grow(1.0)).show(ui);
            if let Some(p) = page {
                self.nav_note(ui, p);
            }
        });
        if resp.clicked() {
            self.menu_open = false;
            match page {
                Some(p) => self.open(self.landing(p)),
                None => self.open_search(),
            }
        }
    }

    /// 页面的标题，窄窗口时和返回按钮在一行
    pub(super) fn page_title(&mut self, ui: &mut Ui, title: &str, narrow: f32, action: Option<(Icon, &str)>) -> bool {
        let c = pal(ui);
        let mut hit = false;
        let id = ui.make_id("page-title");
        ui.describe(id, Semantics::new(Role::Heading, title));
        let style = Style::row().height(CIRCLE).padding((0.0, 0.0)).margin(Edges::new(52.0 * narrow + 4.0 * (1.0 - narrow), 0.0, 0.0, 8.0));
        ui.add(Node::new(id, style), |ui| {
            label(title, 21.0, 600, c.text).ellipsis().styled(|s| s.grow(1.0)).show(ui);
            if let Some((icon, name)) = action {
                let id = ui.make_id("page-action");
                hit = round_button(ui, id, icon, name, 36.0, 20.0, c.text).clicked();
            }
        });
        hit
    }
}

/// 平的一层：只糊、只上色，没有折射和亮边
fn flat() -> Glass {
    Glass { refraction: 0.0, dispersion: 0.0, bezel: 0.0, saturation: 1.0, rim: 0.0, glow: 0.0, shadow: 0.0, legibility: 0.0, ..Glass::CLEAR }
}

/// 两条横线、叉、返回箭头，都是同样两条线
fn bars(p: &mut Painter, at: Vec2, cross: f32, back: f32, color: Color) {
    let back = back.clamp(0.0, 1.0) * (1.0 - cross.clamp(0.0, 1.0));
    let half = 9.0;
    let turn = std::f32::consts::FRAC_PI_4 * cross;
    let w = 1.7;
    for s in [-1.0f32, 1.0] {
        let y = 3.6 * s * (1.0 - cross.clamp(0.0, 1.0));
        let d = Vec2::from_angle(-turn * s) * (half - 0.8 * cross);
        let (a, b) = (at + vec2(0.0, y) - d, at + vec2(0.0, y) + d);
        // 返回：两条线各自变成箭头的一边
        let (tip, end) = (at + vec2(-4.0, 0.0), at + vec2(3.2, 7.2 * s));
        p.line(a.lerp(tip, back), b.lerp(end, back), w, color);
    }
}

/// 一行字，上面有一道慢慢扫过的光。`light` 从 0 到 1 是光走过的路
pub fn shimmer(p: &mut Painter, spec: &TextSpec, r: Rect, base: Color, bright: Color, light: Option<f32>) {
    let l = p.layout_text(spec, Some(r.w + 0.5));
    let at = vec2(r.center().x - l.size.x * 0.5, r.center().y - l.size.y * 0.5);
    p.text(&l, at, base);
    let Some(k) = light else { return };
    let wide = 46.0;
    let x = at.x - wide + (l.size.x + wide * 2.0) * k;
    const N: usize = 11;
    let step = wide / N as f32;
    for i in 0..N {
        let u = (i as f32 + 0.5) / N as f32 * 2.0 - 1.0;
        let a = (1.0 - u * u).powi(2) * 0.95;
        p.with_clip(rect(x + i as f32 * step - wide * 0.5, r.y, step, r.h), 0.0, |p| p.text(&l, at, bright.fade(a)));
    }
}
