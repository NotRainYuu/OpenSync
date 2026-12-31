//! 界面说中文还是英文。两种写法并排放在用的地方，编译时就能查出漏了哪个。
//!
//! ```
//! use opensync::{core::lang::tr, tf};
//! let n = 3;
//! assert_eq!(tr("设置", "Settings"), "设置");
//! assert_eq!(tf!("{n} 个文件", "{n} files"), "3 个文件");
//! ```
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

#[path = "../../setup/src/locale.rs"]
mod locale;

/// 0 中文，1 英文。没有调用过 [`load`] 时（测试里）是中文
static NOW: AtomicU8 = AtomicU8::new(0);
const FILE: &str = "language.txt";
/// 是自动选的，不是你在设置里定的
static AUTO: AtomicBool = AtomicBool::new(false);

/// 设置里选的
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    /// 平时是英文，电脑是中文环境就用中文
    #[default]
    System,
    Chinese,
    English,
}

impl Language {
    fn word(self) -> &'static str {
        match self {
            Language::System => "system",
            Language::Chinese => "zh",
            Language::English => "en",
        }
    }
    fn english(self) -> bool {
        match self {
            Language::System => !locale::chinese(),
            l => l == Language::English,
        }
    }
}

/// 现在是不是英文
pub fn en() -> bool {
    NOW.load(Relaxed) == 1
}
/// 服务器认得的写法
pub fn code() -> &'static str {
    if en() { "en" } else { "zh" }
}
/// 两种写法里取现在该用的那一种
pub fn tr<T>(zh: T, english: T) -> T {
    if en() { english } else { zh }
}
/// 和 `format!` 一样，先中文，再英文，两边用同样的变量
#[macro_export]
macro_rules! tf {
    ($zh:literal, $en:literal $(, $($rest:tt)*)?) => {
        if $crate::core::lang::en() { format!($en $(, $($rest)*)?) } else { format!($zh $(, $($rest)*)?) }
    };
}
/// 英文的单复数：`plural(1, "file", "files")`
pub fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

pub fn set(english: bool) {
    NOW.store(english as u8, Relaxed);
}

pub fn auto() -> bool {
    AUTO.load(Relaxed)
}

/// 程序一启动就调用：读出上次选的，没选过就自动
pub fn load() -> Language {
    let saved = super::system::config(FILE).and_then(|f| std::fs::read_to_string(f).ok());
    let l = match saved.as_deref().map(str::trim) {
        Some("zh") => Language::Chinese,
        Some("en") => Language::English,
        _ => Language::System,
    };
    AUTO.store(l == Language::System, Relaxed);
    set(l.english());
    l
}
/// 在设置里换了
pub fn choose(l: Language) {
    AUTO.store(l == Language::System, Relaxed);
    set(l.english());
    let Some(f) = super::system::config(FILE) else { return };
    _ = f.parent().map(std::fs::create_dir_all);
    _ = std::fs::write(f, l.word());
}
