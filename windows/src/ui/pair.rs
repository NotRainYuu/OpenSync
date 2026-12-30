//! 还没有连上服务器时看到的那一页；以后也能从设置里打开它来换服务器。
use synex_ui::prelude::*;

use super::connect::{drawer, point};
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, fold, label, row, spring};
use super::{App, icons as service};
use crate::core::Link;
use crate::core::lang::tr;
use crate::core::store::Task;
use crate::tf;

impl App {
    /// 开始页：正在启动、连不上的原因、手动连接
    pub(super) fn start_page(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let (title, text, waiting) = match &self.store.link {
            Link::Starting => (tr("正在启动", "Starting"), tr("它住在这台电脑上，第一次要等几秒。", "It lives on this PC. The first start takes a few seconds.").to_string(), true),
            Link::Connecting | Link::Online => (tr("正在连接", "Connecting"), tr("马上就好。", "Almost there.").to_string(), true),
            Link::Offline(e) => (tr("连不上服务器", "Can’t reach the server"), tf!("{e}我会一直重试。", "{e} It keeps trying."), true),
            Link::Unpaired(e) => (tr("还没有连上", "Not connected yet"), e.clone(), false),
        };
        let place = Style::column().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).padding((0.0, theme::TITLE_BAR, 0.0, 0.0));
        // 放得下就在正中间，放不下能滚
        let tall = ui.window_size().y - theme::TITLE_BAR;
        let content = Style::column().align(Align::Center).justify(Justify::Center).min_height(tall).padding((20.0, 4.0, 20.0, 20.0));
        // 有背景时下面蒙着一层玻璃，要浮起来才在它上面
        let mut page = Node::new(Id::new("start"), place);
        if theme::has_picture() {
            page = page.raised();
        }
        ui.add(page, |ui| {
            ScrollArea::vertical().id(Id::new("start-scroll")).content(|_| content).styled(|s| s.width(Len::FULL).grow(1.0).min_height(0.0)).show(ui, |ui| {
            column().width(Len::FULL).max_width(360.0).align(Align::Center).gap(8.0).shrink(0.0).show(ui, |ui| {
                // 矮窗口里要填东西时，图标让出地方，按钮才露得全
                if !self.settings.manual || ui.window_size().y >= 640.0 {
                    let img = self.logo.clone();
                    ui.canvas(72.0, 72.0, Sense::NONE, move |p, r| p.image(&img, r, 72.0 * 0.224, Fit::Cover));
                    ui.space(10.0);
                }
                let id = Id::new("start-title");
                ui.describe(id, Semantics::new(Role::Alert, title));
                ui.add(Node::new(id, Style::row().gap(10.0)), |ui| {
                    if waiting {
                        Spinner::new().size(17.0).color(c.text_secondary).label(title).show(ui);
                    }
                    label(title, 20.0, 600, c.text).show(ui);
                });
                label(text, theme::TEXT, 400, c.text_secondary).text_align(TextAlign::Center).show(ui);
                ui.space(8.0);
                let stuck = !matches!(self.store.link, Link::Starting | Link::Connecting | Link::Online);
                row().gap(8.0).show(ui, |ui| {
                    if matches!(self.store.link, Link::Unpaired(_)) {
                        // 被别处取消了配对，再试也进不去，能做的是改用这台电脑上的
                        let text = if self.store.removed { tr("用这台电脑", "Use this PC") } else { tr("再试一次", "Try again") };
                        if Pill::new(text, Kind::Brick).height(36.0).show(ui).clicked() {
                            self.store.find_server();
                        }
                    } else if matches!(self.store.link, Link::Offline(_)) && self.store.elsewhere() && Pill::new(tr("改用这台电脑", "Use this PC"), Kind::Grey).height(36.0).show(ui).clicked() {
                        self.settings.unpairing = true;
                    }
                    if !self.settings.manual && Pill::new(tr("手动连接", "Connect by hand"), if stuck { Kind::Grey } else { Kind::Quiet }).height(36.0).show(ui).clicked() {
                        self.settings.manual = true;
                        ui.focus(Id::new("pair-address"));
                    }
                });
                let wide = ui.window_size().x.min(400.0) - 40.0;
                fold(ui, Id::new("manual"), self.settings.manual, true, spring(0.42, 0.0), wide, |ui| {
                    column().width(Len::FULL).padding((0.0, 10.0, 0.0, 0.0)).show(ui, |ui| self.pair_form(ui));
                });
            });
            });
        });
        self.unpair_alert(ui);
    }

    /// 改回本机之前问一次。开始页和设置里都用
    pub(super) fn unpair_alert(&mut self, ui: &mut Ui) {
        let back = Alert::new(tr("改回这台电脑？", "Switch back to this PC?"))
            .message(tr("会断开现在的服务器，改用这台电脑上的。那边的对话不会删。", "This disconnects from the current server and uses the one on this PC. The chat over there is not deleted."))
            .buttons(tr(["先不", "改回来"], ["Cancel", "Switch back"]))
            .id(Id::new("unpair"))
            .show(ui, &mut self.settings.unpairing);
        if back == Some(1) {
            self.store.unpair();
        }
    }

    /// 服务器不在这台电脑上：配对网页只有那边打得开，地址和码直接写在这里
    pub(super) fn phone_sheet(&mut self, ui: &mut Ui) {
        let mut open = self.settings.phone;
        drawer(ui, Id::new("phone-sheet"), &mut open, tr("在手机上打开", "Open on phone"), 360.0, |ui| {
            let c = pal(ui);
            match self.store.pair_code.clone() {
                Task::Done(p) => {
                    column().gap(10.0).align(Align::Center).show(ui, |ui| {
                        label(tr("打开 iPhone 上的 App，扫这个码。", "Open the app on your iPhone and scan this code."), theme::TEXT, 400, c.text).show(ui);
                        qr(ui, &p.qr);
                        label(tr("或者手动输入", "Or type it in"), theme::SMALL, 400, c.text_secondary).show(ui);
                        label(p.url.as_str(), theme::TEXT, 400, c.text).selectable().text_align(TextAlign::Center).show(ui);
                        label(format!("{} {}", &p.code[..p.code.len().min(3)], &p.code[p.code.len().min(3)..]), 30.0, 600, c.text).selectable().show(ui);
                        label(tr("10 分钟内有效，只能用一次。", "Works once, for the next 10 minutes."), theme::SMALL, 400, c.text_secondary).show(ui);
                    });
                }
                Task::Failed(e) => {
                    point(ui, icons::WARNING, &e, c.danger);
                    if Pill::new(tr("再试一次", "Try again"), Kind::Grey).show(ui).clicked() {
                        self.store.ask_pair_code();
                    }
                }
                _ => {
                    row().gap(10.0).justify(Justify::Center).min_height(120.0).show(ui, |ui| {
                        Spinner::new().size(17.0).color(c.text_secondary).label(tr("正在取配对码", "Getting a pairing code")).show(ui);
                    });
                }
            }
        });
        // 码用掉或者看完了就不留着
        if self.settings.phone && !open {
            self.store.pair_code = Task::Idle;
        }
        self.settings.phone &= open;
    }

    /// 地址和 6 位配对码
    fn pair_form(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let busy = self.store.pairing.busy();
        column().gap(12.0).width(Len::FULL).show(ui, |ui| {
            label(tr("在装了服务器的那台电脑上打开「在手机上打开」，照着填。", "On the computer that runs the server, choose “Open on phone” and enter what it shows."), theme::SMALL, 400, c.text_secondary).show(ui);
            TextField::new().label(tr("地址", "Address")).placeholder(tr("例如 192.168.1.8:8787", "For example: 192.168.1.8:8787")).enabled(!busy).id(Id::new("pair-address")).styled(|s| s.width(Len::FULL)).show(ui, &mut self.settings.address);
            let mut full = PinField::new(6).group(3).label(tr("配对码", "Pairing code")).enabled(!busy).id(Id::new("pair-code")).show(ui, &mut self.settings.code).submitted;
            if let Task::Failed(e) = &self.store.pairing {
                point(ui, icons::WARNING, e, c.danger);
            }
            let ok = !self.settings.address.trim().is_empty() && self.settings.code.trim().len() == 6;
            full |= Pill::new(if busy { tr("正在连接", "Connecting") } else { tr("连接", "Connect") }, Kind::Brick).busy(busy).enabled(ok).wide().height(38.0).id(Id::new("pair-go")).show(ui).clicked();
            if full && ok && !busy {
                self.store.pair(self.settings.address.trim(), self.settings.code.trim());
            }
        });
    }

    /// 从设置里换一个服务器
    pub(super) fn pair_sheet(&mut self, ui: &mut Ui) {
        if self.pairing && matches!(self.store.pairing, Task::Done(())) {
            self.pairing = false;
            self.store.pairing = Task::Idle;
            self.settings.code.clear();
            ui.show_toast(Toast::success(tr("连上了", "Connected")));
        }
        let mut open = self.pairing;
        drawer(ui, Id::new("pair-sheet"), &mut open, tr("连接别的服务器", "Connect to another server"), 400.0, |ui| self.pair_form(ui));
        self.pairing &= open;
    }
}

/// 白底黑块，深色下也扫得出来
fn qr(ui: &mut Ui, rows: &[String]) {
    if rows.is_empty() {
        return;
    }
    let rows = rows.to_vec();
    let resp = ui.canvas(208.0, 208.0, Sense::NONE, move |p, r| {
        p.rect(r, 14.0, Color::WHITE);
        let one = (r.w - 24.0) / rows.len() as f32;
        for (y, row) in rows.iter().enumerate() {
            // 连着的几格画成一条，中间才没有缝
            let mut x = 0;
            for run in row.as_bytes().chunk_by(|a, b| a == b) {
                if run[0] == b'1' {
                    p.rect(rect(r.x + 12.0 + x as f32 * one, r.y + 12.0 + y as f32 * one, run.len() as f32 * one, one + 0.3), 0.0, Color::BLACK);
                }
                x += run.len();
            }
        }
    });
    ui.describe(resp.id, Semantics::new(Role::Image, tr("配对二维码", "Pairing QR code")));
}

/// 应用自己的图标
pub fn logo() -> Image {
    service::app()
}
