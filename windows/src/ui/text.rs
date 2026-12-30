//! 消息里的 Markdown。行高照截图（约 1.39），新到的字逐个淡入。
use std::collections::VecDeque;
use std::ops::Range;

use synex_ui::prelude::*;

use super::theme::{self, pal};
use super::widgets::{column, hairline, label};

/// 一个字从看不见到清楚要多久
const FADE: f64 = 0.2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    spans: Vec<Span>,
    links: Vec<(Range<usize>, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Inline),
    Heading(u8, Inline),
    /// 缩进几层、前面的记号（空是圆点）
    Item(usize, String, Inline),
    Quote(Inline),
    Rule,
    /// 代码和表格交给 SynexUI 画
    Other(String),
}

/// 一行里的记号。`open`：还在往外写，没写完的 `**` 先当作有另一半
fn inline(s: &str, open: bool) -> Inline {
    let mut out = Inline::default();
    let (mut bold, mut italic, mut strike) = (false, false, false);
    let mut i = 0;
    let mut from = 0;
    let push = |out: &mut Inline, from: usize, bold: bool, italic: bool, strike: bool| {
        let range = from..out.text.len();
        if !range.is_empty() && (bold || italic || strike) {
            let mut sp = Span::new(range);
            (sp.weight, sp.italic, sp.strike) = (bold.then_some(600), italic, strike);
            out.spans.push(sp);
        }
    };
    macro_rules! flip {
        ($which:ident, $n:expr) => {{
            push(&mut out, from, bold, italic, strike);
            from = out.text.len();
            $which = !$which;
            i += $n;
        }};
    }
    while i < s.len() {
        let rest = &s[i..];
        let ahead = |mark: &str| open || rest[mark.len()..].contains(mark);
        let before = s[..i].chars().next_back();
        // 单词中间的下划线不是斜体
        let slants = |m: char| rest[1..].contains(m) && !rest[1..].starts_with([' ', m]) && (m == '*' || before.is_none_or(|c| !c.is_alphanumeric()));
        if let Some(c) = rest.strip_prefix('\\').and_then(|r| r.chars().next()).filter(char::is_ascii_punctuation) {
            out.text.push(c);
            i += 1 + c.len_utf8();
        } else if ["**", "__"].into_iter().any(|m| rest.starts_with(m) && (bold || ahead(m))) {
            flip!(bold, 2);
        } else if rest.starts_with("~~") && (strike || ahead("~~")) {
            flip!(strike, 2);
        } else if ['*', '_'].into_iter().any(|m| rest.starts_with(m) && (italic || slants(m))) {
            flip!(italic, 1);
        } else if let Some(end) = rest.strip_prefix('`').and_then(|r| r.find('`')) {
            push(&mut out, from, bold, italic, strike);
            let a = out.text.len();
            out.text.push_str(&rest[1..1 + end]);
            let mut sp = Span::new(a..out.text.len());
            sp.mono = true;
            if !sp.range.is_empty() {
                out.spans.push(sp);
            }
            from = out.text.len();
            i += end + 2;
        } else if let Some((name, url)) = link(rest) {
            push(&mut out, from, bold, italic, strike);
            let a = out.text.len();
            out.text.push_str(name);
            out.links.push((a..out.text.len(), url.to_string()));
            from = a;
            i += name.len() + url.len() + 4;
        } else if (rest.starts_with("https://") || rest.starts_with("http://")) && before.is_none_or(|c| !c.is_ascii_alphanumeric()) {
            let end = rest.find(|c: char| c.is_whitespace() || "，。；：！？、）》」<>\"".contains(c)).unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ')', ';', ':', '*']);
            let a = out.text.len();
            out.text.push_str(url);
            if url.len() > 8 {
                out.links.push((a..out.text.len(), url.to_string()));
            }
            i += url.len();
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            out.text.push(c);
            i += c.len_utf8();
        }
    }
    push(&mut out, from, bold, italic, strike);
    // 「**海边便利店**：」的冒号跟着粗。单独一个中文标点放在另一种字重里，会配到别的字体
    for i in 0..out.spans.len() {
        let end = out.spans[i].range.end;
        let next = out.text[end..].chars().next().filter(|c| "，。、；：！？）」》”…".contains(*c));
        if let (Some(_), Some(c)) = (out.spans[i].weight, next)
            && out.spans.get(i + 1).is_none_or(|s| s.range.start > end)
            && out.links.iter().all(|l| l.0.start != end)
        {
            out.spans[i].range.end += c.len_utf8();
        }
    }
    out
}

/// `[名字](网址)`
fn link(s: &str) -> Option<(&str, &str)> {
    let r = s.strip_prefix('[')?;
    let a = r.find("](")?;
    let name = &r[..a];
    let b = r[a + 2..].find(')')?;
    let url = &r[a + 2..a + 2 + b];
    (!name.is_empty() && !name.contains(['\n', '[']) && !url.is_empty() && !url.contains(char::is_whitespace)).then_some((name, url))
}

/// 列表项：缩进、记号、内容
fn item(line: &str) -> Option<(usize, String, &str)> {
    let t = line.trim_start();
    let depth = (line.len() - t.len()).min(8) / 2;
    if let Some(r) = ["- ", "* ", "+ ", "• "].iter().find_map(|m| t.strip_prefix(m)) {
        return Some((depth, String::new(), r));
    }
    let n = t.find(|c: char| !c.is_ascii_digit())?;
    let r = t[n..].strip_prefix(". ").or(t[n..].strip_prefix(") "))?;
    (1..=3).contains(&n).then(|| (depth, format!("{}.", &t[..n]), r))
}

pub fn parse(s: &str, open: bool) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    // 还没结束的一段，和它要变成什么
    let mut text = String::new();
    let mut kind: Option<Block> = None;
    fn close(out: &mut Vec<Block>, text: &mut String, kind: &mut Option<Block>, open: bool) {
        let Some(k) = kind.take() else { return };
        let i = inline(text.trim_end(), open);
        text.clear();
        out.push(match k {
            Block::Heading(n, _) => Block::Heading(n, i),
            Block::Item(d, m, _) => Block::Item(d, m, i),
            Block::Quote(_) => Block::Quote(i),
            _ => Block::Para(i),
        });
    }
    let lines: Vec<&str> = s.lines().collect();
    let mut n = 0;
    while n < lines.len() {
        let line = lines[n];
        let t = line.trim();
        n += 1;
        if t.is_empty() {
            close(&mut out, &mut text, &mut kind, false);
            continue;
        }
        if t.starts_with("```") {
            close(&mut out, &mut text, &mut kind, false);
            let mut code = format!("{t}\n");
            while n < lines.len() && !lines[n].trim().starts_with("```") {
                code.push_str(lines[n]);
                code.push('\n');
                n += 1;
            }
            n += 1;
            code.push_str("```");
            out.push(Block::Other(code));
            continue;
        }
        let ruled = |l: &str| l.contains('-') && l.contains('|') && l.trim().chars().all(|c| "|-: ".contains(c));
        if t.contains('|') && lines.get(n).is_some_and(|l| ruled(l)) {
            close(&mut out, &mut text, &mut kind, false);
            let mut table = format!("{t}\n");
            while n < lines.len() && lines[n].contains('|') {
                table.push_str(lines[n]);
                table.push('\n');
                n += 1;
            }
            out.push(Block::Other(table));
            continue;
        }
        if t.len() >= 3 && ["-", "*", "_"].iter().any(|c| t.replace(' ', "").replace(c, "").is_empty() && !t.starts_with("- ")) {
            close(&mut out, &mut text, &mut kind, false);
            out.push(Block::Rule);
            continue;
        }
        let level = t.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&level) && t[level..].starts_with(' ') {
            close(&mut out, &mut text, &mut kind, false);
            kind = Some(Block::Heading(level as u8, Inline::default()));
            text.push_str(t[level..].trim());
            close(&mut out, &mut text, &mut kind, open && n == lines.len());
            continue;
        }
        if let Some((d, m, r)) = item(line) {
            close(&mut out, &mut text, &mut kind, false);
            kind = Some(Block::Item(d, m, Inline::default()));
            text.push_str(r);
            continue;
        }
        if let Some(r) = t.strip_prefix('>') {
            if !matches!(kind, Some(Block::Quote(_))) {
                close(&mut out, &mut text, &mut kind, false);
                kind = Some(Block::Quote(Inline::default()));
            } else {
                text.push('\n');
            }
            text.push_str(r.trim_start());
            continue;
        }
        if kind.is_none() {
            kind = Some(Block::Para(Inline::default()));
        } else {
            text.push('\n');
        }
        text.push_str(t);
    }
    close(&mut out, &mut text, &mut kind, open);
    out
}

/// 去掉记号的纯文字，复制用
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    for b in parse(s, false) {
        if !out.is_empty() {
            out.push('\n');
        }
        match b {
            Block::Para(i) | Block::Heading(_, i) | Block::Quote(i) => out.push_str(&i.text),
            Block::Item(d, m, i) => {
                out.push_str(&"  ".repeat(d));
                out.push_str(if m.is_empty() { "•" } else { &m });
                out.push(' ');
                out.push_str(&i.text);
            }
            Block::Rule => out.push_str("———"),
            Block::Other(s) => out.push_str(&s),
        }
    }
    out
}

/// 正在写的消息露出来多少，每个字又是什么时候露出来的
#[derive(Clone, Debug, Default)]
pub struct Reveal {
    /// 露到第几个字，带小数
    pub at: f32,
    now: f64,
    /// 到这里为止的字都已经清楚了
    solid: f32,
    /// 走到过哪里、在什么时候，只留还没清楚的
    trail: VecDeque<(f32, f64)>,
}

impl Reveal {
    /// 一打开就全部看得见
    pub fn whole(s: &str) -> Reveal {
        let at = s.chars().count() as f32;
        Reveal { at, solid: at, ..Default::default() }
    }

    /// 往前走一帧：匀速，落后太多时赶上去。返回是不是已经全部清楚了
    pub fn step(&mut self, s: &str, now: f64, dt: f32) -> bool {
        let n = s.chars().count() as f32;
        let at = (self.at + dt * ((n - self.at) / 0.15).max(24.0)).min(n);
        if at > self.at {
            self.trail.push_back((at, now));
        }
        (self.at, self.now) = (at, now);
        while let Some((to, _)) = self.trail.pop_front_if(|x| now - x.1 >= FADE) {
            self.solid = to;
        }
        at >= n && self.trail.is_empty()
    }

    /// 第 `i` 个字有多清楚
    fn clear(&self, i: usize) -> f32 {
        if (i as f32) < self.solid {
            return 1.0;
        }
        self.trail.iter().find(|x| x.0 > i as f32).map_or(0.0, |x| ((self.now - x.1) / FADE) as f32)
    }

    fn cut(s: &str, n: usize) -> &str {
        &s[..s.char_indices().nth(n).map_or(s.len(), |(i, _)| i)]
    }

    /// 露出来的字要多宽。最后一个字露了一半，就只算一半
    pub fn width(&self, ui: &mut Ui, s: &str, max: f32) -> f32 {
        let a = width(ui, Self::cut(s, self.at as usize), max);
        if a >= max || self.at.fract() == 0.0 {
            return a;
        }
        a + (width(ui, Self::cut(s, self.at.ceil() as usize), max) - a).max(0.0) * self.at.fract()
    }
}

/// `tail`：正在露出来的消息，和这一段在整条里到第几个字为止
fn words(ui: &mut Ui, i: &Inline, size: f32, weight: u16, color: Color, tail: Option<(&Reveal, usize)>) {
    let mut spans = i.spans.clone();
    if let Some((r, end)) = tail {
        // 从最后一个字往前，直到已经清楚的。同时露出来的字并在一起
        let mut run: Option<(Range<usize>, f32)> = None;
        for (k, (at, ch)) in i.text.char_indices().rev().enumerate() {
            let a = r.clear(end.saturating_sub(k + 1));
            match &mut run {
                Some((x, b)) if *b == a => x.start = at,
                _ => {
                    if let Some((x, b)) = run.take() {
                        paint(&mut spans, x, color.fade(b));
                    }
                    if a >= 1.0 {
                        break;
                    }
                    run = Some((at..at + ch.len_utf8(), a));
                }
            }
        }
        if let Some((x, b)) = run {
            paint(&mut spans, x, color.fade(b));
        }
    }
    // 链接是蓝的。正在露出来的字已经有自己的颜色，跟着它变淡
    let blue = pal(ui).link;
    for (r, _) in &i.links {
        tint(&mut spans, r.clone(), color, blue);
    }
    let mut l = label(i.text.as_str(), size, weight, color).spans(spans);
    for (r, url) in &i.links {
        l = l.link(r.clone(), url.as_str());
    }
    if i.links.is_empty() {
        return l.styled(|s| s.min_width(0.0)).show(ui);
    }
    // 下面那条细线也用同样的蓝
    ui.with_theme(move |t| t.accent = blue, |ui| l.styled(|s| s.min_width(0.0)).show(ui));
}

/// 链接换成蓝色。已经在变淡的那几个字，淡多少照旧
fn tint(spans: &mut Vec<Span>, r: Range<usize>, ink: Color, blue: Color) {
    let faint: Vec<(Range<usize>, f32)> = spans
        .iter()
        .filter_map(|s| Some((s.range.start.max(r.start)..s.range.end.min(r.end), s.color?.a / ink.a.max(0.01))))
        .filter(|x| !x.0.is_empty())
        .collect();
    paint(spans, r, blue);
    for (r, a) in faint {
        paint(spans, r, blue.fade(a));
    }
}

/// 给一段文字上色，不动其他样式。跨过几种样式的，一种一种来
fn paint(spans: &mut Vec<Span>, r: Range<usize>, c: Color) {
    let edge = spans.iter().flat_map(|s| [s.range.start, s.range.end]).filter(|e| r.start < *e && *e < r.end).min();
    if let Some(e) = edge {
        paint(spans, r.start..e, c);
        return paint(spans, e..r.end, c);
    }
    let Some(i) = spans.iter().position(|s| s.range.start <= r.start && s.range.end >= r.end) else {
        let mut s = Span::new(r.clone());
        s.color = Some(c);
        let at = spans.iter().position(|s| s.range.start >= r.end).unwrap_or(spans.len());
        return spans.insert(at, s);
    };
    let old = spans.remove(i);
    let cut = |a: usize, b: usize, color| Span { range: a..b, color, ..old.clone() };
    let parts = [cut(old.range.start, r.start, old.color), cut(r.start, r.end, Some(c)), cut(r.end, old.range.end, old.color)];
    for p in parts.into_iter().rev().filter(|p| !p.range.is_empty()) {
        spans.insert(i, p);
    }
}

/// 画一条消息。`reveal` 为空时全部显示
pub fn show(ui: &mut Ui, s: &str, reveal: Option<&Reveal>) {
    let c = pal(ui);
    let cut = reveal.map_or(s, |r| Reveal::cut(s, r.at.ceil() as usize));
    let blocks = parse(cut, reveal.is_some());
    // 每一段在整条里到第几个字为止，从后往前估；记号差几个字看不出来
    let mut ends = vec![0; blocks.len()];
    let mut end = cut.trim_end().chars().count();
    for (e, b) in ends.iter_mut().zip(&blocks).rev() {
        *e = end;
        end = end.saturating_sub(match b {
            Block::Para(t) | Block::Heading(_, t) | Block::Quote(t) => t.text.chars().count() + 2,
            Block::Item(_, m, t) => t.text.chars().count() + m.len() + 3,
            Block::Rule => 5,
            Block::Other(t) => t.chars().count() + 2,
        });
    }
    // 列表项之间比段落之间近
    let mut before: Option<&Block> = None;
    column().show(ui, |ui| {
        for (i, b) in blocks.iter().enumerate() {
            let gap = match (before, b) {
                (None, _) => 0.0,
                (Some(Block::Item(..)), Block::Item(..)) => 9.0,
                (_, Block::Heading(..)) => 16.0,
                _ => 13.0,
            };
            before = Some(b);
            let tail = reveal.map(|r| (r, ends[i]));
            ui.push_id(i, |ui| {
                column().margin(Edges::new(0.0, gap, 0.0, 0.0)).show(ui, |ui| match b {
                    Block::Para(t) => words(ui, t, theme::TEXT, 400, c.text, tail),
                    Block::Heading(n, t) => words(ui, t, if *n <= 2 { 18.0 } else { 16.0 }, 600, c.text, tail),
                    Block::Quote(t) => {
                        let id = ui.make_id("quote");
                        let style = Style::column().padding((12.0, 0.0, 0.0, 0.0));
                        ui.add(Node::new(id, style).paint(move |p, r| p.rect(rect(r.x, r.y + 2.0, 2.5, r.h - 4.0), 1.25, c.dashed)), |ui| {
                            words(ui, t, theme::TEXT, 400, c.text_secondary, tail)
                        });
                    }
                    Block::Item(depth, mark, t) => {
                        let place = Style::row().align(Align::Start).padding((*depth as f32 * 19.0, 0.0, 0.0, 0.0));
                        Container::new(place).show(ui, |ui| {
                            let id = ui.make_id("mark");
                            let line = theme::TEXT * 1.4;
                            if mark.is_empty() {
                                let hollow = depth % 2 == 1;
                                ui.leaf(Node::new(id, Style::row().size(20.0, line).shrink(0.0)).paint(move |p, r| {
                                    let at = vec2(r.x + 9.0, r.center().y);
                                    if hollow { p.arc(at, 2.1, 1.0, 0.0, std::f32::consts::TAU, c.text) } else { p.circle(at, 2.3, c.text) }
                                }));
                            } else {
                                let spec = TextSpec::new(mark.as_str(), theme::font(theme::TEXT, 400));
                                ui.text_node(id, Style::row().min_width(22.0).padding((0.0, 0.0, 5.0, 0.0)).shrink(0.0), spec, c.text);
                            }
                            column().grow(1.0).min_width(0.0).show(ui, |ui| words(ui, t, theme::TEXT, 400, c.text, tail));
                        });
                    }
                    Block::Rule => hairline(ui),
                    Block::Other(t) => _ = Markdown::new(t.as_str()).selectable(false).show(ui),
                });
            });
        }
    });
}

/// 这些文字自然排开有多宽，最多 `max`
pub fn width(ui: &mut Ui, s: &str, max: f32) -> f32 {
    let mut w = 0.0f32;
    for b in parse(s, true) {
        let (t, size, weight, extra) = match &b {
            Block::Para(t) => (t, theme::TEXT, 400, 0.0),
            Block::Heading(n, t) => (t, if *n <= 2 { 18.0 } else { 16.0 }, 600, 0.0),
            Block::Item(d, m, t) => (t, theme::TEXT, 400, *d as f32 * 19.0 + if m.is_empty() { 20.0 } else { 28.0 }),
            Block::Quote(t) => (t, theme::TEXT, 400, 12.0),
            Block::Rule | Block::Other(_) => return max,
        };
        let mut spec = TextSpec::new(t.text.as_str(), theme::font(size, weight));
        spec.spans = t.spans.clone();
        w = w.max(ui.layout_text(&spec, None).size.x.ceil() + 1.0 + extra);
        if w >= max {
            return max;
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_new_character_fades_in_by_its_own_age() {
        let mut r = Reveal::whole("已经在的");
        let s = "已经在的，刚到三个";
        let mut seen = [0.0f32; 9];
        for f in 1..=60 {
            let over = r.step(s, f as f64 / 60.0, 1.0 / 60.0);
            for (i, was) in seen.iter_mut().enumerate() {
                let now = r.clear(i);
                assert!(now >= *was, "不会又变淡");
                assert!(i < 4 || now - *was < 0.12, "第 {i} 个字一帧里跳了 {}", now - *was);
                *was = now;
            }
            // 前面的总比后面的清楚
            assert!(seen.windows(2).all(|w| w[0] >= w[1]), "{seen:?}");
            assert!(!over || (r.at == 9.0 && seen.iter().all(|a| *a == 1.0)));
            if f == 60 {
                assert!(over);
            }
        }
    }

    #[test]
    fn colour_goes_over_bold_and_plain() {
        let i = inline("一**二三**四", false);
        let mut spans = i.spans.clone();
        paint(&mut spans, 0..i.text.len(), Color::BLACK);
        assert_eq!(spans.len(), 3);
        assert!(spans.iter().all(|s| s.color == Some(Color::BLACK)));
        assert_eq!(spans.iter().map(|s| s.weight).collect::<Vec<_>>(), [None, Some(600), None]);
        assert!(spans.windows(2).all(|w| w[0].range.end == w[1].range.start));
    }

    #[test]
    fn reads_what_the_agent_writes() {
        let b = parse("附近这几家：\n\n- **海边便利店**：约 20 分钟\n- 鲜市\n\n1. 一\n2. 二\n\n## 标题\n> 引用", false);
        assert_eq!(b.len(), 7);
        let Block::Item(0, m, i) = &b[1] else { panic!("{b:?}") };
        assert!(m.is_empty());
        assert_eq!(i.text, "海边便利店：约 20 分钟");
        assert_eq!(i.spans[0].range, 0.."海边便利店：".len(), "冒号跟着粗");
        assert_eq!(i.spans[0].weight, Some(600));
        assert!(matches!(&b[4], Block::Item(0, m, _) if m == "2."));
        assert!(matches!(&b[5], Block::Heading(2, _)));
    }

    #[test]
    fn marks_that_are_not_marks_stay() {
        assert_eq!(inline("3 * 4 = 12，snake_case_name", false).text, "3 * 4 = 12，snake_case_name");
        assert_eq!(inline("a ** b", false).text, "a ** b");
        let i = inline("**好**，[看](https://a.com)**行**[看](https://a.com)", false);
        assert_eq!(i.spans.iter().map(|s| &i.text[s.range.clone()]).collect::<Vec<_>>(), ["好，", "行"]);
        assert_eq!(inline("\\*星号\\*", false).text, "*星号*");
    }

    #[test]
    fn half_written_marks_are_not_shown() {
        let i = inline("今晚 **26 度", true);
        assert_eq!(i.text, "今晚 26 度");
        assert_eq!(i.spans.len(), 1);
    }

    #[test]
    fn links_and_bare_addresses() {
        let i = inline("看[这里](https://a.com/x)，或 https://b.com/y。", false);
        assert_eq!(i.text, "看这里，或 https://b.com/y。");
        assert_eq!(i.links.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["https://a.com/x", "https://b.com/y"]);
    }

    #[test]
    fn colouring_a_character_keeps_its_weight() {
        let mut s = inline("**粗体字**", false).spans;
        paint(&mut s, 3..6, Color::WHITE);
        assert_eq!(s.len(), 3);
        assert!(s.iter().all(|s| s.weight == Some(600)));
        assert_eq!(s[1].color, Some(Color::WHITE));
    }

    #[test]
    fn plain_text_for_copying() {
        assert_eq!(plain("**好**的\n\n- 一\n- 二"), "好的\n• 一\n• 二");
    }
}
