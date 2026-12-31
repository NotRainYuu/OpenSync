//! 它自己的两个文件：SOUL.md 是人设，MEMORY.md 是一直记着的事。看、改、在文件夹里找到它。
use synex_ui::prelude::*;

use super::connect::drawer;
use super::library::{when, within};
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, label, row};
use super::{App, text};
use crate::core::lang::tr;
use crate::core::store::Task;
use crate::core::{Millis, OwnFile};
use crate::tf;

#[derive(Default)]
pub struct Own {
    open: bool,
    which: OwnFile,
    editing: bool,
    /// 正在改的，和打开时的样子
    text: String,
    was: String,
}

/// 卡片的两头颜色：白字在上面都看得清
const SOUL: [Color; 2] = [Color::hex(0x8F5146), Color::hex(0x4C2B2E)];
const MEMORY: [Color; 2] = [Color::hex(0x1B7078), Color::hex(0x1C3F5E)];

/// 文件里的标题就是文件名，抽屉上已经写了
fn body(text: &str) -> &str {
    text.strip_prefix("# SOUL.md").or(text.strip_prefix("# MEMORY.md")).unwrap_or(text).trim_start()
}

impl App {
    /// 并排的两张卡片
    pub(super) fn own_cards(&mut self, ui: &mut Ui) {
        let now = self.now();
        let soul = self.store.state.soul.at;
        let memory = self.store.state.memories.iter().map(|m| m.at).fold(0.0, f64::max);
        row().gap(10.0).margin(Edges::new(0.0, 2.0, 0.0, 8.0)).show(ui, |ui| {
            for (which, name, file, icon, ink, at) in [
                (OwnFile::Soul, tr("人设", "Persona"), "SOUL.md", icons::HEART_FILLED, SOUL, soul),
                (OwnFile::Memory, tr("记忆", "Memory"), "MEMORY.md", icons::CHAT, MEMORY, memory),
            ] {
                if own_card(ui, name, file, icon, ink, at, now) {
                    self.open_own(which);
                }
            }
        });
    }
    pub(super) fn open_own(&mut self, which: OwnFile) {
        self.own = Own { open: true, which, ..Default::default() };
        self.store.ask_own();
    }

    pub(super) fn own_sheet(&mut self, ui: &mut Ui) {
        let mut open = self.own.open;
        let which = self.own.which;
        let now = self.now();
        drawer(ui, Id::new("own-sheet"), &mut open, which.name(), 560.0, |ui| {
            let c = pal(ui);
            let files = match &self.store.own {
                Task::Done(f) => f.clone(),
                Task::Failed(e) => {
                    label(e.as_str(), theme::TEXT, 400, c.text_secondary).show(ui);
                    return;
                }
                _ => {
                    row().justify(Justify::Center).padding((0.0, 48.0)).show(ui, |ui| Spinner::new().size(20.0).color(c.text_secondary).label(tr("正在读", "Loading")).show(ui));
                    return;
                }
            };
            let (content, at) = match which {
                OwnFile::Soul => (&files.soul.text, files.soul.at),
                OwnFile::Memory => (&files.memory.text, files.memory.at),
            };
            let note = match which {
                OwnFile::Soul => tr("它是什么性子、怎么待你。每次说话前都会看。相处久了它会自己改，改了会告诉你。你也随时能改。", "What it is like and how it treats you. It reads this before every reply. It may adjust it over time and tells you when it does. You can edit it too."),
                OwnFile::Memory => tr("它一直记着的事，每次说话前都会看。聊完它自己更新，可能会过时。一行一条，你随时能改。", "What it always keeps in mind. It reads this before every reply and updates it after you chat, so it can be out of date. One item per line, and you can edit anything."),
            };
            label(note, theme::SMALL, 400, c.text_secondary).show(ui);
            ui.space(10.0);
            if self.own.editing {
                TextArea::new().id(Id::new("own-text")).label(which.name()).rows(12, 16).autofocus().show(ui, &mut self.own.text);
                let (mut save, mut back, mut start) = (false, false, false);
                let old = which == OwnFile::Soul && files.soul.at > 0.0;
                ui.dialog_footer(|ui| {
                    if old {
                        start = Pill::new(tr("用回最初的", "Start over"), Kind::Quiet).grow().height(38.0).show(ui).clicked();
                    }
                    back = Pill::new(tr("不改了", "Cancel"), Kind::Quiet).grow().height(38.0).show(ui).clicked();
                    save = Pill::new(tr("存好", "Save"), Kind::Brick).enabled(!self.own.text.trim().is_empty() && self.own.text != self.own.was).grow().height(38.0).show(ui).clicked();
                });
                if save || start {
                    let text = if start { String::new() } else { self.own.text.trim().to_string() };
                    self.store.save_own(which, text, self.own.was.clone());
                }
                self.own.editing = !(save || back || start);
                return;
            }
            ScrollArea::vertical().id(Id::new("own-scroll")).styled(|s| s.width(Len::FULL).max_height(400.0)).show(ui, |ui| {
                column().width(Len::FULL).gap(8.0).show(ui, |ui| text::show(ui, body(content), None));
            });
            if at > 0.0 {
                ui.space(8.0);
                let day = within(when(at, now));
                let by = if which == OwnFile::Soul && files.soul.by == "it" { tf!("{day}它自己改的", "Changed by itself {day}") } else { tf!("{day}更新", "Updated {day}") };
                label(by, theme::SMALL, 400, c.text_secondary).show(ui);
            }
            // 文件在服务器那台电脑上，在别处就打不开
            let here = super::settings::is_here(self.store.server_url()) && !files.folder.is_empty();
            let (mut edit, mut show) = (false, false);
            ui.dialog_footer(|ui| {
                if here {
                    show = Pill::new(tr("在文件夹里看", "Show in folder"), Kind::Quiet).grow().height(38.0).show(ui).clicked();
                }
                edit = Pill::new(tr("改一下", "Edit"), Kind::Grey).grow().height(38.0).show(ui).clicked();
            });
            if show {
                (self.show_file)(&std::path::Path::new(&files.folder).join(which.name()));
            }
            if edit {
                self.own.text = content.clone();
                self.own.was = content.clone();
                self.own.editing = true;
            }
        });
        self.own.open &= open;
        if !self.own.open {
            self.own.editing = false;
        }
    }
}

fn own_card(ui: &mut Ui, name: &str, file: &str, icon: Icon, ink: [Color; 2], at: Millis, now: Millis) -> bool {
    let id = Id::new("own-card").with(file);
    let day = if at > 0.0 { when(at, now) } else { tr("还没改过", "Not changed yet").into() };
    let resp = ui.interact(id, Sense::CLICK);
    ui.describe(id, Semantics::new(Role::Button, tf!("{name}，{file}", "{name}, {file}")));
    if resp.hovered {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let (m, focus, c) = (PressMotion::new(ui, &resp), resp.focus_visible, pal(ui));
    let node = Node::new(id, Style::column().grow(1.0).min_width(0.0).height(112.0).padding((16.0, 14.0)))
        .scale(m.scale)
        .paint(move |p, r| {
            p.rect(r, 20.0, Fill::Linear { from: ink[0].lighten(0.06 * m.hover), to: ink[1], angle: 0.9 });
            p.icon(icon, rect(r.right() - 40.0, r.bottom() - 38.0, 22.0, 22.0), Color::WHITE.with_alpha(0.7));
        })
        .paint_over(move |p, r| {
            if focus {
                focus_ring(p, r, 20.0, c.accent_text);
            }
        });
    ui.add(node, |ui| {
        let soft = Color::WHITE.with_alpha(0.86);
        label(name, 17.0, 600, Color::WHITE).ellipsis().show(ui);
        label(file, theme::SMALL, 400, soft).ellipsis().show(ui);
        ui.spacer();
        label(day, theme::SMALL, 400, soft).ellipsis().show(ui);
    });
    resp.clicked()
}
