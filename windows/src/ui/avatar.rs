//! 它的头像。同一张图，做不同的事有不同的样子：闲着时会朝你的鼠标看，想的时候三个光点绕着转，
//! 办事时一道光绕圈、角上写着在办什么，等你点头时停下来亮着，办完了高兴地弹一下。
//!
//! 闲着不动、等着你的时候一帧也不画。
use std::f32::consts::TAU;

use synex_ui::prelude::*;

use super::App;
use super::theme::{self, Pal, pal};
use super::widgets::{spring, sprung};
use crate::core::Phase;
use crate::core::lang::en;
use crate::core::voice::{Mood, Stage};

/// 在做什么样的事
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pose {
    #[default]
    Idle,
    Thinking,
    Working,
    Writing,
    Waiting,
    Talking,
}
const POSES: [Pose; 5] = [Pose::Thinking, Pose::Working, Pose::Writing, Pose::Waiting, Pose::Talking];

/// 角上的小图形
#[derive(Clone, Copy, Default)]
struct Mark {
    icon: Option<Icon>,
}

#[derive(Clone, Copy, Default)]
struct Life {
    pose: Pose,
    mark: Mark,
    /// 什么时候办完的，弹一下
    done: Option<f64>,
    /// 什么时候开始等你的，点两下头
    asked: Option<f64>,
}

impl App {
    fn pose(&self) -> Pose {
        if self.store.talk.as_ref().is_some_and(|t| t.now().stage == Stage::On && t.now().mood == Mood::Speaking) {
            return Pose::Talking;
        }
        match self.store.state.run.state {
            Phase::Idle => Pose::Idle,
            Phase::Thinking => Pose::Thinking,
            Phase::Tool => Pose::Working,
            Phase::Writing => Pose::Writing,
            Phase::Waiting => Pose::Waiting,
        }
    }

    /// 办的是哪一类事，看它自己写的那句话
    fn mark(&self, pose: Pose) -> Option<Icon> {
        let say = self.store.state.run.label.as_deref().unwrap_or_default();
        // 中文的、英文的
        let small = say.to_lowercase();
        let has = |zh: &[&str], english: &[&str]| if en() { english.iter().any(|w| small.contains(w)) } else { zh.iter().any(|w| say.contains(w)) };
        match pose {
            Pose::Idle | Pose::Thinking | Pose::Writing => None,
            Pose::Waiting => Some(icons::BELL),
            Pose::Talking => Some(icons::MIC),
            Pose::Working => Some(match () {
                _ if self.store.pc.doing.is_some() || has(&["电脑", "窗口", "打开程序"], &["this pc", "your pc", "window"]) => icons::MONITOR,
                _ if has(&["命令", "运行", "PowerShell"], &["powershell", "command", "script"]) => icons::TERMINAL,
                _ if has(&["电话", "通话", "拨"], &["calling", "phone"]) => icons::PHONE,
                _ if has(&["邮件", "邮箱"], &["email", "inbox"]) => icons::MAIL,
                _ if has(&["日程", "日历", "提醒"], &["calendar", "schedule", "event", "remind"]) => icons::CALENDAR,
                _ if has(&["资料库", "记"], &["library", "memory", "remember"]) => icons::BOOKMARK,
                _ if has(&["文件", "文档", "表格"], &["file", "document", "spreadsheet"]) => icons::FILE,
                _ if self.store.state.browser.open && has(&["网页", "点", "填", "翻", "等", "选", "按"], &["page", "site", "click", "fill", "scroll", "wait", "choos", "press"]) => icons::GLOBE,
                _ => icons::SEARCH,
            }),
        }
    }

    pub(super) fn avatar(&mut self, ui: &mut Ui, id: Id, size: f32) {
        let c = pal(ui);
        let path = self.store.state.persona.avatar.clone().unwrap_or_default();
        let img = self.picture(ui, &path);
        // 没起名字、也没选头像的时候，头像就是标志
        let img = img.or_else(|| (path.is_empty() && self.store.display_name() == "OpenSync").then(super::icons::app));
        let first = self.store.display_name().chars().next().unwrap_or('A').to_uppercase().to_string();
        let still = ui.reduced_motion();
        let now = ui.time();

        let pose = self.pose();
        let mut life: Life = ui.state(id);
        if life.pose != pose {
            if pose == Pose::Idle && life.pose != Pose::Waiting {
                life.done = Some(now);
            }
            life.asked = (pose == Pose::Waiting).then_some(now);
            life.pose = pose;
        }
        let mark = self.mark(pose);
        // 收回去的路上还是原来那个图形
        life.mark.icon = mark.or(life.mark.icon);
        let k = POSES.map(|p| ui.animate_bool(id.with(("pose", p as u8)), pose == p, spring(0.45, 0.0)).clamp(0.0, 1.0));
        let badge = ui.animate_bool(id.with("badge"), mark.is_some(), spring(0.38, 0.32)).clamp(0.0, 1.25);
        let dots = ui.animate_bool(id.with("dots"), pose == Pose::Writing, spring(0.38, 0.25)).clamp(0.0, 1.2);

        // 一下一下的动作：办完弹一下，要你点头时点两下。做完就不再画
        let mut pop = |since: &mut Option<f64>, long: f32| {
            let t = since.map_or(long, |s| (now - s) as f32);
            if t >= long || still {
                *since = None;
                return None;
            }
            ui.request_repaint();
            Some(t)
        };
        let done = pop(&mut life.done, 1.1);
        let asked = pop(&mut life.asked, 1.0);
        ui.set_state(id, life);
        let bounce = done.map_or(0.0, |t| (sprung(t, 0.5, 0.55) - 1.0) * -0.10 * (1.0 - t / 1.1)) + asked.map_or(0.0, |t| 0.07 * (t * TAU).sin().max(0.0) * (1.0 - t * 0.5));

        // 闲着时朝鼠标那边看。鼠标不动就不画
        let at = ui.rect_of(id).map(|r| r.center());
        let gaze = match (ui.pointer(), at) {
            (Some(p), Some(a)) if !still => {
                let d = p - a;
                d * (1.0 / (d.length() + 160.0))
            }
            _ => Vec2::ZERO,
        };
        let look = vec2(ui.animate(id.with("gx"), gaze.x, spring(0.5, 0.0)), ui.animate(id.with("gy"), gaze.y, spring(0.5, 0.0)));

        let moving = matches!(pose, Pose::Thinking | Pose::Working | Pose::Writing | Pose::Talking);
        if moving && !still {
            ui.request_repaint_endless();
        }
        let time = if still { 0.35 } else { now };
        let level = self.store.talk.as_ref().map_or(0.0, |t| t.level());
        let loud = ui.animate(id.with("loud"), if pose == Pose::Talking { level.clamp(0.0, 1.0) } else { 0.0 }, spring(0.16, 0.0)).clamp(0.0, 1.0);
        let icon = life.mark.icon;

        ui.leaf(Node::new(id, Style::row().size(size, size).shrink(0.0)).paint(move |p, r| {
            let [think, work, write, wait, talk] = k;
            let u = size / 60.0;
            halo(p, r, u, &c, time, k, loud);
            // 图比框大一点，在里面慢慢飘，像是活的
            let (sin, cos) = ((time * 1.7).sin() as f32, (time * 1.3).cos() as f32);
            let drift = vec2(sin, cos) * (1.6 * think + 1.0 * write) + vec2(0.0, ((time * 5.2).sin() as f32) * 1.3 * work) + look * 3.2;
            let scale = 1.0 + bounce + 0.035 * loud * talk;
            let face = r.scale_about(r.center(), scale);
            match &img {
                Some(i) => p.with_clip(face, face.w * 0.5, |p| {
                    let zoom = 1.12 + 0.02 * sin * (think + work).min(1.0);
                    let inner = face.scale_about(face.center(), zoom);
                    p.image(i, Rect { x: inner.x + drift.x * u, y: inner.y + drift.y * u, ..inner }, 0.0, Fit::Cover);
                }),
                None => {
                    p.rect(face, size * 0.5, Fill::vertical(c.accent_edge, c.accent_fill));
                    let to = Rect { x: face.x + drift.x * u, y: face.y + drift.y * u, ..face };
                    p.text_centered(&TextSpec::new(first, theme::font(size * 0.42, 600)), to, c.user_text);
                }
            }
            // 角上：在办哪一类事；在写的时候三个点轮流跳
            // 下面有名字挡着，所以在右上
            let corner = r.center() + vec2(0.78, -0.62) * (size * 0.5);
            if badge > 0.01 {
                let b = 10.5 * u * badge;
                let hot = wait > 0.5;
                p.circle(corner, b + 2.0 * u, c.background);
                p.circle(corner, b, if hot { c.accent_fill } else { c.bubble_control });
                if let Some(i) = icon {
                    p.icon(i, Rect::from_center_size(corner, Vec2::splat(b * 1.24)), if hot { c.user_text } else { c.text });
                }
            }
            if dots > 0.01 {
                let (w, h) = (25.0 * u * dots, 15.0 * u * dots);
                let pill = Rect::from_center_size(corner, vec2(w, h));
                p.rect(pill.expand(2.0 * u), h, c.background);
                p.rect(pill, h * 0.5, c.bubble_control);
                for i in 0..3 {
                    let hop = ((time * 1.5 - i as f64 * 0.16).rem_euclid(1.0) as f32 * TAU).sin().max(0.0);
                    p.circle(corner + vec2((i as f32 - 1.0) * 6.0 * u, -2.2 * u * hop) * dots, 1.9 * u * dots, c.text.fade(0.5 + 0.5 * hop));
                }
            }
        }));
    }
}

/// 外面那一圈光
fn halo(p: &mut Painter, r: Rect, u: f32, c: &Pal, time: f64, [think, work, write, wait, talk]: [f32; 5], loud: f32) {
    let at = r.center();
    let ring = r.w * 0.5 + 4.5 * u;
    let turn = |speed: f64| (time * speed).rem_euclid(1.0) as f32 * TAU;
    let breath = 0.5 - 0.5 * ((time * std::f64::consts::TAU / 2.6).cos() as f32);
    // 想：三个光点一前一后绕着转，越转越近又散开
    if think > 0.01 {
        p.arc(at, ring, 1.2 * u, 0.0, TAU, c.accent_edge.fade(0.16 * think));
        for i in 0..3 {
            let gap = 0.5 + 0.35 * ((time * 2.1).sin() as f32);
            let a = turn(0.42) - i as f32 * gap;
            let ink = c.accent_edge.fade(think * (1.0 - 0.27 * i as f32));
            p.circle(at + Vec2::from_angle(a) * ring, (2.7 - 0.6 * i as f32) * u * think, ink);
        }
    }
    // 办事：一道拖着尾巴的光绕圈
    if work > 0.01 {
        p.arc(at, ring, 2.0 * u, 0.0, TAU, c.accent_edge.fade(0.18 * work));
        const N: usize = 28;
        let head = turn(0.75);
        let tail: Vec<Vec2> = (0..=N).map(|i| at + Vec2::from_angle(head - TAU * 0.4 * i as f32 / N as f32) * ring).collect();
        p.polyline_colored(&tail, 2.4 * u, |i| c.accent_edge.fade(work * (1.0 - i as f32 / N as f32).powi(2)));
        p.circle(tail[0], 1.9 * u * work, c.accent_edge);
    }
    // 写：一圈砖红慢慢呼吸
    if write > 0.01 {
        p.circle(at, ring + (1.5 + 2.5 * breath) * u, c.accent.fade(0.16 * write * breath));
        p.arc(at, ring - 1.0 * u, 2.0 * u, 0.0, TAU, c.accent_edge.fade(write * (0.35 + 0.5 * breath)));
    }
    // 等你：停住，亮着
    if wait > 0.01 {
        p.circle(at, ring + 3.0 * u, c.accent.fade(0.18 * wait));
        p.arc(at, ring - 0.5 * u, 2.4 * u, 0.0, TAU, c.accent_edge.fade(wait));
    }
    // 说话：两圈跟着声音张开
    if talk > 0.01 {
        for (grow, ink) in [(9.0, 0.16), (4.0, 0.30)] {
            p.circle(at, r.w * 0.5 + (2.0 + grow * loud) * u, c.accent.fade(ink * talk));
        }
        p.arc(at, r.w * 0.5 + 2.0 * u, 1.6 * u, 0.0, TAU, c.accent_edge.fade(talk * (0.5 + 0.5 * loud)));
    }
}
