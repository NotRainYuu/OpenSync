//! 搜以前的对话：Ctrl+F，或者点放大镜。
use synex_ui::prelude::*;

use super::connect::drawer;
use super::theme::{self, pal};
use super::widgets::{column, label, row_button};
use super::{App, Page};
use crate::core::lang::tr;
use crate::core::store::Task;
use crate::core::system::{clock, day_label};
use crate::tf;

#[derive(Default)]
pub struct Search {
    pub open: bool,
    text: String,
    /// 问过服务器的是哪几个字，和字是什么时候变的
    asked: String,
    changed: f64,
}

impl App {
    pub fn open_search(&mut self) {
        self.search = Search { open: true, ..Default::default() };
        self.store.find("");
        self.menu_open = false;
    }

    pub(super) fn search_sheet(&mut self, ui: &mut Ui) {
        if self.page == Page::Chat && !self.search.open && ui.consume_key(Modifiers::COMMAND, Key::Char('f')) {
            self.open_search();
        }
        let mut open = self.search.open;
        let now = self.now();
        let mut to = None;
        drawer(ui, Id::new("search-sheet"), &mut open, tr("搜以前的对话", "Search past chats"), 520.0, |ui| {
            let c = pal(ui);
            let s = &mut self.search;
            let r = TextField::new().search().placeholder(tr("说过的话、店名、网站", "Something you said, a store, a website")).id(Id::new("search-chat")).styled(|s| s.width(Len::FULL)).autofocus().show(ui, &mut s.text);
            let words = s.text.trim().to_string();
            if r.changed {
                s.changed = ui.time();
            }
            // 打字停一下再去问
            let again = r.submitted && matches!(self.store.found, Task::Failed(_));
            if words != s.asked || again {
                let wait = 0.22 - (ui.time() - s.changed);
                if wait <= 0.0 || r.submitted || words.is_empty() {
                    s.asked = words.clone();
                    self.store.find(&words);
                } else {
                    ui.request_repaint_after(wait as f32 + 0.01);
                }
            }
            ui.space(6.0);
            let list = Style::column().width(Len::FULL).height(380.0f32.min(ui.window_size().y - 220.0).max(160.0));
            ScrollArea::vertical().id(Id::new("search-list")).styled(move |_| list).show(ui, |ui| {
                let say = |ui: &mut Ui, t: &str| {
                    column().align(Align::Center).padding((16.0, 48.0)).show(ui, |ui| label(t, theme::TEXT, 400, c.text_secondary).text_align(TextAlign::Center).show(ui));
                };
                match &self.store.found {
                    _ if words.is_empty() => say(ui, tr("几个词用空格隔开，都有的才列出来。点一条就回到那里。", "Type a few words to find messages that contain all of them. Choose one to go there.")),
                    Task::Done(l) if l.is_empty() => say(ui, tr("没有找到。换个词试试。", "Nothing found. Try another word.")),
                    Task::Done(l) => {
                        for f in l {
                            let who = if f.mine { tr("你", "You") } else { self.store.display_name() };
                            let when = format!("{} {}", day_label(f.at, now), clock(f.at));
                            let style = Style::column().gap(2.0).padding((12.0, 9.0)).width(Len::FULL).shrink(0.0);
                            let r = row_button(ui, Id::new("found").with(&f.id), &tf!("{who}，{when}，{}", "{who}, {when}, {}", f.text), style, 12.0, |ui| {
                                label(format!("{who} · {when}"), theme::TINY, 400, c.text_secondary).show(ui);
                                label(f.text.as_str(), theme::TEXT, 400, c.text).max_lines(2).show(ui);
                            });
                            if r.clicked() {
                                to = Some(f.id.clone());
                            }
                        }
                    }
                    Task::Failed(e) => say(ui, e),
                    _ => column().align(Align::Center).padding((0.0, 48.0)).show(ui, |ui| _ = Spinner::new().size(20.0).color(c.text_secondary).label(tr("正在找", "Searching")).show(ui)),
                }
            });
        });
        self.search.open = open && to.is_none();
        if let Some(id) = to {
            self.show_item(&id);
        }
    }
}
