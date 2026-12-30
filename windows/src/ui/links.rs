//! 推荐的几样东西：视频、店、酒店。带封面，点一下就打开。
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};

use synex_ui::prelude::*;

use super::App;
use super::theme::{self, pal};
use super::widgets::{column, label, row};
use crate::core::lang::tr;
use crate::core::{LinksCard, Link1};
use crate::tf;

const GAP: f32 = 12.0;
/// 封面解出来最长留这么多像素，再大也看不出来
const SIDE: u32 = 560;
/// 手上最多留几张。翻走了的先扔，翻回来再取一次很快
const KEEP: usize = 24;

enum State {
    /// 正在从服务器取
    Asked,
    Loading(Receiver<Option<Image>>),
    Ready(Image),
    /// 没有取到。过了这个时间再试一次
    Broken(f64),
}
pub struct Cover {
    state: State,
    pub(super) seen: f64,
}
pub type Covers = HashMap<String, Cover>;

/// 缩到够用的大小：每个新的点是它盖住的那一块的平均
pub(super) fn shrink(img: Image, side: u32) -> Image {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let k = side as f32 / w.max(h) as f32;
    if k >= 1.0 {
        return img;
    }
    let (nw, nh) = (((w as f32 * k).round() as usize).max(1), ((h as f32 * k).round() as usize).max(1));
    // 先横着缩，再竖着缩
    let across = squeeze(img.pixels(), w, nw, h, 4, w * 4);
    let down = squeeze(&across, h, nh, nw, nw * 4, 4);
    // 竖着缩的结果是一列一列排的，转回来
    let mut out = vec![0; nw * nh * 4];
    for x in 0..nw {
        for y in 0..nh {
            let (a, b) = ((x * nh + y) * 4, (y * nw + x) * 4);
            out[b..b + 4].copy_from_slice(&down[a..a + 4]);
        }
    }
    Image::from_rgba(nw as u32, nh as u32, out).unwrap_or(img)
}
/// 把 `lines` 条、每条 `from` 个点的线缩成 `to` 个点。`step` 是同一条里隔多远，`line` 是两条隔多远
fn squeeze(src: &[u8], from: usize, to: usize, lines: usize, step: usize, line: usize) -> Vec<u8> {
    let size = from as f32 / to as f32;
    let mut out = Vec::with_capacity(lines * to * 4);
    for l in 0..lines {
        for t in 0..to {
            let (a, b) = (t as f32 * size, ((t + 1) as f32 * size).min(from as f32));
            let (mut sum, mut all) = ([0.0f32; 4], 0.0f32);
            for i in a as usize..(b.ceil() as usize).min(from) {
                let part = (b.min((i + 1) as f32) - a.max(i as f32)).max(0.0);
                let at = l * line + i * step;
                for (s, v) in sum.iter_mut().zip(&src[at..at + 4]) {
                    *s += *v as f32 * part;
                }
                all += part;
            }
            out.extend(sum.map(|s| (s / all.max(1e-6)).round() as u8));
        }
    }
    out
}

impl App {
    fn cover(&mut self, ui: &mut Ui, path: &str) -> Option<Image> {
        let now = ui.time();
        if !self.covers.contains_key(path) {
            // 太多了，把最久没看的扔掉
            while self.covers.len() >= KEEP {
                let Some(old) = self.covers.iter().filter(|(_, c)| now - c.seen > 2.0).min_by(|a, b| a.1.seen.total_cmp(&b.1.seen)).map(|x| x.0.clone()) else { break };
                self.covers.remove(&old);
            }
            self.covers.insert(path.into(), Cover { state: State::Asked, seen: now });
        }
        // 一次只解一张，几张大图一起解会占很多内存
        let turn = !self.covers.values().any(|c| matches!(c.state, State::Loading(_)));
        let c = self.covers.get_mut(path)?;
        c.seen = now;
        if matches!(c.state, State::Broken(t) if now > t) {
            c.state = State::Asked;
        }
        match &c.state {
            State::Asked => {
                if self.store.no_image(path) {
                    // 可能只是断网了一下：忘掉这次，等一会儿再取
                    self.store.drop_image(path);
                    c.state = State::Broken(now + 30.0);
                } else if let Some(bytes) = self.store.image(path).filter(|_| turn).map(<[u8]>::to_vec) {
                    // 原来的文件不用再留着
                    self.store.drop_image(path);
                    let (tx, rx) = channel();
                    let w = ui.waker();
                    std::thread::spawn(move || {
                        _ = tx.send(Image::decode(&bytes).ok().map(|i| shrink(i, SIDE)));
                        w.wake();
                    });
                    c.state = State::Loading(rx);
                }
                None
            }
            State::Loading(rx) => {
                if let Ok(i) = rx.try_recv() {
                    c.state = i.map_or(State::Broken(f64::INFINITY), State::Ready);
                    ui.request_repaint();
                }
                None
            }
            State::Ready(i) => Some(i.clone()),
            State::Broken(_) => None,
        }
    }

    /// 一行排几个：宽的时候并排，窄的时候一样一行
    pub(super) fn links_card(&mut self, ui: &mut Ui, item: &str, x: &LinksCard, wide: f32) {
        let c = pal(ui);
        let pictures = x.items.iter().any(|i| i.image.is_some());
        column().width(wide).show(ui, |ui| {
            if let Some(t) = &x.title {
                label(t.as_str(), theme::TEXT, 600, c.text).show(ui);
                ui.space(10.0);
            }
            if !pictures || (wide < 400.0 && x.items.len() > 1) {
                column().gap(4.0).margin((-6.0, 0.0)).show(ui, |ui| {
                    for (n, i) in x.items.iter().enumerate() {
                        self.link_row(ui, Id::new("link").with(item).with(n), i, pictures);
                    }
                });
                return;
            }
            let per = if x.items.len() == 1 { 1 } else if x.items.len() == 2 || x.items.len() == 4 || wide < 560.0 { 2 } else { 3 };
            let w = ((wide - GAP * (per - 1) as f32) / per as f32).floor();
            column().gap(14.0).show(ui, |ui| {
                for (r, line) in x.items.chunks(per).enumerate() {
                    row().gap(GAP).align(Align::Stretch).show(ui, |ui| {
                        for (n, i) in line.iter().enumerate() {
                            self.link_tile(ui, Id::new("link").with(item).with(r * per + n), i, w);
                        }
                    });
                }
            });
        });
    }

    /// 封面在上，字在下
    fn link_tile(&mut self, ui: &mut Ui, id: Id, x: &Link1, w: f32) {
        let c = pal(ui);
        let resp = press(ui, id, x);
        let m = PressMotion::new(ui, &resp);
        let focus = resp.focus_visible;
        let img = x.image.as_ref().and_then(|p| self.cover(ui, p));
        let node = Node::new(id, Style::column().width(w).shrink(0.0)).scale(m.scale).paint_over(move |p, r| {
            if focus {
                focus_ring(p, r.expand(3.0), 14.0, c.accent_text);
            }
        });
        ui.add(node, |ui| {
            let k = ui.animate_bool(id.with("in"), img.is_some(), Spring::SMOOTH).clamp(0.0, 1.0);
            let (video, tag) = (x.video, x.tag.clone());
            let high = (w * 9.0 / 16.0).round();
            ui.leaf(Node::new(id.with("cover"), Style::row().size(w, high).shrink(0.0)).paint(move |p, r| {
                blank(p, r, 12.0, &c);
                if let Some(i) = &img {
                    p.with_opacity(k, |p| {
                        p.with_clip(r, 12.0, |p| p.image(i, r.scale_about(r.center(), 1.0 + 0.03 * m.hover), 0.0, Fit::Cover));
                    });
                }
                if video {
                    play(p, r.center(), 19.0, m.hover);
                }
                if let Some(t) = &tag {
                    let l = p.layout_text(&TextSpec::new(t.as_str(), theme::font(theme::TINY, 600)), None);
                    let b = rect(r.x + 8.0, r.y + 8.0, l.size.x + 16.0, 22.0);
                    p.rect(b, 11.0, c.accent_fill);
                    p.text(&l, vec2(b.x + 8.0, b.center().y - l.size.y * 0.5), c.user_text);
                }
            }));
            ui.space(8.0);
            label(x.title.as_str(), 14.0, 500, c.text).max_lines(2).show(ui);
            notes(ui, x, &c);
        });
        self.go(ui, x, &resp);
    }

    /// 窄窗口里，或者一张封面都没有：图在左，字在右
    fn link_row(&mut self, ui: &mut Ui, id: Id, x: &Link1, pictures: bool) {
        let c = pal(ui);
        let resp = press(ui, id, x);
        let m = PressMotion::new(ui, &resp);
        let focus = resp.focus_visible;
        let img = x.image.as_ref().and_then(|p| self.cover(ui, p));
        let node = Node::new(id, Style::row().gap(12.0).padding((6.0, 6.0))).paint(move |p, r| {
            p.rect(r, 14.0, c.text.with_alpha(0.055 * m.hover + 0.04 * m.press));
            if focus {
                focus_ring(p, r.expand(-2.0), 14.0, c.accent_text);
            }
        });
        ui.add(node, |ui| {
            let size = if pictures { vec2(112.0, 63.0) } else { vec2(36.0, 36.0) };
            let video = x.video;
            ui.leaf(Node::new(id.with("cover"), Style::row().size(size.x, size.y).shrink(0.0)).paint(move |p, r| {
                blank(p, r, 10.0, &c);
                if let Some(i) = &img {
                    p.image(i, r, 10.0, Fit::Cover);
                }
                if video {
                    play(p, r.center(), if pictures { 13.0 } else { 11.0 }, m.hover);
                }
            }));
            column().grow(1.0).min_width(0.0).show(ui, |ui| {
                label(x.title.as_str(), 14.0, 500, c.text).max_lines(2).show(ui);
                notes(ui, x, &c);
            });
        });
        self.go(ui, x, &resp);
    }

    fn go(&mut self, ui: &mut Ui, x: &Link1, resp: &Response) {
        if resp.clicked() {
            ui.open_url(x.url.as_str());
        }
        let url = x.url.clone();
        resp.context_menu(ui, |m| {
            if m.item(tr("复制链接", "Copy link")).icon(icons::LINK).clicked() {
                m.ui().copy_text(url);
            }
        });
    }
}

fn press(ui: &mut Ui, id: Id, x: &Link1) -> Response {
    let resp = ui.interact(id, Sense::CLICK);
    ui.describe(id, Semantics::new(Role::Link, tf!("{}，{}", "{}, {}", x.title, x.site)));
    if resp.hovered {
        ui.set_cursor(CursorIcon::Pointer);
    }
    resp
}

/// 价格、说明、网站
fn notes(ui: &mut Ui, x: &Link1, c: &theme::Pal) {
    if let Some(p) = &x.price {
        ui.space(2.0);
        label(p.as_str(), theme::TEXT, 600, c.text).ellipsis().show(ui);
    }
    if let Some(n) = &x.note {
        ui.space(2.0);
        label(n.as_str(), theme::SMALL, 400, c.text_secondary).max_lines(2).show(ui);
    }
    ui.space(2.0);
    label(x.site.as_str(), theme::TINY, 400, c.text_secondary).ellipsis().show(ui);
}

/// 还没有封面时的底
fn blank(p: &mut Painter, r: Rect, radius: f32, c: &theme::Pal) {
    p.rect(r, radius, c.bubble_control);
    p.icon(icons::GLOBE, r.centered_square((r.h * 0.34).clamp(17.0, 26.0)), c.text_secondary);
}

/// 视频上的三角
fn play(p: &mut Painter, at: Vec2, size: f32, hover: f32) {
    let r = size * (1.0 + 0.08 * hover);
    p.circle(at, r, Color::BLACK.with_alpha(0.58 + 0.2 * hover));
    p.icon(icons::PLAY, Rect::from_center_size(at + vec2(r * 0.06, 0.0), Vec2::splat(r)), Color::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_cover_is_made_small_and_a_small_one_is_kept() {
        let big = Image::from_rgba(1200, 630, [10, 20, 30, 255].repeat(1200 * 630)).unwrap();
        let s = shrink(big, SIDE);
        assert_eq!((s.width(), s.height()), (560, 294));
        assert_eq!(s.pixels()[..4], [10, 20, 30, 255]);
        // 左黑右白，缩了还是左黑右白
        let half: Vec<u8> = (0..900 * 1200).flat_map(|i| if i % 900 < 450 { [0, 0, 0, 255] } else { [255; 4] }).collect();
        let s = shrink(Image::from_rgba(900, 1200, half).unwrap(), SIDE);
        assert_eq!((s.width(), s.height()), (420, 560));
        let at = |x: usize, y: usize| s.pixels()[(y * 420 + x) * 4];
        assert_eq!((at(5, 3), at(205, 550), at(214, 3), at(419, 559)), (0, 0, 255, 255));
        let small = Image::from_rgba(480, 360, vec![9; 480 * 360 * 4]).unwrap();
        assert_eq!(shrink(small, SIDE).width(), 480);
    }
}
