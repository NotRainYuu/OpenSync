//! 几个反复用到的小部件。
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use synex_ui::prelude::*;

use super::theme::{self, Pal, pal};

/// 弹簧：响应时间和回弹，和 iOS 的写法一样
pub const fn spring(response: f32, bounce: f32) -> Spring {
    Spring::new(response, 1.0 - bounce)
}

/// 从 0 到 1 的弹簧在 `t` 秒时的位置。用在从某个时刻开始、只放一次的动作上
pub fn sprung(t: f32, response: f32, bounce: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let (w, z) = (TAU / response, 1.0 - bounce);
    let e = (-z * w * t).exp();
    if z >= 0.999 {
        return 1.0 - e * (1.0 + w * t);
    }
    let d = w * (1.0 - z * z).sqrt();
    1.0 - e * ((d * t).cos() + z * w / d * (d * t).sin())
}

/// 只放一次的动作到了哪里：弹簧的位置（会稍微超过 1）和放完没有。减弱动态效果时是 0.2 秒的淡入
pub fn once(ui: &mut Ui, since: f64, response: f32, bounce: f32) -> (f32, bool) {
    let t = (ui.time() - since) as f32;
    if ui.reduced_motion() {
        if t < 0.2 {
            ui.request_repaint();
        }
        return ((t / 0.2).clamp(0.0, 1.0), t >= 0.2);
    }
    let over = t >= response * 2.4;
    if !over {
        ui.request_repaint();
    }
    (if over { 1.0 } else { sprung(t, response, bounce) }, over)
}

pub fn label(s: impl Into<Arc<str>>, size: f32, weight: u16, c: Color) -> Label {
    Label::new(s).font(theme::font(size, weight)).color(c)
}

/// 细分隔线
pub fn hairline(ui: &mut Ui) {
    let c = pal(ui).hairline;
    ui.canvas(Len::FULL, 1.0, Sense::NONE, move |p, r| p.rect(rect(r.x, r.y, r.w, 1.0 / p.scale_factor().min(1.0)), 0.0, c));
}

/// 沿着圆角矩形画虚线
pub fn dashed(p: &mut Painter, r: Rect, radius: f32, width: f32, color: Color) {
    let r = r.expand(-width * 0.5);
    let q = radius.min(r.h * 0.5).min(r.w * 0.5);
    let (w, h, arc) = (r.w - 2.0 * q, r.h - 2.0 * q, PI * 0.5 * q);
    let around = 2.0 * (w + h) + 4.0 * arc;
    // 线长 3、间隔 3，凑成整数段，首尾就接得上
    let n = (around / 6.0).round().max(4.0);
    let step = around / n;
    let at = |s: f32| -> (Vec2, u8) {
        let mut s = s.rem_euclid(around);
        let corners = [(vec2(r.right() - q, r.y + q), -PI * 0.5), (vec2(r.right() - q, r.bottom() - q), 0.0), (vec2(r.x + q, r.bottom() - q), PI * 0.5), (vec2(r.x + q, r.y + q), PI)];
        let sides = [(vec2(r.x + q, r.y), vec2(1.0, 0.0), w), (vec2(r.right(), r.y + q), vec2(0.0, 1.0), h), (vec2(r.right() - q, r.bottom()), vec2(-1.0, 0.0), w), (vec2(r.x, r.bottom() - q), vec2(0.0, -1.0), h)];
        for i in 0..4 {
            let (from, dir, len) = sides[i];
            if s <= len {
                return (from + dir * s, i as u8);
            }
            s -= len;
            let (c, start) = corners[i];
            if s <= arc {
                return (c + Vec2::from_angle(start + s / q.max(0.01)) * q, 4);
            }
            s -= arc;
        }
        (vec2(r.x + q, r.y), 0)
    };
    for i in 0..n as usize {
        let s = i as f32 * step;
        let ((a, sa), (b, sb)) = (at(s), at(s + step * 0.5));
        if sa == sb && sa < 4 {
            let half = width * 0.5;
            p.rect(Rect::from_min_max(a.min(b), a.max(b)).expand2(if sa % 2 == 1 { half } else { 0.0 }, if sa % 2 == 0 { half } else { 0.0 }), 0.0, color);
        } else {
            let points: Vec<Vec2> = (0..=3).map(|k| at(s + step * 0.5 * k as f32 / 3.0).0).collect();
            p.polyline(&points, width, color);
        }
    }
}

/// 转圈，画在指定的地方
pub fn spin(p: &mut Painter, c: Vec2, size: f32, time: f64, color: Color) {
    let w = (size * 0.13).max(1.5);
    let start = (time * 0.9).fract() as f32 * TAU;
    p.arc(c, (size - w) * 0.5, w, 0.0, TAU, color.fade(0.22));
    p.arc(c, (size - w) * 0.5, w, start, TAU * 0.28, color);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 灰底白字，最常用
    Grey,
    /// 砖红实心：每张卡片里只有一个
    Brick,
    /// 红：挂断、清空
    Danger,
    /// 没有底色，不显眼
    Quiet,
    /// 已经做完，不能点
    Done,
}

#[derive(Clone, Debug, PartialEq)]
struct Face {
    text: Arc<str>,
    icon: Option<Icon>,
    busy: bool,
}

#[derive(Clone, Default)]
struct Swap {
    now: Option<Face>,
    before: Option<Face>,
    turns: f32,
}

/// 胶囊按钮。文字变了会上下替换，不会闪
pub struct Pill {
    face: Face,
    kind: Kind,
    height: f32,
    wide: bool,
    /// 剩下多少，画成倒计时环
    ring: Option<f32>,
    name: Option<Arc<str>>,
    id: Option<Id>,
    grow: bool,
    least: f32,
    enabled: bool,
}

impl Pill {
    pub fn new(text: impl Into<Arc<str>>, kind: Kind) -> Pill {
        Pill { face: Face { text: text.into(), icon: None, busy: false }, kind, height: 32.0, wide: false, ring: None, name: None, id: None, grow: false, least: 28.0, enabled: true }
    }
    pub fn icon(mut self, i: Icon) -> Pill {
        self.face.icon = Some(i);
        self
    }
    pub fn busy(mut self, on: bool) -> Pill {
        self.face.busy = on;
        self
    }
    pub fn height(mut self, h: f32) -> Pill {
        self.height = h;
        self
    }
    /// 占满一整行
    pub fn wide(mut self) -> Pill {
        self.wide = true;
        self
    }
    /// 和旁边的按钮平分
    pub fn grow(mut self) -> Pill {
        self.grow = true;
        self
    }
    /// 至少这么宽
    pub fn least(mut self, w: f32) -> Pill {
        self.least = w;
        self
    }
    /// 整个显示出来要多宽，不算图标
    pub fn natural(ui: &mut Ui, text: &str, height: f32) -> f32 {
        let size = if height < 30.0 { theme::SMALL } else { (height * 0.45).min(theme::TEXT) };
        ui.layout_text(&TextSpec::new(text, theme::font(size, 500)), None).size.x.ceil() + 21.0
    }
    pub fn ring(mut self, left: Option<f32>) -> Pill {
        self.ring = left;
        self
    }
    pub fn id(mut self, id: Id) -> Pill {
        self.id = Some(id);
        self
    }
    /// 读屏念的名字，和显示的不一样时才用
    pub fn name(mut self, s: impl Into<Arc<str>>) -> Pill {
        self.name = Some(s.into());
        self
    }
    pub fn enabled(mut self, on: bool) -> Pill {
        self.enabled = on;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        if !self.enabled {
            return ui.disabled(true, |ui| Pill { enabled: true, ..self }.show(ui));
        }
        let id = self.id.unwrap_or_else(|| ui.make_id(("pill", &self.face.text)));
        let c = pal(ui);
        let live = !self.face.busy && self.kind != Kind::Done;
        let resp = ui.interact(id, if live { Sense::CLICK } else { Sense::HOVER });
        let name = self.name.clone().unwrap_or_else(|| self.face.text.clone());
        ui.describe(id, Semantics::new(if live { Role::Button } else { Role::Label }, &*name));
        if resp.hovered && live {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);

        // 换字
        let sid = id.with("swap");
        let mut s: Swap = ui.state(sid);
        if s.now.as_ref() != Some(&self.face) {
            s.before = s.now.replace(self.face.clone());
            if s.before.is_some() {
                s.turns += 1.0;
            }
            ui.set_state(sid, s.clone());
        }
        let turns = ui.animate(sid, s.turns, spring(0.34, 0.12));
        let f = if s.turns == 0.0 { 1.0 } else { (turns - (s.turns - 1.0)).clamp(0.0, 1.2) };

        let size = if self.height < 30.0 { theme::SMALL } else { (self.height * 0.45).min(theme::TEXT) };
        let style = theme::font(size, 500);
        let spec = TextSpec::new(self.face.text.clone(), style.clone()).ellipsis();
        let extra = if self.face.icon.is_some() || self.face.busy || self.ring.is_some() { size + 7.0 } else { 0.0 };
        let pad = if self.kind == Kind::Quiet { 10.0 } else { self.height * 0.5 };
        let want = ui.layout_text(&spec, None).size.x.ceil() + extra + pad * 2.0;
        let (fill, ink) = match self.kind {
            Kind::Grey => (c.bubble_control, c.text),
            Kind::Brick => (c.accent, c.user_text),
            Kind::Danger => (c.danger, c.background),
            Kind::Quiet => (Color::TRANSPARENT, c.text_secondary),
            Kind::Done => (c.bubble_control, c.text),
        };
        let fill = ui.animate_color(id.with("fill"), fill, Spring::SMOOTH);
        let ink = ui.animate_color(id.with("ink"), ink, Spring::SMOOTH);
        let mut place = Style::row().height(self.height).shrink(1.0).min_width(self.least);
        place = match (self.wide, self.grow) {
            (true, _) => place.width(Len::FULL),
            (_, true) => place.grow(1.0),
            _ => {
                let w = ui.animate(id.with("width"), want, spring(0.34, 0.12));
                place.width(w)
            }
        };
        let radii = self.height * 0.5;
        let (hover, press, focus, ring_color) = (m.hover, m.press, resp.focus_visible, c.accent_text);
        let spinning = self.face.busy || s.before.as_ref().is_some_and(|b| b.busy && f < 1.0);
        if spinning {
            ui.request_repaint_endless();
        }
        let (time, now, before, ring, quiet, text) = (ui.time(), self.face, s.before, self.ring, self.kind == Kind::Quiet, c.text);
        let node = Node::new(id, place).scale(m.scale).paint(move |p, r| {
            p.rect(r, radii, fill);
            p.rect(r, radii, text.with_alpha(0.07 * hover + 0.05 * press));
            let face = |p: &mut Painter, a: &Face, dy: f32, o: f32| {
                if o <= 0.0 {
                    return;
                }
                let spec = TextSpec::new(a.text.clone(), style.clone()).ellipsis();
                let mark = a.icon.is_some() || a.busy || ring.is_some();
                let extra = if mark { size + 7.0 } else { 0.0 };
                let room = (r.w - extra - 2.0 * if quiet { 4.0 } else { 10.0 }).max(8.0);
                let l = p.layout_text(&spec, Some(room));
                let x = r.center().x - (l.size.x + extra) * 0.5;
                let y = r.center().y + dy;
                let ink = ink.fade(o);
                if mark {
                    let at = rect(x, y - size * 0.55, size * 1.1, size * 1.1);
                    match (ring, a.busy, a.icon) {
                        (Some(left), ..) => {
                            p.arc(at.center(), size * 0.48, 1.8, 0.0, TAU, ink.fade(0.25));
                            p.arc(at.center(), size * 0.48, 1.8, -PI * 0.5, TAU * left.clamp(0.0, 1.0), ink);
                        }
                        (_, true, _) => spin(p, at.center(), size * 1.05, time, ink),
                        (.., Some(i)) => p.icon(i, at, ink),
                        _ => {}
                    }
                }
                p.text(&l, vec2(x + extra, y - l.size.y * 0.5), ink);
            };
            p.with_clip(r, radii, |p| {
                let way = r.h * 0.7;
                if let Some(b) = before.filter(|_| f < 1.0) {
                    face(p, &b, -way * f, 1.0 - f * 1.4);
                }
                face(p, &now, way * (1.0 - f), (f * 1.4 - 0.4).clamp(0.0, 1.0));
            });
            if focus {
                focus_ring(p, r, radii, ring_color);
            }
        });
        ui.leaf(node);
        resp
    }
}

/// 可以点的一整行：悬停变亮，键盘能到
pub fn row_button<R>(ui: &mut Ui, id: Id, name: &str, style: Style, radius: f32, f: impl FnOnce(&mut Ui) -> R) -> Response {
    let resp = ui.interact(id, Sense::CLICK);
    ui.describe(id, Semantics::new(Role::Button, name));
    if resp.hovered {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let c = pal(ui);
    let m = PressMotion::new(ui, &resp);
    let (focus, lit) = (resp.focus_visible, 0.055 * m.hover + 0.04 * m.press);
    let node = Node::new(id, style).paint(move |p, r| {
        p.rect(r, radius, c.text.with_alpha(lit));
    });
    let node = node.paint_over(move |p, r| {
        if focus {
            focus_ring(p, r.expand(-3.0), radius, c.accent_text);
        }
    });
    ui.add(node, |ui| ui.with_scope(id, f));
    resp
}

/// 只有图标的圆按钮，平的
pub fn round_button(ui: &mut Ui, id: Id, icon: Icon, name: &str, size: f32, glyph: f32, color: Color) -> Response {
    let resp = ui.interact(id, Sense::CLICK);
    ui.describe(id, Semantics::new(Role::Button, name));
    if resp.hovered {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let c = pal(ui);
    let m = PressMotion::new(ui, &resp);
    let focus = resp.focus_visible;
    let node = Node::new(id, Style::row().size(size, size).shrink(0.0)).scale(m.scale).paint(move |p, r| {
        p.circle(r.center(), r.w * 0.5, c.text.with_alpha(0.08 * m.hover + 0.05 * m.press));
        p.icon(icon, r.centered_square(glyph), color);
        if focus {
            focus_ring(p, r.expand(-3.0), r.w * 0.5, c.accent_text);
        }
    });
    ui.leaf(node);
    resp.tooltip(ui, name)
}

/// 完成的勾，画出来的过程可以控制
pub fn check(p: &mut Painter, r: Rect, k: f32, width: f32, color: Color) {
    let q = |x: f32, y: f32| vec2(r.x + r.w * x, r.y + r.h * y);
    let (a, b, d) = (q(0.18, 0.53), q(0.41, 0.75), q(0.83, 0.28));
    let (l1, l2) = (a.distance(b), b.distance(d));
    let s = k.clamp(0.0, 1.0) * (l1 + l2);
    if s <= 0.0 {
        return;
    }
    if s <= l1 {
        p.polyline(&[a, a.lerp(b, s / l1)], width, color);
    } else {
        p.polyline(&[a, b, b.lerp(d, (s - l1) / l2)], width, color);
    }
}

/// 横排、竖排，没有自带的间距
pub fn row() -> Container {
    Container::new(Style::row())
}
pub fn column() -> Container {
    Container::new(Style::column())
}

/// 页面里的小标题
pub fn section(ui: &mut Ui, text: &str) {
    let c = pal(ui);
    let id = ui.make_id(("section", text));
    ui.describe(id, Semantics::new(Role::Heading, text));
    let style = Style::row().margin(Edges::new(14.0, 10.0, 14.0, 0.0));
    ui.text_node(id, style, TextSpec::new(text, theme::font(theme::SMALL, 500)), c.text_secondary);
}

/// 页面里一组实色的行
pub fn group<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let c = pal(ui);
    let id = ui.make_id("group");
    let style = Style::column().width(Len::FULL).padding((4.0, 4.0));
    ui.add(Node::new(id, style).paint(move |p, r| p.rect(r, 18.0, c.bubble)), |ui| ui.with_scope(id, f))
}

/// 第几步，前面一个带圈的数字
pub fn number(ui: &mut Ui, n: usize, text: &str) {
    let c = pal(ui);
    row().align(Align::Start).gap(9.0).show(ui, |ui| {
        ui.canvas(19.0, 21.0, Sense::NONE, move |p, r| {
            let b = r.centered_square(19.0);
            p.circle(b.center(), 9.5, c.bubble_control);
            p.text_centered(&TextSpec::new(n.to_string(), theme::font(11.5, 600)), b, c.text);
        });
        label(text, theme::TEXT, 400, c.text).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
    });
}

/// 空页面：说清以后会有什么，给一个开始
pub fn empty(ui: &mut Ui, icon: Icon, title: &str, text: &str, action: Option<&str>) -> bool {
    let c = pal(ui);
    column().align(Align::Center).gap(8.0).padding((20.0, 56.0)).show(ui, |ui| {
        ui.icon_colored(icon, 30.0, c.text_secondary);
        ui.space(4.0);
        label(title, 17.0, 600, c.text).text_align(TextAlign::Center).show(ui);
        label(text, theme::TEXT, 400, c.text_secondary).text_align(TextAlign::Center).styled(|s| s.max_width(360.0)).show(ui);
        ui.space(6.0);
        action.is_some_and(|a| Pill::new(a, Kind::Brick).show(ui).clicked())
    })
}

/// 收放：高度跟着弹簧走，下面的东西跟着动。宽度不变，不然右边的字会被切掉。`enter`：第一次出现也从零长出来
pub fn fold(ui: &mut Ui, id: Id, open: bool, enter: bool, spring: Spring, width: f32, f: impl FnOnce(&mut Ui)) {
    let v = ui.animate_from(id.with("fold"), if open && !enter { 1.0 } else { 0.0 }, open as u8 as f32, spring);
    let inner = id.with("inner");
    let tall = match ui.rect_of(inner) {
        Some(r) => {
            ui.set_state(inner, r.h);
            r.h
        }
        None => ui.state::<f32>(inner),
    };
    if !open && v * tall < 0.5 {
        return;
    }
    let done = open && v == 1.0;
    let seen = ((v - 0.1) / 0.7).clamp(0.0, 1.0);
    let mut style = Style::column().shrink(0.0);
    if !done {
        style = style.height((tall * v).max(0.0)).width(width);
    }
    let mut node = Node::new(id, style).inert(!open);
    if !done {
        node = node.clip(0.0).clip_bleed(6.0, 0.0);
    }
    ui.add(node, |ui| {
        let inside = Node::new(inner, Style::column().width(width).shrink(0.0)).opacity(if done { 1.0 } else { seen });
        ui.add(inside, |ui| ui.with_scope(id, f));
    });
}

/// 蓝点：有新东西
pub fn dot(p: &mut Painter, c: Vec2, k: f32, pal: &Pal) {
    p.circle(c, 5.5 * k, pal.background);
    p.circle(c, 3.75 * k, pal.unread);
}

#[cfg(test)]
mod tests {
    use super::sprung;

    #[test]
    fn a_spring_starts_at_zero_overshoots_a_little_and_rests_at_one() {
        assert_eq!(sprung(0.0, 0.45, 0.18), 0.0);
        let top = (1..200).map(|i| sprung(i as f32 * 0.005, 0.45, 0.18)).fold(0.0, f32::max);
        assert!(top > 1.0 && top < 1.05, "{top}");
        assert!((sprung(0.45 * 2.4, 0.45, 0.18) - 1.0).abs() < 0.002);
    }
}
