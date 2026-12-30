//! 它动手前问你多少：Ask、Auto、Full、No rejection。设置里能选，输入框旁边也能随手换。
use synex_ui::prelude::*;

use super::App;
use super::composer::capsule_id;
use super::theme::{self, pal};
use super::widgets::{Kind, Pill, column, label, row, spring};
use crate::core::lang::tr;

/// 菜单里窄，写短的
fn short() -> [&'static str; 4] {
    tr(
        ["每一步、每个新网站都先问", "看网页不问，要改动的先问", "几乎不问，花钱和永久删除才问", "围栏也不拦，改成问你一次"],
        ["Asks before every step and new site", "Reads freely, asks before changes", "Asks only to spend or delete for good", "No safeguards. It asks you once instead"],
    )
}
type Mode = (&'static str, &'static str, &'static str, Icon);
/// 编号、名字、一句话、图形
fn modes() -> [Mode; 4] {
    tr(MODES, ENGLISH)
}
const ENGLISH: [Mode; 4] = [
    ("ask", "Ask", "It asks before every step that does something and before every new site", icons::HELP),
    ("auto", "Auto", "Safe things like opening pages happen without asking. It asks before sending, changing files or running commands", icons::SHIELD),
    ("full", "Full", "It hardly asks and gets on with it. It still asks before spending money or deleting something for good", icons::ZAP),
    ("open", "No rejection (dangerous)", "The safeguards are off too. Instead of blocking something, it asks you once", icons::WARNING),
];
const MODES: [Mode; 4] = [
    ("ask", "Ask", "每个会动手的步骤、每个新网站都先问你", icons::HELP),
    ("auto", "Auto", "打开网页这类安全的不问；发送、改文件、跑命令先问", icons::SHIELD),
    ("full", "Full", "几乎不问，直接做；花钱、找不回来的删除还会问", icons::ZAP),
    ("open", "No rejection（危险）", "连围栏都不拦，原来拦下的改成问你一次", icons::WARNING),
];
const OPEN: usize = 3;
const WARN_ENGLISH: &str = "OpenSync’s own safeguards no longer stop it. Things that were not allowed, such as wiping a disk, turning off system protection, transferring money or changing passwords, become a single question. If you say yes, it really does it.\n\nEveryday things happen without asking: sending messages, changing files, running commands. Malicious text in web pages and emails could trick it into acting, and some of that can’t be undone.\n\nYou still enter passwords and verification codes yourself, and it never calls emergency numbers.";
const WARN: &str = "我们自己的围栏不再拦它。原来不让做的，例如清空硬盘、关掉系统防护、转账、改密码，会变成问你一次；你点了「还是做」，它就真的做。\n\n平常的事它不问就做：发消息、改文件、跑命令。网页和邮件里的坏话可能骗它动手，做了不一定找得回来。\n\n密码和验证码还是你自己填，报警、急救电话它不打。";

impl App {
    fn mode(&self) -> usize {
        MODES.iter().position(|m| m.0 == self.store.state.prefs.mode).unwrap_or(1)
    }
    /// 前三档马上换；最后一档先说清楚后果
    fn pick_mode(&mut self, i: usize) {
        if i == OPEN {
            self.mode_ask = true;
        } else {
            self.store.set_mode(MODES[i].0);
        }
    }

    /// 输入框旁边的那个。宽的时候写着名字
    pub(super) fn mode_button(&mut self, ui: &mut Ui) {
        let id = Id::new("mode");
        let c = pal(ui);
        let i = self.mode();
        let (_, name, _, icon) = modes()[i];
        let name = if i == OPEN { "No rejection" } else { name };
        // 旁边还有「在哪里做事」，挤的时候先收起这个的字；危险的那一档一直写着
        let room = ui.rect_of(capsule_id()).map_or(900.0, |r| r.w);
        let wide = room >= if i == OPEN { 440.0 } else { 520.0 };
        let ink = if i == OPEN { c.danger } else { c.text };
        let resp = ui.interact(id, Sense::CLICK);
        ui.describe(id, Semantics::new(Role::Button, tr("权限", "Permissions")).value(name));
        if resp.hovered {
            ui.set_cursor(CursorIcon::Pointer);
        }
        let m = PressMotion::new(ui, &resp);
        let focus = resp.focus_visible;
        let spec = TextSpec::new(name, theme::font(theme::SMALL, 500));
        let text = if wide { ui.layout_text(&spec, None).size.x.ceil() + 5.0 } else { 0.0 };
        let w = ui.animate(id.with("w"), if wide { text + 37.0 } else { 32.0 }, spring(0.34, 0.0));
        let node = Node::new(id, Style::row().size(w.max(0.0), 32.0).shrink(0.0)).scale(m.scale).clip(16.0).paint(move |p, r| {
            let pill = r.expand2(0.0, -2.0);
            p.rect(pill, 14.0, ink.with_alpha(0.07 + 0.06 * m.hover + 0.05 * m.press));
            p.icon(icon, Rect::from_center_size(vec2(r.x + 16.0, r.center().y), Vec2::splat(16.0)), ink);
            if wide {
                let l = p.layout_text(&spec, None);
                p.text(&l, vec2(r.x + 28.0, r.center().y - l.size.y * 0.5), ink);
            }
            if focus {
                focus_ring(p, pill, 14.0, c.accent_text);
            }
        });
        ui.leaf(node);
        let pick = Menu::new(&resp).side(Side::Top).align_to(0.0).min_width(300.0).show(ui, |menu| {
            let mut to = None;
            for (k, (_, name, _, icon)) in modes().into_iter().enumerate() {
                let mut at = i;
                if menu.radio(name, &mut at, k).icon(icon).description(short()[k]).clicked() {
                    to = Some(k);
                }
            }
            to
        });
        if let Some(k) = pick.flatten() {
            self.pick_mode(k);
        }
    }

    pub(super) fn mode_settings(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let mut i = self.mode();
        let was = i;
        RadioGroup::new(modes().map(|m| m.1)).label(tr("动手前问你多少", "How much it asks before acting")).descriptions(modes().map(|m| m.2)).show(ui, &mut i);
        if i != was {
            self.pick_mode(i);
        }
        if was == OPEN && !self.store.pc.loose {
            // 在手机上选的：这台电脑的围栏要在这里点头才放行
            row().gap(10.0).align(Align::Center).show(ui, |ui| {
                column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    label(tr("这台电脑的围栏还开着", "The safeguards on this PC are still on"), theme::TEXT, 400, c.text).show(ui);
                    label(tr("是在别处选的 No rejection。要让它在这台电脑上也不拦，在这里确认一次。", "No rejection was chosen on another device. To turn the safeguards off on this PC too, confirm it here."), theme::SMALL, 400, c.text_secondary).show(ui);
                });
                if Pill::new(tr("确认", "Confirm"), Kind::Grey).name(tr("这台电脑也不拦", "Turn the safeguards off on this PC too")).id(Id::new("mode-here")).show(ui).clicked() {
                    self.mode_ask = true;
                }
            });
        }
        label(tr("它自己换不了这个。同意过的网站，连同它的子域名，以后都不问。", "It can’t change this itself. Sites you approved, including their subdomains, are not asked about again."), theme::SMALL, 400, c.text_secondary).show(ui);
    }

    pub(super) fn mode_alert(&mut self, ui: &mut Ui) {
        let r = Alert::new(tr("打开 No rejection？", "Turn on No rejection?")).message(tr(WARN, WARN_ENGLISH)).buttons(tr(["先不", "打开"], ["Cancel", "Turn on"])).danger().id(Id::new("mode-ask")).show(ui, &mut self.mode_ask);
        if r == Some(1) {
            self.store.set_mode(MODES[OPEN].0);
        }
    }
}
