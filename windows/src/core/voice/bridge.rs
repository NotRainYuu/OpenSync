//! 用你自己的电话号码、WhatsApp、微信打。这里只打开那个 App、把声音接来接去，
//! 拨打和挂断都由你点：不替你点，也不碰它们的协议。
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use windows::Foundation::Uri;
use windows::System::{Launcher, LauncherOptions};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::core::HSTRING;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};

use super::super::client::{Client, Failure};
use super::super::lang::tr;
use super::super::model::CallApp;
use super::sound::{self, Ear, Hearing, MIC};
use super::{Call, Line, News, Stage, Tell};
use crate::tf;

/// 一直没有声音，等这么久就换一种收法
const SILENT: Duration = Duration::from_secs(6);
/// 它替你说的话，你旁听时放多大声
pub(super) const ASIDE: f32 = 0.35;

/// 替你打的这一通
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bridge {
    pub item: String,
    pub app: CallApp,
    pub name: String,
    #[serde(default)]
    pub number: String,
    /// 虚拟声卡的编号
    #[serde(skip)]
    pub cable: String,
}

/// 服务器要做的一件：`call_check`、`call_open`、`call_close`。做完了自己回话
pub fn job(client: Client, id: &str, op: &str, args: Value, real: bool, tell: Tell) {
    let r = match op {
        "call_check" => Ok(check(real, &tell)),
        "call_open" => open(&client, args, real, tell),
        "call_close" => {
            tell(News::Unbridge(args["item"].as_str().unwrap_or_default().into()));
            Ok(json!({}))
        }
        _ => Err(Failure::new("bad", tr("这个版本的程序还不会做这件事，要更新一下。", "This version of the app cannot do that yet. It needs an update."))),
    };
    let reply = match r {
        Ok(value) => json!({ "id": id, "ok": true, "value": value }),
        Err(e) => json!({ "id": id, "ok": false, "code": e.code, "message": e.message }),
    };
    if client.call("POST", "/v1/pc/result", Some(&reply)).is_err() {
        std::thread::sleep(Duration::from_millis(500));
        _ = client.call("POST", "/v1/pc/result", Some(&reply));
    }
}

fn cable() -> Option<(String, String)> {
    sound::cable(!running(|n| n.starts_with("voicemeeter")).is_empty())
}

/// 连接「我的号码」时问的。没有虚拟声卡，就在电脑上带着装
fn check(real: bool, tell: &Tell) -> Value {
    let cable = if real { cable().map(|c| c.1) } else { Some("CABLE Input".into()) };
    if cable.is_none() {
        tell(News::NoCable);
    }
    json!({
        "cable": cable.unwrap_or_default(),
        "apps": { "phone": CallApp::Phone.installed(), "whatsapp": CallApp::Whatsapp.installed(), "wechat": CallApp::Wechat.installed() },
        "build": env!("CARGO_PKG_VERSION"),
    })
}

fn open(client: &Client, args: Value, real: bool, tell: Tell) -> Result<Value, Failure> {
    let mut b: Bridge = serde_json::from_value(args).map_err(|_| Failure::new("bad", tr("这通电话的内容读不懂，可能客户端和服务器的版本不一样。", "The call details could not be read. The app and the server may be different versions.")))?;
    if real {
        if !b.app.installed() {
            return Err(Failure::new("no_app", tf!("电脑上没有装「{}」，先装好再打。", "{} is not installed on this PC. Install it, then call.", b.app.title())));
        }
        let Some((id, _)) = cable() else {
            tell(News::NoCable);
            return Err(Failure::new("no_cable", tr("电脑上还没有虚拟声卡，它的声音送不进电话里。照着电脑上的三步装好，再打一次。", "This PC has no virtual audio cable yet, so its voice cannot reach the call. Follow the three steps on the PC, then call again.")));
        };
        b.cable = id;
        b.app.launch(&b.number).map_err(|_| Failure::new("bad", tf!("没能打开「{}」，你先自己打开它，再打一次。", "{} did not open. Open it yourself, then call again.", b.app.title())))?;
    }
    let call = Call::start(client.clone(), Some(b), real, tell.clone());
    let line = call.clone();
    tell(News::Bridge(call));
    let start = Instant::now();
    loop {
        let n = line.now();
        match n.stage {
            Stage::On => return Ok(json!({})),
            Stage::Over => return Err(Failure::new("bad", n.note().unwrap_or_else(|| tr("线路没接上，再打一次。", "The line did not connect. Call again.").into()))),
            _ if start.elapsed() > Duration::from_secs(20) => {
                line.stop();
                return Err(Failure::new("bad", tr("线路没接上，再打一次。", "The line did not connect. Call again.")));
            }
            _ => std::thread::sleep(Duration::from_millis(30)),
        }
    }
}

impl Bridge {
    /// 收那个 App 播的声音，直到挂断。它关了就算结束
    pub(super) fn hear(&self, line: &Line) {
        let mut h = Hearing::new(MIC);
        // 只听它自己的听不到时，改听它在用的那个喇叭
        let (mut seen, mut at) = (false, None::<String>);
        while line.on() {
            let Some(pid) = self.app.family().first().copied() else {
                if seen {
                    return line.stop();
                }
                h.rest(Duration::from_millis(500), |b| line.heard(b));
                continue;
            };
            seen = true;
            // 旁听的那一份也在同一个喇叭里，会被一起录回来，先不放
            line.outs[1].0.loud(if at.is_some() && at == sound::speaker() { 0.0 } else { ASIDE });
            let (mut loud, mut check) = (Instant::now(), Instant::now());
            let ear = at.as_deref().map_or(Ear::App(pid), Ear::Speaker);
            let mut next = None;
            let r = h.run(&ear, |b| {
                // 差一两格的是换算时带出来的，不算声音
                if b.iter().any(|s| s.unsigned_abs() > 2) {
                    loud = Instant::now();
                }
                if check.elapsed() > Duration::from_secs(1) {
                    check = Instant::now();
                    let all = self.app.family();
                    if all.first() != Some(&pid) {
                        return false;
                    }
                    // 通话的声音，Windows 不让单独录。它明明在响却听不到，就去录它在用的喇叭；换了喇叭也跟着换
                    if let Some((to, its)) = sound::sounding(&all).filter(|s| at.as_ref() != Some(&s.0) && (at.is_none() || s.1))
                        && loud.elapsed() > if its { Duration::from_secs(1) } else { SILENT }
                    {
                        next = Some(to);
                        return false;
                    }
                }
                line.heard(b)
            });
            at = next.or(at.filter(|_| r.is_ok()));
            if r.is_err() {
                h.rest(Duration::from_millis(500), |b| line.heard(b));
            }
        }
    }
}

impl CallApp {
    /// 商店里的应用，编号是固定的
    fn package(self) -> Option<&'static str> {
        match self {
            CallApp::Phone => Some("Microsoft.YourPhone_8wekyb3d8bbwe"),
            CallApp::Whatsapp => Some("5319275A.WhatsAppDesktop_cv1g1gvanyjgm"),
            CallApp::Wechat => None,
        }
    }
    fn processes(self) -> &'static [&'static str] {
        match self {
            CallApp::Phone => &["phoneexperiencehost.exe"],
            CallApp::Whatsapp => &["whatsapp.root.exe", "whatsapp.exe"],
            CallApp::Wechat => &["weixin.exe", "wechat.exe"],
        }
    }
    /// 它现在的几个进程，最早的那个在前面
    fn family(self) -> Vec<u32> {
        running(|n| self.processes().contains(&n))
    }

    fn installed(self) -> bool {
        match self.package() {
            Some(f) => {
                let (name, author) = f.split_once('_').unwrap();
                subkeys(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages").iter().any(|k| k.starts_with(&format!("{name}_")) && k.ends_with(author))
            }
            None => wechat().is_some(),
        }
    }

    /// 打开它，停在这个人那里。只打开，不拨打
    fn launch(self, number: &str) -> windows::core::Result<()> {
        let Some(family) = self.package() else {
            // 已经开着的话，再开一次就是把它放到前面来
            const NEW_GROUP: u32 = 0x200;
            let exe = wechat().ok_or_else(windows::core::Error::empty)?;
            Command::new(exe).creation_flags(NEW_GROUP).spawn()?;
            return Ok(());
        };
        let o = LauncherOptions::new()?;
        // 别的程序也会说自己能打电话，只要这一个来接
        o.SetTargetApplicationPackageFamilyName(&HSTRING::from(family))?;
        let ok = Launcher::LaunchUriWithOptionsAsync(&Uri::CreateUri(&HSTRING::from(self.link(number)))?, &o)?.join()?;
        ok.then_some(()).ok_or_else(windows::core::Error::empty)
    }
    fn link(self, number: &str) -> String {
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        match self {
            CallApp::Whatsapp if digits.is_empty() => "whatsapp://".into(),
            CallApp::Whatsapp => format!("whatsapp://send?phone={digits}"),
            _ if digits.is_empty() => "ms-phone:".into(),
            _ => format!("tel:{}{digits}", if number.trim_start().starts_with('+') { "+" } else { "" }),
        }
    }
}

/// 微信装在哪里。4.0 以后换了名字
fn wechat() -> Option<PathBuf> {
    [("Weixin", "Weixin.exe"), ("WeChat", "WeChat.exe")].iter().find_map(|(key, exe)| {
        let dir = value(&format!(r"Software\Tencent\{key}"), "InstallPath")?;
        Some(PathBuf::from(dir).join(exe)).filter(|p| p.exists())
    })
}

/// 注册表里的一个字，和一格下面有哪几格
fn value(key: &str, name: &str) -> Option<String> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let (mut b, mut n) = ([0u16; 1024], 2048);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut n) };
    (r == 0).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])).filter(|s| !s.is_empty())
}
fn subkeys(key: &str) -> Vec<String> {
    let (key, mut k) = (HSTRING::from(key), std::ptr::null_mut());
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_READ, &mut k) } != 0 {
        return Vec::new();
    }
    let none = std::ptr::null_mut;
    let all = (0..).map_while(|i| {
        let (mut b, mut n) = ([0u16; 256], 256);
        let r = unsafe { RegEnumKeyExW(k, i, b.as_mut_ptr(), &mut n, std::ptr::null(), none(), std::ptr::null_mut(), std::ptr::null_mut()) };
        (r == 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
    });
    let all = all.collect();
    unsafe { RegCloseKey(k) };
    all
}

/// 名字对得上的程序，和它带出来的所有。最早的那个在前面
fn running(fit: impl Fn(&str) -> bool) -> Vec<u32> {
    let (mut all, mut own) = (Vec::new(), Vec::new());
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return own };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let long = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            all.push((e.th32ProcessID, e.th32ParentProcessID, fit(&String::from_utf16_lossy(&e.szExeFile[..long]).to_lowercase())));
            more = Process32NextW(s, &mut e).is_ok();
        }
        _ = CloseHandle(s);
    }
    let fits = |pid: u32| all.iter().any(|p| p.0 == pid && p.2);
    own.extend(all.iter().find(|p| p.2 && !fits(p.1)).map(|p| p.0));
    let mut i = 0;
    while i < own.len() {
        let kids: Vec<u32> = all.iter().filter(|p| p.1 == own[i] && !own.contains(&p.0)).map(|p| p.0).collect();
        own.extend(kids);
        i += 1;
    }
    own
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn links_open_the_person_and_never_dial() {
        assert_eq!(CallApp::Whatsapp.link("+66 81-234 5678"), "whatsapp://send?phone=66812345678");
        assert_eq!(CallApp::Whatsapp.link(""), "whatsapp://");
        assert_eq!(CallApp::Phone.link("+66 (0)2 123"), "tel:+6602123");
        assert_eq!(CallApp::Phone.link("02 123 4567"), "tel:021234567");
        assert_eq!(CallApp::Phone.link(""), "ms-phone:");
    }

    #[test]
    fn the_job_reads_what_the_server_sends() {
        let b: Bridge = serde_json::from_value(json!({ "item": "i1", "app": "wechat", "name": "妈妈" })).unwrap();
        assert_eq!((b.app, b.number.as_str()), (CallApp::Wechat, ""));
        assert!(serde_json::from_value::<Bridge>(json!({ "item": "i1", "app": "fax", "name": "x" })).is_err());
    }

    #[test]
    fn the_check_answers_what_the_server_asks_for() {
        let v = check(true, &(Arc::new(|_| {}) as Tell));
        assert!(v["cable"].is_string() && v["build"].is_string());
        assert!(["phone", "whatsapp", "wechat"].iter().all(|a| v["apps"][a].is_boolean()), "{v}");
    }

    #[test]
    fn a_program_is_found_by_its_name() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(!running(|n| n == me).is_empty());
        assert!(running(|n| n == "没有这个.exe").is_empty());
    }
}
