//! 对话：一条条气泡、滚动、建议回答、消息出现时的动作。
use std::collections::{HashMap, HashSet};

use synex_ui::anim::SpringState;
use synex_ui::prelude::*;

use super::App;
use super::icons::VOICE;
use super::text::{self, Reveal};
use super::theme::{self, FAR, JOINED, NEAR, PAD, ROUND, pal};
use super::widgets::{Kind, Pill, column, dashed, label, once, row, spring, sprung};
use crate::core::lang::tr;
use crate::core::store::Moved;
use crate::core::system::{clock, day_label, local};
use crate::core::{Card, Item, ItemKind};
use crate::tf;

/// 三个点的气泡有多宽、多高
const DOTS: Vec2 = vec2(62.0, 49.0);
/// 视野外多排这么多，滚动时不会看到空白
const MARGIN: f32 = 420.0;
const GUESS: f32 = 90.0;
/// 不是真的消息，是它先说的那句话
const WELCOME: &str = "welcome";

/// 从某处飞过来变成你的气泡
pub struct Flight {
    item: String,
    text: String,
    from: Rect,
    /// 里面的字从哪里开始
    text_from: Vec2,
    since: f64,
    reply: bool,
}

/// 选了一个建议回答以后，正在收起来的那几行
struct Leaving {
    item: String,
    replies: Vec<String>,
    picked: usize,
    since: f64,
}

/// 卡片里正在改的正文
pub struct BodyEdit {
    /// 是从哪一份改起的
    from: String,
    pub text: String,
}

impl BodyEdit {
    pub fn new(body: &str) -> Self {
        BodyEdit { from: body.into(), text: body.into() }
    }
    /// 在手机上改过、又撤回来了：这里没动过就换成新的，动过就留着这里写的
    pub fn follow(&mut self, body: &str) {
        if self.from != body {
            if self.text == self.from {
                self.text = body.into();
            }
            self.from = body.into();
        }
    }
}

#[derive(Default)]
pub struct Chat {
    heights: HashMap<String, f32>,
    /// 哪一条不动，其余往上下排。空是最后面
    anchor: Option<String>,
    /// 它上次排在第几个
    anchor_at: usize,
    at: Option<SpringState>,
    to: f32,
    stick: bool,
    fresh: u8,
    view: Rect,
    /// 上下两截的高度，量出来的
    spans: (f32, f32),
    push: f32,
    far: f32,
    built: (bool, bool),
    known: HashSet<String>,
    started: bool,
    arrivals: u64,
    /// 刚来的，正在放出现的动作
    born: HashMap<String, f64>,
    reveal: HashMap<String, Reveal>,
    greeting: Option<Greeting>,
    replies_since: Option<(String, f64)>,
    leaving: Option<Leaving>,
    pub flights: Vec<Flight>,
    typing: Option<f64>,
    pub jump: Option<String>,
    flash: Option<(String, f64)>,
    focus: Option<Id>,
    moved: f64,
    /// 刚发出去、服务器还没确认的附件名
    pub outgoing: HashMap<String, Vec<String>>,
    /// 卡片上还没提交的改动
    pub edits: HashMap<String, BodyEdit>,
    pub always: HashSet<String>,
    pub open: HashSet<String>,
    /// 挪过地方的卡片原来的 id。画的时候还用它，样子才接得上
    first: HashMap<String, String>,
    slide: Option<Slide>,
}

/// 一张卡片从上面挪到最下面，中间的几条往上让
struct Slide {
    card: String,
    over: Vec<String>,
    since: f64,
}

#[derive(Clone)]
struct Row {
    id: String,
    /// 在 `items` 里的位置；空是「正在输入」
    item: Option<usize>,
    gap: f32,
    above: bool,
    below: bool,
    /// 上面写一行时间：换了一天，或者隔了很久
    when: Option<String>,
}

/// 隔这么久没说话，再写一次时间
const LULL: f64 = 3_600_000.0;
const DAY: f64 = 86_400_000.0;

/// 开头那句欢迎。第一条消息一来它就没了，留着样子好淡出
struct Greeting {
    none: bool,
    shape: Shape,
    max: f32,
    at: Rect,
    /// 上次画它是什么时候
    seen: f64,
    /// 点走的那一行，它自己飞出去
    picked: Option<usize>,
    leaving: Option<f64>,
}

/// 气泡的四个角
#[derive(Clone, Copy)]
pub struct Shape {
    pub mine: bool,
    above: bool,
    below: bool,
}

pub fn scope() -> Id {
    Id::new("chat-rows")
}
/// 一条消息的气泡
pub fn bubble_id(item: &str) -> Id {
    scope().with(item).with("bubble")
}

impl Shape {
    fn radii(self, ui: &mut Ui, id: Id) -> Radii {
        let to = |on: bool| if on { JOINED } else { ROUND };
        let a = ui.animate(id.with("corner-a"), to(self.above), Spring::SMOOTH);
        let b = ui.animate(id.with("corner-b"), to(self.below), Spring::SMOOTH);
        if self.mine { Radii::new(ROUND, a, b, ROUND) } else { Radii::new(a, ROUND, ROUND, b) }
    }
}

/// 三个点依次起伏
fn dots(p: &mut Painter, r: Rect, time: f64, o: f32, still: bool, c: Color) {
    for i in 0..3 {
        let t = (time * 1.15 - i as f64 * 0.16).rem_euclid(1.0) as f32;
        let up = if still || t > 0.5 { 0.0 } else { (t * 2.0 * std::f32::consts::PI).sin() };
        let at = vec2(r.x + PAD + 5.0 + i as f32 * 12.0, r.y + DOTS.y * 0.5 - 3.5 * up);
        p.circle(at, 3.6, c.fade(o * (0.45 + 0.4 * up)));
    }
}

impl Chat {
    pub fn new() -> Chat {
        Chat { stick: true, fresh: 3, ..Default::default() }
    }

    /// 有没有对话滑到头像下面
    pub fn under(&self, head: f32) -> bool {
        self.at.is_some_and(|a| a.value - self.spans.0 < head - 24.0)
    }

    /// 离底部多远
    pub fn far(&self) -> f32 {
        self.far
    }

    pub fn go_down(&mut self) {
        self.stick = true;
        // 太远就先跳近一点，滚起来不会飞一大段
        if let Some(at) = &mut self.at
            && self.far > self.view.h * 1.6
        {
            self.anchor = None;
            at.value = self.view.h + self.view.h * 0.8;
            at.velocity = 0.0;
            self.to = at.value;
        }
    }

    /// 键盘翻页
    pub fn page(&mut self, pages: f32) {
        self.push -= pages * self.view.h * 0.8;
        self.stick &= pages > 0.0;
    }

    /// 看看多了哪些消息，新来的要放动作
    fn notice(&mut self, items: &[Item], arrivals: u64, ready: bool, now: f64) {
        if !ready {
            return;
        }
        if self.started && self.arrivals == arrivals && items.last().is_none_or(|i| self.known.contains(&i.id)) {
            return;
        }
        self.arrivals = arrivals;
        let new: Vec<&Item> = items.iter().rev().take_while(|i| !self.known.contains(&i.id)).collect();
        // 第一次打开，或者离开很久回来，不一条条放
        if self.started && new.len() <= 4 {
            for i in &new {
                if i.kind == ItemKind::Agent && (i.streaming || self.typing.is_some()) {
                    self.reveal.insert(i.id.clone(), Reveal::default());
                } else {
                    self.born.insert(i.id.clone(), now);
                }
            }
        } else {
            for i in new.iter().filter(|i| i.streaming) {
                self.reveal.insert(i.id.clone(), Reveal::whole(&i.text));
            }
        }
        self.started = true;
        self.known.extend(items.iter().map(|i| i.id.clone()));
    }

    /// 卡片挪到最下面了：接着原来的样子，不重新出现
    pub fn moved(&mut self, m: Moved, items: &[Item], now: f64) {
        if let Some(h) = self.heights.remove(&m.old) {
            self.heights.insert(m.new.clone(), h);
        }
        // 它是基准的话，换成顶上来的那一条，整段对话就不动
        if self.anchor.as_ref() == Some(&m.old) {
            self.anchor = items.get(m.at).map(|i| i.id.clone());
        }
        // 基准在它下面：它本来就在视野上面，跟着往下翻就行，不用滑
        let above = items.iter().skip(m.at + 1).any(|i| self.anchor.as_ref() == Some(&i.id));
        self.known.insert(m.new.clone());
        self.first.insert(m.new.clone(), self.first.get(&m.old).cloned().unwrap_or(m.old));
        let over = items.iter().skip(m.at).map(|i| i.id.clone()).take_while(|i| *i != m.new).collect();
        self.slide = (self.stick && !above).then_some(Slide { card: m.new, over, since: now });
    }
    pub fn first_id<'a>(&'a self, item: &'a str) -> &'a str {
        self.first.get(item).map_or(item, |s| s)
    }
    /// 正在挪的时候，这一条离它最后的位置还有多远
    fn slid(&mut self, ui: &mut Ui, id: &str) -> f32 {
        let Some(s) = self.slide.as_ref().filter(|_| !ui.reduced_motion()) else { return 0.0 };
        let (k, over) = once(ui, s.since, 0.42, 0.0);
        let d = if s.card == id {
            -s.over.iter().map(|i| self.height(i)).sum::<f32>()
        } else if s.over.iter().any(|i| i == id) {
            self.height(&s.card)
        } else {
            0.0
        };
        if over {
            self.slide = None;
        }
        d * (1.0 - k)
    }

    fn height(&self, id: &str) -> f32 {
        self.heights.get(id).copied().unwrap_or(GUESS)
    }
}

impl App {
    fn rows(&self) -> Vec<Row> {
        let items = &self.store.state.items;
        let mut rows: Vec<Row> = Vec::with_capacity(items.len() + 1);
        let mut mine = None;
        // 每一条都去问系统是哪天太慢：按现在的时差算，靠近半夜的才问（有的地方冬天夏天差一小时）
        let now = self.now();
        let l = local(now);
        let zone = l.days() as f64 * DAY + (l.hour * 60 + l.minute) as f64 * 60_000.0 - (now / 60_000.0).floor() * 60_000.0;
        let day = |at: f64| {
            let d = (at + zone) / DAY;
            if (d.fract() - 0.5).abs() > 0.41 { local(at).days() as f64 } else { d.floor() }
        };
        let mut last: Option<f64> = None;
        for (i, it) in items.iter().enumerate() {
            if it.kind == ItemKind::Card && matches!(it.card, None | Some(Card::Unknown)) {
                continue;
            }
            let me = it.kind == ItemKind::User;
            // 有「每天早上 8 点」这样一行说明的，另起一组
            let new_day = last.is_none_or(|l| day(l) != day(it.at));
            let when = (it.at > 0.0 && (new_day || last.is_some_and(|l| it.at - l > LULL))).then(|| if new_day { format!("{} {}", day_label(it.at, now), clock(it.at)) } else { clock(it.at) });
            last = Some(it.at);
            let above = mine == Some(me) && it.event.is_none() && when.is_none();
            if above && let Some(r) = rows.last_mut() {
                r.below = true;
            }
            let gap = if rows.is_empty() { 0.0 } else if above { NEAR } else { FAR };
            rows.push(Row { id: it.id.clone(), item: Some(i), gap, above, below: false, when });
            mine = Some(me);
        }
        let extra = if self.is_typing() {
            "typing"
        } else if self.no_ai() || rows.is_empty() {
            WELCOME
        } else {
            return rows;
        };
        let above = mine == Some(false);
        if above && let Some(r) = rows.last_mut() {
            r.below = true;
        }
        let gap = if rows.is_empty() { 0.0 } else if above { NEAR } else { FAR };
        rows.push(Row { id: extra.into(), item: None, gap, above, below: false, when: None });
        rows
    }

    /// 没有接 AI，也没有开演示，它回不了话
    fn no_ai(&self) -> bool {
        !self.store.state.demo && !self.store.state.ai.configured
    }

    /// 还没有内容，或者还没接 AI 时，它先说的那句话
    fn welcome(&mut self, ui: &mut Ui, shape: Shape, max: f32) {
        let none = self.no_ai();
        let picked = self.say_welcome(ui, none, shape, max, None, 1.0);
        let at = ui.rect_of(bubble_id(WELCOME)).unwrap_or_default();
        self.chat.greeting = Some(Greeting { none, shape, max, at, seen: ui.time(), picked, leaving: None });
    }

    /// 返回点了第几行
    fn say_welcome(&mut self, ui: &mut Ui, none: bool, shape: Shape, max: f32, gone: Option<usize>, o: f32) -> Option<usize> {
        let c = pal(ui);
        let mut picked = None;
        let (text, list) = if none {
            (tr("我还没有接上 AI，现在回不了你的话。", "I am not connected to an AI yet, so I cannot answer."), tr(&["接上 AI", "先看演示"][..], &["Connect AI", "See the demo"][..]))
        } else {
            (tr("想让我做什么，直接说就行。可以先试试：", "Just say what you need. You could start with:"), tr(&["看看我明天的安排", "每天早上 8 点告诉我天气", "你能做什么"][..], &["What is on for tomorrow?", "Tell me the weather at 8 every morning", "What can you do?"][..]))
        };
        let id = bubble_id(WELCOME);
        let radii = shape.radii(ui, id);
        let style = Style::column().padding(PAD).width(max.min(360.0)).gap(12.0);
        ui.add(Node::new(id, style).opacity(o).inert(o < 1.0).paint(move |p, r| p.rect(r, radii, c.bubble)), |ui| {
            label(text, theme::TEXT, 400, c.text).show(ui);
            column().gap(8.0).show(ui, |ui| {
                for (i, s) in list.iter().enumerate() {
                    let r = dashed_row(ui, id.with(("start", none, i)), s, if gone == Some(i) { 0.0 } else { 1.0 }, 0.0);
                    if !r.clicked() {
                        continue;
                    }
                    picked = Some(i);
                    match (none, i) {
                        (true, 0) => self.open_ai_settings(),
                        (true, _) => self.store.set_demo(true),
                        _ => {
                            let before = self.store.arrivals;
                            self.store.send(s, vec![], false);
                            let at = r.rect.min() + vec2(13.0, (r.rect.h - theme::TEXT * 1.4) * 0.5);
                            self.fly(ui, before, s, r.rect, at, true, vec![]);
                        }
                    }
                }
            });
        });
        picked
    }

    /// 欢迎刚没了的那一下，在原来的地方淡出，不占位置
    fn farewell(&mut self, ui: &mut Ui, origin: Vec2) {
        let now = ui.time();
        let Some(g) = &mut self.chat.greeting else { return };
        if g.leaving.is_none() && (now - g.seen > 0.25 || ui.reduced_motion()) {
            self.chat.greeting = None;
            return;
        }
        let o = 1.0 - ((now - *g.leaving.get_or_insert(now)) / 0.2) as f32;
        if o <= 0.0 {
            self.chat.greeting = None;
            return;
        }
        ui.request_repaint();
        let (none, shape, max, picked, at) = (g.none, g.shape, g.max, g.picked, g.at.min() - origin);
        let place = Style::column().absolute(Some(at.x), Some(at.y), None, None);
        ui.add(Node::new(Id::new("farewell"), place), |ui| {
            _ = self.say_welcome(ui, none, shape, max, picked, o.min(0.999));
        });
    }

    /// 在忙，但还没有正在写的消息
    fn is_typing(&self) -> bool {
        let s = &self.store.state;
        s.run.busy() && !s.items.last().is_some_and(|i| i.streaming)
    }

    /// 发出一条消息，气泡从输入框升起
    pub fn send(&mut self, ui: &mut Ui, words: &str, files: Vec<crate::core::store::Draft>, from: Rect, text_from: Vec2) {
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        let before = self.store.arrivals;
        self.store.send(words, files, false);
        self.fly(ui, before, words, from, text_from, false, names);
    }

    #[allow(clippy::too_many_arguments)]
    fn fly(&mut self, ui: &mut Ui, before: u64, words: &str, from: Rect, text_from: Vec2, reply: bool, names: Vec<String>) {
        if self.store.arrivals == before {
            return;
        }
        let Some(item) = self.store.state.items.last().map(|i| i.id.clone()) else { return };
        let now = ui.time();
        self.chat.known.insert(item.clone());
        self.chat.arrivals = self.store.arrivals;
        let words = words.trim();
        if !names.is_empty() {
            self.chat.outgoing.insert(item.clone(), names);
            self.chat.born.insert(item, now);
        } else if from.is_empty() || ui.reduced_motion() || words.chars().count() > 400 {
            self.chat.born.insert(item, now);
        } else {
            self.chat.flights.push(Flight { item, text: words.into(), from, text_from, since: now, reply });
        }
        self.chat.go_down();
        ui.request_repaint();
    }

    /// 选了一个建议回答：那一行飞出去变成你的气泡，其余收起
    fn pick_reply(&mut self, ui: &mut Ui, item: &str, replies: &[String], picked: usize, row: Rect) {
        let before = self.store.arrivals;
        self.store.send(&replies[picked], vec![], true);
        self.chat.leaving = Some(Leaving { item: item.into(), replies: replies.to_vec(), picked, since: ui.time() });
        self.fly(ui, before, &replies[picked], row, row.min() + vec2(13.0, (row.h - theme::TEXT * 1.4) * 0.5), true, vec![]);
    }

    /// 对话那一块。`top`、`bottom`：被顶部和输入框盖住的高度
    /// `clear`：从哪里往下才完全看得清，上面有头像
    pub(super) fn chat_view(&mut self, ui: &mut Ui, top: f32, bottom: f32, clear: f32) {
        let now = ui.time();
        let vid = Id::new("chat-view");
        let window = ui.window_size();
        let old = self.chat.view;
        let view = ui.rect_of(vid).unwrap_or(rect(0.0, 0.0, window.x, window.y));
        self.chat.view = view;
        self.chat.notice(&self.store.state.items, self.store.arrivals, self.store.ready, now);
        let typing = self.is_typing();
        self.chat.typing = typing.then(|| self.chat.typing.unwrap_or(now));

        let rows = self.rows();
        let bid = |s: &str| scope().with(s);
        for r in &rows {
            // 量出来的高度会因为对齐像素差不到 1，差那么一点不算变
            if let Some(h) = ui.rect_of(bid(&r.id)).map(|r| r.h)
                && (self.chat.height(&r.id) - h).abs() > 1.01
            {
                self.chat.heights.insert(r.id.clone(), h);
            }
        }

        // 跳到某一条（从活动页点过来）
        if let Some(j) = self.chat.jump.clone() {
            if rows.iter().any(|r| r.id == j) {
                self.chat.jump = None;
                self.chat.stick = false;
                self.chat.anchor = Some(j.clone());
                self.chat.to = top + 40.0;
                self.chat.at = Some(SpringState::at(top + 40.0));
                self.chat.spans = (f32::MAX, f32::MAX);
                self.chat.fresh = 3;
                self.chat.flash = Some((j, now));
            } else if !self.store.load_older() {
                // 断着线，更早的取不到。不能一直记着，不然等会儿自己跳走
                if self.store.state.has_more {
                    ui.show_toast(Toast::new(tr("那一条在更早的对话里，现在取不到，连上以后再点。", "That message is further back and cannot be loaded offline. Try again once connected.")));
                }
                self.chat.jump = None;
            }
        }

        let c = &mut self.chat;
        let mut a = match &c.anchor {
            // 那一条没了：同一个位置上的顶替，别的就不会动
            Some(id) => rows.iter().position(|r| &r.id == id).unwrap_or(c.anchor_at.min(rows.len())),
            None => rows.len(),
        };
        let sum = |c: &Chat, r: &[Row]| r.iter().map(|r| c.height(&r.id)).sum::<f32>();
        let (est_above, est_below) = (sum(c, &rows[..a]), sum(c, &rows[a..]));
        // 头尾都排出来了就用真的高度
        let measure = |id: Id, built: bool, last: f32, est: f32| match ui.rect_of(id).filter(|_| built) {
            Some(r) if (r.h - last).abs() <= 1.01 => last,
            Some(r) => r.h,
            None => est,
        };
        let above = measure(Id::new("chat-above"), c.built.0, c.spans.0, est_above);
        let below = measure(Id::new("chat-below"), c.built.1, c.spans.1, est_below);
        c.spans = (above, below);

        let high = top + above;
        let low = (view.h - bottom - below).min(high);
        c.to += std::mem::take(&mut c.push);
        if c.to <= low + 1.5 && c.fresh == 0 {
            c.stick = true;
        }
        c.to = if c.stick { low } else { c.to.clamp(low, high) };
        let resized = old.size() != view.size() && !old.is_empty();
        let at = c.at.get_or_insert(SpringState::at(c.to));
        if c.fresh > 0 || ui.reduced_motion() || (resized && c.stick) {
            *at = SpringState::at(c.to);
            c.fresh = c.fresh.saturating_sub(1);
            if c.fresh > 0 {
                ui.request_repaint();
            }
        } else if at.settled(c.to, 0.3) {
            *at = SpringState::at(c.to);
        } else {
            at.step(c.to, if c.stick { spring(0.42, 0.0) } else { spring(0.2, 0.0) }, ui.dt());
            c.moved = now;
            ui.request_repaint();
        }
        let mut y = at.value;
        c.far = (y - low).max(0.0);

        // 换一条在视野里的当基准，它不动，上下怎么变都不会跳
        {
            let sure = |c: &Chat, r: &Row| c.heights.contains_key(&r.id);
            let mut b = a;
            let mut yb = y;
            while b > 0 && yb > top * 0.6 && sure(c, &rows[b - 1]) {
                b -= 1;
                yb -= c.height(&rows[b].id);
            }
            while b < rows.len() && sure(c, &rows[b]) && yb + c.height(&rows[b].id) <= top * 0.6 {
                yb += c.height(&rows[b].id);
                b += 1;
            }
            if b != a && b < rows.len() {
                c.to += yb - y;
                if let Some(at) = &mut c.at {
                    at.value = yb;
                }
                // 两截的高度跟着换算，下一帧再量
                c.spans = (above + yb - y, below - (yb - y));
                (a, y) = (b, yb);
                c.anchor = Some(rows[b].id.clone());
            }
            c.anchor_at = a;
        }

        // 只排视野附近的
        let (mut first, mut last) = (a, a);
        let mut t = y;
        while first > 0 && t > -MARGIN {
            first -= 1;
            t -= c.height(&rows[first].id);
        }
        let mut t = y;
        while last < rows.len() && t < view.h + MARGIN {
            t += c.height(&rows[last].id);
            last += 1;
        }
        c.built = (first == 0, last == rows.len());
        if first == 0 && y - above > top - 700.0 {
            self.store.load_older();
        }

        let wide = (view.w - 32.0).clamp(40.0, theme::COLUMN);
        let x = ((view.w - wide) * 0.5).max(0.0);
        let resp = ui.interact(vid, Sense::SCROLL);
        let style = Style::column().fill().min_height(0.0);
        // 头像后面的字要干净地没掉，不能半透明地叠在一起：从这里往上整个不画，下面一小截淡入
        let cut = (clear - 24.0).max(0.0);
        let window = Style::column().absolute(Some(0.0), Some(cut), Some(0.0), Some(0.0));
        let window = Node::new(Id::new("chat-window"), window).clip(0.0).clip_fade(Edges::new(0.0, clear - cut, 0.0, bottom * 0.9)).scroll(vec2(0.0, cut - y));
        ui.add(Node::new(vid, style), |ui| ui.add(window, |ui| {
            let line = Style::column().absolute(Some(x), Some(0.0), None, None).width(wide).height(0.0);
            ui.add(Node::new(Id::new("chat-line"), line), |ui| {
                if !rows.iter().any(|r| r.id == WELCOME) {
                    self.farewell(ui, view.min() + vec2(x, y));
                }
                let up = Style::column().absolute(Some(0.0), None, Some(0.0), Some(0.0));
                ui.add(Node::new(Id::new("chat-above"), up), |ui| {
                    for r in &rows[first..a] {
                        self.row(ui, r, wide);
                    }
                });
                let down = Style::column().absolute(Some(0.0), Some(0.0), Some(0.0), None);
                ui.add(Node::new(Id::new("chat-below"), down), |ui| {
                    for r in &rows[a..last] {
                        self.row(ui, r, wide);
                    }
                });
            });
        }));

        let wheel = ui.wheel(vid).y;
        if wheel != 0.0 {
            self.chat.push += wheel;
            if wheel > 0.0 {
                self.chat.stick = false;
            }
            ui.take_wheel(false, true);
            ui.request_repaint();
        }
        // Tab 走到视野外的按钮时跟过去
        let focus = ui.focused();
        if focus != self.chat.focus {
            self.chat.focus = focus;
            if let Some(f) = focus.filter(|f| ui.focusable_in(vid).contains(f))
                && let Some(r) = ui.rect_of(f)
            {
                let (lo, hi) = (view.y + top + 8.0, view.bottom() - bottom - 8.0);
                let d = if r.y < lo { lo - r.y } else if r.bottom() > hi { (hi - r.bottom()).max(lo - r.y) } else { 0.0 };
                if d != 0.0 {
                    self.chat.push += d;
                    self.chat.stick = false;
                    ui.request_repaint();
                }
            }
        }
        self.scroll_bar(ui, view, top, bottom, resp.hovered);
        // 放完的动作收掉
        self.chat.born.retain(|_, t| now - *t < 1.5);
        self.chat.flash.take_if(|f| now - f.1 > 1.6);
    }

    fn scroll_bar(&mut self, ui: &mut Ui, view: Rect, top: f32, bottom: f32, over: bool) {
        let c = &mut self.chat;
        let total = c.spans.0 + c.spans.1;
        let room = view.h - top - bottom;
        let id = Id::new("chat-bar");
        let resp = ui.interact(id, Sense::DRAG);
        let now = ui.time();
        let near = over && ui.pointer().is_some_and(|p| p.x > view.right() - 26.0);
        let recent = now - c.moved < 0.9 && c.moved > 0.0;
        if recent {
            ui.request_repaint_after((0.92 - (now - c.moved)) as f32);
        }
        let on = total > room + 4.0 && (near || resp.hovered || resp.dragged || recent);
        let v = ui.animate_bool(id.with("on"), on, Spring::SMOOTH).clamp(0.0, 1.0);
        if v <= 0.0 || total <= room {
            return;
        }
        let track = view.h - top - bottom;
        let len = (track * room / total).clamp(36.0, track);
        let k = ((top - (c.at.map_or(0.0, |a| a.value) - c.spans.0)) / (total - room)).clamp(0.0, 1.0);
        if resp.dragged {
            c.push -= resp.drag_delta.y * (total - room) / (track - len).max(1.0);
            c.stick = false;
            ui.request_repaint();
        }
        let color = pal(ui).text_secondary;
        let wide = 3.0 + 2.0 * ui.animate_bool(id.with("wide"), resp.hovered || resp.dragged, Spring::SMOOTH);
        let style = Style::row().absolute(None, Some(top + (track - len) * k), Some(0.0), None).size(12.0, len);
        ui.leaf(Node::new(id, style).opacity(v).paint(move |p, r| {
            p.rect(rect(r.right() - 3.0 - wide, r.y, wide, r.h), wide * 0.5, color.fade(0.75));
        }));
    }

    fn row(&mut self, ui: &mut Ui, row: &Row, wide: f32) {
        let rid = scope().with(row.id.as_str());
        let item = row.item.map(|i| self.store.state.items[i].clone());
        let mine = item.as_ref().is_some_and(|i| i.kind == ItemKind::User);
        let shape = Shape { mine, above: row.above, below: row.below };
        let style = Style::column().width(Len::FULL).padding((0.0, row.gap, 0.0, 0.0)).align(if mine { Align::End } else { Align::Start }).shrink(0.0);
        // 屏宽的 86% 和 78%
        let screen = wide + 32.0;
        let max = (screen * if mine { 0.78 } else { 0.86 }).min(wide).floor();
        ui.add(Node::new(rid, style), |ui| {
            ui.with_scope(rid, |ui| match item {
                None if row.id == WELCOME => self.welcome(ui, shape, max),
                None => self.typing_bubble(ui, shape),
                Some(it) => {
                    if let Some(w) = &row.when {
                        stamp(ui, w);
                    }
                    if let Some(e) = &it.event {
                        self.event_line(ui, e);
                    }
                    let (k, rise) = match self.chat.born.get(&it.id) {
                        Some(t) => (once(ui, *t, 0.35, 0.12).0, mine),
                        None => (1.0, false),
                    };
                    let slid = self.chat.slid(ui, &it.id);
                    let id = Id::new("in").with(rid);
                    let style = Style::column().align(if mine { Align::End } else { Align::Start }).max_width(max);
                    let mut node = Node::new(id, style).opacity(k.clamp(0.0, 1.0)).origin(if mine { 1.0 } else { 0.0 }, 1.0);
                    if !ui.reduced_motion() {
                        node = node.scale(0.94 + 0.06 * k).offset(vec2(0.0, slid + if rise { 36.0 * (1.0 - k) } else { 0.0 }));
                    }
                    ui.add(node, |ui| match it.kind {
                        ItemKind::User => self.my_bubble(ui, &it, shape, max),
                        ItemKind::Agent => self.agent_bubble(ui, &it, shape, max),
                        ItemKind::Card => self.card(ui, &it, shape, max),
                    });
                }
            })
        });
    }

    fn event_line(&mut self, ui: &mut Ui, e: &crate::core::ItemEvent) {
        let c = pal(ui);
        let icon = e.connector_id.as_ref().and_then(|id| self.store.connector(id)).map(|c| c.icon.clone());
        // 后面有图片时，这行小字要自己的底
        let id = ui.make_id("event-line");
        let on = theme::has_picture();
        let style = Style::row().gap(5.0).margin(if on { Edges::new(0.0, 4.0, 0.0, 4.0) } else { Edges::new(4.0, 6.0, 0.0, 6.0) }).padding(if on { (9.0, 3.0) } else { (0.0, 0.0) });
        ui.add(Node::new(id, style).paint(move |p, r| if on { p.rect(r, r.h * 0.5, c.bubble) }), |ui| {
            match icon {
                Some(i) => super::icons::show(ui, &i, 14.0),
                None => ui.icon_colored(icons::CLOCK, 13.0, c.text_secondary),
            }
            label(e.label.as_str(), theme::TINY, 400, c.text_secondary).ellipsis().show(ui);
        });
    }

    fn typing_bubble(&mut self, ui: &mut Ui, shape: Shape) {
        let c = pal(ui);
        let id = bubble_id("typing");
        let since = self.chat.typing.unwrap_or(0.0);
        let (k, _) = once(ui, since, 0.35, 0.12);
        let radii = shape.radii(ui, id);
        let still = ui.reduced_motion();
        if !still {
            ui.request_repaint_endless();
        }
        let time = ui.time();
        ui.describe(id, Semantics::new(Role::Alert, tr("正在输入", "Typing")));
        ui.leaf(Node::new(id, Style::row().size(DOTS.x, DOTS.y)).origin(0.0, 1.0).scale(0.94 + 0.06 * k).opacity(k.clamp(0.0, 1.0)).paint(move |p, r| {
            p.rect(r, radii, c.bubble);
            dots(p, r, time, 1.0, still, c.text);
        }));
    }

    /// 气泡的底，也负责右键菜单和跳过来时闪一下
    pub(super) fn bubble<R>(&mut self, ui: &mut Ui, it: &Item, shape: Shape, style: Style, clip: bool, f: impl FnOnce(&mut App, &mut Ui) -> R) -> R {
        let id = bubble_id(&it.id);
        let c = pal(ui);
        let fill = if it.kind == ItemKind::User { c.user_bubble } else { c.bubble };
        let radii = shape.radii(ui, id);
        let flash = self.chat.flash.as_ref().filter(|x| x.0 == it.id).map_or(0.0, |x| {
            ui.request_repaint();
            let t = ((ui.time() - x.1) / 1.5) as f32;
            (1.0 - t).clamp(0.0, 1.0) * (t * 12.0).min(1.0)
        });
        let mut resp = ui.interact(id, Sense::HOVER);
        // 文字自己有一个「复制选中」的菜单；没有选中文字时，右键复制整条
        let words = id.with("words");
        let over = ui.interact(words, Sense::NONE);
        resp.secondary_clicked |= over.secondary_clicked && ui.selected_text().is_none();
        let voice = it.voice;
        let mut node = Node::new(id, style).paint(move |p, r| {
            p.rect(r, radii, fill);
            // 说出来的话，旁边有个小记号
            if voice {
                let x = if shape.mine { r.x - 21.0 } else { r.right() + 7.0 };
                p.icon(VOICE, rect(x, r.bottom() - 28.0, 14.0, 14.0), c.text_secondary);
            }
            if flash > 0.0 {
                p.rect(r, radii, c.text.with_alpha(0.12 * flash));
            }
        });
        if clip {
            node = node.clip(radii);
        }
        let out = ui.add(node, |ui| f(self, ui));
        if !it.text.is_empty() {
            let all = if shape.mine { it.text.clone() } else { text::plain(&it.text) };
            resp.context_menu(ui, |m| {
                if m.item(tr("复制", "Copy")).icon(icons::COPY).clicked() {
                    m.ui().copy_text(all);
                }
            });
        }
        out
    }

    /// 可以用鼠标选的文字。刚右键那一帧让出来，好让整条的菜单打开
    fn words<R>(ui: &mut Ui, item: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
        let id = bubble_id(item).with("words");
        let whole = ui.interact(id, Sense::NONE).secondary_clicked && ui.selected_text().is_none();
        if whole {
            ui.interact(id, Sense::DRAG_HELD);
            return ui.add(Node::new(id, Style::column()), |ui| ui.with_scope(id, f));
        }
        Selectable::new().id(id).styled(|_| Style::column()).show(ui, f)
    }

    fn my_bubble(&mut self, ui: &mut Ui, it: &Item, shape: Shape, max: f32) {
        let c = pal(ui);
        let flying = self.chat.flights.iter().any(|f| f.item == it.id);
        let id = Id::new("mine").with(it.id.as_str());
        ui.add(Node::new(id, Style::column().align(Align::End).gap(4.0)).opacity(if flying { 0.0 } else { 1.0 }), |ui| {
            let waiting = self.chat.outgoing.get(&it.id).cloned().unwrap_or_default();
            if !it.files.is_empty() || !waiting.is_empty() {
                self.attachments(ui, it, &waiting, max);
            }
            if !it.text.is_empty() {
                let style = Style::column().padding(PAD).max_width(max);
                self.bubble(ui, it, shape, style, false, |_, ui| {
                    ui.with_theme(
                        move |t| t.selection = c.user_text.with_alpha(0.28),
                        |ui| App::words(ui, &it.id, |ui| label(it.text.as_str(), theme::TEXT, 400, c.user_text).show(ui)),
                    );
                });
            }
            if self.store.unsent.contains(&it.id) {
                row().gap(2.0).show(ui, |ui| {
                    ui.icon_colored(icons::WARNING, 14.0, c.danger);
                    ui.space(3.0);
                    label(tr("没发出去", "Not sent"), theme::SMALL, 400, c.danger).show(ui);
                    if Pill::new(tr("重发", "Resend"), Kind::Quiet).height(28.0).show(ui).clicked() {
                        self.store.resend(&it.id);
                    }
                });
            }
        });
    }

    fn attachments(&mut self, ui: &mut Ui, it: &Item, waiting: &[String], max: f32) {
        let c = pal(ui);
        let mine = it.kind == ItemKind::User;
        let (fill, ink) = if mine { (c.user_bubble, c.user_text) } else { (c.bubble_control, c.text) };
        // 已经在服务器上的能点开；还在传的只是样子
        let chip = |ui: &mut Ui, key: &str, name: &str, note: Option<String>| -> bool {
            let id = ui.make_id(("file", key));
            let style = Style::row().gap(9.0).padding((13.0, 9.0)).max_width(max);
            let resp = ui.interact(id, if note.is_some() { Sense::CLICK } else { Sense::NONE });
            ui.describe(id, if note.is_some() { Semantics::new(Role::Button, tf!("打开 {name}", "Open {name}")) } else { Semantics::new(Role::Label, name) });
            if resp.hovered && note.is_some() {
                ui.set_cursor(CursorIcon::Pointer);
            }
            let m = PressMotion::new(ui, &resp);
            let (focus, lit) = (resp.focus_visible, fill.lerp(ink, 0.07 * m.hover + 0.06 * m.press));
            let face = move |p: &mut Painter, r: Rect| {
                p.rect(r, 16.0, lit);
                if focus {
                    focus_ring(p, r, 16.0, c.accent_text);
                }
            };
            ui.add(Node::new(id, style).scale(m.scale).paint(face), |ui| {
                ui.icon_colored(icons::FILE, 18.0, ink);
                column().min_width(0.0).show(ui, |ui| {
                    label(name, 14.0, 500, ink).ellipsis().show(ui);
                    if let Some(n) = note {
                        label(n, theme::TINY, 400, ink.fade(0.75)).show(ui);
                    }
                });
            });
            resp.clicked()
        };
        if it.files.is_empty() {
            for n in waiting {
                chip(ui, n, n, None);
            }
            return;
        }
        for f in &it.files {
            let picture = if f.mime.starts_with("image/") { self.picture(ui, &f.url) } else { None };
            match picture {
                Some(img) => {
                    let s = img.size();
                    let k = (260.0f32.min(max) / s.x).min(220.0 / s.y).min(1.0);
                    let id = ui.make_id(("picture", &f.id));
                    ui.describe(id, Semantics::new(Role::Image, f.name.as_str()));
                    ui.leaf(Node::new(id, Style::row().size(s.x * k, s.y * k)).paint(move |p, r| p.image(&img, r, 16.0, Fit::Cover)));
                }
                None => {
                    let note = if self.store.fetching.contains(&f.id) { tr("正在打开", "Opening").into() } else { size_of(f.size) };
                    if chip(ui, &f.id, &f.name, Some(note)) {
                        self.store.open_file(f);
                    }
                }
            }
        }
    }

    /// 正在写的这条露到第几个字了。测试用
    #[doc(hidden)]
    pub fn written(&self, item: &str) -> Option<f32> {
        self.chat.reveal.get(item).map(|r| r.at)
    }

    fn agent_bubble(&mut self, ui: &mut Ui, it: &Item, shape: Shape, max: f32) {
        let c = pal(ui);
        let mut shown = self.chat.reveal.remove(&it.id);
        if let Some(r) = &mut shown {
            let clear = if ui.reduced_motion() {
                *r = Reveal::whole(&it.text);
                true
            } else {
                r.step(&it.text, ui.time(), ui.dt())
            };
            if !clear {
                ui.request_repaint();
            } else if !it.streaming {
                shown = None;
            }
        }
        let inner = max - PAD * 2.0;
        let bid = bubble_id(&it.id);
        let Some(reveal) = shown else {
            let style = Style::column().padding(PAD).max_width(max);
            self.bubble(ui, it, shape, style, false, |app, ui| {
                if !it.text.is_empty() {
                    App::words(ui, &it.id, |ui| text::show(ui, &it.text, None));
                }
                if !it.files.is_empty() {
                    column().gap(6.0).margin(Edges::new(0.0, 8.0, 0.0, 0.0)).align(Align::Start).show(ui, |ui| app.attachments(ui, it, &[], inner));
                }
                app.error_action(ui, it);
                app.replies(ui, it, inner);
            });
            return;
        };
        // 从三个点长成文字：里面按最后的宽度排好，外面的框追上去，已有的字就不会动
        let want = text::width(ui, &it.text, inner).max(DOTS.x - PAD * 2.0);
        let w = ui.animate_from(bid.with("w"), DOTS.x, want + PAD * 2.0, spring(0.35, 0.0));
        // 弹簧总会慢半拍，露出来的字不能被边切掉
        let need = if w < want + PAD * 2.0 - 0.5 { reveal.width(ui, &it.text, inner) + PAD * 2.0 } else { 0.0 };
        let style = Style::column().width(w.max(need).max(DOTS.x)).min_height(DOTS.y);
        let time = ui.time();
        let still = ui.reduced_motion();
        self.bubble(ui, it, shape, style, true, |_, ui| {
            let gone = (reveal.at / 4.0).clamp(0.0, 1.0);
            if gone < 1.0 {
                if it.text.is_empty() && !still {
                    ui.request_repaint_endless();
                }
                let id = ui.make_id("dots");
                let over = Style::row().absolute(Some(0.0), Some(0.0), None, None).size(DOTS.x, DOTS.y);
                ui.leaf(Node::new(id, over).paint(move |p, r| dots(p, r, time, 1.0 - gone, still, c.text)));
            }
            let id = ui.make_id("inner");
            ui.add(Node::new(id, Style::column().padding(PAD).width(want + PAD * 2.0).shrink(0.0)), |ui| {
                App::words(ui, &it.id, |ui| text::show(ui, &it.text, Some(&reveal)));
            });
        });
        self.chat.reveal.insert(it.id.clone(), reveal);
    }

    fn error_action(&mut self, ui: &mut Ui, it: &Item) {
        let Some(e) = &it.error else { return };
        let (text, icon) = match e.action.as_str() {
            "settings" => (tr("去设置", "Open settings"), icons::SETTINGS),
            "retry" => (tr("再试一次", "Try again"), icons::REFRESH),
            _ => return,
        };
        row().margin(Edges::new(0.0, 12.0, 0.0, 0.0)).show(ui, |ui| {
            if Pill::new(text, Kind::Grey).icon(icon).show(ui).clicked() {
                if e.action == "settings" { self.open_ai_settings() } else { self.store.retry(&it.id) }
            }
        });
    }

    fn replies(&mut self, ui: &mut Ui, it: &Item, wide: f32) {
        let now = ui.time();
        let active = self.store.active_replies().filter(|a| a.0 == it.id).map(|a| a.1.to_vec());
        let leaving = self.chat.leaving.as_ref().filter(|l| l.item == it.id).map(|l| (l.replies.clone(), l.picked, l.since));
        let (list, picked, k) = match (active, leaving) {
            (Some(l), _) => {
                // 刚来的消息，等字都露完了再一行行出现；打开时就在的直接显示
                if self.chat.replies_since.as_ref().is_none_or(|s| s.0 != it.id) {
                    let new = self.chat.fresh == 0 && self.chat.started && self.chat.replies_since.is_some();
                    self.chat.replies_since = Some((it.id.clone(), if new { now } else { f64::MIN }));
                }
                let since = self.chat.replies_since.as_ref().map_or(f64::MIN, |s| s.1);
                (l, None, if since == f64::MIN { 1.0 } else { once(ui, since, 0.42, 0.0).0 })
            }
            (None, Some((l, p, since))) => {
                let (k, over) = once(ui, since, 0.45, 0.18);
                if over {
                    self.chat.leaving = None;
                    return;
                }
                (l, Some((p, since)), 1.0 - k)
            }
            _ => {
                if self.chat.replies_since.is_none() {
                    self.chat.replies_since = Some((String::new(), f64::MIN));
                }
                return;
            }
        };
        // 宽窗口里并排，按字的长短；要排三行以上的，还是一条一行
        let chips = wide > 500.0;
        let (wide, chips) = match chips.then(|| chip_width(ui, &list, wide)).flatten() {
            Some(w) => (w, true),
            None => (wide, false),
        };
        let id = Id::new("replies").with(it.id.as_str());
        let inner = id.with("inner");
        let tall = ui.rect_of(inner).map(|r| r.h);
        let mut frame = Style::column().min_width(0.0);
        let mut node = match tall {
            Some(h) if k != 1.0 => {
                frame = frame.height((h * k).max(0.0)).width(wide * k.clamp(0.0, 1.0));
                Node::new(id, frame).clip(0.0).clip_bleed(PAD, 0.0)
            }
            _ => Node::new(id, frame.width(wide)),
        };
        if picked.is_some() {
            node = node.inert(true);
        }
        let since = self.chat.replies_since.as_ref().map_or(f64::MIN, |s| s.1);
        let mut chosen = None;
        ui.add(node, |ui| {
            let style = if chips { Style::row().wrap() } else { Style::column() };
            let style = style.gap(8.0).width(wide).shrink(0.0).padding((0.0, 14.0, 0.0, 2.0));
            ui.add(Node::new(inner, style), |ui| {
                for (i, s) in list.iter().enumerate() {
                    let (o, dy) = match picked {
                        Some((p, _)) if p == i => (0.0, 0.0),
                        Some((_, t)) => (1.0 - ((now - t) as f32 / 0.16).clamp(0.0, 1.0), 0.0),
                        None if since == f64::MIN => (1.0, 0.0),
                        None => {
                            let (k, _) = once(ui, since + 0.08 + i as f64 * 0.05, 0.35, 0.12);
                            (k.clamp(0.0, 1.0), if ui.reduced_motion() { 0.0 } else { 6.0 * (1.0 - k) })
                        }
                    };
                    let bid = id.with(("reply", i));
                    let resp = dashed_row(ui, bid, s, o, dy);
                    if resp.clicked() {
                        chosen = Some((i, resp.rect));
                    }
                }
            });
        });
        if let Some((i, r)) = chosen {
            self.pick_reply(ui, &it.id, &list, i, r);
        }
    }

    /// 飞在最上面的气泡：从建议回答那一行，或者从输入框，到它在对话里的位置
    pub(super) fn show_flights(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let now = ui.time();
        let mut left = Vec::new();
        for f in std::mem::take(&mut self.chat.flights) {
            let (response, bounce) = if f.reply { (0.45, 0.18) } else { (0.4, 0.15) };
            let t = (now - f.since) as f32;
            if t > response * 2.2 {
                ui.request_repaint();
                continue;
            }
            ui.request_repaint();
            let id = bubble_id(&f.item);
            if let Some(to) = ui.rect_of(id).filter(|r| !r.is_empty()) {
                let k = sprung(t, response, bounce);
                // 形状比位置先到，看起来是甩出去的
                let shape = sprung(t, response * 0.8, 0.0);
                let r = Rect::from_center_size(f.from.center().lerp(to.center(), k), f.from.size().lerp(to.size(), shape));
                let round = theme::ROUND;
                let from_round = if f.reply { DASHED } else { 20.0f32.min(f.from.h * 0.5) };
                let radius = from_round + (round - from_round) * shape;
                let spec = TextSpec::new(f.text.as_str(), theme::font(theme::TEXT, 400)).wrap();
                let start = if f.reply { Color::TRANSPARENT } else { c.composer };
                let fill = if f.reply { c.user_bubble.fade((t / 0.12).clamp(0.0, 1.0)) } else { start.lerp(c.user_bubble, (t / 0.16).clamp(0.0, 1.0)) };
                let text_at = (f.text_from - f.from.min()).lerp(vec2(PAD, PAD), shape);
                let (reply, ink) = (f.reply, c.text.lerp(c.user_text, shape));
                let layer = ui.make_id(("flight", &f.item));
                let style = Style::row().absolute(Some(r.x), Some(r.y), None, None).size(r.w, r.h);
                let inner = to.w - PAD * 2.0;
                ui.leaf(Node::new(layer, style).raised().paint(move |p, _| {
                    p.rect(r, radius, fill);
                    if reply && shape < 0.6 {
                        dashed(p, r, radius, 1.0, c.dashed.fade(1.0 - shape / 0.6));
                    }
                    p.with_clip(r, radius, |p| {
                        let l = p.layout_text(&spec, Some(inner + 0.5));
                        p.text(&l, r.min() + text_at, ink);
                    });
                }));
            }
            left.push(f);
        }
        self.chat.flights = left;
    }

    /// 砖红的「滚到底部」，离开底部 200 以上才凝结出来
    pub(super) fn bottom_button(&mut self, ui: &mut Ui, bottom: f32) {
        let id = Id::new("to-bottom");
        const SIZE: f32 = 36.0;
        // 放在对话那一栏的右边，不压着卡片上的按钮；窗口窄就贴着右边
        let wide = self.chat.view.w;
        let side = (wide - (wide - 32.0).min(theme::COLUMN)) * 0.5;
        let right = if side >= SIZE + 20.0 { side - SIZE - 12.0 } else { 10.0 };
        let on = self.chat.far > 200.0 && self.chat.fresh == 0;
        let Some(k) = ui.presence(id.with("on"), on, spring(0.36, 0.2)) else { return };
        let c = pal(ui);
        let resp = ui.interact(id, if on { Sense::CLICK } else { Sense::NONE });
        if on {
            ui.describe(id, Semantics::new(Role::Button, tr("滚到底部", "Scroll to the bottom")));
        }
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let glass = Glass { rim: 0.0, ..theme::glass(c.accent_fill, 0.86, ui.theme().dark) };
        let focus = resp.focus_visible;
        let place = Style::row().absolute(None, None, Some(right), Some(bottom + 4.0));
        ui.add(Node::new(id.with("place"), place), |ui| {
            let size = SIZE;
            let k = k.max(0.0);
            // 大圆先软后实：缩放和透明一起，像凝结出来
            let node = Node::new(id, Style::row().size(size, size))
                .raised()
                .scale((0.5 + 0.5 * k) * m.scale)
                .opacity(k.clamp(0.0, 1.0))
                .glass(m.light(glass), size * 0.5, GlassState { amount: k.clamp(0.0, 1.0), touch: None })
                .paint(move |p, r| {
                    p.stroke(r, size * 0.5, 1.2, c.accent_edge.lighten(0.1 * m.hover));
                    p.icon(icons::CHEVRON_DOWN, r.centered_square(16.0), c.user_text);
                    if focus {
                        focus_ring(p, r, size * 0.5, c.accent_text);
                    }
                });
            ui.leaf(node);
        });
        if resp.clicked() {
            self.chat.go_down();
            ui.request_repaint();
        }
    }
}

/// 中间一行小字：「今天 13:26」
fn stamp(ui: &mut Ui, text: &str) {
    let c = pal(ui);
    // 后面有图片时要自己的底
    let on = theme::has_picture();
    let style = Style::row().align_self(Align::Center).margin(Edges::new(0.0, 6.0, 0.0, 10.0)).padding(if on { (10.0, 3.0) } else { (0.0, 0.0) });
    let id = ui.make_id("stamp");
    ui.add(Node::new(id, style).paint(move |p, r| if on { p.rect(r, r.h * 0.5, c.bubble) }), |ui| label(text, theme::TINY, 400, c.text_secondary).show(ui));
}

/// 虚线框的圆角
const DASHED: f32 = 8.0;

/// 并排放要多宽；放不进两行就没有
fn chip_width(ui: &mut Ui, list: &[String], room: f32) -> Option<f32> {
    let (mut x, mut most, mut lines) = (0.0f32, 0.0f32, 1);
    for s in list {
        let w = ui.layout_text(&TextSpec::new(s.as_str(), theme::font(theme::TEXT, 400)), None).size.x.ceil() + 27.0;
        if w > room {
            return None;
        }
        if x > 0.0 && x + 8.0 + w > room {
            (x, lines) = (0.0, lines + 1);
        }
        x += if x > 0.0 { 8.0 + w } else { w };
        most = most.max(x);
    }
    (lines <= 2).then_some(most + 1.0)
}

/// 一条能点的回答：整行的虚线框，字靠左
fn dashed_row(ui: &mut Ui, id: Id, text: &str, opacity: f32, dy: f32) -> Response {
    let c = pal(ui);
    let resp = ui.interact(id, Sense::CLICK);
    ui.describe(id, Semantics::new(Role::Button, text));
    if resp.hovered {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let m = PressMotion::new(ui, &resp);
    let focus = resp.focus_visible;
    let style = Style::row().min_height(38.0).padding((13.0, 7.0));
    let n = Node::new(id, style).opacity(opacity).offset(vec2(0.0, dy)).paint(move |p, r| {
        p.rect(r, DASHED, c.text.with_alpha(0.06 * m.hover + 0.05 * m.press));
        dashed(p, r, DASHED, 1.0, c.dashed.lerp(c.text, 0.25 * m.hover));
        if focus {
            focus_ring(p, r, DASHED, c.accent_text);
        }
    });
    ui.add(n, |ui| label(text, theme::TEXT, 400, c.text).id(id.with("text")).show(ui));
    resp
}

pub(super) fn size_of(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}
