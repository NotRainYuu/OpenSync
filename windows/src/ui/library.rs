//! 资料库：一页一件事，聊着聊着它自己整理；还有它一直记着的几句话，和它做好的东西（在 `made.rs`）。
use synex_ui::prelude::*;

use super::connect::drawer;
use super::pages::Doomed;
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, empty, group, label, row, row_button, section};
use super::{App, Page, text};
use crate::core::lang::{en, plural, tr};
use crate::core::store::Task;
use crate::core::system::{local, month};
use crate::core::{Entry, Millis};
use crate::tf;

/// 存的字（两种语言都存中文的）、英文、图标
const KINDS: [(&str, &str, Icon); 6] = [("人", "People", icons::USER), ("项目", "Projects", icons::FOLDER), ("事情", "Tasks", icons::CHECK), ("地点", "Places", icons::MAP_PIN), ("喜好", "Likes", icons::HEART), ("资料", "Notes", icons::FILE_TEXT)];

#[derive(Default)]
pub struct Library {
    /// 0 资料库，1 一直记着的，2 做好的东西
    pub tab: usize,
    search: String,
    /// 打开着哪一页
    open: bool,
    at: Entry,
    editing: bool,
    /// 上一次看这页时问过没有
    asked: bool,
    asked_made: bool,
}

fn icon_of(kind: &str) -> Icon {
    KINDS.iter().find(|k| k.0 == kind).map_or(icons::FILE_TEXT, |k| k.2)
}
/// 这一类叫什么。不认识的照写
fn name_of(kind: &str) -> &str {
    KINDS.iter().find(|k| k.0 == kind).map_or(kind, |k| tr(k.0, k.1))
}
/// 哪天改的：「今天」「昨天」「12 月 20 日」
pub(super) fn when(at: Millis, now: Millis) -> String {
    let (a, n) = (local(at), local(now));
    match (a.year == n.year, a.month == n.month, n.day as i32 - a.day as i32) {
        (true, true, 0) => tr("今天", "Today").into(),
        (true, true, 1) => tr("昨天", "Yesterday").into(),
        (true, ..) if en() => format!("{} {}", month(a.month), a.day),
        _ if en() => format!("{} {}, {}", month(a.month), a.day, a.year),
        (true, ..) => format!("{} 月 {} 日", a.month, a.day),
        _ => format!("{} 年 {} 月 {} 日", a.year, a.month, a.day),
    }
}
/// 哪天夹在一句英文中间：「Paired today」
pub(super) fn within(day: String) -> String {
    match day.as_str() {
        "Today" | "Tomorrow" | "Yesterday" => day.to_lowercase(),
        _ => day,
    }
}
/// 一行说清这页讲什么
fn gist(e: &Entry) -> String {
    // 表格和代码挤成一行没法看
    let lines = e.text.lines().filter(|l| !l.trim_start().starts_with(['|', '`']));
    text::plain(&lines.collect::<Vec<_>>().join("\n")).lines().map(|l| l.trim().trim_start_matches(['•', '◦', ' '])).filter(|l| !l.is_empty()).take(3).map(str::to_string).collect::<Vec<_>>().join(" · ")
}

impl App {
    pub(super) fn library_page(&mut self, ui: &mut Ui) {
        // 每次进来都看一眼有没有新的；看着的时候有变化会自己来
        if !self.library.asked {
            self.library.asked = true;
            self.store.ask_library();
        }
        self.page(ui, Page::Memory.name(), None, |app, ui| {
            row().margin(Edges::new(0.0, 0.0, 0.0, 4.0)).show(ui, |ui| {
                Segmented::new(tr(["资料", "一直记着的", "做好的东西"], ["Notes", "Memory", "Made for you"])).label(tr("看哪一种", "What to show")).fit().id(Id::new("library-tab")).show(ui, &mut app.library.tab);
            });
            if app.library.tab == 2 && !std::mem::replace(&mut app.library.asked_made, true) {
                app.store.ask_made();
            }
            match app.library.tab {
                1 => app.memory_list(ui),
                2 => app.made_list(ui),
                _ => app.entries(ui),
            }
        });
        self.entry_sheet(ui);
        self.memory_sheet(ui);
    }
    pub(super) fn leave_library(&mut self) {
        (self.library.asked, self.library.asked_made) = (false, false);
    }

    fn entries(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        label(tr("聊过的人、项目和在办的事，它自己整理成一页页，越用越全。说到相关的事，它会自己翻出来看。", "It keeps pages on the people, projects and plans you talk about, and looks them up when they matter. They fill in as you go."), theme::TEXT, 400, c.text_secondary).styled(|s| s.margin(Edges::new(4.0, 0.0, 4.0, 6.0))).show(ui);
        let all = match &self.store.library {
            Task::Done(l) => l.clone(),
            Task::Failed(e) => {
                let e = e.clone();
                if empty(ui, icons::WARNING, tr("没读出来", "Could not load this"), &e, Some(tr("再试一次", "Try again"))) {
                    self.store.ask_library();
                }
                return;
            }
            _ => {
                row().justify(Justify::Center).padding((0.0, 48.0)).show(ui, |ui| Spinner::new().size(20.0).color(c.text_secondary).label(tr("正在读", "Loading")).show(ui));
                return;
            }
        };
        row().gap(8.0).show(ui, |ui| {
            TextField::new().search().placeholder(tr("找一页", "Find a page")).id(Id::new("find-entry")).styled(|s| s.grow(1.0)).show(ui, &mut self.library.search);
            if Pill::new(tr("写一页", "New page"), Kind::Brick).height(36.0).show(ui).clicked() {
                self.library.at = Entry { kind: "资料".into(), ..Default::default() };
                (self.library.open, self.library.editing) = (true, true);
            }
        });
        if all.is_empty() {
            ui.space(4.0);
            if empty(ui, icons::DATABASE, tr("还没有资料", "Nothing here yet"), tr("聊完一段，过一两分钟它就会把以后用得上的整理进来：人、项目、定下的方案、你发来的文件讲了什么。密码和证件号不会存。", "A minute or two after you chat, it saves what will be useful later: people, projects, decisions, what your files say. Passwords and ID numbers are never saved."), Some(if self.store.learning.busy() { tr("正在整理", "Tidying up") } else { tr("现在就整理", "Do it now") })) {
                self.store.learn();
            }
            return;
        }
        let find = self.library.search.trim().to_lowercase();
        let hit = |e: &Entry| find.split_whitespace().all(|w| [e.title.as_str(), &e.text, name_of(&e.kind)].iter().any(|s| s.to_lowercase().contains(w)) || e.keys.iter().any(|k| k.to_lowercase().contains(w)));
        let mut any = false;
        let now = self.now();
        for (kind, english, icon) in KINDS {
            let list: Vec<&Entry> = all.iter().filter(|e| (e.kind == kind || (kind == "资料" && !KINDS.iter().any(|k| k.0 == e.kind))) && hit(e)).collect();
            if list.is_empty() {
                continue;
            }
            any = true;
            section(ui, tr(kind, english));
            group(ui, |ui| {
                for e in list {
                    let name = tf!("{}，{}", "{}, {}", e.title, when(e.at, now));
                    let r = row_button(ui, Id::new("entry").with(&e.id), &name, Style::row().gap(12.0).padding((10.0, 9.0)), 14.0, |ui| {
                        ui.canvas(36.0, 36.0, Sense::NONE, move |p, r| {
                            p.rect(r, 10.0, c.bubble_control);
                            p.icon(icon, r.centered_square(18.0), c.text);
                        });
                        column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                            label(e.title.as_str(), theme::TEXT, 500, c.text).ellipsis().show(ui);
                            label(gist(e), theme::SMALL, 400, c.text_secondary).ellipsis().show(ui);
                        });
                        label(when(e.at, now), theme::SMALL, 400, c.text_secondary).styled(|s| s.shrink(0.0)).show(ui);
                        ui.icon_colored(icons::CHEVRON_RIGHT, 14.0, c.text_secondary);
                    });
                    if r.clicked() {
                        self.library.at = e.clone();
                        (self.library.open, self.library.editing) = (true, false);
                    }
                }
            });
        }
        if !any {
            label(tf!("没有找到「{}」。", "Nothing found for “{}”.", self.library.search.trim()), theme::TEXT, 400, c.text_secondary).styled(|s| s.margin((14.0, 14.0))).show(ui);
        }
        ui.space(8.0);
        row().gap(10.0).padding((4.0, 0.0)).show(ui, |ui| {
            let busy = self.store.learning.busy();
            if Pill::new(if busy { tr("正在整理", "Tidying up") } else { tr("现在就整理", "Tidy up now") }, Kind::Grey).busy(busy).show(ui).clicked() && !busy {
                self.store.learn();
            }
            let note = match &self.store.learning {
                Task::Done(0) => tr("没有新的要记。", "Nothing new to save.").into(),
                Task::Done(n) => if en() { format!("{n} {} updated.", plural(*n, "page", "pages")) } else { format!("整理好了 {n} 页。") },
                Task::Failed(e) => e.clone(),
                _ => tr("平常聊完一两分钟会自己整理，每次用一点点 AI 额度。", "It does this by itself a minute or two after a chat, and uses a little AI credit each time.").to_string(),
            };
            label(note, theme::SMALL, 400, c.text_secondary).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
        });
    }

    /// 看一页、改一页、写一页
    fn entry_sheet(&mut self, ui: &mut Ui) {
        // 看着的时候它又整理了一遍：跟着换。正在改的不动
        if self.library.open && !self.library.editing && let Task::Done(l) = &self.store.library {
            match l.iter().find(|e| e.id == self.library.at.id) {
                Some(e) if *e != self.library.at => self.library.at = e.clone(),
                None => self.library.open = false,
                _ => {}
            }
        }
        let now = self.now();
        let (mut open, editing) = (self.library.open, self.library.editing);
        let new = self.library.at.id.is_empty();
        let title = if new { tr("写一页", "New page").to_string() } else if editing { tr("改这一页", "Edit page").into() } else { self.library.at.title.clone() };
        drawer(ui, Id::new("entry-sheet"), &mut open, &title, 560.0, |ui| {
            let c = pal(ui);
            let e = &mut self.library.at;
            if !editing {
                row().gap(8.0).show(ui, |ui| {
                    ui.icon_colored(icon_of(&e.kind), 15.0, c.text_secondary);
                    label(tf!("{} · {} · {}更新", "{} · {} · Updated {}", name_of(&e.kind), e.from, within(when(e.at, now))), theme::SMALL, 400, c.text_secondary).ellipsis().styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
                });
                ui.space(4.0);
                ScrollArea::vertical().id(Id::new("entry-scroll")).styled(|s| s.width(Len::FULL).max_height(420.0)).show(ui, |ui| {
                    column().width(Len::FULL).gap(8.0).show(ui, |ui| text::show(ui, &e.text, None));
                });
                if !e.keys.is_empty() {
                    ui.space(4.0);
                    label(tf!("也叫：{}", "Also called: {}", e.keys.join(tr("、", ", "))), theme::SMALL, 400, c.text_secondary).show(ui);
                }
                let (mut edit, mut gone) = (false, false);
                ui.dialog_footer(|ui| {
                    gone = Pill::new(tr("删掉", "Delete"), Kind::Quiet).grow().height(38.0).show(ui).clicked();
                    edit = Pill::new(tr("改一下", "Edit"), Kind::Grey).grow().height(38.0).show(ui).clicked();
                });
                self.library.editing = edit;
                if gone {
                    let (id, t) = (e.id.clone(), e.title.clone());
                    self.doom(Doomed::Entry(id, t));
                }
                return;
            }
            column().gap(12.0).show(ui, |ui| {
                TextField::new().label(tr("标题", "Title")).placeholder(tr("例如 家里的网络", "For example: Home network")).max_length(60).id(Id::new("entry-title")).styled(|s| s.width(Len::FULL)).autofocus().show(ui, &mut e.title);
                let mut i = KINDS.iter().position(|k| k.0 == e.kind).unwrap_or(5);
                let names = KINDS.map(|k| tr(k.0, k.1));
                // 英文的长，窄窗口里一排放不下
                let changed = if en() && ui.window_size().x < 640.0 {
                    Select::new(&names).hidden_label("Kind").id(Id::new("entry-kind")).styled(|s| s.width(Len::FULL)).show(ui, &mut i).changed()
                } else {
                    Segmented::new(names).label(tr("哪一类", "Kind")).fit().id(Id::new("entry-kind")).show(ui, &mut i).changed()
                };
                if changed {
                    e.kind = KINDS[i].0.into();
                }
                TextArea::new().id(Id::new("entry-text")).placeholder(tr("写什么都行。可以用列表、表格和代码块", "Write anything. Lists, tables and code blocks work")).rows(8, 16).show(ui, &mut e.text);
            });
            let ok = !e.title.trim().is_empty() && !e.text.trim().is_empty();
            let (mut save, mut back) = (false, false);
            ui.dialog_footer(|ui| {
                if !new {
                    back = Pill::new(tr("不改了", "Cancel"), Kind::Quiet).grow().height(38.0).show(ui).clicked();
                }
                save = Pill::new(tr("存好", "Save"), Kind::Brick).enabled(ok).grow().height(38.0).show(ui).clicked();
            });
            if save {
                self.store.save_entry(e);
                self.library.open = !new;
            }
            self.library.editing = !(save || back);
        });
        self.library.open &= open;
        if !self.library.open {
            self.library.editing = false;
        }
    }
}
