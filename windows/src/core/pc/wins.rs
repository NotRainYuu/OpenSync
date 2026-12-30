//! 桌面上的窗口：有哪些、是哪个程序的、怎么放到前面。
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PWSTR, w};

use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};

use super::super::lang::tr;
use super::{Done, Job, act, bad, changed, fence, gone};
use crate::tf;

/// 一个窗口，和它是谁的
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub class: String,
    /// 小写的文件名。空的就是看不出来
    pub exe: String,
    /// 程序自己写的名字
    pub app: String,
    /// 就是这个程序的窗口
    pub own: bool,
    /// 用管理员身份开的，权限比这里高
    pub above: bool,
}

pub fn handle(h: isize) -> HWND {
    HWND(h as _)
}

fn text(read: impl Fn(&mut [u16]) -> i32) -> String {
    let mut b = [0u16; 512];
    let n = read(&mut b).clamp(0, 512) as usize;
    String::from_utf16_lossy(&b[..n])
}
pub fn title(h: HWND) -> String {
    text(|b| unsafe { GetWindowTextW(h, b) }).trim().to_string()
}
pub fn class(h: HWND) -> String {
    text(|b| unsafe { GetClassNameW(h, b) })
}
fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}
/// 不带阴影的边
pub fn frame(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32).is_err() {
            _ = GetWindowRect(h, &mut r);
        }
    }
    r
}

/// 自己关得掉的句柄
pub struct Held(pub HANDLE);
impl Drop for Held {
    fn drop(&mut self) {
        _ = unsafe { CloseHandle(self.0) };
    }
}

/// 权限有多高。问不到就是比这里高
fn rank(process: HANDLE) -> Option<u32> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = Held(token);
        let mut b = [0u64; 16];
        let mut n = 0;
        GetTokenInformation(token.0, TokenIntegrityLevel, Some(b.as_mut_ptr().cast()), size_of_val(&b) as u32, &mut n).ok()?;
        let sid = (*b.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        Some(*GetSidSubAuthority(sid, *GetSidSubAuthorityCount(sid) as u32 - 1))
    }
}
/// 这里自己的权限
fn own_rank() -> u32 {
    static R: LazyLock<u32> = LazyLock::new(|| rank(unsafe { GetCurrentProcess() }).unwrap_or(0));
    *R
}
/// 这个程序自己就是用管理员身份开的
pub fn elevated() -> bool {
    own_rank() >= 0x3000
}

/// 程序的文件，和权限是不是比这里高
fn owner(pid: u32) -> (String, bool) {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (String::new(), true) };
        let p = Held(p);
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let path = match QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) {
            Ok(()) => String::from_utf16_lossy(&b[..n as usize]),
            Err(_) => String::new(),
        };
        (path, rank(p.0).is_none_or(|r| r > own_rank()))
    }
}

/// 文件说明里写的名字，例如「记事本」
fn describe(path: &str) -> Option<String> {
    unsafe {
        let file = HSTRING::from(path);
        let n = GetFileVersionInfoSizeW(&file, None);
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&file, None, n, b.as_mut_ptr().cast()).ok()?;
        let ask = |what: &str| {
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            VerQueryValueW(b.as_ptr().cast(), &HSTRING::from(what), &mut p, &mut n).as_bool().then_some((p, n as usize)).filter(|x| x.1 > 0)
        };
        let (lang, _) = ask("\\VarFileInfo\\Translation")?;
        let lang = std::slice::from_raw_parts(lang.cast::<u16>(), 2);
        let (s, n) = ask(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", lang[0], lang[1]))?;
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(s.cast::<u16>(), n));
        Some(s.trim_matches(['\0', ' ']).to_string()).filter(|s| !s.is_empty())
    }
}
fn app_name(path: &str, exe: &str) -> String {
    static NAMES: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
    let mut all = NAMES.lock().unwrap();
    all.entry(path.into()).or_insert_with(|| describe(path).unwrap_or_else(|| exe.trim_end_matches(".exe").into())).clone()
}

/// 这是谁的窗口。每次动手之前都重新问，窗口会换人
pub fn info(h: HWND) -> Option<Win> {
    let owned = pid(h);
    if owned == 0 {
        return None;
    }
    let class = class(h);
    // 商店里的应用都装在同一个壳里，真正的程序在里面
    let mut inner = owned;
    if class == "ApplicationFrameWindow" {
        unsafe extern "system" fn find(h: HWND, to: LPARAM) -> BOOL {
            let to = unsafe { &mut *(to.0 as *mut u32) };
            let p = pid(h);
            if p != *to && self::class(h) == "Windows.UI.Core.CoreWindow" {
                *to = p;
                return false.into();
            }
            true.into()
        }
        _ = unsafe { EnumChildWindows(Some(h), Some(find), LPARAM(&raw mut inner as isize)) };
    }
    let (path, above) = owner(inner);
    let exe = path.rsplit('\\').next().unwrap_or("").to_lowercase();
    let app = app_name(&path, &exe);
    Some(Win { hwnd: h.0 as isize, pid: owned, title: title(h), class, exe, app, own: inner == unsafe { GetCurrentProcessId() }, above })
}

/// 能看见的窗口，最前面的在前。不算任务栏、桌面和藏起来的
fn visible(titled: bool) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> BOOL {
        unsafe {
            let mut cloaked = 0u32;
            _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            if IsWindowVisible(h).as_bool() && cloaked == 0 {
                (*(to.0 as *mut Vec<HWND>)).push(h);
            }
        }
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    if titled {
        all.retain(|h| {
            let tool = unsafe { GetWindowLongW(*h, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW.0 != 0;
            !tool && !title(*h).is_empty() && !matches!(class(*h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
        });
    }
    all
}

/// 屏幕上从下到上每个窗口在哪里、要不要涂黑、是不是一定挡得住后面的
pub fn stack() -> Vec<(RECT, bool, bool)> {
    let one = |h: HWND| {
        let style = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32;
        // 透明的、只是浮着的，看得到后面的
        let solid = style & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0) == 0;
        info(h).map(|w| (frame(h), fence::private(&w), solid))
    };
    visible(false).into_iter().rev().filter(|h| !minimized(h.0 as isize)).filter_map(one).collect()
}

/// 别的程序的窗口
pub fn list() -> Vec<Win> {
    visible(true).into_iter().filter_map(info).filter(|w| !w.own).collect()
}

/// 不给编号时说的那个：最前面的，不算自己的
pub fn top() -> Done<Win> {
    list().into_iter().find(|w| !minimized(w.hwnd)).ok_or_else(|| gone(tr("现在没有开着的窗口。", "No windows are open.")))
}

pub fn minimized(h: isize) -> bool {
    unsafe { IsIconic(handle(h)).as_bool() }
}

impl Win {
    /// 给服务器的编号。系统会把用过的窗口号再给别人，所以带上是谁的
    pub fn id(&self) -> String {
        format!("{:x}.{:x}", self.hwnd, self.pid)
    }
    pub fn find(id: &str) -> Done<Win> {
        let lost = || gone(tr("这个窗口已经不在了，重新看一下有哪些窗口。", "This window is gone. Check which windows are open."));
        let (h, p) = id.trim().split_once('.').ok_or_else(lost)?;
        let (h, p) = (isize::from_str_radix(h, 16).map_err(|_| lost())?, u32::from_str_radix(p, 16).map_err(|_| lost())?);
        info(handle(h)).filter(|w| w.pid == p).ok_or_else(lost)
    }
    /// 现在能不能碰它
    pub fn open(self) -> Done<Win> {
        match fence::window(&self) {
            Some(why) => Err(super::blocked(why)),
            None => Ok(self),
        }
    }
    /// 不能碰的，连标题也不说
    pub fn json(&self) -> Value {
        let no = fence::window(self);
        let title = if no.is_some() { &self.app } else { &self.title };
        let mut v = json!({ "id": self.id(), "title": title, "app": self.app, "exe": self.exe, "active": front_now() == self.hwnd, "minimized": minimized(self.hwnd) });
        if let Some(why) = no {
            v["blocked"] = json!(why);
        }
        v
    }
    /// 窗口和标题的指纹，变了就是换了地方。未读数、没存的星号这些不算
    pub fn place(&self) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        let title: String = self.title.chars().filter(|c| c.is_alphanumeric() && !c.is_numeric()).collect();
        (self.hwnd, self.pid, title).hash(&mut h);
        format!("{:016x}", h.finish())
    }
}

pub fn front_now() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}
fn root_owner(h: HWND) -> HWND {
    unsafe { GetAncestor(h, GA_ROOTOWNER) }
}
/// 这个点上最上面的窗口，是不是它，或者它自己的菜单
pub fn owns(w: &Win, p: POINT) -> bool {
    let at = unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) };
    !at.is_invalid() && (at.0 as isize == w.hwnd || pid(at) == w.pid && title(at).is_empty() || root_owner(at) == root_owner(handle(w.hwnd)) && title(at).is_empty())
}
/// 整个被别的窗口盖住了，一点都没有露出来
pub fn buried(w: &Win) -> bool {
    let r = frame(handle(w.hwnd));
    let at = |a: i32, b: i32, i: i32| a + (b - a) * (2 * i + 1) / 16;
    (0..64).all(|i| !owns(w, POINT { x: at(r.left, r.right, i % 8), y: at(r.top, r.bottom, i / 8) }))
}
/// 在别的窗口后面打开的网页，Chrome 和 Edge 放到前面以后还是不画，窗口动一下才画。挪一个像素，再挪回来
pub fn stir(job: &Job, w: &Win) -> Done<()> {
    let h = handle(w.hwnd);
    let mut r = RECT::default();
    if unsafe { GetWindowRect(h, &mut r) }.is_ok() {
        for x in [r.left + 1, r.left] {
            _ = unsafe { SetWindowPos(h, None, x, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
            job.rest(60)?;
        }
    }
    Ok(())
}
/// 按键现在会到它这里：它在最前面，或者前面是它自己的菜单
pub fn in_front(h: isize) -> bool {
    let f = handle(front_now());
    f.0 as isize == h || !f.is_invalid() && root_owner(f) == root_owner(handle(h)) && title(f).is_empty()
}

/// 它弹了一个框，要先处理那个
pub fn covered(w: &Win) -> Done<()> {
    let h = handle(w.hwnd);
    if unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h) }.as_bool() {
        return Ok(());
    }
    let over = visible(true).into_iter().find(|x| *x != h && root_owner(*x) == root_owner(h)).map(title);
    Err(changed(match over {
        Some(t) => tf!("它弹出了「{t}」，先看那个窗口。", "It opened “{t}”. Look at that window first."),
        None => tr("它现在点不了，可能弹出了别的窗口。", "It cannot be clicked right now. Another window may have opened.").into(),
    }))
}

/// 菜单、下拉的那些小窗口：同一个程序的，没有标题
pub fn popups(w: &Win) -> Vec<HWND> {
    let mut all = visible(false);
    all.retain(|h| {
        let style = unsafe { GetWindowLongW(*h, GWL_STYLE) } as u32;
        let r = frame(*h);
        h.0 as isize != w.hwnd && pid(*h) == w.pid && style & WS_POPUP.0 != 0 && title(*h).is_empty() && r.right - r.left > 8 && r.bottom - r.top > 8
    });
    all
}

/// 轮到你的时候，自己的窗口浮到了最上面（没有抢键盘），是哪一个
pub static RISEN: AtomicIsize = AtomicIsize::new(0);
/// 自己的窗口还挡在它上面
fn hiding(h: isize) -> bool {
    let own = handle(RISEN.load(SeqCst));
    if own.is_invalid() || own.0 as isize == h || !unsafe { IsWindowVisible(own) }.as_bool() {
        return false;
    }
    let (a, b) = (frame(own), frame(handle(h)));
    if a.left >= b.right || b.left >= a.right || a.top >= b.bottom || b.top >= a.bottom {
        return false;
    }
    let mut at = own;
    for _ in 0..500 {
        match unsafe { GetWindow(at, GW_HWNDNEXT) } {
            Ok(w) if w.0 as isize == h => return true,
            Ok(w) => at = w,
            Err(_) => break,
        }
    }
    false
}

/// 放到最前面，并且确认真的在前面
pub fn bring(job: &Job, h: isize) -> Done<()> {
    if job.aside.get() {
        return Err(super::trouble("front", ""));
    }
    front(job, h)?;
    // 让到它后面去，不然点不到。窗口是界面线程的，等它真的让开
    for i in 0..20 {
        if !hiding(h) {
            break;
        }
        if i == 0 {
            _ = unsafe { SetWindowPos(handle(RISEN.load(SeqCst)), Some(handle(h)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
        }
        job.rest(30)?;
    }
    Ok(())
}
fn front(job: &Job, h: isize) -> Done<()> {
    let w = handle(h);
    unsafe {
        if IsIconic(w).as_bool() {
            _ = ShowWindow(w, SW_RESTORE);
            job.rest(200)?;
        }
        for _ in 0..3 {
            if in_front(h) {
                return Ok(());
            }
            // 刚有过输入的程序才能换前面的窗口。这一下什么都不动
            act::nudge();
            _ = SetForegroundWindow(w);
            for _ in 0..10 {
                if in_front(h) {
                    return Ok(());
                }
                job.rest(30)?;
            }
        }
    }
    Err(bad(tr("没能把这个窗口放到前面。", "This window could not be brought to the front.")))
}

/// 请它自己关。没存的东西它会问
pub fn close(h: isize) -> Done<()> {
    unsafe { PostMessageW(Some(handle(h)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.map_err(|_| gone(tr("这个窗口已经不在了。", "This window is gone.")))
}

/// 「运行」框里那个能打命令的格子
pub fn runs_commands(h: isize) -> bool {
    let w = handle(h);
    unsafe { GetDlgItem(Some(w), 12298).is_ok() || FindWindowExW(Some(w), None, w!("ComboBoxEx32"), None).is_ok() }
}

/// 打开以前有哪些窗口
pub struct Before {
    all: Vec<(isize, String)>,
    front: isize,
}
impl Before {
    /// 浏览器已经开着：在原来的窗口里多一个标签页，标题会变，或者从后面到了前面。别的程序的窗口怎么变都不算
    fn moved(&self, now: &[Win], front: isize, mine: impl Fn(&Win) -> bool) -> Option<isize> {
        now.iter().find(|w| mine(w) && (w.hwnd == front && front != self.front || self.all.iter().any(|b| b.0 == w.hwnd && b.1 != w.title))).map(|w| w.hwnd)
    }
}
pub fn before() -> Before {
    Before { all: list().into_iter().map(|w| (w.hwnd, w.title)).collect(), front: front_now() }
}

/// 等打开的窗口出来。`mine`：是不是要打开的那个程序；`only`：确定是哪个程序，别的窗口都不算
pub fn newcomer(job: &Job, before: &Before, mine: impl Fn(&Win) -> bool, only: bool, wait: Duration) -> Done<Option<Win>> {
    let start = std::time::Instant::now();
    let mut was = before.front;
    let fresh = |w: &&Win| (!only || mine(w)) && !before.all.iter().any(|b| b.0 == w.hwnd);
    while start.elapsed() < wait {
        job.rest(120)?;
        let now = list();
        if let Some(w) = now.iter().find(|w| fresh(w) && mine(w)).or_else(|| now.iter().find(fresh)) {
            // 有的程序先闪一个启动画面
            job.rest(400)?;
            return Ok(info(handle(w.hwnd)).filter(|x| !x.title.is_empty()).or_else(|| list().iter().find(fresh).cloned()));
        }
        let front = front_now();
        if only {
            if let Some(w) = before.moved(&now, front, &mine) {
                job.rest(400)?;
                return Ok(info(handle(w)));
            }
        } else if job.hub.hands.busy() {
            // 你自己换了窗口，不是它打开的
            was = front;
        } else if start.elapsed() > Duration::from_millis(1200)
            && let Some(w) = now.into_iter().find(|w| w.hwnd == front && front != was)
        {
            // 只开一个的程序：原来的那个会到前面来
            return Ok(Some(w));
        }
    }
    // 本来就在前面、标题也没变的
    Ok(list().into_iter().find(|w| mine(w) && !minimized(w.hwnd)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_opens_in_the_browser_not_in_your_game() {
        let w = |hwnd, exe: &str, title: &str| Win { hwnd, exe: exe.into(), title: title.into(), ..Default::default() };
        let was = Before { all: vec![(1, "住宿群组首页 - Google Chrome".into()), (2, "Roblox".into())], front: 1 };
        let mine = |w: &Win| w.exe == "chrome.exe";
        let (same, game) = (w(1, "chrome.exe", "住宿群组首页 - Google Chrome"), w(2, "robloxplayerbeta.exe", "Roblox"));
        // 等的时候你切回了游戏
        assert_eq!(was.moved(&[game.clone(), same.clone()], 2, mine), None);
        // 新的标签页打开了，游戏还在前面
        assert_eq!(was.moved(&[game.clone(), w(1, "chrome.exe", "无标题 - Google Chrome")], 2, mine), Some(1));
        let behind = Before { front: 2, ..was };
        assert_eq!(behind.moved(&[same, game], 1, mine), Some(1), "浏览器自己到前面来了");
    }
}
