//! OpenSync 的安装程序、便携版的外壳、卸载程序。
//!
//! 安装程序：`/S` 不出对话框，`/nodesktop` 不放桌面图标，`/nostart` 装完不打开，
//! `/update <pid>` 是 OpenSync 自己叫来换新版的，等那个程序退出再换。
//! 结束时的数字：0 好了，1 没装成，2 你取消了，3 OpenSync 还开着。
#![windows_subsystem = "windows"]
mod files;
mod locale;
mod names;
mod win;

use std::path::{Path, PathBuf};
use std::process::{Command, exit};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use win::{Ask, Work, ask};

const PAYLOAD: &[u8] = include_bytes!(env!("PAYLOAD"));
const BUILD: &str = env!("BUILD");

/// 为什么没成
enum Fail {
    Open,
    Stopped,
    Other(String),
}
impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Fail {
        if e.kind() == std::io::ErrorKind::Interrupted { Fail::Stopped } else { Fail::Other(e.to_string()) }
    }
}

struct Args {
    all: Vec<String>,
}
impl Args {
    fn has(&self, name: &str) -> bool {
        self.all.iter().any(|a| a.eq_ignore_ascii_case(name))
    }
    fn after(&self, name: &str) -> Option<&String> {
        self.all.iter().position(|a| a.eq_ignore_ascii_case(name)).and_then(|i| self.all.get(i + 1))
    }
}

fn folder(name: &str) -> PathBuf {
    match std::env::var_os(name).filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => std::env::temp_dir(),
    }
}
/// OpenSync 存数据的地方。名字是老的，一直没改
fn home() -> PathBuf {
    folder("LOCALAPPDATA").join("PersonalAgent")
}
fn installed() -> PathBuf {
    folder("LOCALAPPDATA").join("Programs").join("OpenSync")
}
fn start_menu() -> PathBuf {
    folder("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs\OpenSync.lnk")
}
fn desktop() -> Option<PathBuf> {
    win::desktop().map(|d| d.join("OpenSync.lnk"))
}

fn main() {
    let args = Args { all: std::env::args().skip(1).collect() };
    // 便携版的设置在它自己旁边
    let beside = || Some(std::env::current_exe().ok()?.parent()?.join(names::PORTABLE).join("user"));
    let kept = if env!("KIND") == "portable" { beside().unwrap_or_else(home) } else { home() };
    let zh = win::chinese(&kept);
    exit(match env!("KIND") {
        "portable" => portable(zh),
        "uninstall" => uninstall(&args, zh),
        _ => setup(&args, zh),
    })
}

/// 解到 `<dir>.new`，请开着的退出，再整个换过去
fn put(dir: &Path, kind: &str, work: &Work) -> Result<files::Index, Fail> {
    files::mend(dir)?;
    let new = files::beside(dir, ".new");
    files::clear(&new)?;
    std::fs::create_dir_all(&new)?;
    let undone = |e: Fail| {
        _ = files::clear(&new);
        e
    };
    let index = files::unpack(PAYLOAD, &new, |k| {
        work.at.store((k * 940.0) as u32, Relaxed);
        !work.stop.load(Relaxed)
    })
    .map_err(|e| undone(e.into()))?;
    // 便携版没有装过，不用卸载
    if kind == "portable" {
        _ = std::fs::remove_file(new.join("Uninstall.exe"));
    }
    let edition = serde_json::json!({ "kind": kind, "version": index.version, "build": BUILD });
    std::fs::write(new.join(names::EDITION), edition.to_string()).map_err(|e| undone(e.into()))?;
    work.firm.store(true, Relaxed);
    if !win::close_app(dir, 25) {
        return Err(undone(Fail::Open));
    }
    files::swap(dir).map_err(|e| undone(e.into()))?;
    work.at.store(1000, Relaxed);
    Ok(index)
}

fn setup(args: &Args, zh: bool) -> i32 {
    let tr = |a, b| if zh { a } else { b };
    let dir = installed();
    let from = args.after("/update").and_then(|p| p.parse::<u32>().ok());
    let (quiet, start) = (args.has("/S"), !args.has("/nostart"));
    let first = !dir.join("OpenSync.exe").is_file() && !files::beside(&dir, ".old").exists();
    let say = |title: &str, text: &str| {
        log(&format!("{title} {text}"));
        if !quiet {
            ask(&Ask { title, text, ok: tr("好", "OK"), cancel: "", check: None, warning: true });
        }
    };
    if first && dir.read_dir().is_ok_and(|mut d| d.next().is_some()) {
        say(tr("这个文件夹里有别的东西", "That folder is already in use"), &dir.display().to_string());
        return 1;
    }
    let mut icon = first && !args.has("/nodesktop");
    if !quiet && from.is_none() {
        let version = files::open(PAYLOAD).map(|p| p.0.version).unwrap_or_default();
        let title = if first { tr("安装 OpenSync", "Install OpenSync") } else { tr("把 OpenSync 换成这一版", "Replace OpenSync with this version") };
        let text = if zh {
            format!("版本 {version}。只装给你自己用，不要管理员权限。\n以后有新版会自己更新，在设置里能关掉。")
        } else {
            format!("Version {version}. Installed just for you, with no administrator rights.\nNew versions install themselves. You can turn that off in Settings.")
        };
        let (go, on) = ask(&Ask { title, text: &text, ok: if first { tr("安装", "Install") } else { tr("换上", "Replace") }, cancel: tr("取消", "Cancel"), check: first.then_some((tr("在桌面放一个图标", "Put an icon on the desktop"), icon)), warning: false });
        if !go {
            return 2;
        }
        icon = first && on;
    }
    if let Some(pid) = from {
        win::wait_for(pid, 60);
    }
    let silent = quiet || (from.is_some() && !start);
    let title = if from.is_some() { tr("正在更新 OpenSync", "Updating OpenSync") } else { tr("正在安装 OpenSync", "Installing OpenSync") };
    let done = loop {
        let r = if silent { put(&dir, "installed", &Work::default()) } else { win::progress(title, tr("取消", "Cancel"), |w| put(&dir, "installed", w)) };
        // 还开着：请你关掉再试
        if matches!(r, Err(Fail::Open)) && !silent {
            let a = Ask { title: tr("OpenSync 还开着", "OpenSync is still open"), text: tr("右键点时钟旁边的图标，选「退出」，再点重试。", "Right-click its icon next to the clock and choose Quit, then try again."), ok: tr("重试", "Try again"), cancel: tr("取消", "Cancel"), check: None, warning: true };
            if ask(&a).0 {
                continue;
            }
        }
        break r;
    };
    let exe = dir.join("OpenSync.exe");
    let index = match done {
        Ok(i) => i,
        Err(why) => {
            let code = match &why {
                Fail::Stopped => 2,
                Fail::Open => 3,
                Fail::Other(_) => 1,
            };
            match why {
                Fail::Other(e) => say(tr("没有装成", "The installation didn’t work"), &e),
                Fail::Open => log("OpenSync is still open"),
                Fail::Stopped => {}
            }
            // 换不成也别让它就这么不见了
            if from.is_some() && start && exe.is_file() {
                _ = Command::new(&exe).current_dir(&dir).spawn();
            }
            return code;
        }
    };
    // 新的根本打不开：马上换回旧的，这一版不再试
    if from.is_some() && !opens(&exe) {
        return back(&dir, &index.version, start);
    }
    let list = || win::register(&dir, &index.version, (index.files.iter().map(|f| f.1).sum::<u64>() / 1024) as u32);
    // 更新的要等它真的开起来，不然换回旧的以后，「已安装的应用」里写的是新的
    if from.is_none() || !start {
        list();
    }
    // 你删掉过的图标，更新时不放回去
    if first || start_menu().exists() {
        _ = win::shortcut(&start_menu(), &exe);
    }
    if icon && let Some(d) = desktop() {
        _ = win::shortcut(&d, &exe);
    }
    if !start {
        return 0;
    }
    match Command::new(&exe).current_dir(&dir).spawn() {
        Ok(mut child) if from.is_some() => {
            // 新的一打开就坏：换回旧的，这一版不再试
            let since = Instant::now();
            while since.elapsed() < Duration::from_secs(15) {
                if let Ok(Some(end)) = child.try_wait() {
                    if !end.success() {
                        return back(&dir, &index.version, true);
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            list();
            0
        }
        Ok(_) => 0,
        Err(e) => {
            say(tr("装好了，但是打不开", "Installed, but it didn’t open"), &e.to_string());
            1
        }
    }
}

/// 让它打开一下就退出，看它起不起得来
fn opens(exe: &Path) -> bool {
    let Ok(mut c) = Command::new(exe).arg("--check").spawn() else { return false };
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(20) {
        match c.try_wait() {
            Ok(Some(end)) => return end.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return false,
        }
    }
    // 自己开的，自己关掉
    _ = c.kill();
    _ = c.wait();
    false
}
/// 换回上一版，记下这一版是坏的
fn back(dir: &Path, version: &str, start: bool) -> i32 {
    let r = files::undo(dir);
    _ = std::fs::write(home().join("updates").join("bad.txt"), version);
    log(&format!("{version} did not start. Going back to the previous version: {}", r.as_ref().map_or_else(|e| e.to_string(), |_| "done".into())));
    if r.is_ok() && start {
        _ = Command::new(dir.join("OpenSync.exe")).current_dir(dir).spawn();
    }
    1
}

/// 第一次打开时解到旁边，以后直接开
fn portable(zh: bool) -> i32 {
    let tr = |a, b| if zh { a } else { b };
    let Some(beside) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf())) else { return 1 };
    let dir = beside.join(names::PORTABLE).join("app");
    let ready = || std::fs::read(dir.join(names::EDITION)).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|v| v["build"] == BUILD) && dir.join("OpenSync.exe").is_file();
    while !ready() {
        let (title, text) = match win::progress(tr("正在准备，只有第一次要等", "Getting ready. This only happens once"), tr("取消", "Cancel"), |w| put(&dir, "portable", w)) {
            Ok(_) => {
                _ = files::clear(&files::beside(&dir, ".old"));
                break;
            }
            Err(Fail::Stopped) => return 2,
            Err(Fail::Open) => (tr("OpenSync 还开着", "OpenSync is still open").to_string(), tr("右键点时钟旁边的图标，选「退出」，再点重试。", "Right-click its icon next to the clock and choose Quit, then try again.").to_string()),
            Err(Fail::Other(e)) => (tr("这里写不进去", "It can’t write to this folder").to_string(), format!("{}\n{e}", tr("把 OpenSync-Portable.exe 放到一个你能存东西的文件夹里，再打开。", "Move OpenSync-Portable.exe to a folder you can save to, then open it again."))),
        };
        if !ask(&Ask { title: &title, text: &text, ok: tr("重试", "Try again"), cancel: tr("取消", "Cancel"), check: None, warning: true }).0 {
            return 1;
        }
    }
    match Command::new(dir.join("OpenSync.exe")).args(std::env::args_os().skip(1)).current_dir(&dir).spawn() {
        Ok(_) => 0,
        Err(e) => {
            ask(&Ask { title: tr("打不开", "It didn’t open"), text: &e.to_string(), ok: tr("好", "OK"), cancel: "", check: None, warning: true });
            1
        }
    }
}

fn uninstall(args: &Args, zh: bool) -> i32 {
    let tr = |a, b| if zh { a } else { b };
    let quiet = args.has("/S");
    let Ok(me) = std::env::current_exe() else { return 1 };
    // 自己开着就删不掉自己：先抄一份到临时文件夹，由那一份来删
    let Some(dir) = args.after("/from").map(PathBuf::from) else {
        let Some(dir) = me.parent() else { return 1 };
        let copy = std::env::temp_dir().join("OpenSync-Uninstall.exe");
        if std::fs::copy(&me, &copy).is_err() {
            return 1;
        }
        let r = Command::new(copy).args(&args.all).arg("/from").arg(dir).current_dir(std::env::temp_dir()).spawn();
        return r.is_err() as i32;
    };
    // 只删安装程序装的那个文件夹
    if dir != installed() || !dir.join(names::EDITION).is_file() {
        return 1;
    }
    let mut data = false;
    if !quiet {
        let a = Ask {
            title: tr("卸载 OpenSync？", "Remove OpenSync?"),
            text: tr("你的对话、记忆和连接默认留着，以后再装回来还在。", "Your chats, memory and connections stay unless you tick the box, so they’re there if you install it again."),
            ok: tr("卸载", "Remove"),
            cancel: tr("取消", "Cancel"),
            check: Some((tr("连对话、记忆和密钥一起删掉，找不回来", "Also delete my chats, memory and keys for good"), false)),
            warning: false,
        };
        let (go, on) = ask(&a);
        if !go {
            return 2;
        }
        data = on;
    }
    while !win::close_app(&dir, 25) {
        let a = Ask { title: tr("OpenSync 还开着", "OpenSync is still open"), text: tr("右键点时钟旁边的图标，选「退出」，再点重试。", "Right-click its icon next to the clock and choose Quit, then try again."), ok: tr("重试", "Try again"), cancel: tr("取消", "Cancel"), check: None, warning: true };
        if quiet || !ask(&a).0 {
            return 3;
        }
    }
    let gone = files::clear(&dir);
    for end in [".old", ".new", ".broken"] {
        _ = files::clear(&files::beside(&dir, end));
    }
    if let Err(e) = gone {
        if !quiet {
            ask(&Ask { title: tr("有文件删不掉", "Some files couldn’t be deleted"), text: &format!("{}\n{e}", dir.display()), ok: tr("好", "OK"), cancel: "", check: None, warning: true });
        }
        return 1;
    }
    // 只拿走指着这里的图标，同名的别的东西不动
    for l in [Some(start_menu()), desktop()].into_iter().flatten().filter(|l| win::leads_to(l, &dir.join("OpenSync.exe"))) {
        _ = std::fs::remove_file(l);
    }
    win::unregister();
    _ = files::clear(&home().join("updates"));
    if data {
        _ = files::clear(&home());
    }
    if !quiet {
        ask(&Ask { title: tr("OpenSync 已经卸载", "OpenSync has been removed"), text: if data { "" } else { tr("你的数据还在这里：\n%LOCALAPPDATA%\\PersonalAgent", "Your data is still here:\n%LOCALAPPDATA%\\PersonalAgent") }, ok: tr("好", "OK"), cancel: "", check: None, warning: false });
    }
    0
}

/// 不出对话框的时候，原因写在这里
fn log(s: &str) {
    let d = home().join("updates");
    _ = std::fs::create_dir_all(&d);
    _ = std::fs::write(d.join("setup.log"), format!("{s}\n"));
}
