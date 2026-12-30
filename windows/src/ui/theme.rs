//! 颜色和字：全部从 `shared/palette.json` 来，别处不写色值。
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};

use serde::Deserialize;
use synex_ui::prelude::*;

use crate::core::lang::{self, Language};

/// Windows 的正文是 15，iPhone 是 17，其余尺寸按这个比例缩
pub const TEXT: f32 = 15.0;
pub const SMALL: f32 = 13.0;
pub const TINY: f32 = 12.0;
/// 气泡：内边距、外侧圆角、相接处的圆角
pub const PAD: f32 = 14.0;
pub const ROUND: f32 = 21.0;
pub const JOINED: f32 = 5.0;
/// 同一方连续消息的间距，和换一方时的
pub const NEAR: f32 = 4.0;
pub const FAR: f32 = 14.0;
/// 对话栏最宽
pub const COLUMN: f32 = 760.0;
/// 宽窗口从这里开始
pub const WIDE: f32 = 900.0;
/// 窗口最小能缩到多大
pub const MIN: Vec2 = vec2(380.0, 560.0);
/// 侧栏连同它左边的空隙
pub const SIDEBAR: f32 = 236.0;
/// 侧栏离窗口的边多远
pub const INSET: f32 = 8.0;
pub const TITLE_BAR: f32 = 40.0;

macro_rules! palette {
    ($($name:ident),*) => {
        /// 一套颜色
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Pal { $(pub $name: Color),* }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw { $($name: String),* }

        impl Raw {
            fn colors(&self) -> Pal {
                Pal { $($name: Color::parse_hex(&self.$name).expect("palette.json 里的颜色")),* }
            }
        }
        impl Pal {
            fn lerp(&self, o: &Pal, t: f32) -> Pal {
                Pal { $($name: self.$name.lerp(o.$name, t)),* }
            }
        }
    };
}
palette!(
    background, bubble, bubble_control, user_bubble, user_text, accent, accent_fill, accent_edge, accent_text, cursor, dashed, text, text_secondary, placeholder,
    composer, composer_edge, glass_button, name_pill, hairline, unread, link, success, warning, danger
);

fn both() -> &'static (Pal, Pal) {
    static P: OnceLock<(Pal, Pal)> = OnceLock::new();
    P.get_or_init(|| {
        #[derive(Deserialize)]
        struct File {
            dark: Raw,
            light: Raw,
        }
        let f: File = serde_json::from_str(include_str!("../../../shared/palette.json")).expect("palette.json");
        (f.light.colors(), f.dark.colors())
    })
}

/// 0 浅色，1 深色，切换时在中间
pub fn pal_at(dark: f32) -> Pal {
    let (l, d) = both();
    match dark {
        0.0 => *l,
        1.0 => *d,
        _ => l.lerp(d, dark),
    }
}

thread_local! {
    /// 窗口后面有没有图片、场景或视频。没有时是纯色
    static PICTURE: Cell<bool> = const { Cell::new(false) };
}

pub fn has_picture() -> bool {
    PICTURE.get()
}

pub fn pal(ui: &Ui) -> Pal {
    now_at(ui.theme().dark)
}

fn now_at(dark: f32) -> Pal {
    let p = pal_at(dark);
    if has_picture() { over_picture(p, dark) } else { p }
}

/// 后面有图片时：气泡透一点点光，次要的字重一些，最亮和最暗的图片上也看得清
fn over_picture(p: Pal, dark: f32) -> Pal {
    let strong = |c: Color| c.lerp(p.text, 0.38 + 0.18 * dark);
    Pal {
        bubble: p.bubble.with_alpha(0.88),
        text_secondary: strong(p.text_secondary),
        placeholder: strong(p.placeholder),
        dashed: strong(p.dashed),
        accent_text: p.accent_text.lerp(p.text, 0.2),
        link: p.link.lerp(p.text, 0.25),
        success: p.success.lerp(p.text, 0.25),
        warning: p.warning.lerp(p.text, 0.15 + 0.1 * (1.0 - dark)),
        danger: p.danger.lerp(p.text, 0.2),
        ..p
    }
}

pub fn font(size: f32, weight: u16) -> TextStyle {
    TextStyle::new(size, weight).line_height(1.4)
}

/// 液态玻璃：边缘把后面的东西折弯，中间只糊一点点。`alpha` 是它自己的颜色盖多重，
/// 后面有图片时再减轻，让图片透出来
pub fn glass(tint: Color, alpha: f32, dark: f32) -> Glass {
    let seen = has_picture();
    Glass {
        blur: 7.0,
        refraction: 52.0,
        bezel: 20.0,
        dispersion: if seen { 0.25 } else { 0.0 },
        tint: tint.with_alpha(if seen { alpha * (0.72 + 0.08 * dark) } else { alpha }),
        saturation: 1.3,
        brightness: 0.0,
        // 纯黑上的亮边淡一些，只是一道灰线
        rim: if seen { 0.80 } else { 0.42 + 0.30 * (1.0 - dark) },
        glow: if seen { 0.26 } else { 0.14 },
        shadow: 0.30 * dark + 0.14 * (1.0 - dark),
        shadow_blur: 20.0,
        shadow_y: 6.0,
        legibility: 1.0,
        grain: 0.0,
        body: Body::Glass,
    }
}

/// 侧栏、菜单和弹出来的面板：大块的玻璃，糊得多一些，字才好读
pub fn sheet(tint: Color, alpha: f32, dark: f32) -> Glass {
    Glass { blur: 20.0, refraction: 64.0, bezel: 26.0, shadow: 0.34 * dark + 0.16 * (1.0 - dark), shadow_blur: 36.0, shadow_y: 12.0, ..glass(tint, alpha, dark) }
}

fn dress(t: &mut Theme) {
    let p = now_at(t.dark);
    let d = t.dark;
    t.accent = p.accent;
    t.on_accent = p.user_text;
    (t.danger, t.warning, t.success) = (p.danger, p.warning, p.success);
    // 表单格子的底和输入框不一样，提示字要稍重一点才有 4.5:1
    (t.text, t.text_secondary, t.text_tertiary) = (p.text, p.text_secondary, Color::hex(0x68686C).lerp(Color::hex(0x848484), d));
    // 面板里的控件都是灰阶
    (t.fill, t.fill_hover, t.fill_pressed) = (p.text.with_alpha(0.07), p.text.with_alpha(0.10), p.text.with_alpha(0.15));
    t.well = p.bubble_control.lerp(p.bubble, 0.5 * (1.0 - d)).lerp(p.background, 0.35 * d);
    // 组件会把这条线再加重一半，所以要半透明的
    (t.separator, t.outline) = (p.text.with_alpha(0.13), p.text.with_alpha(0.13));
    t.focus = p.accent_text;
    t.selection = p.accent.with_alpha(0.25 + 0.25 * d);
    t.glass_panel = sheet(p.composer, 0.62, d);
    t.glass_card = Glass::solid(p.bubble);
    t.glass_control = Glass::solid(p.bubble_control);
    t.glass_overlay = Glass { blur: 26.0, shadow: 0.45 * d + 0.18 * (1.0 - d), shadow_blur: 44.0, shadow_y: 16.0, ..sheet(p.glass_button.lerp(p.background, 0.25), 0.80, d) };
    t.caption = font(TINY, 400);
    t.body = font(TEXT, 400);
    t.body_strong = font(TEXT, 500);
    t.title3 = font(17.0, 600);
    (t.radius_md, t.radius_lg, t.radius_xl) = (12.0, 18.0, ROUND + 3.0);
}

/// 界面库的英文：时间和别处一样写成 15:30，拼写用美式
const ENGLISH: Locale = Locale {
    hour12: false,
    wallpaper: WallpaperText { plain_color: "Plain color", colors: "Colors", accent_from_wallpaper: "Accent color from the wallpaper", accent: "Accent color", ..WallpaperText::ENGLISH },
    ..Locale::ENGLISH
};

/// 跟随系统，或者自己选
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    System,
    Light,
    Dark,
}

impl Choice {
    fn word(self) -> &'static str {
        match self {
            Choice::System => "system",
            Choice::Light => "light",
            Choice::Dark => "dark",
        }
    }
}

/// 深浅色、语言和背景的当前状态
pub struct Look {
    pub choice: Choice,
    /// 设置里选的语言
    pub language: Language,
    /// 自己选的背景。没有就是调色板里的纯色
    wall: Option<Background>,
    /// 它打不开（文件没了、不是图片），先用纯色
    pub broken: bool,
    /// 自己加过的图片和视频，最近的在前
    pub recent: Vec<PathBuf>,
    /// 现在窗口上是哪一种
    shown: Option<(bool, bool, bool)>,
    /// 往这台电脑上存。测试里没有，不读也不写
    keep: Option<Sender<(&'static str, String)>>,
}

static SYSTEM_LIGHT: AtomicBool = AtomicBool::new(false);

const THEME: &str = "theme.txt";
const WALL: &str = "background.txt";

impl Look {
    pub fn load() -> Look {
        let read = |name| std::fs::read_to_string(file(name)?).ok();
        let choice = match read(THEME).as_deref().map(str::trim) {
            Some("light") => Choice::Light,
            Some("dark") => Choice::Dark,
            _ => Choice::System,
        };
        let (wall, recent) = read(WALL).map(|s| from_words(&s)).unwrap_or_default();
        SYSTEM_LIGHT.store(system_light(), Relaxed);
        Look { choice, language: lang::load(), wall, broken: false, recent, shown: None, keep: Some(keeper()) }
    }
    pub fn fixed(dark: bool) -> Look {
        let language = lang::tr(Language::Chinese, Language::English);
        Look { choice: if dark { Choice::Dark } else { Choice::Light }, language, wall: None, broken: false, recent: Vec::new(), shown: None, keep: None }
    }
    /// 给测试用的：一打开就是这张背景
    pub fn on(mut self, wall: Background) -> Look {
        self.wall = Some(wall);
        self
    }
    pub fn dark(&self) -> bool {
        match self.choice {
            Choice::System => !SYSTEM_LIGHT.load(Relaxed),
            c => c == Choice::Dark,
        }
    }
    /// 没有选背景时的纯色
    pub fn plain(&self) -> Background {
        Look::calm(Background::color(pal_at(self.dark() as u8 as f32).background))
    }
    /// 场景先停着，想让它动再自己调。用别的程序时不动，动起来也不超过 30 帧
    pub fn calm(b: Background) -> Background {
        b.speed(0.0).pause_unfocused(true).max_fps(30.0)
    }
    pub fn background(&self) -> Background {
        self.wall.clone().filter(|_| !self.broken).unwrap_or_else(|| self.plain())
    }
    pub fn choose(&mut self, c: Choice) {
        self.choice = c;
        self.save(THEME, c.word().into());
    }
    /// 换语言。下一帧起所有的字都换；测试里不往这台电脑上存
    pub fn speak(&mut self, l: Language) {
        self.language = l;
        match l {
            _ if self.keep.is_some() => lang::choose(l),
            Language::System => {}
            _ => lang::set(l == Language::English),
        }
    }
    /// 换背景。`None` 是回到纯色
    pub fn hang(&mut self, wall: Option<Background>) {
        (self.wall, self.broken) = (wall, false);
        self.save(WALL, to_words(self.wall.as_ref(), &self.recent));
    }
    fn save(&self, name: &'static str, words: String) {
        if let Some(k) = &self.keep {
            _ = k.send((name, words));
        }
    }
    /// 每帧调用：第一次把主题装好，之后只在深浅或背景变了的时候动
    pub fn apply(&mut self, ui: &mut Ui) {
        // 设置里正在换的，由那边自己说明
        if self.wall.is_some() && self.shown.is_some() && !ui.background_loading() && ui.background_error().is_some() {
            self.broken = true;
        }
        let (dark, picture) = (self.dark(), self.wall.is_some() && !self.broken);
        PICTURE.set(picture);
        let english = lang::en();
        if self.shown == Some((dark, picture, english)) {
            return;
        }
        let first = self.shown.replace((dark, picture, english)).is_none();
        ui.set_locale(if english { ENGLISH } else { Locale::CHINESE });
        if first {
            if self.keep.is_some() {
                watch(ui.waker());
            }
        }
        ui.customize_theme(dress);
        ui.set_scheme(if dark { Scheme::Dark } else { Scheme::Light });
        ui.set_accent(Some(pal_at(dark as u8 as f32).accent));
        if first {
            // 界面库打开窗口时，背景从它自己的蓝黑色淡过来，浅色时就是闪一下黑。
            // 同一个背景再设一次不算数，所以先换成别的，再立刻换回来
            ui.set_background_with(Background::color(Color::rgba(0.5, 0.5, 0.5, 1.0)), Transition::None);
            ui.set_background_with(self.plain(), Transition::None);
        }
        // 图片要读一会儿，好了再从纯色淡过来
        ui.set_background_with(self.background(), if first && !picture { Transition::None } else { Transition::Fade });
        ui.request_repaint();
    }
}

/// 第一行是背景，后面每行一个自己加过的文件
fn to_words(wall: Option<&Background>, recent: &[PathBuf]) -> String {
    let first = wall.and_then(Background::to_text).unwrap_or_else(|| "plain".into());
    std::iter::once(first).chain(recent.iter().filter_map(|p| p.to_str().map(String::from))).collect::<Vec<_>>().join("\n")
}

fn from_words(s: &str) -> (Option<Background>, Vec<PathBuf>) {
    let mut lines = s.lines().map(str::trim);
    let wall = lines.next().and_then(Background::from_text);
    (wall, lines.filter(|l| !l.is_empty()).map(PathBuf::from).collect())
}

fn file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("PersonalAgent").join(name))
}

/// 在后台存设置。拖滑块时一秒有几十次，只写最后的样子
fn keeper() -> Sender<(&'static str, String)> {
    let (tx, rx) = channel::<(&'static str, String)>();
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut last = vec![first];
            while let Ok(next) = rx.try_recv() {
                last.retain(|x| x.0 != next.0);
                last.push(next);
            }
            for (name, words) in last {
                let Some(f) = file(name) else { continue };
                _ = f.parent().map(std::fs::create_dir_all);
                _ = std::fs::write(f, words);
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    });
    tx
}

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0";

#[cfg(windows)]
fn system_light() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let (key, name) = (wide(KEY), wide("AppsUseLightTheme\0"));
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut v).cast(), &mut n) };
    r == 0 && v != 0
}

/// 睡着等系统设置改变，不轮询
#[cfg(windows)]
fn watch(w: Waker) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegNotifyChangeKeyValue, RegOpenKeyExW};
    std::thread::spawn(move || {
        let key: Vec<u16> = KEY.encode_utf16().collect();
        let mut h = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_NOTIFY, &mut h) } != 0 {
            return;
        }
        while unsafe { RegNotifyChangeKeyValue(h, 0, REG_NOTIFY_CHANGE_LAST_SET, std::ptr::null_mut(), 0) } == 0 {
            let now = system_light();
            if SYSTEM_LIGHT.swap(now, Relaxed) != now {
                w.wake();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_from_the_shared_palette() {
        assert_eq!(pal_at(1.0).background.to_hex().to_uppercase().trim_start_matches('#'), "050505");
        assert_eq!(pal_at(1.0).bubble.to_hex().to_uppercase().trim_start_matches('#'), "1F1F1F");
        assert_eq!(pal_at(0.0).background, Color::WHITE);
    }

    #[test]
    fn a_background_is_the_same_after_it_was_saved() {
        let wall = Background::file("D:\\图片\\海; 边.jpg").blur(4.0).dim(0.25).focus(0.5, 0.3);
        let recent = vec![PathBuf::from("D:\\图片\\海; 边.jpg"), PathBuf::from("C:\\a.mp4")];
        assert_eq!(from_words(&to_words(Some(&wall), &recent)), (Some(wall), recent.clone()));
        assert_eq!(from_words(&to_words(None, &recent)), (None, recent));
        assert_eq!(from_words(""), (None, vec![]));
    }
}
