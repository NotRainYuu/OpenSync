//! 它做好的东西：对话里的卡片，和资料库里的「做好的东西」。
use synex_ui::prelude::*;

use super::App;
use super::cards::SHUT;
use super::chat::size_of;
use super::icons::TABLE;
use super::library::when;
use super::pages::Doomed;
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, empty, fold, group, label, round_button, row, row_button};
use crate::core::lang::tr;
use crate::core::store::Task;
use crate::core::*;
use crate::tf;

/// 图标和叫什么
fn face(kind: MadeKind) -> (Icon, &'static str) {
    match kind {
        MadeKind::App => (icons::WINDOW, tr("小工具", "Mini app")),
        MadeKind::Pdf => (icons::FILE_TEXT, "PDF"),
        MadeKind::Word => (icons::FILE_TEXT, tr("Word 文档", "Word document")),
        MadeKind::Sheet => (TABLE, tr("表格", "Spreadsheet")),
        MadeKind::Text => (icons::FILE_TEXT, tr("文字", "Text")),
        MadeKind::Audio => (icons::MUSIC, tr("声音", "Audio")),
        MadeKind::Other => (icons::FILE, tr("文件", "File")),
    }
}

fn tile(ui: &mut Ui, icon: Icon) {
    let c = pal(ui);
    ui.canvas(36.0, 36.0, Sense::NONE, move |p, r| {
        p.rect(r, 10.0, c.bubble_control);
        p.icon(icon, r.centered_square(18.0), c.text);
    });
}

impl App {
    fn copy_made(&mut self, ui: &mut Ui, url: String) {
        let here = super::settings::is_here(&url);
        ui.copy_text(url);
        ui.show_toast(Toast::success(tr("链接复制好了", "Link copied")).description(if here { tr("服务器在这台电脑上，这个链接只有这台电脑打得开。", "The server is on this PC, so the link only opens on this PC.") } else { tr("发到手机上，点开就能用。", "Send it to your phone and tap it to use it there.") }));
    }
    fn show_made(&mut self, ui: &mut Ui, p: &std::path::Path) {
        if p.exists() {
            (self.show_file)(p);
        } else {
            ui.show_toast(Toast::new(tr("文件已经不在那里了", "The file is no longer there")).description(tr("点「打开」会重新下载。", "Choose Open to download it again.")));
        }
    }

    pub(super) fn made_card(&mut self, ui: &mut Ui, item: &str, m: &Made, wide: f32) {
        let c = pal(ui);
        let id = Id::new("made").with(item);
        let gone = self.store.deleted.contains(&m.id);
        let (icon, kind) = face(m.kind);
        column().width(wide).show(ui, |ui| {
            row().gap(11.0).show(ui, |ui| {
                tile(ui, icon);
                column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    label(m.title.as_str(), theme::TEXT, 600, if gone { c.text_secondary } else { c.text }).show(ui);
                    let say = if gone { tr("已经删掉了", "Deleted").into() } else { format!("{kind} · {}", size_of(m.file.size)) };
                    let line = id.with("say");
                    ui.describe(line, Semantics::new(Role::Label, say.as_str()));
                    ui.text_node(line, Style::row(), TextSpec::new(say, theme::font(theme::SMALL, 400)), c.text_secondary);
                });
            });
            if let Some(n) = m.note.as_ref().filter(|n| !n.is_empty()) {
                ui.space(10.0);
                label(n.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
            }
            fold(ui, id.with("tools"), !gone, false, SHUT, wide, |ui| {
                row().gap(8.0).padding((0.0, 12.0, 0.0, 0.0)).show(ui, |ui| {
                    let busy = self.store.opening(m);
                    if Pill::new(if busy { tr("正在打开", "Opening") } else { tr("打开", "Open") }, Kind::Brick).busy(busy).grow().height(34.0).id(id.with("open")).name(tf!("打开：{}", "Open: {}", m.title)).show(ui).clicked() {
                        self.store.open_made(m);
                    }
                    if let Some(url) = self.store.made_link(m) {
                        if Pill::new(tr("复制链接", "Copy link"), Kind::Grey).height(34.0).id(id.with("copy")).show(ui).clicked() {
                            self.copy_made(ui, url);
                        }
                    } else if let Some(p) = self.store.made_file(m).cloned()
                        && Pill::new(tr("在文件夹里看", "Show in folder"), Kind::Grey).height(34.0).id(id.with("folder")).show(ui).clicked()
                    {
                        self.show_made(ui, &p);
                    }
                });
            });
        });
    }

    // ---------- 资料库里的那一段 ----------

    pub(super) fn made_list(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        label(tr("它替你做的小工具和文件。小工具在浏览器里打开，把链接发到手机上也能用。", "Mini apps and files it made for you. Mini apps open in your browser. Send the link to your phone to use them there too."), theme::TEXT, 400, c.text_secondary).styled(|s| s.margin(Edges::new(4.0, 0.0, 4.0, 6.0))).show(ui);
        let all = match &self.store.made {
            Task::Done(l) => l.clone(),
            Task::Failed(e) => {
                let e = e.clone();
                if empty(ui, icons::WARNING, tr("没读出来", "Could not load this"), &e, Some(tr("再试一次", "Try again"))) {
                    self.store.ask_made();
                }
                return;
            }
            _ => {
                row().justify(Justify::Center).padding((0.0, 48.0)).show(ui, |ui| Spinner::new().size(20.0).color(c.text_secondary).label(tr("正在读", "Loading")).show(ui));
                return;
            }
        };
        if all.is_empty() {
            empty(ui, icons::PACKAGE, tr("还没有做过东西", "Nothing made yet"), tr("在对话里说一声就行：「把这个月的开销做成表格」「做一个旅行记账的小工具」。", "Just ask in the chat: “Put this month’s spending in a spreadsheet” or “Make a mini app for travel costs”."), None);
            return;
        }
        let now = self.now();
        group(ui, |ui| {
            for m in &all {
                self.made_row(ui, m, now);
            }
        });
    }

    fn made_row(&mut self, ui: &mut Ui, m: &Made, now: Millis) {
        let c = pal(ui);
        let id = Id::new("made-row").with(&m.id);
        let (icon, kind) = face(m.kind);
        ui.add(Node::new(id, Style::row().padding((0.0, 0.0, 6.0, 0.0))), |ui| {
            let busy = self.store.opening(m);
            let r = row_button(ui, id.with("open"), &tf!("打开：{}", "Open: {}", m.title), Style::row().gap(12.0).padding((10.0, 9.0)).grow(1.0).min_width(0.0), 14.0, |ui| {
                tile(ui, icon);
                column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    label(m.title.as_str(), theme::TEXT, 500, c.text).ellipsis().show(ui);
                    let line = if busy { tr("正在打开", "Opening").into() } else { format!("{kind} · {} · {}", size_of(m.file.size), when(m.at, now)) };
                    label(line, theme::SMALL, 400, c.text_secondary).ellipsis().show(ui);
                });
            });
            if r.clicked() {
                self.store.open_made(m);
            }
            if let Some(url) = self.store.made_link(m) {
                if round_button(ui, id.with("copy"), icons::LINK, &tf!("复制链接：{}", "Copy link: {}", m.title), 32.0, 16.0, c.text_secondary).clicked() {
                    self.copy_made(ui, url);
                }
            } else if let Some(p) = self.store.made_file(m).cloned()
                && round_button(ui, id.with("folder"), icons::FOLDER_OPEN, &tf!("在文件夹里看：{}", "Show in folder: {}", m.title), 32.0, 16.0, c.text_secondary).clicked()
            {
                self.show_made(ui, &p);
            }
            if round_button(ui, id.with("delete"), icons::TRASH, &tf!("删掉：{}", "Delete: {}", m.title), 32.0, 16.0, c.text_secondary).clicked() {
                self.doom(Doomed::Made(m.id.clone(), m.title.clone()));
            }
        });
    }
}
