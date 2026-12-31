//! 安装程序和 OpenSync 都认的几个名字。两边用同一个文件，不会对不上。
use std::path::Path;

/// 装的是哪一种，写在 OpenSync.exe 旁边。最后才写它，所以有它就是装全了
pub const EDITION: &str = "edition.json";
/// 便携版的东西都在这个文件夹里，放在 OpenSync-Portable.exe 旁边
pub const PORTABLE: &str = "OpenSync-Data";

/// 同一个文件夹总是同一串字，用在「叫它退出」这种名字里
pub fn mark(dir: &Path) -> String {
    let s = dir.to_string_lossy().trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase();
    format!("{:016x}", s.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)))
}
/// 装在这个文件夹里的 OpenSync 等着它：一响就自己退出
pub fn quit_event(dir: &Path) -> String {
    format!("Local\\OpenSync.Quit.{}", mark(dir))
}
