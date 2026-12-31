//! 新版：在后台看有没有、下好、验过签名，等你退出或重新打开时换上。换的活由安装程序做。
//!
//! 只有官方打包、用安装程序装的才会更新。便携版、自己编译的、老的 zip 都不会。
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use aws_lc_rs::{digest, signature};
use serde::Deserialize;

use super::lang::tr;
use super::system::home;
use crate::tf;

#[path = "../../setup/src/names.rs"]
pub mod names;

/// 源代码和发布都在这里
pub const REPO: &str = "https://github.com/NotRainYuu/OpenSync";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// 只有拿着私钥的人签过的新版才会装。换了这一把，已经装出去的就再也收不到更新
const KEY: &str = include_str!("../../assets/update-key.pub");

// ---------- 装的是哪一种 ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edition {
    /// 用安装程序装的，会自己更新
    Installed,
    /// OpenSync-Portable.exe，数据也在它旁边，不更新
    Portable,
    /// 从源码跑的，或者老的 zip
    Loose,
}
fn beside() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}
pub fn edition() -> Edition {
    static E: std::sync::OnceLock<Edition> = std::sync::OnceLock::new();
    *E.get_or_init(|| {
        let v: Option<serde_json::Value> = beside().and_then(|d| serde_json::from_slice(&std::fs::read(d.join(names::EDITION)).ok()?).ok());
        match v.as_ref().and_then(|v| v["kind"].as_str()) {
            Some("installed") => Edition::Installed,
            Some("portable") => Edition::Portable,
            _ => Edition::Loose,
        }
    })
}
/// 便携版把数据放在哪里：`OpenSync-Data\user`，和程序的 `OpenSync-Data\app` 并排
pub fn portable_home() -> Option<PathBuf> {
    (edition() == Edition::Portable).then(|| Some(beside()?.parent()?.join("user"))).flatten()
}
/// 别人拿代码自己打包的，不会被换成我们的版本
pub fn can() -> bool {
    edition() == Edition::Installed && option_env!("OPENSYNC_OFFICIAL").is_some()
}

// ---------- 新版 ----------

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Notes {
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub en: String,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Release {
    pub version: String,
    /// 新的安装程序
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// 改了什么，一两句
    #[serde(default)]
    pub notes: Notes,
}
/// `update.json`：里面那段原文和它的签名
#[derive(Deserialize)]
struct Signed {
    signed: String,
    sig: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    /// 这一份不会自己更新
    #[default]
    Off,
    Idle,
    Checking,
    Latest,
    /// 下到几分之几
    Fetching(Release, f32),
    Ready(Release),
    Failed(String),
}

/// 去哪里看、信谁签的、放在哪。测试里换成自己的
pub struct Source {
    pub feed: String,
    /// 新版只能从这个地址下面下
    pub files: String,
    pub key: String,
    pub now: String,
    pub dir: PathBuf,
}
impl Source {
    pub fn official() -> Option<Source> {
        Some(Source { feed: format!("{REPO}/releases/latest/download/update.json"), files: format!("{REPO}/releases/download/"), key: KEY.trim().into(), now: VERSION.into(), dir: home()?.join("updates") })
    }
    fn file(&self, r: &Release) -> PathBuf {
        self.dir.join(format!("OpenSync-{}.exe", r.version))
    }
    /// 验过签名、而且比现在的新，才算数。旧的签过名也不要：不能让人把你退回有毛病的那版
    fn read(&self, bytes: &[u8]) -> Result<Option<Release>, String> {
        let wrong = || tr("更新信息的签名不对，没有用它。", "The update isn’t signed correctly, so it wasn’t used.").to_string();
        let s: Signed = serde_json::from_slice(bytes).map_err(|_| wrong())?;
        let (key, sig) = (unhex(&self.key).ok_or_else(wrong)?, unhex(&s.sig).ok_or_else(wrong)?);
        signature::UnparsedPublicKey::new(&signature::ED25519, key).verify(s.signed.as_bytes(), &sig).map_err(|_| wrong())?;
        let r: Release = serde_json::from_str(&s.signed).map_err(|_| wrong())?;
        let named = r.version.len() < 40 && r.version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if !named || !r.url.starts_with(&self.files) || r.size > 1 << 30 {
            return Err(wrong());
        }
        let bad = std::fs::read_to_string(self.dir.join("bad.txt")).is_ok_and(|b| b.trim() == r.version);
        Ok((newer(&r.version, &self.now) && !bad).then_some(r))
    }
    pub fn look(&self) -> Result<Option<(Release, Vec<u8>)>, String> {
        let mut bytes = Vec::new();
        get(&self.feed)?.take(1 << 16).read_to_end(&mut bytes).map_err(offline)?;
        Ok(self.read(&bytes)?.map(|r| (r, bytes)))
    }
    /// 下好的那一份。每次都重新验：签名、大小、内容
    pub fn ready(&self) -> Option<Release> {
        let r = self.read(&std::fs::read(self.dir.join("ready.json")).ok()?).ok()??;
        let data = std::fs::read(self.file(&r)).ok()?;
        (data.len() as u64 == r.size && hex(digest::digest(&digest::SHA256, &data).as_ref()) == r.sha256.to_lowercase()).then_some(r)
    }
    pub fn fetch(&self, r: &Release, signed: &[u8], mut each: impl FnMut(f32)) -> Result<(), String> {
        let failed = |e: std::io::Error| tf!("新版没有存下来：{e}", "The new version couldn’t be saved: {e}");
        std::fs::create_dir_all(&self.dir).map_err(failed)?;
        // 以前下的、下了一半的都不要了
        for f in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().starts_with("OpenSync-") {
                _ = std::fs::remove_file(f.path());
            }
        }
        let part = self.file(r).with_extension("part");
        let mut out = std::fs::File::create(&part).map_err(failed)?;
        let (mut from, mut sum, mut n) = (get(&r.url)?.take(r.size + 1), digest::Context::new(&digest::SHA256), 0);
        let mut buf = vec![0; 1 << 17];
        loop {
            let k = from.read(&mut buf).map_err(offline)?;
            if k == 0 {
                break;
            }
            out.write_all(&buf[..k]).map_err(failed)?;
            sum.update(&buf[..k]);
            n += k as u64;
            each(n as f32 / r.size.max(1) as f32);
        }
        out.sync_all().map_err(failed)?;
        drop(out);
        if n != r.size || hex(sum.finish().as_ref()) != r.sha256.to_lowercase() {
            _ = std::fs::remove_file(&part);
            return Err(tr("新版没有下完整，过一会儿再试。", "The download was incomplete. It will try again later.").into());
        }
        std::fs::rename(&part, self.file(r)).map_err(failed)?;
        _ = std::fs::remove_file(self.dir.join("tried.txt"));
        std::fs::write(self.dir.join("ready.json"), signed).map_err(failed)
    }
    /// 该换了没有。同一版换两次都没换成，就不再自己试，不然会一直重开
    fn turn(&self) -> Option<PathBuf> {
        let r = self.ready()?;
        let f = self.dir.join("tried.txt");
        let n = std::fs::read_to_string(&f).ok().and_then(|s| s.strip_prefix(&format!("{} ", r.version))?.trim().parse::<u32>().ok()).unwrap_or(0);
        if n >= 2 || std::fs::write(&f, format!("{} {}", r.version, n + 1)).is_err() {
            return None;
        }
        Some(self.file(&r))
    }
}

fn get(url: &str) -> Result<impl Read + use<>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_connect(Some(Duration::from_secs(10))).timeout_per_read(Some(Duration::from_secs(40))).user_agent("OpenSync").build().into();
    let r = agent.get(url).call().map_err(offline)?;
    if r.status().as_u16() != 200 {
        return Err(tf!("GitHub 现在给不了新版（{}），过一会儿再试。", "GitHub can’t provide the update right now ({}). It will try again later.", r.status().as_u16()));
    }
    Ok(r.into_body().into_reader())
}
fn offline(_: impl std::fmt::Display) -> String {
    tr("连不上 GitHub，过一会儿再试。", "GitHub can’t be reached. It will try again later.").into()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    (s.len() % 2 == 0 && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
}
/// 1.10.0 比 1.9.2 新；1.2.0-beta 比 1.2.0 旧
pub fn newer(a: &str, b: &str) -> bool {
    let read = |s: &str| {
        let (n, pre) = s.split_once('-').map_or((s, None), |x| (x.0, Some(x.1.to_string())));
        let mut n = n.split('.').map(|x| x.parse::<u64>().unwrap_or(0));
        ([n.next(), n.next(), n.next()].map(|x| x.unwrap_or(0)), pre.is_none(), pre)
    };
    read(a) > read(b)
}

// ---------- 自动 ----------

fn setting() -> Option<PathBuf> {
    Some(home()?.join("update.json"))
}
/// 设置里的「自动更新」。没动过就是开着
pub fn auto() -> bool {
    let read = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(setting()?).ok()?).ok()?["auto"].as_bool();
    read().unwrap_or(true)
}
pub fn set_auto(on: bool) {
    let Some(f) = setting() else { return };
    _ = f.parent().map(std::fs::create_dir_all);
    _ = std::fs::write(f, serde_json::json!({ "auto": on }).to_string());
}

/// 在后台看着。往返回的那一头送一下，就是现在去看一次
pub fn watch(from: Source, tell: impl Fn(Update) + Send + 'static) -> Sender<()> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        // 刚打开时别的事更要紧
        let mut wait = Duration::from_secs(30);
        if let Some(r) = from.ready() {
            tell(Update::Ready(r));
        }
        loop {
            let asked = match rx.recv_timeout(wait) {
                Ok(()) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            wait = Duration::from_secs(6 * 3600);
            tidy(&from);
            if asked || auto() {
                let end = once(&from, asked, &tell);
                // 没成的早点再试
                if matches!(end, Update::Failed(_)) {
                    wait = Duration::from_secs(3600);
                }
                // 自己去看的，没看成不用告诉你。已经下好的还是好的
                tell(if asked || !matches!(end, Update::Failed(_)) { end } else { from.ready().map_or(Update::Idle, Update::Ready) });
            }
        }
    });
    tx
}
pub fn once(from: &Source, asked: bool, tell: &impl Fn(Update)) -> Update {
    if asked {
        tell(Update::Checking);
    }
    let (r, signed) = match from.look() {
        Ok(Some(x)) => x,
        Ok(None) => return Update::Latest,
        Err(e) => return Update::Failed(e),
    };
    if from.ready().as_ref() == Some(&r) {
        return Update::Ready(r);
    }
    let mut shown = -1.0;
    let done = from.fetch(&r, &signed, |k| {
        if k - shown >= 0.01 {
            shown = k;
            tell(Update::Fetching(r.clone(), k));
        }
    });
    done.map_or_else(Update::Failed, |_| Update::Ready(r))
}
/// 这一版好好地跑了一会儿了：换下来的旧版、下过的安装程序都可以扔了
fn tidy(from: &Source) {
    if let Some(d) = beside().filter(|_| edition() == Edition::Installed) {
        let mut old = d.into_os_string();
        old.push(".old");
        _ = std::fs::remove_dir_all(old);
    }
    let signed = std::fs::read(from.dir.join("ready.json"));
    if signed.is_ok_and(|b| !matches!(from.read(&b), Ok(Some(_)))) {
        for f in std::fs::read_dir(&from.dir).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().starts_with("OpenSync-") || f.file_name() == "ready.json" || f.file_name() == "tried.txt" {
                _ = std::fs::remove_file(f.path());
            }
        }
    }
}

/// 你点了「现在换上」：退出以后换好再打开
static AGAIN: AtomicBool = AtomicBool::new(false);
pub fn again() {
    AGAIN.store(true, Relaxed);
    // 是你要换的，以前没换成过几次不算
    if let Some(s) = Source::official() {
        _ = std::fs::remove_file(s.dir.join("tried.txt"));
    }
}
/// 窗口已经关了：有新版就换上。你点了「现在换上」却没换成的，也要给你打开回来
pub fn leave() {
    let again = AGAIN.load(Relaxed);
    if !change(again)
        && again
        && let Ok(me) = std::env::current_exe()
    {
        _ = std::process::Command::new(me).spawn();
    }
}

/// 有下好的就叫安装程序来换，它会等这个程序退出。`open`：换好再打开。返回真的就该马上退出
pub fn change(open: bool) -> bool {
    if !can() || !(auto() || AGAIN.load(Relaxed)) {
        return false;
    }
    let Some(f) = Source::official().and_then(|s| s.turn()) else { return false };
    let mut c = std::process::Command::new(&f);
    c.arg("/update").arg(std::process::id().to_string()).current_dir(f.parent().unwrap_or(Path::new(".")));
    if !open {
        c.arg("/nostart");
    }
    c.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        for (a, b) in [("1.1.0", "1.0.9"), ("1.10.0", "1.9.9"), ("2.0.0", "1.99.99"), ("1.2.0", "1.2.0-beta"), ("1.2.0-beta", "1.1.9"), ("1.2.1", "1.2")] {
            assert!(newer(a, b) && !newer(b, a), "{a} {b}");
        }
        assert!(!newer("1.1.0", "1.1.0") && !newer("", "1.0.0") && !newer("abc", "0.0.1"));
    }
    #[test]
    fn the_key_in_the_program_is_a_real_one() {
        assert_eq!(unhex(KEY).unwrap().len(), 32);
        assert!(unhex("0g").is_none() && unhex("abc").is_none() && unhex("é1").is_none());
    }
    #[test]
    fn a_copy_that_was_not_installed_never_updates() {
        assert_eq!(edition(), Edition::Loose);
        assert!(!can() && !change(true) && portable_home().is_none());
    }
}
