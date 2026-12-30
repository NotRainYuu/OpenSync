//! 它自己的浏览器：对话里的卡片，和占满一页的实时画面。
use std::collections::HashMap;

use synex_ui::prelude::*;

use super::cards::{SHUT, reason};
use super::connect::amid;
use super::theme::{self, TITLE_BAR, pal};
use super::widgets::{Kind, Pill, check, column, empty, fold, label, once, round_button, row, row_button, spin, spring};
use super::{App, Page, Picture};
use crate::core::lang::{en, tr};
use crate::core::live::{self, Frame, Input, Line, Size};
use crate::core::{Auto, AutoState, Block, BrowserCard, BrowserStatus, Card, CardAction, Hand, Item, system};
use crate::tf;

/// 小图和画面的圆角，比外面的小一圈
const CORNER: f32 = 12.0;
const TILE: f32 = 36.0;
const BAR: f32 = 40.0;
/// 画面传到显卡上的旧图攒到这么多就清掉。界面库自己要过 5 秒才清，画面一直在动时会占得太多
const SPENT: usize = 160 << 20;

/// 对话里浏览器卡片的小图。换图时旧的留到新的淡入完
#[derive(Default)]
pub struct Shot {
    path: String,
    now: Option<Image>,
    before: Option<Image>,
    since: f64,
    /// 上次画它是什么时候
    seen: f64,
}
pub type Shots = HashMap<String, Shot>;

/// 它在办的一件事，卡片上要写的
pub(super) struct Work<'a> {
    pub id: Id,
    /// 小图记在哪一条名下，和现在是哪一条
    pub key: &'a str,
    pub item: &'a str,
    pub icon: Icon,
    pub title: &'a str,
    pub note: &'a str,
    pub state: (&'static str, Color),
    pub done: bool,
    pub over: bool,
    pub shot: Option<&'a str>,
    /// 点小图会怎样，不能点就没有
    pub live: Option<&'static str>,
    pub step: Option<&'a str>,
}

/// 正在填的验证码。卡片上和实时画面里是同一份
#[derive(Default)]
pub struct Code {
    text: String,
    error: Option<String>,
    /// 刚点了「填进去」，服务器还没回话
    sent: f64,
    /// 服务器正在填
    sending: bool,
    /// 「这个网站以后都这样」
    always: bool,
}
pub type Codes = HashMap<String, Code>;

/// 实时画面这一页
#[derive(Default)]
pub struct Viewer {
    /// 一打开就接管
    grab: bool,
    /// 告诉过服务器的大小；现在的大小，和变成这样的时间
    told: Option<Size>,
    size: (Size, f64),
    /// 正在改网址
    address: Option<String>,
    dragging: bool,
    /// 鼠标上次告诉网页停在哪，悬停的菜单要靠它展开
    hover: (f32, f32),
    /// 最后点的地方，输入法的候选框跟着它
    caret: Option<Vec2>,
    /// 输入法里还没上屏的字
    preedit: String,
    /// 什么时候接管的，是不是用键盘，「你来操作了」显示一会儿
    taken: Option<(f64, bool)>,
    /// 等你做的那一步，和它什么时候弄好的
    asked: Option<(String, Block)>,
    done: Option<f64>,
    /// 网页的确认框：正在问，答过了
    asking: bool,
    answered: bool,
    /// 画过第几张画面，传给显卡多少了
    frames: u64,
    spent: usize,
}

/// 去掉 www 的网站名
fn site(url: &str) -> &str {
    let s = url.split_once("://").map_or(url, |x| x.1);
    let s = s.split(['/', '?', '#']).next().unwrap_or("");
    s.strip_prefix("www.").unwrap_or(s)
}

/// 网页的图：和框一样宽，从顶上开始露出来
fn from_top(p: &mut Painter, img: &Image, r: Rect) {
    let high = r.w * img.height() as f32 / img.width() as f32;
    if high >= r.h { p.image(img, rect(r.x, r.y, r.w, high), 0.0, Fit::Stretch) } else { p.image(img, r, 0.0, Fit::Cover) }
}

/// 整个放得下的最大的一块，居中
fn fitted(r: Rect, w: f32, h: f32) -> Rect {
    let k = (r.w / w).min(r.h / h).max(0.0);
    // 对齐到整点，字才清楚
    let (w, h) = ((w * k).round(), (h * k).round());
    rect((r.x + (r.w - w) * 0.5).round(), (r.y + (r.h - h) * 0.5).round(), w, h)
}

/// 网页认识的键
fn key_name(k: Key) -> Option<String> {
    Some(match k {
        Key::Enter => "Enter".into(),
        Key::Tab => "Tab".into(),
        Key::Space => " ".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        Key::Escape => "Escape".into(),
        Key::Left => "ArrowLeft".into(),
        Key::Right => "ArrowRight".into(),
        Key::Up => "ArrowUp".into(),
        Key::Down => "ArrowDown".into(),
        Key::Home => "Home".into(),
        Key::End => "End".into(),
        Key::PageUp => "PageUp".into(),
        Key::PageDown => "PageDown".into(),
        Key::Char(c) => c.into(),
        _ => return None,
    })
}

/// 它正在操作。旁边有地方要认出这一句，所以只写一次
fn working() -> &'static str {
    tr("在操作", "Working")
}

/// 打进来的字。字母、数字和空格当成按键，网页的快捷键和一格一个字的验证码框才有反应；
/// 标点、中文直接上屏
fn typed(s: &str) -> Vec<Input> {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| if c.is_ascii_alphanumeric() || c == ' ' { Input::Key { k: c.into(), mods: 0 } } else { Input::Text { s: c.into() } })
        .collect()
}

impl App {
    /// 菜单里「浏览器」右边写什么，要不要醒目
    pub(super) fn browser_note(&self) -> Option<(&'static str, bool)> {
        let (_, b) = self.store.browsing().filter(|(_, b)| !b.over())?;
        Some(if b.block.as_ref().is_some_and(Block::looking) {
            (tr("等验证码", "Waiting for code"), false)
        } else if b.block.is_some() || self.store.nodding() {
            (tr("等你", "Your turn"), true)
        } else if self.store.state.browser.control == Hand::User {
            (tr("你在操作", "You are in control"), false)
        } else {
            (working(), false)
        })
    }

    /// 打开实时画面。`grab`：顺便接管
    fn open_browser(&mut self, grab: bool) {
        self.viewer = Viewer { grab, ..Default::default() };
        self.open(Page::Browser);
    }

    // ---------- 卡片 ----------

    /// 现在的小图、上一张、新的淡入到哪了。没有取到时什么都没有
    fn shot(&mut self, ui: &mut Ui, key: &str, path: Option<&str>) -> Option<(Option<Image>, Option<Image>, f32)> {
        let path = path?;
        let img = self.picture(ui, path);
        let s = self.shots.entry(key.into()).or_default();
        s.seen = ui.time();
        if let Some(i) = img.filter(|_| s.path != path) {
            let old = std::mem::replace(&mut s.path, path.into());
            (s.before, s.since) = (s.now.replace(i), ui.time());
            // 旧的地址不会再用了
            self.pictures.remove(&old);
            self.store.drop_image(&old);
        }
        let s = &mut self.shots.get_mut(key)?;
        if s.now.is_none() && (self.store.no_image(path) || matches!(self.pictures.get(path), Some((Picture::Broken, _)))) {
            return None;
        }
        let k = ((ui.time() - s.since) / 0.25).clamp(0.0, 1.0) as f32;
        if s.now.is_some() && k < 1.0 {
            ui.request_repaint();
        } else {
            s.before = None;
        }
        Some((s.now.clone(), s.before.clone(), k))
    }

    /// 它在办的一件事，浏览器和操控电脑的卡片都长这样：上面一行、一张小图、正在做哪一步。
    /// 返回有没有点小图
    pub(super) fn work(&mut self, ui: &mut Ui, x: Work, wide: f32) -> bool {
        let c = pal(ui);
        let (id, over) = (x.id, x.over);
        let shot = self.shot(ui, x.key, x.shot);
        let big = shot.is_some() && (!over || self.chat.open.contains(x.item));
        // 上面一行。办完以后只剩它，小图缩成左边的小方块
        let small = ui.animate_bool(id.with("small"), over && shot.is_some(), SHUT).clamp(0.0, 1.0);
        let thumb = shot.as_ref().and_then(|s| s.0.clone());
        let head = |ui: &mut Ui| {
            ui.canvas(TILE, TILE, Sense::NONE, move |p, r| {
                p.rect(r, 10.0, c.bubble_control);
                p.icon(x.icon, r.centered_square(19.0), c.text.fade(1.0 - small));
                if let Some(i) = thumb.filter(|_| small > 0.0) {
                    p.with_opacity(small, |p| p.with_clip(r, 10.0, |p| from_top(p, &i, r)));
                }
            });
            column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                label(x.title, theme::TEXT, 500, c.text).ellipsis().show(ui);
                if !x.note.is_empty() {
                    label(x.note, theme::SMALL, 400, c.text_secondary).ellipsis().show(ui);
                }
            });
            let (text, ink) = x.state;
            row().gap(4.0).shrink(0.0).show(ui, |ui| {
                if x.done {
                    let k = ui.animate_from(id.with("draw"), 0.0, 1.0, spring(0.5, 0.0));
                    ui.canvas(15.0, 15.0, Sense::NONE, move |p, r| check(p, r, k, 1.8, c.success));
                }
                let state = ui.make_id("state");
                ui.describe(state, Semantics::new(Role::Alert, text));
                ui.text_node(state, Style::row(), TextSpec::new(text, theme::font(theme::SMALL, 400)), ink);
            });
        };
        let style = Style::row().gap(11.0).padding((6.0, 3.0)).margin(Edges::new(-6.0, -3.0, -6.0, -3.0));
        if over && shot.is_some() {
            let name = tf!("{}，{}", "{}, {}", x.title, if big { tr("收起大图", "hide the picture") } else { tr("看大图", "show the picture") });
            if row_button(ui, id.with("line"), &name, style, 12.0, head).clicked() {
                if big { self.chat.open.remove(x.item) } else { self.chat.open.insert(x.item.into()) };
                ui.request_repaint();
            }
        } else {
            ui.add(Node::new(id.with("line"), style), |ui| ui.with_scope(id.with("line"), head));
        }

        let mut clicked = false;
        fold(ui, id.with("shot"), big, false, SHUT, wide, |ui| {
            ui.space(12.0);
            let pid = id.with("picture");
            let live = x.live.filter(|_| !over);
            let resp = ui.interact(pid, if live.is_some() { Sense::CLICK } else { Sense::HOVER });
            if let Some(name) = live {
                ui.describe(pid, Semantics::new(Role::Button, name));
                if resp.hovered {
                    ui.set_cursor(CursorIcon::Pointer);
                }
            }
            let (m, focus) = (PressMotion::new(ui, &resp), resp.focus_visible);
            let (now, before, k) = shot.clone().unwrap_or_default();
            let lit = live.is_some() as u8 as f32;
            ui.leaf(Node::new(pid, Style::row().size(wide, (wide * 0.625).round())).paint(move |p, r| {
                p.with_clip(r, CORNER, |p| {
                    p.rect(r, 0.0, c.bubble_control);
                    if let Some(i) = before {
                        from_top(p, &i, r);
                    }
                    if let Some(i) = now {
                        p.with_opacity(k, |p| from_top(p, &i, r));
                    }
                    p.rect(r, 0.0, c.text.with_alpha(lit * (0.05 * m.hover + 0.05 * m.press)));
                });
                p.stroke(r, CORNER, 1.0, c.text.with_alpha(0.10));
                if focus {
                    focus_ring(p, r, CORNER, c.accent_text);
                }
            }));
            clicked = resp.clicked();
        });

        let step = kept(ui, id.with("step-text"), x.step.map(str::to_string));
        fold(ui, id.with("step"), x.step.is_some(), true, SHUT, wide, |ui| {
            ui.space(10.0);
            let light = self.glint(ui);
            let spec = TextSpec::new(step.unwrap_or_default(), theme::font(14.0, 400)).ellipsis();
            ui.canvas(Len::FULL, 20.0, Sense::NONE, move |p, r| {
                let w = p.layout_text(&spec, Some(r.w)).size.x;
                super::shell::shimmer(p, &spec, rect(r.x, r.y, w, r.h), if light.is_some() { c.text_secondary } else { c.text }, c.text, light);
            });
        });
        clicked
    }

    pub(super) fn browser_card(&mut self, ui: &mut Ui, item: &str, x: &BrowserCard, wide: f32) {
        let c = pal(ui);
        let key = self.chat.first_id(item).to_string();
        let id = Id::new("browser-card").with(key.as_str());
        let nod = self.store.nodding() && self.store.browsing().is_some_and(|b| b.0 == item);
        let state = match x.status {
            BrowserStatus::Working if !nod => (working(), c.text_secondary),
            BrowserStatus::Blocked if x.block.as_ref().is_some_and(Block::looking) => (tr("等验证码", "Waiting for code"), c.text_secondary),
            BrowserStatus::Working | BrowserStatus::Blocked => (tr("等你", "Your turn"), c.accent_text),
            BrowserStatus::User => (tr("你在操作", "You are in control"), c.text_secondary),
            BrowserStatus::Done => (tr("办完了", "Done"), c.text_secondary),
            BrowserStatus::Stopped => (tr("停了", "Stopped"), c.text_secondary),
        };
        let work = Work { id, key: &key, item, icon: icons::GLOBE, title: &x.title, note: &x.site, state, done: x.status == BrowserStatus::Done, over: x.over(), shot: x.shot.as_deref(), live: Some(tr("打开实时画面", "Open the live view")), step: x.step.as_deref().filter(|_| x.status == BrowserStatus::Working) };
        column().width(wide).show(ui, |ui| {
            if self.work(ui, work, wide) {
                self.open_browser(false);
            }

            let block = kept(ui, id.with("block"), x.block.clone());
            let blocked = x.status == BrowserStatus::Blocked && x.block.is_some();
            fold(ui, id.with("ask"), blocked, false, SHUT, wide, |ui| {
                if let Some(b) = &block {
                    self.card_ask(ui, id, item, &key, b, &x.site, wide);
                }
            });

            fold(ui, id.with("user"), x.status == BrowserStatus::User, true, SHUT, wide, |ui| {
                if let Some(b) = &block {
                    ui.space(12.0);
                    label(tf!("还差：{}", "Still to do: {}", b.title), 17.0, 600, c.text).show(ui);
                }
                ui.space(12.0);
                row().gap(8.0).show(ui, |ui| {
                    if Pill::new(tr("交还给它", "Hand back"), Kind::Brick).grow().height(34.0).id(id.with("give")).show(ui).clicked() {
                        self.store.give_back();
                    }
                    if Pill::new(tr("打开浏览器", "Open browser"), Kind::Grey).height(34.0).id(id.with("back-in")).show(ui).clicked() {
                        self.open_browser(true);
                    }
                });
            });

            fold(ui, id.with("watch"), x.status == BrowserStatus::Working, false, SHUT, wide, |ui| {
                ui.space(12.0);
                if Pill::new(tr("看它操作", "Watch it work"), Kind::Grey).wide().height(34.0).id(id.with("look")).show(ui).clicked() {
                    self.open_browser(false);
                }
            });
        });
    }

    /// 要你做什么，和能点的几样
    #[allow(clippy::too_many_arguments)]
    fn card_ask(&mut self, ui: &mut Ui, id: Id, item: &str, key: &str, b: &Block, site: &str, wide: f32) {
        let c = pal(ui);
        let code = b.kind == "code";
        ui.space(12.0);
        label(b.title.as_str(), 17.0, 600, c.text).show(ui);
        if let Some(h) = &b.hint {
            ui.space(2.0);
            label(h.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
        }
        ui.space(10.0);
        if code {
            self.code_row(ui, id.with("code"), item, key, b);
            self.auto_rows(ui, id.with("auto"), item, key, b, site, wide);
            ui.space(8.0);
        } else if let Some(e) = &b.error {
            reason(ui, e);
            ui.space(10.0);
        }
        let acting = self.store.acting.contains(item) || b.sending;
        row().gap(8.0).show(ui, |ui| {
            let open = Pill::new(tr("打开浏览器", "Open browser"), if code { Kind::Grey } else { Kind::Brick }).grow().height(34.0).id(id.with("open"));
            if open.show(ui).clicked() {
                self.open_browser(true);
            }
            if !code && Pill::new(tr("好了", "Done"), Kind::Grey).height(34.0).enabled(!acting).id(id.with("resume")).show(ui).clicked() {
                self.store.act(item, CardAction::Resume);
            }
            if Pill::new(tr("先不做", "Skip"), Kind::Quiet).height(34.0).enabled(!acting).id(id.with("skip")).show(ui).clicked() {
                self.store.act(item, CardAction::Skip);
            }
        });
    }

    /// 验证码的框和「填进去」。不对就清空、抖一下、光标放回去
    fn code_row(&mut self, ui: &mut Ui, id: Id, item: &str, key: &str, b: &Block) {
        let (field, shake) = (id.with("field"), id.with("shake"));
        let now = ui.time();
        let acting = self.store.acting.contains(item);
        let first = !self.codes.contains_key(key);
        let s = self.codes.entry(key.into()).or_default();
        // 填过了就清空，接着要第二个验证码时里面不是旧的
        if std::mem::replace(&mut s.sending, b.sending) && !b.sending {
            s.text.clear();
        }
        if s.error != b.error {
            s.error = b.error.clone();
            if b.error.is_some() && !first {
                s.text.clear();
                s.sent = 0.0;
                if !ui.reduced_motion() {
                    ui.impulse(shake, 420.0);
                }
                // 你已经去别处打字了，就不抢
                if ui.focused().is_none_or(|f| f == field || f == id.with("go")) {
                    ui.focus(field);
                }
            }
        }
        // 点了以后到服务器说「正在填」之间，也锁着
        let wait = s.sent > 0.0 && now - s.sent < 0.6;
        if wait {
            ui.request_repaint_after(0.6);
        }
        let busy = b.sending || acting || wait;
        let x = ui.animate(shake, 0.0, Spring::new(0.22, 0.28));
        let mut go = false;
        // 框和按钮在同一个胶囊里
        let (t, lit) = (ui.theme(), ui.has_focus(field));
        let line = ui.animate_color(id.with("line"), if lit { t.focus } else { t.outline }, Spring::SMOOTH);
        let frame = Node::new(id, Style::row().height(40.0).padding((2.0, 0.0, 4.0, 0.0))).offset(vec2(x, 0.0)).paint(move |p, r| {
            p.rect(r, 20.0, t.well);
            p.stroke(r, 20.0, 1.0, line);
        });
        ui.add(frame, |ui| {
            let r = TextField::new()
                .id(field)
                .placeholder(tr("验证码", "Verification code"))
                .filter(|c| c.is_ascii_alphanumeric())
                .max_length(12)
                .bare()
                .enabled(!busy)
                .styled(|s| s.grow(1.0).min_width(80.0))
                .show(ui, &mut s.text);
            let ready = !s.text.is_empty();
            // 醒目的只有一个：你没打字时，是下面让它自己拿的那个
            let kind = if ready || busy || b.auto.is_none() || b.looking() { Kind::Brick } else { Kind::Grey };
            let pill = Pill::new(if busy { tr("正在填", "Filling in") } else { tr("填进去", "Fill in") }, kind).busy(busy).height(32.0).enabled(ready || busy).id(id.with("go"));
            go = pill.show(ui).clicked() || r.submitted;
            go &= ready && !busy;
        });
        if go {
            let code = s.text.clone();
            s.sent = now;
            self.store.act(item, CardAction::Code { code });
        }
        if let Some(e) = &b.error {
            ui.space(8.0);
            reason(ui, e);
        }
    }

    /// 填写框下面的另一条路：它自己去邮件、通知里拿验证码。`wide`：这一块有多宽
    #[allow(clippy::too_many_arguments)]
    fn auto_rows(&mut self, ui: &mut Ui, id: Id, item: &str, key: &str, b: &Block, site: &str, wide: f32) {
        let c = pal(ui);
        // 正在填的时候不用再选；收起来的路上还显示着原来的
        let now = b.auto.clone().filter(|_| !b.sending);
        let state = now.as_ref().map(|a| a.state);
        let Some(Auto { from, text, .. }) = kept(ui, id, now) else { return };
        let acting = self.store.acting.contains(item);
        let name = self.store.display_name().to_string();
        let mut go = false;
        let kind = if self.codes.get(key).is_some_and(|s| !s.text.is_empty()) { Kind::Grey } else { Kind::Brick };
        let button = |ui: &mut Ui, text: String| Pill::new(text, kind).wide().height(34.0).busy(acting).id(id.with("go")).show(ui).clicked();
        fold(ui, id.with("ask"), state == Some(AutoState::Ask), false, SHUT, wide, |ui| {
            ui.space(8.0);
            go |= button(ui, if en() { format!("Let {name} fill it in") } else { amid("让", &name, "自己填") });
            ui.space(7.0);
            let look = if from.is_empty() { String::new() } else if en() { format!("Looks in {from}. ") } else { amid("从", &from, "里找，") };
            label(tf!("{look}只填进这个网页，AI 看不到", "{look}It only goes into this page, and the AI never sees it."), theme::SMALL, 400, c.text_secondary).show(ui);
            if !site.is_empty() {
                ui.space(2.0);
                let s = self.codes.entry(key.into()).or_default();
                let text = if en() { format!("Always do this on {site}") } else { amid("", site, "以后都这样") };
                Checkbox::new(text.trim_start()).id(id.with("always")).show(ui, &mut s.always);
            }
        });
        fold(ui, id.with("looking"), state == Some(AutoState::Looking), false, SHUT, wide, |ui| {
            ui.space(10.0);
            let say = tr("正在等验证码", "Waiting for the code");
            let line = id.with("wait");
            ui.describe(line, Semantics::new(Role::Alert, say).value(from.as_str()));
            ui.add(Node::new(line, Style::row().align(Align::Start).gap(8.0)), |ui| {
                ui.canvas(15.0, 20.0, Sense::NONE, move |p, r| p.icon(icons::CLOCK, r.centered_square(15.0), c.text_secondary));
                let more = if from.is_empty() { String::new() } else if en() { format!(", watching {from}") } else { amid("，看着", &from, "") };
                label(format!("{say}{more}"), 14.0, 400, c.text).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
            });
        });
        fold(ui, id.with("found"), state == Some(AutoState::Found), false, SHUT, wide, |ui| {
            ui.space(10.0);
            label(tr("收到一个，不确定是不是这个网站的：", "One arrived, but it may not be for this site:"), theme::SMALL, 400, c.text_secondary).show(ui);
            ui.space(6.0);
            let well = Node::new(id.with("text"), Style::column().width(Len::FULL).padding((12.0, 9.0))).paint(move |p, r| p.rect(r, 12.0, c.bubble_control));
            ui.add(well, |ui| label(text.unwrap_or_default(), 14.0, 400, c.text).show(ui));
            ui.space(8.0);
            go |= button(ui, tr("就用这个", "Use this one").into());
        });
        fold(ui, id.with("none"), state == Some(AutoState::None), false, SHUT, wide, |ui| {
            ui.space(10.0);
            label(tr("等了几分钟，没有收到。", "Nothing arrived after a few minutes."), theme::SMALL, 400, c.text_secondary).show(ui);
            ui.space(7.0);
            go |= button(ui, tr("再等一次", "Wait again").into());
        });
        if go && !acting {
            let always = state == Some(AutoState::Ask) && self.codes.get(key).is_some_and(|s| s.always);
            self.store.act(item, CardAction::Autocode { always });
        }
    }

    // ---------- 实时画面 ----------

    pub(super) fn browser_page(&mut self, ui: &mut Ui) {
        let b = &self.store.state.browser;
        let coming = self.viewer.grab || self.store.live.as_ref().is_some_and(|l| l.asking == Some(Hand::User));
        let (demo, bare) = (self.store.state.demo, !b.ready);
        let (title, text, button) = if demo {
            (tr("演示模式没有真的浏览器", "No real browser in demo mode"), tr("接上 AI，它就能用自己的浏览器办事。", "Connect an AI and it can use a browser of its own."), tr("接上 AI", "Connect AI"))
        } else if bare {
            (tr("还没有装 Chrome", "Chrome is not installed"), tr("在开着服务器的电脑上装好它就行。", "Install it on the computer that runs the server."), tr("去下载", "Get Chrome"))
        } else if !b.open && !coming {
            (tr("它自己的浏览器", "Its own browser"), tr("要上网站办的事，它在这里办。你登录过的网站，它会记得。", "This is where it gets things done on websites. It remembers the sites you signed in to."), tr("打开浏览器", "Open browser"))
        } else {
            return self.live_page(ui);
        };
        self.page(ui, Page::Browser.name(), None, |app, ui| {
            if empty(ui, icons::GLOBE, title, text, Some(button)) {
                match (demo, bare) {
                    (true, _) => app.open_ai_settings(),
                    (_, true) => ui.open_url("https://www.google.com/chrome/"),
                    _ => app.viewer = Viewer { grab: true, ..Default::default() },
                }
            }
        });
    }

    fn live_page(&mut self, ui: &mut Ui) {
        self.follow_block(ui);
        let free = ui.focused().is_none_or(|f| f == stage_id() || f == hand_id());
        if self.store.state.browser.control == Hand::Agent && free && ui.consume_key(Modifiers::NONE, Key::Escape) {
            return self.open(Page::Chat);
        }
        let id = Id::new("live-page");
        let style = Style::column().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).padding((12.0, TITLE_BAR + 4.0, 12.0, 12.0)).gap(10.0).align(Align::Center);
        ui.add(Node::new(id, style), |ui| {
            self.live_bar(ui);
            self.live_ask(ui);
            self.stage(ui);
            self.live_foot(ui);
        });
        self.page_dialog(ui);
    }

    /// 每帧最后收拾一下：离开这一页就停下，画面占的显存还给系统
    pub(super) fn after_browser(&mut self, ui: &mut Ui) {
        let here = self.page == Page::Browser && self.store.ready;
        if !here && self.store.live.is_some() {
            self.store.unwatch();
            self.viewer = Default::default();
            ui.release_memory();
        }
        // 翻走了的小图不留着，翻回来再解一次很快
        let now = ui.time();
        for (_, s) in self.shots.extract_if(|_, s| now - s.seen > 20.0) {
            self.pictures.remove(&s.path);
        }
        self.covers.retain(|_, c| now - c.seen < 30.0);
        self.tidy_pictures(now);
        // 不用再填的验证码也不留着
        if !self.codes.is_empty() {
            let (chat, items) = (&self.chat, &self.store.state.items);
            let asks = |i: &Item| matches!(&i.card, Some(Card::Browser(b)) if b.block.as_ref().is_some_and(|b| b.kind == "code"));
            self.codes.retain(|k, _| items.iter().any(|i| asks(i) && chat.first_id(&i.id) == k));
        }
    }

    /// 等你做的那一步：弄好了说一声，过一会儿自己回到对话
    fn follow_block(&mut self, ui: &mut Ui) {
        let v = &mut self.viewer;
        let now = self.store.browsing();
        if let Some((id, b)) = now
            && let Some(b) = &b.block
        {
            (v.asked, v.done) = (Some((id.into(), b.clone())), None);
            return;
        }
        // 整件事已经结束时没有「正在办的」，看原来那张卡片
        let old = |id: &String| self.store.state.items.iter().find(|i| i.id == *id).and_then(|i| if let Some(Card::Browser(b)) = &i.card { Some(b.status) } else { None });
        match now.map(|(_, b)| b.status).or_else(|| v.asked.as_ref().and_then(|a| old(&a.0))) {
            // 整件事做完了，或者正接着做，都是弄好了
            Some(BrowserStatus::Working | BrowserStatus::Done) if v.asked.is_some() => {
                let t = *v.done.get_or_insert(ui.time());
                if ui.time() - t >= 1.5 {
                    self.open(Page::Chat);
                } else {
                    ui.request_repaint_after((1.52 - (ui.time() - t)) as f32);
                }
            }
            _ => (v.asked, v.done) = (None, None),
        }
    }

    /// 上面一条：关闭、前进后退、刷新、网址；第二行是标签页
    fn live_bar(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let user = self.store.state.browser.control == Hand::User;
        let tabs = self.store.live.as_ref().map(|l| l.scene.tabs.clone()).unwrap_or_default();
        let id = Id::new("live-bar");
        let glass = theme::glass(c.composer, 0.62, ui.theme().dark);
        // 窄窗口左边是「返回对话」的圆按钮
        let left = row().width(Len::FULL).shrink(0.0).padding((52.0 * (1.0 - self.wide), 0.0, 0.0, 0.0));
        let bar = Node::new(id, Style::column().grow(1.0).min_width(0.0)).raised().glass(glass, BAR * 0.5, GlassState::default());
        left.show(ui, |ui| ui.add(bar, |ui| {
            row().height(BAR).padding((4.0, 0.0)).gap(2.0).show(ui, |ui| {
                if self.wide > 0.5 && round_button(ui, Id::new("live-close"), icons::CLOSE, tr("关闭", "Close"), 32.0, 17.0, c.text).clicked() {
                    self.open(Page::Chat);
                }
                ui.disabled(!user, |ui| {
                    let ink = if user { c.text } else { c.text_secondary.fade(0.6) };
                    for (icon, name, e) in [(icons::ARROW_LEFT, tr("后退", "Back"), Input::Back), (icons::ARROW_RIGHT, tr("前进", "Forward"), Input::Forward), (icons::REFRESH, tr("刷新", "Reload"), Input::Reload)] {
                        if round_button(ui, Id::new("live").with(name), icon, name, 32.0, 17.0, ink).clicked() {
                            self.store.touch(e);
                        }
                    }
                });
                self.address(ui);
            });
            if tabs.len() > 1 {
                row().height(34.0).padding((8.0, 0.0, 8.0, 6.0)).gap(4.0).show(ui, |ui| {
                    for t in &tabs {
                        self.live_tab(ui, t, user);
                    }
                });
            }
        }));
    }

    fn live_tab(&mut self, ui: &mut Ui, t: &live::Tab, user: bool) {
        let c = pal(ui);
        let id = Id::new("live-tab").with(t.id.as_str());
        let resp = ui.interact(id, if user { Sense::CLICK } else { Sense::HOVER });
        ui.describe(id, Semantics::new(Role::Tab, t.title.as_str()).toggled(t.on));
        let (m, focus, on) = (PressMotion::new(ui, &resp), resp.focus_visible, t.on);
        let style = Style::row().height(28.0).grow(1.0).max_width(190.0).min_width(28.0).padding((11.0, 0.0, 2.0, 0.0)).gap(2.0);
        let node = Node::new(id, style).paint(move |p, r| {
            p.rect(r, 14.0, c.text.with_alpha(if on { 0.12 } else { 0.05 * m.hover + 0.04 * m.press }));
            if focus {
                focus_ring(p, r, 14.0, c.accent_text);
            }
        });
        ui.add(node, |ui| {
            label(t.title.as_str(), theme::SMALL, 400, if on { c.text } else { c.text_secondary }).ellipsis().styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
            if user && round_button(ui, id.with("close"), icons::CLOSE, &tf!("关掉 {}", "Close {}", t.title), 28.0, 12.0, c.text_secondary).clicked() {
                self.store.touch(Input::Close { id: t.id.clone() });
            }
        });
        if resp.clicked() && !on {
            self.store.touch(Input::Tab { id: t.id.clone() });
        }
    }

    /// 网站名，点一下变成能改的网址
    fn address(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let scene = self.store.live.as_ref().map(|l| l.scene.clone()).unwrap_or_default();
        let url = if scene.url.is_empty() { self.store.state.browser.url.clone() } else { scene.url.clone() };
        let (id, field) = (Id::new("live-address"), Id::new("live-address-field"));
        let shape = Style::row().height(32.0).grow(1.0).min_width(0.0).margin(Edges::new(4.0, 0.0, 0.0, 0.0));
        if let Some(text) = &mut self.viewer.address {
            let hint = if url.is_empty() { tr("搜索或输入网址", "Search or enter an address") } else { url.as_str() };
            let give_up = ui.has_focus(field) && ui.consume_key(Modifiers::NONE, Key::Escape);
            // 和没在改时是同一个底，只多一圈细线
            let r = ui.add(Node::new(id, shape).paint(move |p, r| {
                p.rect(r, 16.0, c.text.with_alpha(0.08));
                p.stroke(r, 16.0, 1.0, c.text.with_alpha(0.22));
            }), |ui| TextField::new().id(field).placeholder(hint).autofocus().bare().styled(|s| s.height(32.0).grow(1.0).min_width(0.0)).show(ui, text));
            if r.submitted && !text.trim().is_empty() {
                let to = text.trim().to_string();
                self.viewer.address = None;
                self.store.browse(&to);
                ui.focus(stage_id());
            } else if give_up || r.lost_focus || r.submitted {
                self.viewer.address = None;
            }
            return;
        }
        let resp = ui.interact(id, Sense::CLICK);
        let name = if url.is_empty() { tr("搜索或输入网址", "Search or enter an address").to_string() } else { site(&url).to_string() };
        ui.describe(id, Semantics::new(Role::Button, tr("网址", "Address")).value(name.as_str()));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Text);
        }
        if scene.loading {
            ui.request_repaint_endless();
        }
        let (m, focus, time) = (PressMotion::new(ui, &resp), resp.focus_visible, ui.time());
        ui.leaf(Node::new(id, shape).paint(move |p, r| {
            p.rect(r, 16.0, c.text.with_alpha(0.06 + 0.05 * m.hover));
            let spec = TextSpec::new(name, theme::font(14.0, 400)).ellipsis();
            let l = p.layout_text(&spec, Some(r.w - 60.0));
            let at = r.center() - l.size * 0.5;
            p.text(&l, at, if url.is_empty() { c.placeholder } else { c.text });
            if scene.loading {
                spin(p, vec2(at.x - 14.0, r.center().y), 13.0, time, c.text_secondary);
            }
            if focus {
                focus_ring(p, r, 16.0, c.accent_text);
            }
        }));
        let resp = resp.tooltip(ui, tr("改网址", "Change the address"));
        if resp.clicked() {
            // 用键盘来的会全部选中，直接打就换掉；用鼠标来的选不中，就空着，现在的网址当提示
            self.edit_address(resp.focus_visible);
        }
    }
    fn edit_address(&mut self, whole: bool) {
        self.viewer.address = Some(if whole { self.store.state.browser.url.clone() } else { String::new() });
    }

    /// 画面上方：要你做什么。验证码在这里也能填
    fn live_ask(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let Some((item, b)) = self.viewer.asked.clone() else { return };
        let done = self.viewer.done.is_some();
        let id = Id::new("live-ask");
        let glass = theme::glass(c.composer, 0.62, ui.theme().dark);
        let wide = b.kind == "code" && !done;
        let style = Style::column().max_width(560.0).width(if wide { Len::FULL } else { Len::Auto }).shrink(0.0).padding((16.0, 10.0));
        let text = if done { tr("好了，它接着做", "Done, it carries on") } else { b.title.as_str() };
        ui.describe(id, Semantics::new(Role::Alert, text));
        ui.add(Node::new(id, style).raised().glass(glass, 20.0, GlassState::default()), |ui| {
            if done {
                row().gap(9.0).min_height(22.0).justify(Justify::Center).show(ui, |ui| {
                    let k = ui.animate_from(id.with("draw"), 0.0, 1.0, spring(0.5, 0.0));
                    ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| check(p, r, k, 1.9, c.success));
                    label(text, theme::TEXT, 500, c.text).show(ui);
                });
                return;
            }
            row().wrap().gap(8.0).show(ui, |ui| {
                column().gap(1.0).grow(1.0).min_width(if wide { 150.0 } else { 0.0 }).show(ui, |ui| {
                    label(text, theme::TEXT, 600, c.text).show(ui);
                    if let Some(h) = &b.hint {
                        label(h.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                    }
                });
                if wide {
                    let key = self.chat.first_id(&item).to_string();
                    let room = ui.rect_of(id.with("code")).map_or(230.0, |r| r.w);
                    let site = self.store.browsing().map(|(_, b)| b.site.clone()).unwrap_or_default();
                    column().grow(1.0).min_width(230.0).show(ui, |ui| {
                        self.code_row(ui, id.with("code"), &item, &key, &b);
                        self.auto_rows(ui, id.with("auto"), &item, &key, &b, &site, room);
                    });
                }
            });
            if let Some(e) = b.error.as_ref().filter(|_| b.kind != "code") {
                ui.space(6.0);
                reason(ui, e);
            }
        });
    }

    /// 画面。没接管时点一下就是接管；接管以后鼠标键盘都归网页
    fn stage(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let id = stage_id();
        let now = ui.time();
        self.keep_size(ui, id);
        let user = self.store.state.browser.control == Hand::User;
        let working = !user && self.browser_note().is_some_and(|n| n.0 == working());
        let (frame, line, focus) = match &self.store.live {
            Some(l) => (l.frame.clone(), l.line.clone(), l.scene.focus.clone()),
            None => (None, Line::Connecting, None),
        };
        self.tidy(ui, frame.as_ref());
        if user && ui.has_focus(id) {
            self.keys(ui, focus.as_ref().is_some_and(|f| f.kind != "password"));
        } else {
            self.viewer.preedit.clear();
        }
        let resp = ui.interact(id, if user { Sense::CLICK | Sense::DRAG | Sense::SCROLL } else { Sense::CLICK });
        ui.describe(id, Semantics::new(if user { Role::Label } else { Role::Button }, if user { tr("网页，按 F6 离开", "Web page, press F6 to leave") } else { tr("网页，点一下接管", "Web page, click to take over") }));
        if let Some(f) = &frame {
            if user {
                self.mouse(ui, &resp, f);
            } else if resp.clicked() {
                self.take_over(ui, resp.focus_visible);
            }
        }

        let glow = ui.animate_bool(id.with("glow"), working, Spring::SMOOTH).clamp(0.0, 1.0);
        let lost = ui.animate_bool(id.with("lost"), line == Line::Lost && frame.is_some(), Spring::SMOOTH).clamp(0.0, 1.0);
        let refused = if let Line::Refused(why) = &line { Some(why.clone()) } else { None };
        let ring = resp.focus_visible;
        let style = Style::stack().grow(1.0).width(Len::FULL).min_height(0.0);
        let some = frame.is_some();
        ui.add(
            Node::new(id, style).paint(move |p, r| {
                let Some(f) = &frame else {
                    return p.rect(r, CORNER, c.bubble);
                };
                let at = fitted(r, f.w, f.h);
                if glow > 0.0 {
                    // 画面外面一圈淡蓝色的光：现在是它在操作
                    p.shadow(at, CORNER, Shadow::new(c.link.fade(0.5 * glow), 24.0, 0.0));
                }
                p.image(&f.image, at, CORNER, Fit::Stretch);
                p.stroke(at, CORNER, 1.0, c.text.with_alpha(0.12));
                if glow > 0.0 {
                    p.stroke(at.expand(1.5), CORNER + 1.5, 1.5, c.link.fade(0.6 * glow));
                }
                if lost > 0.0 {
                    p.rect(at, CORNER, c.background.with_alpha(0.55 * lost));
                }
                if ring && !user {
                    focus_ring(p, at, CORNER, c.accent_text);
                } else if ring {
                    // 正在往网页里打字，圈淡一点，不抢眼
                    p.stroke(at.expand(1.5), CORNER + 1.5, 1.5, c.text.with_alpha(0.35));
                }
            }),
            |ui| {
                let middle = Style::column().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).align(Align::Center).justify(Justify::Center).gap(12.0).padding(20.0);
                ui.add(Node::new(id.with("middle"), middle), |ui| {
                    if let Some(why) = refused {
                        label(why, theme::TEXT, 400, c.text).text_align(TextAlign::Center).show(ui);
                        if Pill::new(tr("再试一次", "Try again"), Kind::Grey).show(ui).clicked() {
                            self.store.watch_again();
                        }
                    } else if !some || lost > 0.0 {
                        let text = if some { tr("正在重新连接", "Reconnecting") } else { tr("正在打开", "Opening") };
                        waiting(ui, id.with("wait"), text, if some { lost } else { 1.0 });
                    }
                });
                self.over_stage(ui, now);
            },
        );
    }

    /// 浮在画面上的两样：刚接管时的一句话，和输入法里还没上屏的字
    fn over_stage(&mut self, ui: &mut Ui, now: f64) {
        let c = pal(ui);
        if let Some((t, keys)) = self.viewer.taken {
            let (k, _) = once(ui, t, 0.35, 0.1);
            let left = (1.7 - (now - t)) as f32;
            if left <= 0.0 {
                self.viewer.taken = None;
            } else {
                ui.request_repaint_after((left - 0.25).max(0.0));
                if left < 0.25 {
                    ui.request_repaint();
                }
                let id = Id::new("taken");
                let glass = theme::glass(c.name_pill, 0.72, ui.theme().dark);
                let place = Style::column().absolute(Some(0.0), Some(14.0), Some(0.0), None).align(Align::Center);
                let text = if keys { tr("你来操作了，按 F6 出来", "You are in control, F6 to leave") } else { tr("你来操作了", "You are in control") };
                ui.describe(id, Semantics::new(Role::Alert, text));
                ui.add(Node::new(id.with("place"), place).inert(true), |ui| {
                    let node = Node::new(id, Style::row().height(32.0).padding((15.0, 0.0))).raised().opacity((left / 0.25).min(k).clamp(0.0, 1.0)).scale(0.94 + 0.06 * k);
                    ui.add(node.glass(glass, 16.0, GlassState::default()), |ui| label(text, 14.0, 500, c.text).show(ui));
                });
            }
        }
        if !self.viewer.preedit.is_empty()
            && let Some(r) = ui.rect_of(stage_id())
        {
            // 靠右边时往左放，字才不会出去
            let at = self.caret(r) - r.min();
            let (left, right) = if at.x < r.w * 0.6 { (Some(at.x), None) } else { (None, Some(r.w - at.x)) };
            let place = Style::row().absolute(left, Some((at.y + 10.0).min(r.h - 34.0)), right, None).height(30.0).padding((10.0, 0.0));
            ui.add(Node::new(Id::new("preedit"), place).raised().inert(true).paint(move |p, r| {
                p.rect(r, 9.0, c.bubble);
                p.stroke(r, 9.0, 1.0, c.hairline);
            }), |ui| label(self.viewer.preedit.as_str(), theme::TEXT, 400, c.text).show(ui));
        }
    }

    /// 光标大概在哪：最后点的地方，没点过就当在画面中间
    fn caret(&self, stage: Rect) -> Vec2 {
        self.viewer.caret.unwrap_or(stage.center())
    }

    /// 下面一条：谁在操作
    fn live_foot(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let user = self.store.state.browser.control == Hand::User;
        let card = self.store.browsing().map(|(_, b)| (b.status, b.step.clone()));
        let looking = self.store.browsing().and_then(|(_, b)| b.block.as_ref()).is_some_and(Block::looking);
        let nod = self.store.nodding();
        let (text, step, kind) = match card {
            _ if user => (tr("你在操作", "You are in control"), None, Kind::Grey),
            _ if nod => (tr("等你点头", "Needs your approval"), None, Kind::Grey),
            Some((BrowserStatus::Working, step)) => (tr("它在操作", "Working"), step, Kind::Grey),
            Some((BrowserStatus::Blocked, _)) if looking => (tr("在等验证码", "Waiting for a code"), None, Kind::Grey),
            Some((BrowserStatus::Blocked, _)) => (tr("在等你", "Your turn"), None, Kind::Brick),
            _ => (tr("现在没有人在操作", "Nobody is using it"), None, Kind::Grey),
        };
        let ask = self.store.live.as_ref().and_then(|l| l.asking);
        let id = Id::new("live-foot");
        ui.describe(id, Semantics::new(Role::Alert, text));
        let glass = theme::glass(c.composer, 0.62, ui.theme().dark);
        let style = Style::row().height(46.0).shrink(0.0).max_width(560.0).padding((18.0, 0.0, 6.0, 0.0)).gap(10.0);
        ui.add(Node::new(id, style).raised().glass(glass, 23.0, GlassState::default()), |ui| {
            label(text, theme::TEXT, 500, c.text).styled(|s| s.shrink(0.0)).show(ui);
            if let Some(s) = step {
                label(s, theme::SMALL, 400, c.text_secondary).ellipsis().styled(|s| s.min_width(0.0).shrink(1.0)).show(ui);
            }
            ui.space(4.0);
            // 要点的卡片在对话里
            if nod && Pill::new(tr("去看看", "Take a look"), Kind::Brick).height(34.0).show(ui).clicked() {
                self.open(Page::Chat);
            }
            let hand = if user { tr("交还给它", "Hand back") } else { tr("接管", "Take over") };
            let resp = Pill::new(hand, kind).height(34.0).busy(ask.is_some()).id(hand_id()).show(ui);
            if resp.clicked() {
                if user {
                    self.store.hand(Hand::Agent);
                } else {
                    self.take_over(ui, resp.focus_visible);
                }
            }
        });
    }

    fn take_over(&mut self, ui: &mut Ui, keys: bool) {
        self.store.hand(Hand::User);
        self.viewer.taken = Some((ui.time(), keys));
        // 又来点了，就不自动回对话
        (self.viewer.asked, self.viewer.done) = (None, None);
        ui.focus(stage_id());
        ui.request_repaint();
    }

    /// 告诉服务器画面有多大。拉窗口时等停下来 0.3 秒再说
    fn keep_size(&mut self, ui: &mut Ui, id: Id) {
        if ui.window_state().hidden || system::minimized() {
            return self.store.pause();
        }
        let Some(r) = ui.rect_of(id).filter(|r| r.w > 40.0 && r.h > 40.0) else { return ui.request_repaint() };
        let now = ui.time();
        let size = Size { w: r.w.round(), h: r.h.round(), dpr: ui.scale_factor() };
        let v = &mut self.viewer;
        if v.size.0 != size {
            v.size = (size, now);
        }
        let still = now - v.size.1;
        if v.told.is_none() || still >= 0.3 {
            v.told = Some(size);
        } else if v.told != Some(size) {
            ui.request_repaint_after((0.31 - still) as f32);
        }
        let grab = std::mem::take(&mut v.grab);
        self.store.watch(v.told.unwrap_or(size));
        if grab {
            self.take_over(ui, false);
            if self.store.state.browser.url.is_empty() && self.store.browsing().is_none() {
                self.edit_address(false);
            }
        }
    }

    /// 旧画面在显卡上攒多了就清掉，不等界面库自己过几秒再清
    fn tidy(&mut self, ui: &mut Ui, frame: Option<&Frame>) {
        let (Some(l), Some(f)) = (&self.store.live, frame) else { return };
        let v = &mut self.viewer;
        if std::mem::replace(&mut v.frames, l.frames) != l.frames {
            // 连同缩小的那几层，多三分之一
            v.spent += f.image.pixels().len() * 4 / 3;
            if v.spent > SPENT {
                v.spent = 0;
                ui.release_memory();
            }
        }
    }

    fn mouse(&mut self, ui: &mut Ui, resp: &Response, f: &Frame) {
        let r = fitted(resp.rect, f.w, f.h);
        let at = |p: Vec2| (((p.x - r.x) / r.w * f.w).clamp(0.0, f.w - 1.0), ((p.y - r.y) / r.h * f.h).clamp(0.0, f.h - 1.0));
        let Some(p) = resp.pointer else { return };
        let (x, y) = at(p);
        let from = p - resp.drag_delta;
        if resp.drag_started && r.contains(from) {
            let (x, y) = at(from);
            self.viewer.dragging = true;
            self.store.touch(Input::Down { x, y });
        }
        if self.viewer.dragging {
            if resp.drag_delta != Vec2::ZERO {
                self.store.touch(Input::Move { x, y });
            }
            if resp.drag_stopped || !resp.dragged {
                self.viewer.dragging = false;
                self.store.touch(Input::Up { x, y });
            }
        } else if (resp.clicked() || resp.secondary_clicked) && r.contains(p) {
            self.viewer.caret = Some(p);
            // 第一下已经发过了，这是第二下
            let n = resp.double_clicked.then_some(2);
            self.viewer.hover = (x, y);
            self.store.touch(Input::Click { x, y, n, b: resp.secondary_clicked.then_some("right") });
        } else if resp.hovered && r.contains(p) && self.viewer.hover != (x, y) {
            self.viewer.hover = (x, y);
            self.store.touch(Input::Move { x, y });
        }
        let wheel = ui.wheel(resp.id);
        if wheel != Vec2::ZERO && r.contains(p) {
            ui.take_wheel(true, true);
            // 滚一格在这里是 60，在 Chrome 里是 100
            self.store.touch(Input::Wheel { x, y, dx: -wheel.x / 0.6, dy: -wheel.y / 0.6 });
        }
    }

    /// 键盘归网页：在界面自己用掉之前先拿走。`ime`：光标在能打中文的框里
    fn keys(&mut self, ui: &mut Ui, ime: bool) {
        let (mut out, mut paste, mut leave, mut address) = (Vec::new(), false, false, false);
        let v = &mut self.viewer;
        ui.consume_events(|e, m| {
            match e {
                Event::Key { key, pressed: true, .. } => match (*key, m.ctrl, m.alt) {
                    (Key::F(6), ..) => leave = true,
                    (Key::F(5), ..) | (Key::Char('r'), true, false) => out.push(Input::Reload),
                    (Key::Char('l'), true, false) => address = true,
                    (Key::Char('v'), true, false) => paste = true,
                    (Key::Left, false, true) => out.push(Input::Back),
                    (Key::Right, false, true) => out.push(Input::Forward),
                    // 能打出字的，等后面那个打字的事件
                    (Key::Char(_) | Key::Space, ctrl, alt) if ctrl == alt => {}
                    (k, ..) => {
                        let Some(k) = key_name(k) else { return false };
                        out.push(Input::Key { k, mods: m.alt as u8 | (m.ctrl as u8) << 1 | (m.logo as u8) << 2 | (m.shift as u8) << 3 });
                    }
                },
                Event::Text(s) => out.extend(typed(s)),
                Event::ImeCommit(s) => {
                    v.preedit.clear();
                    out.push(Input::Text { s: s.clone() });
                }
                Event::ImePreedit { text, .. } => v.preedit = text.clone(),
                _ => return false,
            }
            true
        });
        for e in out {
            self.store.touch(e);
        }
        if let Some(s) = self.store.copied.take() {
            ui.copy_text(s);
        }
        if paste && let Some(s) = ui.clipboard_text() {
            self.store.touch(Input::Text { s });
        }
        if ime && let Some(r) = ui.rect_of(stage_id()) {
            ui.set_ime_area(Rect::from_min_size(self.caret(r), vec2(1.0, 20.0)));
        } else {
            self.viewer.preedit.clear();
        }
        if leave {
            ui.focus(hand_id());
        }
        if address {
            self.edit_address(true);
        }
    }

    /// 网页的确认框
    fn page_dialog(&mut self, ui: &mut Ui) {
        let user = self.store.state.browser.control == Hand::User;
        let dialog = self.store.live.as_ref().and_then(|l| l.scene.dialog.clone()).filter(|_| user);
        let v = &mut self.viewer;
        match &dialog {
            None => (v.asking, v.answered) = (false, false),
            Some(_) => v.asking = !v.answered,
        }
        let title = tf!("{} 问你", "{} asks", site(&self.store.state.browser.url));
        let answer = Alert::new(title).message(dialog.map(|d| d.message).unwrap_or_default()).buttons(tr(["取消", "确定"], ["Cancel", "OK"])).id(Id::new("page-dialog")).show(ui, &mut v.asking);
        if let Some(i) = answer {
            v.answered = true;
            self.store.touch(Input::Dialog { ok: i == 1 });
            ui.focus(stage_id());
        }
    }
}

fn stage_id() -> Id {
    Id::new("live-stage")
}
fn hand_id() -> Id {
    Id::new("live-hand")
}

/// 收起来的路上还要显示的内容：现在有就记下，没有就用上次的
fn kept<T: Clone + 'static>(ui: &mut Ui, id: Id, now: Option<T>) -> Option<T> {
    if now.is_some() {
        ui.set_state(id, now.clone());
        return now;
    }
    ui.state::<Option<T>>(id)
}

/// 转圈和一句话，底是实色的小条，在什么画面上都看得清
fn waiting(ui: &mut Ui, id: Id, text: &str, k: f32) {
    let c = pal(ui);
    ui.describe(id, Semantics::new(Role::Alert, text));
    let style = Style::row().gap(8.0).height(34.0).padding((15.0, 0.0));
    ui.add(Node::new(id, style).opacity(k).paint(move |p, r| p.rect(r, 17.0, c.bubble)), |ui| {
        Spinner::new().size(14.0).color(c.text_secondary).label(text).show(ui);
        label(text, 14.0, 400, c.text).show(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_site() {
        assert_eq!(site("https://www.dticket.railway.co.th/a?b=c"), "dticket.railway.co.th");
        assert_eq!(site("http://127.0.0.1:9000/signin"), "127.0.0.1:9000");
        assert_eq!(site(""), "");
    }

    #[test]
    fn a_picture_is_centred_and_keeps_its_shape() {
        assert_eq!(fitted(rect(10.0, 20.0, 1000.0, 1001.0), 1280.0, 800.0), rect(10.0, 208.0, 1000.0, 625.0));
        assert_eq!(fitted(rect(0.0, 0.0, 1000.0, 500.0), 1000.0, 1000.0), rect(250.0, 0.0, 500.0, 500.0));
    }

    #[test]
    fn letters_are_keys_and_the_rest_is_text() {
        let key = |k: &str| Input::Key { k: k.into(), mods: 0 };
        assert_eq!(typed("a1 .你"), [key("a"), key("1"), key(" "), Input::Text { s: ".".into() }, Input::Text { s: "你".into() }]);
        assert!(typed("\r\u{8}").is_empty());
    }
}
