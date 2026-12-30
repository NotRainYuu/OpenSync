//! 和它说话：输入框上方的通话条。窗口不在眼前，或者它在替你打电话时，屏幕上方有一个小条。
use std::f32::consts::TAU;

use synex_ui::prelude::*;

use super::cards::{SHUT, timer};
use super::connect::drawer;
use super::icons::{MIC_OFF, PHONE_DOWN};
use super::theme::{self, Pal, pal};
use super::widgets::{Kind, Pill, column, fold, label, number, row, spring};
use super::{App, Page};
use crate::core::lang::tr;
use crate::core::store::Store;
use crate::core::voice::bridge::Bridge;
use crate::core::voice::{self, Eye, Mood, Now, Share, Stage};
use crate::core::{CallApp, Card, CardAction};
use crate::tf;

/// 通话条上的圆按钮
const BUTTON: f32 = 38.0;
/// 说完以后那句话留多少秒
const LINGER: f32 = 6.0;
/// 小条上的字有多宽
const WORDS: f32 = 340.0;

#[derive(Default)]
pub struct Talk {
    /// 最后看到的样子。挂断以后收起来时还要画
    now: Now,
    note: String,
    /// 自己的样子
    face: Option<Image>,
    strip: Strip,
    /// 小条被拖开了多远
    moved: Vec2,
    no_voice: bool,
    no_eyes: bool,
    guide: bool,
    /// 共享菜单打开时看到的窗口
    windows: Option<Vec<Share>>,
}

/// 小条上写什么
#[derive(Clone, Default)]
struct Strip {
    /// 替你打的是哪个 App，卡片是哪一张。没有就是你和它在说
    call: Option<(CallApp, String)>,
    title: String,
    text: String,
    ink: Color,
    now: Now,
    level: f32,
}

impl CallApp {
    pub(super) fn icon(self) -> &'static str {
        match self {
            CallApp::Phone => "symbol:phone",
            CallApp::Whatsapp => "brand:whatsapp",
            CallApp::Wechat => "symbol:chat",
        }
    }
}

/// 通话了多久
fn clock(n: &Now) -> Option<String> {
    n.since.map(|s| timer(s.elapsed().as_secs_f64() * 1000.0))
}

/// 现在怎么样，几个字
fn state(n: &Now) -> &str {
    match (n.stage, n.mood) {
        (Stage::Dialing, _) => tr("正在接通", "Connecting"),
        (Stage::Lost, _) => tr("断了，正在重新接", "Dropped, reconnecting"),
        (Stage::Over, _) => tr("挂断了", "Call ended"),
        (_, Mood::Speaking) => tr("在说", "Speaking"),
        (_, Mood::Thinking) if !n.label.is_empty() => &n.label,
        (_, Mood::Thinking) => tr("在想", "Thinking"),
        _ if n.muted => tr("你静音了", "You are muted"),
        (_, Mood::Hearing) => tr("你在说", "Hearing you"),
        _ => tr("在听", "Listening"),
    }
}

/// 几行字幕。放不下时留最后几行，跟着往上走
fn caption(ui: &mut Ui, id: Id, text: &str, lines: usize, size: f32, ink: Color) {
    let wide = ui.rect_of(id).map_or(200.0, |r| r.w);
    let (most, need) = ((size * 1.4 * lines as f32).ceil(), ui.layout_text(&TextSpec::new(text, theme::font(size, 400)).wrap(), Some(wide)).size.y.ceil());
    let tall = ui.animate(id.with("tall"), need.min(most), SHUT);
    let up = ui.animate(id.with("up"), (need - most).max(0.0), SHUT);
    ui.add(Node::new(id, Style::column().width(Len::FULL).height(tall)).clip(0.0), |ui| {
        ui.add(Node::new(id.with("all"), Style::column().shrink(0.0)).offset(vec2(0.0, -up)), |ui| label(text, size, 400, ink).show(ui));
    });
}

/// 会动的圆：安静时不动，有声音就跟着起伏；在想时一道光绕着走
pub fn orb(ui: &mut Ui, id: Id, size: f32, n: &Now, level: f32) {
    let c = pal(ui);
    let still = ui.reduced_motion();
    let on = n.stage == Stage::On;
    let mine = on && n.mood == Mood::Speaking;
    let heard = on && n.mood == Mood::Hearing;
    let busy = n.stage == Stage::Dialing || n.stage == Stage::Lost || (on && n.mood == Mood::Thinking);
    let loud = if on && (mine || !n.muted) { level.clamp(0.0, 1.0) } else { 0.0 };
    let loud = ui.animate(id.with("loud"), loud, spring(0.16, 0.0)).clamp(0.0, 1.0);
    let think = ui.animate_bool(id.with("busy"), busy, Spring::SMOOTH).clamp(0.0, 1.0);
    let (core, light) = match () {
        _ if !on || (n.muted && !mine) => (c.text_secondary.lerp(c.composer, 0.45), c.text_secondary),
        _ if heard => (c.accent, c.user_text),
        _ => (c.accent, c.accent_edge.lighten(0.3)),
    };
    let core = ui.animate_color(id.with("core"), core, Spring::SMOOTH);
    let light = ui.animate_color(id.with("light"), light, Spring::SMOOTH);
    if on && !busy && loud < 0.02 {
        // 安静时不用一直画，隔一会儿看一眼有没有声音
        ui.request_repaint_after(0.06);
    } else if !still {
        ui.request_repaint_endless();
    }
    let time = if still { 0.0 } else { ui.time() };
    ui.canvas(size, size, Sense::NONE, move |p, r| {
        let (at, r) = (r.center(), size * 0.36);
        // 三层，越外面越淡，各转各的
        for (i, (grow, ink)) in [(0.34, core.with_alpha(0.22)), (0.17, core.with_alpha(0.45)), (0.0, core)].into_iter().enumerate() {
            let wave = |a: f32| {
                let t = (time * (1.1 + 0.5 * i as f64)).rem_euclid(TAU as f64 * 60.0) as f32;
                (a * 3.0 + t).sin() * 0.5 + (a * 2.0 - t * 1.3 + i as f32).sin() * 0.5
            };
            blob(p, at, |a| r * (1.0 + grow * (0.35 + 0.65 * loud) + 0.13 * loud * wave(a)), ink, if i == 2 { light.lerp(core, 0.45 - 0.35 * loud) } else { ink });
        }
        if think > 0.0 {
            let turn = (time * 1.2).rem_euclid(1.0) as f32 * TAU;
            p.arc(at, size * 0.47, 1.6, 0.0, TAU, light.fade(0.2 * think));
            p.arc(at, size * 0.47, 1.6, turn, TAU * 0.3, light.fade(think));
        }
    });
}

/// 边会起伏的圆，左上角亮一点，最外面一圈淡掉
fn blob(p: &mut Painter, at: Vec2, radius: impl Fn(f32) -> f32, ink: Color, light: Color) {
    const N: u32 = 64;
    let soft = 1.0 / p.scale_factor();
    let mut points = vec![(at, ink.lerp(light, 0.5))];
    let mut order = vec![];
    for i in 0..N {
        let a = i as f32 / N as f32 * TAU;
        let (d, r) = (Vec2::from_angle(a), radius(a));
        let ink = ink.lerp(light, (0.5 - 0.35 * (d.x + d.y)).clamp(0.0, 1.0));
        points.extend([(at + d * (r - soft * 0.5), ink), (at + d * (r + soft * 0.5), ink.with_alpha(0.0))]);
        let (a, b) = (1 + i * 2, 1 + (i + 1) % N * 2);
        order.extend([0, a, b, a, a + 1, b + 1, a, b + 1, b]);
    }
    p.mesh(&points, &order);
}

/// 通话条上的圆按钮。开着的反过来：底亮，图形暗
fn key(ui: &mut Ui, id: Id, icon: Icon, name: &str, size: f32, on: bool, red: bool) -> bool {
    knob(ui, id, icon, name, size, on, red).clicked()
}
fn knob(ui: &mut Ui, id: Id, icon: Icon, name: &str, size: f32, on: bool, red: bool) -> Response {
    let c = pal(ui);
    let resp = ui.interact(id, Sense::CLICK);
    ui.describe(id, Semantics::new(Role::Button, name));
    if resp.hovered {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let m = PressMotion::new(ui, &resp);
    let (fill, ink) = match (red, on) {
        (true, _) => (c.danger, c.background),
        (_, true) => (c.text, c.background),
        _ => (c.text.with_alpha(0.10), c.text),
    };
    let fill = ui.animate_color(id.with("fill"), fill, Spring::SMOOTH);
    let ink = ui.animate_color(id.with("ink"), ink, Spring::SMOOTH);
    let focus = resp.focus_visible;
    ui.leaf(Node::new(id, Style::row().size(size, size).shrink(0.0)).scale(m.scale).paint(move |p, r| {
        p.circle(r.center(), r.w * 0.5, fill);
        p.circle(r.center(), r.w * 0.5, ink.with_alpha(0.08 * m.hover + 0.06 * m.press));
        p.icon(icon, r.centered_square(size * 0.47), ink);
        if focus {
            focus_ring(p, r, r.w * 0.5, c.accent_text);
        }
    }));
    resp.tooltip(ui, name)
}

impl App {
    /// 每帧先看一眼：快捷键、通话说了什么、要不要带着装虚拟声卡
    pub(super) fn talk_news(&mut self, ui: &mut Ui) {
        if ui.shortcut(Modifiers { shift: true, ..Modifiers::COMMAND }, Key::Space) {
            self.toggle_talk(ui);
        }
        if ui.shortcut(Modifiers { shift: true, ..Modifiers::COMMAND }, Key::Char('s')) {
            self.show_and_talk(ui);
        }
        if let Some(t) = &self.store.talk {
            self.talk.now = t.now();
            let camera = self.talk.now.eye == Eye::Camera;
            self.talk.face = t.face().or(self.talk.face.take()).filter(|_| camera);
        }
        if std::mem::take(&mut self.store.no_cable) {
            self.auth.open = false;
            self.talk.guide = true;
            ui.show_window();
        }
        // 说完的那句话留一会儿就收
        if let Some(n) = self.store.bridge.as_ref().map(|b| b.now()).filter(|n| n.stage == Stage::Over) {
            let left = LINGER - n.end.map_or(LINGER, |e| e.elapsed().as_secs_f32());
            if left <= 0.0 || n.note().is_none() {
                self.store.bridge = None;
            } else {
                ui.request_repaint_after(left);
            }
        }
    }

    /// 开始说话，或者挂断
    pub(super) fn toggle_talk(&mut self, ui: &mut Ui) {
        ui.request_repaint();
        if self.store.talk.take().is_some() {
            return;
        }
        if self.store.bridge.is_some() {
            ui.show_toast(Toast::new(tr("它正在替你打电话，打完再和它说。", "It is on the phone for you. Talk to it after the call.")));
        } else if self.store.state.ai.voice {
            self.store.start_talk();
            self.open(Page::Chat);
        } else {
            self.talk.no_voice = true;
        }
    }

    /// 一下就开始：没在通话就先接通，然后给它看屏幕。已经在看就停下
    pub(super) fn show_and_talk(&mut self, ui: &mut Ui) {
        if self.store.talk.is_none() {
            self.toggle_talk(ui);
            self.talk.now = Now::default();
        }
        self.show_it(Eye::Screen);
        ui.request_repaint();
    }

    /// 共享屏幕的按钮：没在共享时先问共享哪个
    fn screen_key(&mut self, ui: &mut Ui, id: Id, n: &Now, size: f32) {
        let on = n.eye == Eye::Screen;
        let r = knob(ui, id, icons::MONITOR, if on { tr("停止共享屏幕", "Stop sharing") } else { tr("共享屏幕", "Share screen") }, size, on, false);
        if on {
            if r.clicked() {
                self.show_it(Eye::Screen);
            }
            return;
        }
        if !self.store.state.ai.sees {
            self.talk.no_eyes |= r.clicked();
            return;
        }
        let mut all = self.talk.windows.take();
        let real = self.store.is_real();
        let pick = Menu::new(&r).side(Side::Top).align_to(0.5).min_width(240.0).show(ui, |m| {
            let all = all.get_or_insert_with(|| if real { voice::shares() } else { vec![] });
            let mut pick = None;
            if m.item(tr("整个屏幕", "Whole screen")).icon(icons::MONITOR).description(tr("鼠标在哪个屏幕就看哪个", "It sees the screen your mouse is on")).clicked() {
                pick = Some(None);
            }
            if !all.is_empty() {
                m.separator();
                m.header(tr("只给它看一个窗口", "Show it one window only"));
            }
            for w in all.iter().take(10) {
                if m.item(w.title.as_str()).description(w.app.as_str()).clicked() {
                    pick = Some(Some(w.clone()));
                }
            }
            pick
        });
        // 关上以后再打开，重新看有哪些窗口
        self.talk.windows = if pick.is_some() { all } else { None };
        match (pick.flatten(), &self.store.talk) {
            (Some(Some(w)), Some(t)) => t.share(&w),
            (Some(None), Some(t)) => t.look(Eye::Screen),
            _ => {}
        }
    }

    /// 打开或者关掉摄像头、共享屏幕
    fn show_it(&mut self, eye: Eye) {
        let Some(t) = &self.store.talk else { return };
        if self.talk.now.eye == eye {
            t.look(Eye::Off);
        } else if self.store.state.ai.sees {
            t.look(eye);
        } else {
            self.talk.no_eyes = true;
        }
    }

    /// 输入框上方的通话条
    pub(super) fn talk_bar(&mut self, ui: &mut Ui) {
        let id = Id::new("talk");
        let on = self.store.talk.is_some();
        let Some(k) = ui.presence(id, on, SHUT) else {
            self.talk.face = None;
            return;
        };
        let k = k.clamp(0.0, 1.0);
        let c = pal(ui);
        let at = ui.rect_of(id).unwrap_or(rect(0.0, 0.0, 700.0, 72.0));
        let (wide, inner) = (at.w >= 560.0, at.w - 28.0);
        let glass = Glass { rim: 0.0, ..theme::glass(c.composer, 0.66, ui.theme().dark) };
        let (n, face) = (self.talk.now.clone(), self.talk.face.clone());
        let level = self.store.talk.as_ref().map_or(0.0, |t| t.level());
        // 从输入框后面升起来，对话跟着让
        let hold = Style::column().width(Len::FULL).height(at.h * k).margin(Edges::new(0.0, 0.0, 0.0, -8.0 * (1.0 - k))).justify(Justify::End);
        ui.add(Node::new(id.with("hold"), hold).inert(!on), |ui| {
            let node = Node::new(id, Style::column().width(Len::FULL).shrink(0.0).padding((14.0, 10.0)))
                .raised()
                .opacity(k)
                .glass(glass, 24.0, GlassState { amount: k, touch: None })
                .paint_over(move |p, r| p.stroke(r, 24.0, 1.0, c.composer_edge));
            ui.add(node, |ui| {
                row().gap(12.0).show(ui, |ui| {
                    orb(ui, id.with("orb"), 48.0, &n, level);
                    column().grow(1.0).min_width(0.0).min_height(62.0).justify(Justify::Center).show(ui, |ui| {
                        self.talk_state(ui, &n);
                        let (text, ink) = match () {
                            _ if n.mine && !n.me.is_empty() => (n.me.clone(), c.text),
                            _ if !n.you.is_empty() => (tf!("你：{}", "You: {}", n.you), c.text_secondary),
                            _ if n.stage != Stage::On => return,
                            _ if n.muted => (tr("点一下话筒，它就又听得到你。", "Unmute so it can hear you again.").into(), c.text_secondary),
                            _ => (tr("直接说就行，它说话时也可以打断。", "Just talk. You can interrupt it too.").into(), c.text_secondary),
                        };
                        caption(ui, id.with("words"), &text, 2, theme::TEXT, ink);
                    });
                    if n.eye == Eye::Camera {
                        ui.canvas(76.0, 57.0, Sense::NONE, move |p, r| {
                            p.rect(r, 12.0, c.bubble_control);
                            match &face {
                                Some(f) => p.image(f, r, 12.0, Fit::Cover),
                                None => p.icon(icons::VIDEO, r.centered_square(20.0), c.text_secondary),
                            }
                        });
                    }
                    if wide {
                        self.talk_keys(ui, &n, 8.0);
                    }
                });
                if !wide {
                    ui.space(8.0);
                    row().justify(Justify::Center).show(ui, |ui| self.talk_keys(ui, &n, 18.0));
                }
                // 听不见你，或者哪里不对
                let note = n.note();
                if let Some(t) = &note {
                    self.talk.note = t.clone();
                    ui.request_repaint_after(1.0);
                }
                fold(ui, id.with("note"), note.is_some(), false, SHUT, inner, |ui| {
                    row().gap(8.0).min_height(38.0).padding((0.0, 6.0, 0.0, 0.0)).show(ui, |ui| {
                        ui.icon_colored(icons::WARNING, 15.0, c.warning);
                        label(self.talk.note.as_str(), theme::SMALL, 400, c.text).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
                        if n.deaf.is_some() && Pill::new(tr("换一个麦克风", "Switch microphone"), Kind::Grey).height(28.0).id(id.with("mic")).show(ui).clicked() {
                            self.store.talk.iter().for_each(|t| t.next_mic());
                        }
                    });
                });
            });
        });
    }

    /// 「在听 · 0:32」，开着画面时说清给它看着什么
    fn talk_state(&self, ui: &mut Ui, n: &Now) {
        let c = pal(ui);
        let id = Id::new("talk-state");
        ui.describe(id, Semantics::new(Role::Alert, state(n)));
        ui.add(Node::new(id, Style::row().gap(6.0).height(20.0)), |ui| {
            label(state(n), theme::SMALL, 500, c.text).ellipsis().styled(|s| s.min_width(0.0).shrink(1.0)).show(ui);
            if let Some(t) = clock(n) {
                label(t, theme::SMALL, 400, c.text_secondary).show(ui);
                ui.request_repaint_after(0.5);
            }
            let seen = match n.eye {
                Eye::Off => return,
                Eye::Camera => (icons::VIDEO, tr("摄像头开着", "Camera is on").to_string()),
                Eye::Screen if !n.window.is_empty() => (icons::MONITOR, tf!("它看得到「{}」", "It sees “{}”", n.window)),
                Eye::Screen => (icons::MONITOR, tr("它看得到屏幕", "It sees your screen").into()),
            };
            ui.icon_colored(seen.0, 14.0, c.accent_text);
            label(seen.1, theme::SMALL, 500, c.accent_text).ellipsis().styled(|s| s.min_width(0.0).shrink(1.0)).show(ui);
        });
    }

    fn talk_keys(&mut self, ui: &mut Ui, n: &Now, gap: f32) {
        let id = Id::new("talk-key");
        row().gap(gap).shrink(0.0).show(ui, |ui| {
            let mic = if n.muted { (MIC_OFF, tr("取消静音", "Unmute")) } else { (icons::MIC, tr("静音", "Mute")) };
            if key(ui, id.with("mic"), mic.0, mic.1, BUTTON, n.muted, false) {
                self.store.talk.iter().for_each(|t| t.mute(!n.muted));
            }
            let on = n.eye == Eye::Camera;
            if key(ui, id.with("camera"), icons::VIDEO, if on { tr("关掉摄像头", "Turn camera off") } else { tr("打开摄像头", "Turn camera on") }, BUTTON, on, false) {
                self.show_it(Eye::Camera);
            }
            self.screen_key(ui, id.with("screen"), n, BUTTON);
            if key(ui, id.with("end"), PHONE_DOWN, tr("挂断", "Hang up"), BUTTON, false, true) {
                self.toggle_talk(ui);
            }
        });
    }

    // ---------- 小条 ----------

    /// 替你打电话时一直在屏幕上；和它说着话时，看不到通话条才出来
    pub(super) fn call_strips(&mut self, ui: &mut Ui) {
        let away = ui.window_state().hidden || !ui.window_state().focused;
        let (id, here) = (Id::new("call-strip"), Id::new("talk-strip"));
        let (calling, talking) = (self.store.bridge.is_some(), self.store.talk.is_some());
        let far = calling || (talking && away);
        let near = talking && !away && self.page != Page::Chat;
        if calling || talking {
            self.talk.strip = Strip::of(&self.store, &pal(ui)).unwrap_or_default();
        }
        if let Some(k) = ui.presence(here, near, SHUT) {
            let w = ui.window_size();
            let spot = vec2((w.x + theme::SIDEBAR * self.wide) * 0.5, w.y - 52.0 - 16.0);
            self.float(ui, here, near, k, spot);
        }
        if let Some(k) = ui.presence(id, far, SHUT) {
            // 它在操作电脑时，最上面是那个小条
            let y = ui.animate(id.with("y"), if self.store.pc.doing.is_some() { 62.0 } else { 12.0 }, spring(0.4, 0.0));
            // 浮着的玻璃看得到后面的桌面，也就不会被截进给它看的画面里
            DesktopLayer::new(id).live_glass(true).screen(DesktopScreen::Pointer).show(ui, |ui| {
                let spot = vec2(ui.window_size().x * 0.5, y);
                self.float(ui, id, far, k, spot);
            });
        }
    }

    /// `spot`：上边的中点。可以拖开
    fn float(&mut self, ui: &mut Ui, id: Id, on: bool, k: f32, spot: Vec2) {
        let c = pal(ui);
        let s = self.talk.strip.clone();
        let k = k.clamp(0.0, 1.0);
        let resp = ui.interact(id, Sense::CLICK | Sense::DRAG);
        ui.describe(id, Semantics::new(Role::Group, s.title.as_str()));
        self.talk.moved += resp.drag_delta;
        let size = ui.rect_of(id).map_or(vec2(500.0, 52.0), |r| r.size());
        let room = (ui.window_size() - size - Vec2::splat(8.0)).max(Vec2::splat(8.0));
        let from = spot - vec2(size.x * 0.5, 0.0);
        let at = (from + self.talk.moved).max(Vec2::splat(8.0)).min(room);
        if resp.dragged {
            self.talk.moved = at - from;
        }
        let glass = Glass { rim: 0.0, ..theme::glass(c.composer, 0.90, ui.theme().dark) };
        let node = Node::new(id, Style::row().gap(11.0).min_height(52.0).padding((11.0, 7.0, 9.0, 7.0)))
            .overlay(Placement::At(vec2(at.x.round(), at.y.round() - 10.0 * (1.0 - k))))
            .opacity(k)
            .inert(!on)
            .glass(glass, 26.0, GlassState { amount: k, touch: None })
            .paint_over(move |p, r| p.stroke(r, 26.0, 1.0, c.composer_edge));
        ui.add(node, |ui| {
            match &s.call {
                Some((app, _)) => {
                    let (dark, icon, lit) = (ui.theme().dark, app.icon(), ui.animate(id.with("lit"), s.level, spring(0.16, 0.0)).clamp(0.0, 1.0));
                    ui.canvas(30.0, 30.0, Sense::NONE, move |p, r| {
                        super::icons::draw(p, icon, r, dark);
                        p.stroke(r.expand(2.5), 9.0, 1.6, c.accent_text.fade(lit));
                    });
                    ui.request_repaint_after(0.06);
                }
                None => orb(ui, id.with("orb"), 34.0, &s.now, s.level),
            }
            column().width(if s.call.is_some() { WORDS } else { 176.0 }).gap(1.0).show(ui, |ui| {
                row().gap(6.0).show(ui, |ui| {
                    label(s.title.as_str(), theme::TINY, 400, c.text_secondary).ellipsis().styled(|s| s.min_width(0.0).shrink(1.0)).show(ui);
                    if let Some(t) = clock(&s.now) {
                        label(t, theme::TINY, 400, c.text_secondary).show(ui);
                        ui.request_repaint_after(0.5);
                    }
                });
                caption(ui, id.with("words"), &s.text, if s.call.is_some() { 2 } else { 1 }, 14.0, s.ink);
            });
            match &s.call {
                Some((_, item)) => row().gap(6.0).show(ui, |ui| {
                    if s.now.stage == Stage::Over {
                        return;
                    }
                    self.take_over_call(ui, id, item, 34.0);
                    if Pill::new(tr("停", "Stop"), Kind::Danger).height(34.0).id(id.with("stop")).show(ui).clicked() {
                        self.store.act(item, CardAction::Hangup);
                    }
                }),
                None => row().gap(6.0).show(ui, |ui| {
                    let n = &s.now;
                    // 给它看着什么，在这里也看得到，点一下就关
                    let seen = match n.eye {
                        // 在别的窗口里忽然想给它看，不用先回来
                        Eye::Off if self.store.state.ai.sees => {
                            if key(ui, id.with("show"), icons::MONITOR, tr("给它看这个屏幕", "Show it this screen"), 34.0, false, false) {
                                self.show_it(Eye::Screen);
                            }
                            None
                        }
                        Eye::Off => None,
                        Eye::Camera => Some((icons::VIDEO, tr("关掉摄像头", "Turn camera off"))),
                        Eye::Screen => Some((icons::MONITOR, tr("停止共享屏幕", "Stop sharing"))),
                    };
                    if let Some((icon, name)) = seen
                        && key(ui, id.with("eye"), icon, name, 34.0, true, false)
                    {
                        self.show_it(n.eye);
                    }
                    let mic = if n.muted { (MIC_OFF, tr("取消静音", "Unmute")) } else { (icons::MIC, tr("静音", "Mute")) };
                    if key(ui, id.with("mic"), mic.0, mic.1, 34.0, n.muted, false) {
                        self.store.talk.iter().for_each(|t| t.mute(!n.muted));
                    }
                    if key(ui, id.with("end"), PHONE_DOWN, tr("挂断", "Hang up"), 34.0, false, true) {
                        self.toggle_talk(ui);
                    }
                }),
            }
        });
        if resp.clicked() {
            ui.show_window();
            match &s.call {
                Some((_, item)) => self.show_item(item),
                None => self.open(Page::Chat),
            }
        }
    }

    /// 替你打电话时，换你自己说，再还给它
    pub(super) fn take_over_call(&mut self, ui: &mut Ui, id: Id, item: &str, height: f32) {
        let Some(b) = self.store.bridge.as_ref().filter(|b| b.bridge.as_ref().is_some_and(|x| x.item == item)) else { return };
        let n = b.now();
        if matches!(n.stage, Stage::On | Stage::Lost) && Pill::new(if n.taken { tr("让它说", "Let it talk") } else { tr("我来说", "I will talk") }, if n.taken { Kind::Brick } else { Kind::Grey }).height(height).id(id.with("take")).show(ui).clicked() {
            b.take(!n.taken);
        }
    }

    // ---------- 说明 ----------

    pub(super) fn call_dialogs(&mut self, ui: &mut Ui) {
        let go = |ui: &mut Ui, id: &str, title: &str, text: &str, yes: &str, open: &mut bool| Alert::new(title).message(text).buttons([tr("先不用", "Not now"), yes]).id(Id::new(id)).show(ui, open) == Some(1);
        let t = &mut self.talk;
        let key = go(ui, "no-voice", tr("还不能通话", "Calls are not ready yet"), tr("它听你说、念给你听，都要用 DeepSeek 的密钥。在设置里填上就能通话。", "Listening and speaking both need a DeepSeek API key. Add it in Settings to start calling."), tr("去填密钥", "Add API key"), &mut t.no_voice);
        let model = go(ui, "no-eyes", tr("它现在看不了画面", "It cannot see right now"), tr("正在用的模型只认字。在设置里换成 deepseek-flash，就能看摄像头和屏幕。", "The current model only reads text. Switch to deepseek-flash in Settings to let it see your camera and screen."), tr("去换", "Switch"), &mut t.no_eyes);
        if key || model {
            self.open_ai_settings();
        }

        let mut open = self.talk.guide;
        drawer(ui, Id::new("cable"), &mut open, tr("装一个虚拟声卡", "Install a virtual audio cable"), 440.0, |ui| {
            let c = pal(ui);
            column().gap(12.0).show(ui, |ui| {
                label(tr("它的声音要经过虚拟声卡，才能进到电话里。只用装一次。", "Its voice reaches the call through a virtual audio cable. You only install it once."), theme::TEXT, 400, c.text_secondary).show(ui);
                let steps = [
                    tr("打开官网，下载 VB-CABLE，把压缩包解开。", "Open the website, download VB-CABLE and unzip it."),
                    tr("右键 VBCABLE_Setup_x64，选「以管理员身份运行」，点 Install Driver，然后重启电脑。", "Right-click VBCABLE_Setup_x64, choose Run as administrator, click Install Driver, then restart the PC."),
                    tr("在 WhatsApp 或微信的通话设置里，把麦克风选成 CABLE Output。用「手机连接」的话，在 Windows 设置的「音量合成器」里给它选。", "In the call settings of WhatsApp or WeChat, set the microphone to CABLE Output. For Phone Link, set it in Windows Settings under Volume mixer."),
                ];
                for (i, t) in steps.iter().enumerate() {
                    number(ui, i + 1, t);
                }
                label(tr("装好以后电脑没声音了，就在右下角的喇叭那里选回原来的。", "If the PC goes silent afterwards, pick your usual speaker again from the speaker icon near the clock."), theme::SMALL, 400, c.text_secondary).show(ui);
                if Pill::new(tr("打开官网", "Open website"), Kind::Brick).icon(icons::EXTERNAL).wide().height(38.0).id(Id::new("cable-site")).show(ui).clicked() {
                    ui.open_url("https://vb-audio.com/Cable/");
                }
            });
        });
        self.talk.guide = open;
    }
}

impl Strip {
    fn of(store: &Store, c: &Pal) -> Option<Strip> {
        let call = store.bridge.as_ref().or(store.talk.as_ref())?;
        let (now, level) = (call.now(), call.level());
        let said = if now.mine { &now.me } else { &now.you };
        let Some(Bridge { item, app, name, .. }) = &call.bridge else {
            let text = now.note().unwrap_or_else(|| state(&now).into());
            return Some(Strip { call: None, title: tf!("和{}通话", "Call with {}", store.display_name()), text, ink: c.text, level, now });
        };
        // 现在要你做什么，服务器写在卡片上
        let guide = store.state.items.iter().rev().find(|i| i.id == *item).and_then(|i| if let Some(Card::Call(x)) = &i.card { Some(x.guide.as_str()) } else { None });
        let guide = guide.filter(|g| !g.is_empty());
        let text = match (now.note(), guide) {
            (Some(n), _) => n,
            _ if now.taken => tr("你在说，它听着", "You are talking, it listens").into(),
            _ if now.stage == Stage::Dialing => tf!("正在打开 {}", "Opening {}", app.title()),
            (_, Some(g)) => g.into(),
            _ if said.is_empty() && now.mood == Mood::Hearing => tr("对方在说", "They are talking").into(),
            _ if said.is_empty() => state(&now).into(),
            _ if !now.mine => tf!("对方：{said}", "Them: {said}"),
            _ => said.clone(),
        };
        let ink = if now.taken || (!now.mine && guide.is_none() && !said.is_empty()) { c.text_secondary } else { c.text };
        Some(Strip { call: Some((*app, item.clone())), title: format!("{} · {name}", app.title()), text, ink, level, now })
    }
}
