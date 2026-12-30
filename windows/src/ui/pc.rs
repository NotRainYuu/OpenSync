//! 让它操控这台电脑：对话里的卡片、设置里的开关、问你的弹窗，和操作时屏幕上的光。
use synex_ui::prelude::*;

use super::App;
use super::browser::Work;
use super::cards::SHUT;
use super::composer::places;
use super::theme::{self, pal, pal_at};
use super::widgets::{Kind, Pill, column, fold, label, spring};
use crate::core::lang::tr;
use crate::core::store::PC;
use crate::core::{Card, ConnectorStatus, PcCard, PcStatus};
use crate::tf;

/// 屏幕边上的光有多宽
const GLOW: f32 = 14.0;

impl App {
    pub(super) fn pc_card(&mut self, ui: &mut Ui, item: &str, x: &PcCard, wide: f32) {
        let c = pal(ui);
        let id = Id::new("pc-card").with(item);
        let working = x.status == PcStatus::Working;
        // 审批卡片就在下面等着
        let waiting = self.store.state.run.waiting_item_id.as_deref();
        let nod = working && waiting.is_some_and(|w| self.store.state.items.iter().rev().any(|i| i.id == w && matches!(i.card, Some(Card::Approval(_)))));
        let state = match x.status {
            PcStatus::Working if nod => (tr("等你", "Your turn"), c.accent_text),
            PcStatus::Working => (tr("在操作", "Working"), c.text_secondary),
            PcStatus::Done => (tr("办完了", "Done"), c.text_secondary),
            PcStatus::Stopped => (tr("停了", "Stopped"), c.text_secondary),
        };
        let note = x.app.iter().chain([&x.host]).filter(|s| !s.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" · ");
        let work = Work { id, key: item, item, icon: icons::MONITOR, title: &x.title, note: &note, state, done: x.status == PcStatus::Done, over: !working, shot: x.shot.as_deref(), live: None, step: x.step.as_deref().filter(|_| working) };
        column().width(wide).show(ui, |ui| {
            self.work(ui, work, wide);
            fold(ui, id.with("stop"), working, false, SHUT, wide, |ui| {
                ui.space(12.0);
                if Pill::new(tr("停下", "Stop"), Kind::Grey).wide().height(34.0).id(id.with("halt")).show(ui).clicked() {
                    self.store.stop_pc();
                }
            });
        });
    }

    pub(super) fn pc_settings(&mut self, ui: &mut Ui) {
        let mut on = self.store.pc.allow;
        let linked = self.store.connector(PC).is_some_and(|c| c.status == ConnectorStatus::On);
        let note = if on && !linked { tr("还要在连接器里连上「这台电脑」才能用。", "Connect This PC under Connectors as well before it can be used.") } else { tr("看窗口、点按钮、整理文件。你一碰鼠标它就停手，按 Esc 马上停下。", "It sees windows, clicks buttons and sorts files. It pauses when you touch the mouse, and Esc stops it at once.") };
        if Switch::new(tr("让它操控这台电脑", "Let it use this PC")).description(note).id(Id::new("pc-allow")).show(ui, &mut on).changed() {
            self.store.allow_pc(on);
        }
        ui.space(4.0);
        let c = pal(ui);
        if !self.store.state.pc.away {
            column().gap(2.0).show(ui, |ui| {
                label(tr("上网查和在网站上办事", "Browsing and getting things done online"), theme::TEXT, 400, c.text).show(ui);
                label(tr("服务器就在这台电脑上，浏览器开在后台，看不到窗口。服务器搬到云上以后，这里和输入框旁边就能选在云端还是这台电脑做。", "The server is on this PC and the browser runs hidden in the background. Once the server moves to the cloud, you can choose cloud or this PC here and next to the message box."), theme::SMALL, 400, c.text_secondary).show(ui);
            });
            return;
        }
        let places = places();
        let mut i = places.iter().position(|p| p.0 == self.store.state.prefs.place).unwrap_or(0);
        column().gap(6.0).show(ui, |ui| {
            label(tr("上网查和在网站上办事", "Browsing and getting things done online"), theme::TEXT, 400, c.text).show(ui);
            if Segmented::new(places.map(|p| p.1)).label(tr("在哪里做", "Where it works")).fit().id(Id::new("place")).show(ui, &mut i).changed() {
                self.store.work_at(places[i].0);
            }
            label(places[i].2, theme::SMALL, 400, c.text_secondary).show(ui);
        });
    }

    /// 服务器要操控这台电脑，问坐在电脑前的人
    pub(super) fn pc_alert(&mut self, ui: &mut Ui) {
        let id = Id::new("pc-ask");
        let asking = self.store.pc.asking;
        // 窗口可能收着，或者被别的挡着。只在刚问的时候叫一次。不抢键盘：你正在别处打字，那一下回车不能算同意
        let w = ui.window_state();
        if asking && !ui.state::<bool>(id) && !(w.focused && !w.hidden && !crate::core::system::minimized()) {
            self.surface(ui, true);
        }
        ui.set_state(id, asking);
        if asking && self.rising.is_some() {
            return;
        }
        let mut open = asking;
        let nod = if matches!(self.store.state.prefs.mode.as_str(), "full" | "open") { tr("你选的权限是几乎不问，所以大多数事它会直接做。", "Your permission level rarely asks, so it does most things right away.") } else { tr("发送、付款、删除、运行命令，每次都先问你。", "It asks you first every time it sends, pays, deletes or runs a command.") };
        let text = tf!("它能看你开着的窗口、点按钮、打字、整理文件。\n\n{nod}你一碰鼠标它就停手，按 Esc 马上停下。随时能在设置里关掉。", "It can see your open windows, click buttons, type and sort files.\n\n{nod} It pauses when you touch the mouse, and Esc stops it at once. You can turn this off in Settings at any time.");
        let r = Alert::new(tf!("让 {} 操控这台电脑？", "Let {} use this PC?", self.store.display_name())).message(text).buttons(tr(["不允许", "允许"], ["Decline", "Allow"])).id(id).show(ui, &mut open);
        if asking && (r.is_some() || !open) {
            self.store.answer_pc(r == Some(1));
        }
    }

    /// 操作时屏幕四边亮着，上面一个小条。截图和录屏里没有它们，它自己也看不到
    pub(super) fn pc_glow(&mut self, ui: &mut Ui) {
        let id = Id::new("pc-glow");
        let on = self.store.pc.doing.is_some();
        let Some(k) = ui.presence(id, on, spring(0.45, 0.0)) else { return };
        let k = k.min(1.0);
        let paused = self.store.pc.paused;
        // 轮到你了：小条上写着要你做什么，看着哪个窗口都知道
        let yours = self.store.state.run.label.clone().filter(|_| self.store.state.run.yours);
        // 你在用电脑时暗下去：现在不是它在动
        let bright = k * ui.animate(id.with("paused"), if paused { 0.35 } else { 1.0 }, spring(0.4, 0.0));
        let light = pal_at(ui.theme().dark).accent_fill;
        // 四条边各是一层，中间不占地方，也不挡点击。这样开着就不会被截进图里
        let layer = |key: &'static str| DesktopLayer::new((id, key)).live_glass(true).screen(DesktopScreen::Pointer);
        for side in ["top", "bottom", "left", "right"] {
            layer(side).click_through(true).show(ui, |ui| {
                let (Vec2 { x: w, y: h }, g) = (ui.window_size(), GLOW);
                let (r, [a, b, c, d]) = match side {
                    "top" => (rect(0.0, 0.0, w, g), [vec2(0.0, 0.0), vec2(w, 0.0), vec2(w - g, g), vec2(g, g)]),
                    "bottom" => (rect(0.0, h - g, w, g), [vec2(0.0, h), vec2(w, h), vec2(w - g, h - g), vec2(g, h - g)]),
                    "left" => (rect(0.0, 0.0, g, h), [vec2(0.0, 0.0), vec2(0.0, h), vec2(g, h - g), vec2(g, g)]),
                    _ => (rect(w - g, 0.0, g, h), [vec2(w, 0.0), vec2(w, h), vec2(w - g, h - g), vec2(w - g, g)]),
                };
                ui.leaf(Node::new(id.with(side), Style::row().size(r.w, r.h)).overlay(Placement::At(vec2(r.x, r.y))).paint(move |p, _| {
                    // 最外面一道细线，往里慢慢淡掉
                    let mid = |out: Vec2, inn: Vec2, t: f32| out + (inn - out) * t;
                    let ring = [(0.0, 0.95), (0.16, 0.62), (0.45, 0.22), (1.0, 0.0)];
                    let points: Vec<(Vec2, Color)> = ring.iter().flat_map(|(t, v)| [(mid(a, d, *t), *v), (mid(b, c, *t), *v)]).map(|(q, v)| (q, light.with_alpha(v * bright))).collect();
                    p.mesh(&points, &[0, 1, 3, 0, 3, 2, 2, 3, 5, 2, 5, 4, 4, 5, 7, 4, 7, 6]);
                }));
            });
        }
        let stop = layer("pill").show(ui, |ui| {
            let c = pal_at(1.0);
            let w = ui.window_size().x;
            let wide = ui.rect_of(id.with("pill")).map_or(320.0, |r| r.w);
            let node = Node::new(id.with("pill"), Style::row().height(40.0).gap(8.0).padding((14.0, 0.0, 6.0, 0.0)))
                .overlay(Placement::At(vec2(((w - wide) * 0.5).round(), 12.0 - 10.0 * (1.0 - k))))
                .opacity(k)
                .paint(move |p, r| {
                    p.shadow(r, 20.0, Shadow::new(Color::BLACK.with_alpha(0.35), 18.0, 5.0));
                    p.rect(r, 20.0, c.bubble);
                    p.stroke(r, 20.0, 1.0, c.text.with_alpha(0.14));
                });
            ui.add(node, |ui| {
                ui.canvas(8.0, 8.0, Sense::NONE, move |p, r| p.circle(r.center(), 4.0, light.lerp(c.text_secondary, if paused { 1.0 } else { 0.0 })));
                let text = yours.unwrap_or_else(|| if paused { tr("你在用电脑，它先等着", "Waiting while you use the PC") } else { tr("它在操作这台电脑", "It is using this PC") }.into());
                label(text, 14.0, 500, c.text).show(ui);
                label(tr("· 按 Esc 停下", "· Esc to stop"), theme::SMALL, 400, c.text_secondary).show(ui);
                Pill::new(tr("停", "Stop"), Kind::Grey).height(28.0).name(tr("停下", "Stop")).id(id.with("halt")).show(ui).clicked()
            })
        });
        if stop {
            self.store.stop_pc();
        }
    }
}
