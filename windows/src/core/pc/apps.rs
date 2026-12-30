//! 打开程序、文件和网页。程序只从开始菜单里挑，不接受任意的路径。
use std::time::Duration;

use serde_json::{Value, json};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::super::lang::tr;
use super::fence::{self, How};
use super::{Args, Done, Job, bad, blocked, wins};

struct App {
    name: String,
    id: String,
}

/// 开始菜单里的所有程序
fn all() -> Vec<App> {
    let list = || unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None::<&IBindCtx>)?;
        let each: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        let read = |i: &IShellItem, how: SIGDN| {
            let p = i.GetDisplayName(how).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0.cast()));
            s
        };
        let mut out = Vec::new();
        loop {
            let (mut one, mut n) = ([None], 0);
            if each.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return windows::core::Result::Ok(out);
            }
            if let [Some(i)] = &one
                && let (Some(name), Some(id)) = (read(i, SIGDN_NORMALDISPLAY), read(i, SIGDN_PARENTRELATIVEPARSING))
            {
                out.push(App { name, id });
            }
        }
    };
    let mut out = list().unwrap_or_default();
    out.retain(|a| usable(&a.name, &a.id));
    out
}
/// 开始菜单里也有网页、说明书和卸载程序
fn usable(name: &str, id: &str) -> bool {
    let (n, i) = (name.to_lowercase(), id.to_lowercase());
    let bad = ["卸载", "uninstall", "移除"].iter().any(|x| n.contains(x)) || i.contains("uninst") || i.contains("://");
    !bad && ![".txt", ".html", ".htm", ".chm", ".pdf", ".url", ".bat", ".cmd", ".ps1", ".msc", ".reg"].iter().any(|x| i.ends_with(x))
}
/// 打开了也什么都不能做的：命令行、密码管理器、安全中心
fn off_limits(a: &App) -> Option<&'static str> {
    let exe = match a.id.to_lowercase() {
        i if i.contains("windowsterminal") => "windowsterminal.exe".into(),
        i if i.contains("sechealthui") => "sechealthui.exe".into(),
        i => i.rsplit('\\').next().unwrap_or(&i).to_string(),
    };
    let w = wins::Win { exe, app: a.name.clone(), title: a.name.clone(), ..Default::default() };
    fence::window(&w).or_else(|| fence::command_window(&w)).or_else(|| fence::launcher(&w))
}

/// 同一个程序的别的叫法
const ALIAS: &[(&str, &str)] = &[
    ("wechat", "微信"), ("weixin", "微信"), ("notepad", "记事本"), ("calculator", "计算器"), ("calc", "计算器"), ("paint", "画图"), ("settings", "设置"), ("photos", "照片"), ("camera", "相机"), ("clock", "时钟"), ("explorer", "文件资源管理器"),
    ("file explorer", "文件资源管理器"), ("snipping tool", "截图工具"), ("vscode", "visual studio code"), ("edge", "microsoft edge"), ("浏览器", "microsoft edge"), ("chrome", "google chrome"), ("谷歌浏览器", "google chrome"), ("ppt", "powerpoint"),
    ("网易云", "网易云音乐"), ("腾讯会议", "tencent meeting"), ("飞书", "feishu"), ("钉钉", "dingtalk"),
];

/// 有多像。越大越像，0 是不像
fn score(name: &str, id: &str, want: &str) -> u32 {
    let squeeze = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (n, w) = (squeeze(name), squeeze(want));
    if w.is_empty() {
        return 0;
    }
    // 名字越短，多出来的字越少，越可能就是它
    let extra = n.chars().count().abs_diff(w.chars().count()).min(50) as u32;
    if n == w {
        1000
    } else if n.starts_with(&w) {
        800 - extra
    } else if n.contains(&w) {
        600 - extra
    } else if n.chars().count() > 1 && w.contains(&n) {
        400 - extra
    } else if squeeze(id).contains(&w) && w.len() > 2 {
        300 - extra
    } else {
        0
    }
}

pub fn find(a: &Args) -> Done {
    let want = a.text("name").to_lowercase();
    let other = ALIAS.iter().filter_map(|(a, b)| if want == *a { Some(*b) } else if want == *b { Some(*a) } else { None }).collect::<Vec<_>>();
    let mut best: Vec<(u32, App)> = all().into_iter().map(|x| (other.iter().map(|o| score(&x.name, &x.id, o)).chain([score(&x.name, &x.id, &want)]).max().unwrap_or(0), x)).filter(|x| x.0 > 0).collect();
    best.sort_by_key(|x| std::cmp::Reverse(x.0));
    let apps: Vec<Value> = best.iter().take(8).map(|(_, x)| json!({ "name": x.name, "id": x.id })).collect();
    Ok(json!({ "apps": apps }))
}

/// 打开网址用的是哪个浏览器，例如 chrome.exe。问不到就是空的
fn browser() -> String {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    let r = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("https"), PCWSTR::null(), Some(PWSTR(b.as_mut_ptr())), &mut n) };
    let path = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
    if r.is_err() { String::new() } else { path.rsplit('\\').next().unwrap_or("").to_lowercase() }
}

/// 点开只是看的文件。别的可能会运行起来
const SHOWS: &[&str] = &[
    "txt", "md", "log", "csv", "tsv", "json", "xml", "yaml", "yml", "pdf", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "wps", "et", "dps", "png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "avif", "tif", "tiff", "svg", "ico",
    "mp3", "wav", "flac", "m4a", "aac", "ogg", "wma", "mp4", "mov", "mkv", "avi", "webm", "wmv", "zip", "7z", "rar", "epub", "mobi", "ics", "vcf", "eml", "srt", "psd", "ai", "fig", "sketch", "dwg", "blend", "xmind", "drawio",
];

pub fn open(job: &Job, a: &Args) -> Done {
    // 打开以后怎么认出它的窗口：程序看名字，文件看标题，网页看默认的浏览器
    let (mut exe, mut name) = (String::new(), String::new());
    let (file, args) = if let Some(id) = a.get("app") {
        let app = all().into_iter().find(|x| x.id == id).ok_or_else(|| bad(tr("开始菜单里没有这个程序，先用 find_app 找。", "This app is not in the Start menu. Look it up with find_app first.")))?;
        if let Some(why) = off_limits(&app) {
            return Err(blocked(why));
        }
        exe = id.rsplit('\\').next().map(str::to_lowercase).filter(|x| x.ends_with(".exe")).unwrap_or_default();
        name = app.name;
        (format!(r"shell:AppsFolder\{id}"), None)
    } else if let Some(p) = a.get("path") {
        let p = fence::path(&p, How::Read)?;
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !p.exists() {
            return Err(bad(tr("没有这个文件或文件夹。", "This file or folder does not exist.")));
        }
        if p.is_file() && (fence::runs(&p) || !SHOWS.contains(&ext.as_str())) {
            fence::deny("这种文件点开可能会运行程序，不替你打开。请用户自己点。")?;
        }
        name = if p.is_dir() { p.file_name() } else { p.file_stem() }.map(|n| n.to_string_lossy().into()).unwrap_or_default();
        let p = p.to_string_lossy().to_string();
        // 文件夹直接交给资源管理器。旁边要是有同名的程序，系统会打开那个
        if std::path::Path::new(&p).is_dir() { ("explorer.exe".into(), Some(format!("\"{p}\""))) } else { (p, None) }
    } else if let Some(u) = a.get("url") {
        exe = browser();
        (fence::url(&u, job.server())?, None)
    } else {
        return Err(bad("要说打开什么，填 app、path 或者 url。"));
    };
    // 打开程序不用鼠标键盘，你在用电脑也照样开。只等你松开正按着的键
    job.loose()?;
    let before = wins::before();
    let web = a.get("app").is_none() && a.get("path").is_none();
    let (file, args) = (HSTRING::from(file), args.map(HSTRING::from));
    super::act::nudge();
    let r = unsafe { ShellExecuteW(None, w!("open"), &file, args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())), None, SW_SHOWNORMAL) };
    // 32 以下是出错
    if r.0 as isize <= 32 {
        return Err(bad(tr("没能打开，可能没有能打开它的程序。", "It did not open. There may be no app that can open it.")));
    }
    let mine = |w: &wins::Win| !exe.is_empty() && w.exe == exe || name.chars().count() > 1 && (w.app == name || w.title.contains(&name));
    Ok(match wins::newcomer(job, &before, mine, web && !exe.is_empty(), Duration::from_secs(if web { 5 } else { 8 }))? {
        Some(w) => json!({ "window": w.id() }),
        None => json!({}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_browser() {
        let b = browser();
        assert!(b.is_empty() || b.ends_with(".exe") && !b.contains('\\'), "{b}");
    }

    #[test]
    fn the_right_program_first() {
        assert!(score("微信", "x", "微信") > score("微信读书", "x", "微信") && score("微信读书", "x", "微信") > score("企业微信", "x", "微信") - 1);
        assert!(score("Microsoft Excel", "x", "excel") > score("Google Chrome", "x", "excel"));
        assert_eq!(score("画图", "x", "微信"), 0);
        assert!(score("Weixin", r"{x}\Tencent\Weixin\Weixin.exe", "weixin") > 0);
        assert!(!usable("卸载微信", "x") && !usable("帮助", "https://example.com") && !usable("ReadMe", "a.txt") && usable("微信", "wx.exe"));
    }

    #[test]
    fn some_are_not_opened() {
        for (name, id) in [("命令提示符", r"{1AC14E77}\cmd.exe"), ("Windows PowerShell", r"{1AC14E77}\WindowsPowerShell\v1.0\powershell.exe"), ("终端", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"), ("Bitwarden", "com.bitwarden.desktop"), ("Windows 安全中心", "Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI"), ("注册表编辑器", r"{F38BF404}\regedit.exe")] {
            assert!(off_limits(&App { name: name.into(), id: id.into() }).is_some(), "{name}");
        }
        for (name, id) in [("记事本", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"), ("微信", r"{x}\Tencent\Weixin\Weixin.exe"), ("Google Chrome", "Chrome")] {
            assert!(off_limits(&App { name: name.into(), id: id.into() }).is_none(), "{name}");
        }
    }
}
