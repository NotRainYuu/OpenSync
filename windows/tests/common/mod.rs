//! 测试共用：没有窗口的舞台，点按钮、打字、截图。截图在 target/shots，不进 git。
#![allow(dead_code)]
use std::path::PathBuf;

use opensync::core::*;
use opensync::ui::{App, Page};
use synex_ui::prelude::{Event, Id, Key, Modifiers, Rect, Ui, Vec2, vec2};
use synex_ui::testing::Harness;

pub const WIDE: (f32, f32) = (1200.0, 800.0);
pub const NARROW: (f32, f32) = (420.0, 860.0);

pub struct Stage {
    pub h: Harness,
    pub app: App,
}

pub fn shots(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("shots");
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

impl Stage {
    pub fn new(size: (f32, f32), dark: bool) -> Stage {
        Stage::with(App::preview(dark), size)
    }
    pub fn with(app: App, size: (f32, f32)) -> Stage {
        let mut h = Harness::new(size.0, size.1);
        h.background(app.look.background());
        h.window.frameless = true;
        h.window.focused = true;
        let mut s = Stage { h, app };
        s.rest();
        s
    }
    /// 一直跑到不动，等待类的动画除外
    pub fn rest(&mut self) {
        let Stage { h, app } = self;
        h.run(1.6, &mut |ui: &mut Ui| app.show(ui));
    }
    pub fn run(&mut self, secs: f32) {
        let Stage { h, app } = self;
        h.run(secs, &mut |ui: &mut Ui| app.show(ui));
    }
    pub fn click(&mut self, name: &str) {
        let Stage { h, app } = self;
        h.click(name, &mut |ui: &mut Ui| app.show(ui));
    }
    /// 按下再松开，不等动画走完，好拍中间的样子
    pub fn tap(&mut self, name: &str) {
        let at = center(self.h.find(name));
        self.h.move_to(at);
        self.run(0.01);
        self.h.press();
        self.run(0.06);
        self.h.release();
        self.run(0.01);
    }
    /// 用滚轮翻到最下面
    pub fn scroll_all(&mut self) {
        let size = self.h.ui.window_size();
        self.h.move_to(vec2(size.x * 0.6, size.y * 0.6));
        for _ in 0..24 {
            self.h.event(Event::Wheel(vec2(0.0, -400.0)));
            self.run(0.04);
        }
        self.rest();
    }
    /// 用滚轮翻到看得见它
    pub fn reveal(&mut self, name: &str) {
        let size = self.h.ui.window_size();
        self.h.move_to(vec2(size.x * 0.6, size.y * 0.6));
        for _ in 0..80 {
            let r = self.h.id_of(name).and_then(|i| self.h.ui.rect_of(i));
            if r.is_some_and(|r| r.y > 60.0 && r.bottom() < size.y - 20.0) {
                break;
            }
            self.h.event(Event::Wheel(vec2(0.0, -120.0)));
            self.run(0.25);
        }
        self.rest();
    }
    /// 像用键盘的人一样，一直按 Tab 走到它
    pub fn tab_to(&mut self, name: &str) {
        for _ in 0..80 {
            self.key(Modifiers::NONE, Key::Tab);
            if self.h.ui.focused().is_some() && self.h.ui.focused() == self.h.id_of(name) {
                return;
            }
        }
        panic!("按 Tab 走不到「{name}」");
    }
    pub fn click_at(&mut self, p: Vec2) {
        let Stage { h, app } = self;
        h.click_at(p, &mut |ui: &mut Ui| app.show(ui));
    }
    /// 点浮在桌面上的一层里的按钮
    pub fn click_layer(&mut self, layer: Id, name: &str) {
        let Stage { h, app } = self;
        h.click_on_layer(layer, name, &mut |ui: &mut Ui| app.show(ui));
    }
    pub fn right_click_at(&mut self, p: Vec2) {
        let Stage { h, app } = self;
        h.right_click_at(p, &mut |ui: &mut Ui| app.show(ui));
    }
    pub fn key(&mut self, mods: Modifiers, key: Key) {
        let Stage { h, app } = self;
        h.key(mods, key, &mut |ui: &mut Ui| app.show(ui));
    }
    pub fn type_text(&mut self, text: &str) {
        let Stage { h, app } = self;
        h.type_text(text, &mut |ui: &mut Ui| app.show(ui));
    }
    pub fn film(&mut self, name: &str, area: Rect, frames: usize, dt: f32) {
        let Stage { h, app } = self;
        h.filmstrip(shots(name), area, frames, dt, &mut |ui: &mut Ui| app.show(ui));
    }
    pub fn idle(&mut self, secs: f32) -> usize {
        let Stage { h, app } = self;
        h.idle(secs, &mut |ui: &mut Ui| app.show(ui))
    }
    pub fn shot(&mut self, name: &str) {
        self.h.save_png(shots(name));
    }
    pub fn open(&mut self, page: Page) {
        self.app.open(page);
        self.rest();
    }
    /// 把对话滚到这一条
    pub fn to(&mut self, item: &str) {
        self.app.show_item(item);
        self.run(3.2);
    }
    pub fn focus(&mut self, id: Id) {
        self.h.ui.focus(id);
        self.run(0.05);
    }
    pub fn has(&self, name: &str) -> bool {
        self.h.get(name).is_some()
    }
    pub fn card(&mut self, item: &str) -> &mut Card {
        self.app.store.state.items.iter_mut().find(|i| i.id == item).unwrap().card.as_mut().unwrap()
    }
    pub fn item(&mut self, item: &str) -> &mut Item {
        self.app.store.state.items.iter_mut().find(|i| i.id == item).unwrap()
    }
}

/// 一条新的消息或卡片
pub fn item(id: &str, at: f64, kind: ItemKind, text: &str, card: Option<Card>) -> Item {
    Item { id: id.into(), at, kind, text: text.into(), files: vec![], streaming: false, replies: vec![], event: None, error: None, card, voice: false }
}

pub fn center(r: Rect) -> Vec2 {
    vec2(r.x + r.w * 0.5, r.y + r.h * 0.5)
}
