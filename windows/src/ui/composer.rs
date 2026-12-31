//! 输入框和它上方的提示条。
use std::path::Path;

use synex_ui::prelude::*;

use super::theme::{self, pal};
use super::widgets::{column, label, round_button, row, spring};
use super::{App, clipboard};
use crate::core::lang::tr;
use crate::core::store::{Draft, mime_of};
use crate::core::voice::Stage;
use crate::core::{Link, system};
use crate::tf;

const HEIGHT: f32 = 42.0;

/// 上网查和在网站上办事，可以在哪里做
pub fn places() -> [(&'static str, &'static str, &'static str, Icon); 3] {
    [
        ("auto", tr("自动", "Auto"), tr("平常在云端；要用到这台电脑时才在这里做", "In the cloud, here only when needed"), icons::SPARKLES),
        ("cloud", tr("云端", "Cloud"), tr("电脑关着也接着做，不动这台电脑", "Keeps going with the PC off, leaves this PC alone"), icons::CLOUD),
        ("pc", tr("这台电脑", "This PC"), tr("在后台开浏览器，看不到窗口，用你这里的网络", "Runs a hidden browser here, on your network"), icons::MONITOR),
    ]
}

#[derive(Default)]
pub struct Composer {
    pub text: String,
    pub files: Vec<Draft>,
    /// 等输入框真的拿到焦点再打开语音输入
    voice: Option<u8>,
    /// 整个下方区域有多高，对话要让出来
    pub height: f32,
}

pub fn field_id() -> Id {
    Id::new("composer-text")
}
pub(super) fn capsule_id() -> Id {
    Id::new("composer")
}

impl App {
    pub(super) fn attach(&mut self, ui: &mut Ui, files: impl IntoIterator<Item = impl AsRef<Path>>) {
        for f in files {
            let path = f.as_ref().to_path_buf();
            if path.is_dir() {
                ui.show_toast(Toast::warning(tr("文件夹发不了，选里面的文件试试。", "Folders cannot be sent. Pick the files inside.")));
                continue;
            }
            if self.input.files.len() >= 10 {
                ui.show_toast(Toast::warning(tr("一次最多带 10 个文件。", "Up to 10 files at a time.")));
                break;
            }
            let name = path.file_name().map_or_else(|| tr("文件", "File").into(), |n| n.to_string_lossy().into_owned());
            if !self.input.files.iter().any(|d| d.path == path) {
                self.input.files.push(Draft { name, mime: mime_of(&path).into(), path });
            }
        }
        ui.focus(field_id());
        ui.request_repaint();
    }

    fn submit(&mut self, ui: &mut Ui) {
        if self.input.text.trim().is_empty() && self.input.files.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.input.text);
        // 正在说话时，打的字和说的一样
        if self.input.files.is_empty()
            && let Some(t) = self.store.talk.as_ref().filter(|t| t.now().stage == Stage::On)
        {
            return t.text(&text);
        }
        let files = std::mem::take(&mut self.input.files);
        let from = ui.rect_of(capsule_id()).unwrap_or_default();
        let field = ui.rect_of(field_id()).unwrap_or(from);
        self.send(ui, &text, files, from, vec2(field.x + 8.0, field.y + 10.5));
    }

    /// 放在对话下面。返回它盖住了多高
    pub(super) fn composer(&mut self, ui: &mut Ui) {
        let id = Id::new("composer-area");
        if let Some(r) = ui.rect_of(id) {
            self.input.height = r.h;
        }
        // 文件拖进来、粘贴图片
        let dropped = ui.dropped_files().to_vec();
        if !dropped.is_empty() {
            self.attach(ui, dropped);
        }
        if let Some(files) = ui.file_dialog_result(id) {
            self.attach(ui, files);
        }
        if ui.has_focus(field_id()) && clipboard::has_files() && ui.consume_key(Modifiers::COMMAND, Key::Char('v')) {
            self.pasted.ask(ui.waker());
        }
        if let Some(files) = self.pasted.take() {
            self.attach(ui, files);
        }

        let c = pal(ui);
        let hover = ui.files_hovering();
        let style = Style::column().absolute(Some(0.0), None, Some(0.0), Some(0.0)).padding((16.0, 0.0, 16.0, 16.0)).align(Align::Center);
        ui.add(Node::new(id, style), |ui| {
            column().width(Len::FULL).max_width(theme::COLUMN).gap(8.0).show(ui, |ui| {
                self.slip(ui);
                self.strip(ui);
                self.talk_bar(ui);
                self.capsule(ui, hover);
            });
        });
        if hover {
            ui.request_repaint();
            let id = Id::new("drop");
            ui.leaf(Node::new(id, Style::row().absolute(Some(10.0), Some(10.0), Some(10.0), Some(10.0))).raised().inert(true).paint(move |p, r| {
                p.rect(r, 22.0, c.background.with_alpha(0.72));
                super::widgets::dashed(p, r, 22.0, 1.5, c.accent_text);
                p.text_centered(&TextSpec::new(tr("松手就带上这个文件", "Drop to attach"), theme::font(17.0, 500)), r, c.text);
            }));
        }
    }

    /// 输入框上方的一行：断线、演示模式。没接 AI 时对话里自己有入口
    fn strip(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let demo = self.store.state.demo;
        let (text, action): (&str, Option<&str>) = match &self.store.link {
            Link::Offline(_) => (tr("和服务器断开了，正在重新连", "Lost the server, reconnecting"), None),
            Link::Connecting | Link::Starting => (tr("正在连接服务器", "Connecting to server"), None),
            _ if demo => (tr("演示模式，没有接真的 AI", "Demo mode, no real AI yet"), Some(tr("接上 AI", "Connect AI"))),
            _ => return,
        };
        let waiting = !matches!(self.store.link, Link::Online | Link::Unpaired(_));
        let id = ui.make_id("strip");
        ui.describe(id, Semantics::new(Role::Alert, text));
        let glass = theme::glass(c.composer, 0.62, ui.theme().dark);
        let style = Style::row().justify(Justify::Center).align_self(Align::Center).gap(4.0).height(30.0).padding((12.0, 0.0, if action.is_some() { 2.0 } else { 12.0 }, 0.0));
        ui.add(Node::new(id, style).raised().glass(Glass { shadow: 0.0, ..glass }, 15.0, GlassState::default()), |ui| {
            if waiting {
                Spinner::new().size(12.0).color(c.text_secondary).label(tr("正在连接", "Connecting")).show(ui);
                ui.space(3.0);
            }
            label(text, theme::TINY, 400, c.text_secondary).ellipsis().show(ui);
            if let Some(a) = action {
                let id = Id::new("strip-ai");
                let resp = ui.interact(id, Sense::CLICK);
                ui.describe(id, Semantics::new(Role::Button, a));
                if resp.hovered {
                    ui.set_cursor(CursorIcon::Pointer);
                }
                let m = PressMotion::new(ui, &resp);
                let focus = resp.focus_visible;
                let node = Node::new(id, Style::row().height(28.0).padding((10.0, 0.0))).paint(move |p, r| {
                    p.rect(r.expand2(0.0, -2.0), 13.0, c.text.with_alpha(0.08 * m.hover + 0.05 * m.press));
                    if focus {
                        focus_ring(p, r.expand(-3.0), 13.0, c.accent_text);
                    }
                });
                ui.add(node, |ui| label(a, theme::TINY, 600, c.accent_text).show(ui));
                if resp.clicked() {
                    self.open_ai_settings();
                }
            }
        });
    }

    fn capsule(&mut self, ui: &mut Ui, hover: bool) {
        let c = pal(ui);
        let dark = ui.theme().dark;
        let id = capsule_id();
        let has = !self.input.files.is_empty();
        let tall = ui.rect_of(id).map_or(HEIGHT, |r| r.h);
        let radius = (tall * 0.5).min(HEIGHT * 0.5);
        let glass = Glass { rim: 0.0, ..theme::glass(c.composer, 0.60, dark) };
        let lit = ui.animate_bool(id.with("lit"), hover, Spring::SMOOTH).clamp(0.0, 1.0);
        let edge = c.composer_edge.lerp(c.accent_text, lit);
        let node = Node::new(id, Style::column().width(Len::FULL)).raised().glass(glass, radius, GlassState::default()).paint_over(move |p, r| {
            p.stroke(r, radius, 1.0, edge);
        });
        ui.add(node, |ui| {
            if has {
                self.chips(ui);
            }
            Container::new(Style::row().align(Align::End).padding((6.0, 5.0)).min_height(HEIGHT)).show(ui, |ui| {
                let plus = round_button(ui, Id::new("attach"), icons::PLUS, tr("添加文件", "Add files"), 32.0, 20.0, c.text);
                if plus.clicked() {
                    ui.open_file_dialog(Id::new("composer-area"), FileDialog::open().multiple());
                }
                self.place_button(ui);
                self.mode_button(ui);
                self.field(ui);
                self.show_button(ui);
                self.call_button(ui);
                self.action(ui);
            });
        });
    }

    fn field(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let style = Style::column().grow(1.0).min_width(0.0).justify(Justify::Center);
        // 外面的玻璃胶囊就是它的样子
        let r = Container::new(style).show(ui, |ui| {
            ui.with_theme(
                move |t| (t.focus, t.text_tertiary) = (c.cursor, c.placeholder),
                |ui| {
                    TextArea::new()
                        .id(field_id())
                        .bare()
                        .placeholder(tr("发消息", "Message"))
                        .rows(1, 8)
                        .submit_on_enter()
                        .font(theme::font(theme::TEXT, 400))
                        .show(ui, &mut self.input.text)
                },
            )
        });
        if r.submitted {
            self.submit(ui);
        }
        if let Some(n) = &mut self.input.voice {
            // 焦点要到下一帧才到位，早了 Win+H 会找不到输入框
            if ui.has_focus(field_id()) && *n == 0 {
                self.input.voice = None;
                (self.voice)();
            } else {
                *n = n.saturating_sub(1);
                ui.request_repaint();
            }
        }
    }

    /// 在哪里做事：云端还是这台电脑。服务器就在这台电脑上时没得选，不出现
    fn place_button(&mut self, ui: &mut Ui) {
        let id = Id::new("work-place");
        let Some(k) = ui.presence(id, self.store.state.pc.away, spring(0.34, 0.0)) else { return };
        let c = pal(ui);
        let now = self.store.state.prefs.place.clone();
        let (icon, name) = match now.as_str() {
            "cloud" => (icons::CLOUD, tr("云端", "Cloud")),
            "pc" => (icons::MONITOR, tr("这台电脑", "This PC")),
            _ => (icons::SPARKLES, tr("自动", "Auto")),
        };
        let wide = ui.rect_of(capsule_id()).is_none_or(|r| r.w >= 520.0);
        let resp = ui.interact(id, Sense::CLICK);
        ui.describe(id, Semantics::new(Role::Button, tr("在哪里做事", "Where it works")).value(name));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let focus = resp.focus_visible;
        let spec = TextSpec::new(name, theme::font(theme::SMALL, 500));
        let text = if wide { ui.layout_text(&spec, None).size.x.ceil() + 5.0 } else { 0.0 };
        let w = ui.animate(id.with("w"), if wide { text + 37.0 } else { 32.0 }, spring(0.34, 0.0));
        let node = Node::new(id, Style::row().size((w * k).max(0.0), 32.0).shrink(0.0)).scale(m.scale).opacity(k.clamp(0.0, 1.0)).clip(16.0).paint(move |p, r| {
            let pill = r.expand2(0.0, -2.0);
            p.rect(pill, 14.0, c.text.with_alpha(0.07 + 0.06 * m.hover + 0.05 * m.press));
            p.icon(icon, Rect::from_center_size(vec2(r.x + 16.0, r.center().y), Vec2::splat(16.0)), c.text);
            if wide {
                let l = p.layout_text(&spec, None);
                p.text(&l, vec2(r.x + 28.0, r.center().y - l.size.y * 0.5), c.text);
            }
            if focus {
                focus_ring(p, pill, 14.0, c.accent_text);
            }
        });
        ui.leaf(node);
        let pick = Menu::new(&resp).side(Side::Top).align_to(0.0).min_width(280.0).show(ui, |menu| {
            let mut to = None;
            for (key, name, note, icon) in places() {
                let mut at = now.as_str();
                if menu.radio(name, &mut at, key).icon(icon).description(note).clicked() {
                    to = Some(key);
                }
            }
            to
        });
        if let Some(p) = pick.flatten() {
            self.store.work_at(p);
        }
    }

    /// 和它通话。打着字、正说着的时候收起来
    fn call_button(&mut self, ui: &mut Ui) {
        let id = Id::new("talk-start");
        let on = self.store.talk.is_none() && self.input.text.trim().is_empty() && self.input.files.is_empty();
        let Some(k) = ui.presence(id, on, spring(0.34, 0.0)) else { return };
        let ink = pal(ui).text;
        ui.add(Node::new(id.with("room"), Style::row().width(34.0 * k.max(0.0))).opacity(k.clamp(0.0, 1.0)).inert(!on), |ui| {
            if round_button(ui, id, icons::PHONE, tr("和它通话", "Call it"), 32.0, 18.0, ink).clicked() {
                self.toggle_talk(ui);
            }
        });
    }
    /// 给它看着屏幕说。窄的时候收起来，通话条上还有
    fn show_button(&mut self, ui: &mut Ui) {
        let id = Id::new("talk-show");
        let room = ui.rect_of(capsule_id()).is_none_or(|r| r.w >= 520.0);
        let on = room && self.store.state.ai.voice && self.store.state.ai.sees && self.store.talk.is_none() && self.input.text.trim().is_empty() && self.input.files.is_empty();
        let Some(k) = ui.presence(id, on, spring(0.34, 0.0)) else { return };
        let ink = pal(ui).text;
        ui.add(Node::new(id.with("room"), Style::row().width(34.0 * k.max(0.0))).opacity(k.clamp(0.0, 1.0)).inert(!on), |ui| {
            if round_button(ui, id, icons::MONITOR, tr("给它看屏幕，边看边说", "Share your screen and talk"), 32.0, 18.0, ink).clicked() {
                self.show_and_talk(ui);
            }
        });
    }

    /// 右边的按钮：话筒、发送、停止是同一个，互相变形
    fn action(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let id = Id::new("composer-action");
        let filled = !self.input.text.trim().is_empty() || !self.input.files.is_empty();
        let busy = self.store.state.run.busy();
        let (mode, name) = if filled { (1, tr("发送", "Send")) } else if busy { (2, tr("停止", "Stop")) } else { (0, tr("语音输入", "Voice typing")) };
        // 正说着，话筒已经开着了
        if mode == 0 && self.store.talk.is_some() {
            return;
        }
        let resp = ui.interact(id, Sense::CLICK);
        ui.describe(id, Semantics::new(Role::Button, name));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let s = spring(0.34, 0.15);
        let k = [0, 1, 2].map(|i| ui.animate_bool(id.with(("mode", i)), mode == i, s).clamp(0.0, 1.1));
        let focus = resp.focus_visible;
        let node = Node::new(id, Style::row().size(32.0, 32.0).shrink(0.0)).scale(m.scale).paint(move |p, r| {
            let at = r.center();
            p.circle(at, 16.0, c.text.with_alpha((0.08 * m.hover + 0.05 * m.press) * (1.0 - k[1].min(1.0))));
            p.circle(at, 16.0 * (0.55 + 0.45 * k[1]), c.accent.lighten(0.06 * m.hover).fade(k[1].min(1.0)));
            p.circle(at, 16.0 * (0.55 + 0.45 * k[2]), c.bubble_control.fade(k[2].min(1.0)));
            let glyph = |p: &mut Painter, i: Icon, k: f32, size: f32, ink: Color, turn: f32| {
                if k > 0.01 {
                    let sq = Rect::from_center_size(at, Vec2::splat(size * (0.5 + 0.5 * k)));
                    p.icon_rotated(i, sq, ink.fade(k.min(1.0)), turn * (1.0 - k));
                }
            };
            glyph(p, icons::MIC, k[0], 20.0, c.text, 0.0);
            glyph(p, icons::ARROW_UP, k[1], 19.0, c.user_text, 0.9);
            if k[2] > 0.01 {
                p.rect(Rect::from_center_size(at, Vec2::splat(11.0 * k[2])), 2.5, c.text.fade(k[2].min(1.0)));
            }
            if focus {
                focus_ring(p, r.expand(-3.0), 16.0, c.accent_text);
            }
        });
        ui.leaf(node);
        let resp = resp.tooltip(ui, name);
        if resp.clicked() {
            match mode {
                1 => self.submit(ui),
                2 => self.store.stop_run(),
                _ => {
                    ui.focus(field_id());
                    self.input.voice = Some(3);
                    ui.request_repaint();
                }
            }
        }
    }

    fn chips(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let mut gone = None;
        row().wrap().gap(6.0).padding((10.0, 10.0, 10.0, 2.0)).show(ui, |ui| {
            for (i, f) in self.input.files.iter().enumerate() {
                ui.push_id(&f.path, |ui| {
                    let id = ui.make_id("chip");
                    let style = Style::row().gap(6.0).height(30.0).padding((10.0, 0.0, 2.0, 0.0)).max_width(240.0);
                    ui.add(Node::new(id, style).paint(move |p, r| p.rect(r, 15.0, c.bubble_control)), |ui| {
                        let picture = f.mime.starts_with("image/");
                        ui.icon_colored(if picture { icons::IMAGE } else { icons::FILE }, 15.0, c.text_secondary);
                        label(f.name.as_str(), theme::SMALL, 400, c.text).ellipsis().styled(|s| s.min_width(0.0).shrink(1.0)).show(ui);
                        let x = ui.make_id("remove");
                        if round_button(ui, x, icons::CLOSE, &tf!("去掉 {}", "Remove {}", f.name), 28.0, 13.0, c.text_secondary).clicked() {
                            gone = Some(i);
                        }
                    });
                });
            }
        });
        if let Some(i) = gone {
            self.input.files.remove(i);
            ui.focus(field_id());
        }
    }
}

/// 打开 Windows 的语音输入
pub fn dictate() {
    system::voice_typing();
}
