//! 用久了，请你去 GitHub 点颗星。一共只问一次，答了没答都不再问。
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::system::{home, local};

/// 用了这么多天、其中有这么多天真的打开过，才算「一阵子」
const SPAN: i64 = 14;
const DAYS: u32 = 7;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Thanks {
    /// 第一次打开是哪天，从公元元年数起
    first: i64,
    last: i64,
    /// 有几天打开过
    days: u32,
    asked: bool,
    #[serde(skip)]
    file: Option<PathBuf>,
}

impl Thanks {
    pub fn load() -> Thanks {
        let file = home().map(|h| h.join("thanks.json"));
        let t: Thanks = file.as_ref().and_then(|f| serde_json::from_slice(&std::fs::read(f).ok()?).ok()).unwrap_or_default();
        Thanks { file, ..t }
    }
    /// 今天用过了。一天只写一次文件
    pub fn seen(&mut self, now: f64) {
        let today = local(now).days();
        if today == self.last {
            return;
        }
        if self.first == 0 {
            self.first = today;
        }
        self.last = today;
        self.days += 1;
        self.save();
    }
    pub fn due(&self) -> bool {
        !self.asked && self.last - self.first >= SPAN && self.days >= DAYS
    }
    /// 一显示出来就算问过了：窗口关了、电脑关了，也不再问第二次
    pub fn asked(&mut self) {
        self.asked = true;
        self.save();
    }
    fn save(&self) {
        let Some(f) = &self.file else { return };
        _ = f.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(f, serde_json::to_vec(self).unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_once_after_two_weeks_of_real_use() {
        const DAY: f64 = 86_400_000.0;
        let start = 1_798_700_000_000.0;
        let mut t = Thanks::default();
        for d in 0..14 {
            t.seen(start + d as f64 * DAY);
            t.seen(start + d as f64 * DAY + 60_000.0);
            assert!(!t.due(), "第 {d} 天太早");
        }
        t.seen(start + 14.0 * DAY);
        assert!(t.due());
        t.asked();
        t.seen(start + 90.0 * DAY);
        assert!(!t.due());
        // 装了以后很少打开的，不算用久了
        let mut t = Thanks::default();
        for d in [0, 30, 60] {
            t.seen(start + d as f64 * DAY);
        }
        assert!(!t.due());
    }
}
