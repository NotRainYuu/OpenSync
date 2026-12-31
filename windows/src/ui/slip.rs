//! 输入框上面的一张小条子：新版好了，或者用久了请你点颗星。不挡着说话，点一下就没了。
use synex_ui::prelude::*;

use super::App;
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, label, row, spring};
use crate::core::lang::{en, tr};
use crate::core::update::{self, REPO, Update};
use crate::core::{ItemKind, Link};
use crate::tf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slip {
    #[default]
    None,
    Update,
    Star,
}
#[derive(Default)]
pub struct Slips {
    now: Slip,
    /// 收起来的时候还要画着它
    last: Slip,
    /// 这一版你说了等会儿再换
    later: String,
}

impl App {
    /// 现在该不该有，是哪一张
    fn which_slip(&mut self, ui: &mut Ui) -> Slip {
        let s = &self.store;
        if let Update::Ready(r) = &s.update
            && r.version != self.slips.later
        {
            return Slip::Update;
        }
        if self.slips.now == Slip::Star {
            return Slip::Star;
        }
        // 挑你闲着的时候：看着对话、没有在办的事、刚答完一句、没有在打字
        let calm = s.link == Link::Online && !s.state.demo && s.state.ai.configured && !s.state.run.busy() && !s.state.run.yours && s.talk.is_none();
        let done = s.state.items.last().is_some_and(|i| i.kind == ItemKind::Agent && !i.streaming && i.error.is_none());
        let w = ui.window_state();
        if !(calm && done && self.input.text.trim().is_empty() && w.focused && !w.hidden) {
            return Slip::None;
        }
        let now = self.now();
        match &mut self.store.thanks {
            Some(t) => {
                t.seen(now);
                if t.due() {
                    t.asked();
                    return Slip::Star;
                }
                Slip::None
            }
            None => Slip::None,
        }
    }

    pub(super) fn slip(&mut self, ui: &mut Ui) {
        self.slips.now = self.which_slip(ui);
        if self.slips.now != Slip::None {
            self.slips.last = self.slips.now;
        }
        let id = Id::new("slip");
        let on = self.slips.now != Slip::None;
        let Some(k) = ui.presence(id.with("on"), on, spring(0.42, 0.1)) else { return };
        let c = pal(ui);
        let (title, text, no, yes) = match self.slips.last {
            Slip::Star => (
                tr("你用 OpenSync 有一阵子了，谢谢", "You’ve been using OpenSync for a while. Thank you.").to_string(),
                tr("它不收钱，是一个人做的。要是真的帮到了你，去 GitHub 点颗星，能让更多人看到它。没有也没关系，这句只问这一次。", "It’s free, and one person makes it. If it has really helped you, a star on GitHub helps other people find it. If not, that’s fine. This is the only time it asks.").to_string(),
                tr("不用了", "No thanks"),
                tr("去点颗星", "Star it on GitHub"),
            ),
            _ => {
                let r = match &self.store.update {
                    Update::Ready(r) => r.clone(),
                    _ => Default::default(),
                };
                let what = if en() { r.notes.en } else { r.notes.zh };
                // 你关掉了自动更新，就等你点
                let auto = *self.settings.auto_update.get_or_insert_with(update::auto);
                let when = if auto { tr("下次退出时会自己换上。", "It installs the next time you quit.") } else { "" };
                (tf!("新版 {} 好了", "Version {} is ready", r.version), if what.is_empty() { when.into() } else { format!("{what}{}{when}", if en() { " " } else { "" }).trim_end().to_string() }, tr("等会儿", "Later"), tr("现在换上", "Restart now"))
            }
        };
        let k = k.clamp(0.0, 1.0);
        let glass = theme::glass(c.composer, 0.72, ui.theme().dark);
        ui.describe(id, Semantics::new(Role::Alert, title.as_str()));
        let node = Node::new(id, Style::column().width(Len::FULL).gap(10.0).padding((16.0, 14.0, 12.0, 12.0))).raised().inert(!on).opacity(k).scale(0.96 + 0.04 * k).origin(0.5, 1.0).glass(Glass { shadow: 0.0, ..glass }, 20.0, GlassState { amount: k, touch: None });
        let (mut a, mut b) = (false, false);
        ui.add(node, |ui| {
            column().gap(3.0).show(ui, |ui| {
                label(title.as_str(), theme::TEXT, 600, c.text).show(ui);
                label(text.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
            });
            row().gap(8.0).justify(Justify::End).show(ui, |ui| {
                a = Pill::new(no, Kind::Quiet).id(id.with("no")).show(ui).clicked();
                b = Pill::new(yes, Kind::Brick).id(id.with("yes")).show(ui).clicked();
            });
        });
        if !on || !(a || b) {
            return;
        }
        match self.slips.now {
            Slip::Star => {
                self.slips.now = Slip::None;
                if b {
                    ui.open_url(REPO);
                }
            }
            _ if b => self.renew(ui),
            _ => {
                if let Update::Ready(r) = &self.store.update {
                    self.slips.later = r.version.clone();
                }
            }
        }
        // 上面的 which_slip 下一帧再看，星星那张不能又被它接着留下
        ui.request_repaint();
    }

    /// 退出，换好新版再打开
    pub(super) fn renew(&mut self, ui: &mut Ui) {
        update::again();
        ui.window_command(WindowCommand::Close);
    }
}
