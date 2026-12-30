//! 动手：点、打字、按键、滚动。能不动鼠标就不动；真的要点，先看清楚那个位置上是不是它。
// 系统给这些编号起的名字就是大小写混着的
#![allow(non_upper_case_globals)]

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use serde_json::json;
use windows::Win32::Foundation::{LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{BM_CLICK, GetSystemMetrics, PostMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
use windows::core::BSTR;

use super::super::lang::tr;
use super::uia::{Eye, Face, What, middle, overlap, word, written};
use super::wins::{self, Win, handle};
use super::{Args, Done, Job, bad, blocked, changed, fence, gone, screen, watch};
use crate::tf;

type Element = IUIAutomationElement;

/// 已经写了这么多字的地方，不整个清空重写
const LONG: usize = 2000;

// ---------- 键盘和鼠标 ----------

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: watch::OURS } } }
}
fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: watch::OURS } } }
}
const NONE: KEYBD_EVENT_FLAGS = KEYBD_EVENT_FLAGS(0);

/// 一次全部交给系统，中间插不进别的按键，也不会停在按下一半的地方
fn send(all: &[INPUT]) -> Done<()> {
    let sent = unsafe { SendInput(all, size_of::<INPUT>() as i32) } as usize;
    watch::sent();
    const HOLD: [VIRTUAL_KEY; 3] = [VK_CONTROL, VK_SHIFT, VK_MENU];
    if sent < all.len() {
        let up: Vec<INPUT> = HOLD.iter().map(|k| key(*k, 0, KEYEVENTF_KEYUP)).chain((sent > 0).then(|| mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0))).collect();
        unsafe { SendInput(&up, size_of::<INPUT>() as i32) };
        return Err(bad(tr("系统没让按下去，可能正弹着要管理员同意的窗口。", "Windows did not let the press through. A window asking for administrator approval may be open.")));
    }
    // 等它们都过去了，不然会把自己按的当成你按着的
    let start = Instant::now();
    while HOLD.iter().chain(&[VK_LBUTTON, VK_RBUTTON]).any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0) && start.elapsed() < Duration::from_millis(200) {
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}
/// 什么都不做的一下鼠标。发过输入的程序才能把别的窗口放到前面
pub fn nudge() {
    _ = send(&[mouse(MOUSE_EVENT_FLAGS(0), 0, 0, 0)]);
}

/// 移到那里，再点。`n` 是几下
fn tap(p: POINT, right: bool, n: usize) -> Done<()> {
    let (x, y, w, h, swap) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN), GetSystemMetrics(SM_SWAPBUTTON) != 0) };
    // 所有屏幕合起来分成 65536 格，落在那个点的正中间
    let to = |v: i32, from: i32, long: i32| (((v - from) as i64 * 2 + 1) * 32768 / long.max(1) as i64) as i32;
    let mut all = vec![mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, to(p.x, x, w), to(p.y, y, h), 0)];
    let (down, up) = if right != swap { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
    for _ in 0..n {
        all.extend([mouse(down, 0, 0, 0), mouse(up, 0, 0, 0)]);
    }
    send(&all)
}

/// 一组快捷键：先按住的几个，和最后那个
#[derive(Debug, PartialEq)]
pub struct Combo {
    hold: Vec<VIRTUAL_KEY>,
    key: VIRTUAL_KEY,
}
/// 这几个键带「扩展」标记，不带会变成小键盘上的
const EXTENDED: [VIRTUAL_KEY; 10] = [VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_DELETE, VK_INSERT];

const WIN: &str = "不按 Windows 键：它会打开开始菜单和系统的东西。";
impl Combo {
    pub fn parse(raw: &str) -> Done<Combo> {
        let text = raw.trim();
        // 「Ctrl++」最后那个加号就是要按的键
        let (hold, last) = match text.strip_suffix('+') {
            Some(rest) => (rest.trim_end_matches('+'), "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let mut c = Combo { hold: Vec::new(), key: VIRTUAL_KEY(0) };
        for h in hold.split('+').map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty()) {
            c.hold.push(match h.as_str() {
                "ctrl" | "control" => VK_CONTROL,
                "alt" | "option" => VK_MENU,
                "shift" => VK_SHIFT,
                "win" | "windows" | "meta" | "super" | "cmd" | "command" => {
                    fence::deny(WIN)?;
                    VK_LWIN
                }
                _ => return Err(bad(tf!("不认识「{text}」这个按键。", "“{text}” is not a key it knows."))),
            });
        }
        let last = last.trim().to_lowercase();
        let one = last.chars().next().filter(|_| last.chars().count() == 1);
        c.key = match last.as_str() {
            "enter" | "return" | "回车" => VK_RETURN,
            "esc" | "escape" => VK_ESCAPE,
            "tab" => VK_TAB,
            "space" | "空格" => VK_SPACE,
            "" if raw.contains(' ') => VK_SPACE,
            "backspace" | "退格" => VK_BACK,
            "delete" | "del" => VK_DELETE,
            "insert" | "ins" => VK_INSERT,
            "home" => VK_HOME,
            "end" => VK_END,
            "pageup" | "pgup" | "page up" => VK_PRIOR,
            "pagedown" | "pgdn" | "page down" => VK_NEXT,
            "up" | "arrowup" | "上" => VK_UP,
            "down" | "arrowdown" | "下" => VK_DOWN,
            "left" | "arrowleft" | "左" => VK_LEFT,
            "right" | "arrowright" | "右" => VK_RIGHT,
            "win" | "windows" | "meta" | "super" | "cmd" => {
                fence::deny(WIN)?;
                VK_LWIN
            }
            _ => match (one, last.strip_prefix('f').and_then(|n| n.parse::<u16>().ok())) {
                (Some(x), _) if x.is_ascii_alphanumeric() => VIRTUAL_KEY(x.to_ascii_uppercase() as u16),
                (_, Some(n @ 1..=24)) => VIRTUAL_KEY(VK_F1.0 + n - 1),
                // 标点在哪个键上，看用户的键盘
                (Some(x), _) if x.is_ascii_punctuation() => {
                    let k = unsafe { VkKeyScanW(x as u16) };
                    if k == -1 {
                        return Err(bad(tf!("键盘上没有「{x}」。", "The keyboard has no “{x}”.")));
                    }
                    if k & 0x100 != 0 && !c.hold.contains(&VK_SHIFT) {
                        c.hold.push(VK_SHIFT);
                    }
                    VIRTUAL_KEY(k as u16 & 0xff)
                }
                _ => return Err(bad(tf!("不认识「{text}」这个按键。", "“{text}” is not a key it knows."))),
            },
        };
        let (ctrl, alt, shift) = (c.hold.contains(&VK_CONTROL), c.hold.contains(&VK_MENU), c.hold.contains(&VK_SHIFT));
        if alt && matches!(c.key, VK_TAB | VK_ESCAPE | VK_SPACE) || ctrl && c.key == VK_ESCAPE || ctrl && alt && c.key == VK_DELETE || ctrl && shift && c.key == VK_ESCAPE {
            fence::deny("这是系统的快捷键，不按。换窗口用 focus。")?;
            if ctrl && alt && c.key == VK_DELETE {
                return Err(bad(tr("这个组合键 Windows 只认真的键盘，程序按不出来。", "Windows only takes this key combination from a real keyboard.")));
            }
        }
        Ok(c)
    }
    fn inputs(&self) -> Vec<INPUT> {
        let ext = if EXTENDED.contains(&self.key) { KEYEVENTF_EXTENDEDKEY } else { NONE };
        // 有的程序只看键的位置，不看是哪个键
        let press = |k: VIRTUAL_KEY, f| key(k, unsafe { MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_VSC) } as u16, f);
        let mut all: Vec<INPUT> = self.hold.iter().map(|k| press(*k, NONE)).collect();
        all.extend([press(self.key, ext), press(self.key, ext | KEYEVENTF_KEYUP)]);
        all.extend(self.hold.iter().rev().map(|k| press(*k, KEYEVENTF_KEYUP)));
        all
    }
    fn is(&self, k: VIRTUAL_KEY) -> bool {
        self.key == k && self.hold.is_empty()
    }
}

/// 要打的字变成按键。换行用 Shift+回车：聊天框里单独一个回车就发出去了
fn letters(text: &str) -> Vec<Vec<INPUT>> {
    let text = text.replace("\r\n", "\n");
    let mut out: Vec<Vec<INPUT>> = vec![Vec::new()];
    for (i, c) in text.chars().enumerate() {
        if i % 12 == 0 && i > 0 {
            out.push(Vec::new());
        }
        let to = out.last_mut().unwrap();
        match c {
            '\n' => to.extend(Combo { hold: vec![VK_SHIFT], key: VK_RETURN }.inputs()),
            '\t' => to.extend([key(VIRTUAL_KEY(0), ' ' as u16, KEYEVENTF_UNICODE), key(VIRTUAL_KEY(0), ' ' as u16, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]),
            c if c.is_control() => {}
            c => {
                for u in c.encode_utf16(&mut [0; 2]) {
                    to.extend([key(VIRTUAL_KEY(0), *u, KEYEVENTF_UNICODE), key(VIRTUAL_KEY(0), *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
                }
            }
        }
    }
    out
}

// ---------- 一步 ----------

pub fn step(job: &Job, eye: &mut Eye, a: &Args) -> Done {
    let what = a.text("do");
    if what == "wait" {
        job.rest(a.num("text").min(10_000))?;
        return Ok(json!({}));
    }
    loop {
        job.go()?;
        let was = clip();
        // 你在用别的窗口：能直接告诉那个控件的就做，不碰鼠标键盘，也不动你前面的窗口
        job.aside.set(job.hub.hands.busy() && matches!(what.as_str(), "click" | "type" | "scroll" | "close"));
        let first = job.aside.get().then(|| once(job, eye, &what, a));
        job.aside.set(false);
        // 做到一半你碰了键盘鼠标：等你停手，从头看清楚再来
        let r = match first {
            Some(r) if !matches!(&r, Err(e) if e.code == "front") => r,
            _ => {
                job.turn()?;
                once(job, eye, &what, a)
            }
        };
        match r {
            Err(e) if e.code == "again" => continue,
            Err(e) => return Err(e),
            Ok(settle) => {
                job.rest(settle)?;
                // 这一步里剪贴板变了，又没有人碰键盘，就是它自己复制的
                if clip() != was && !job.hub.hands.busy() {
                    eye.copied = clip();
                }
                return Ok(json!({}));
            }
        }
    }
}

/// 剪贴板变过几次
fn clip() -> u32 {
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}
/// 你复制的可能是密码，贴进去它就看得到了，所以只贴它自己复制的
fn may_paste(eye: &Eye) -> Done<()> {
    if eye.copied != 0 && eye.copied == clip() { Ok(()) } else { fence::deny("剪贴板里的东西是用户自己复制的，不贴。要写的字直接用 type。") }
}
fn pastes(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    ["粘贴", "貼上", "paste"].iter().any(|x| n.starts_with(x))
}

/// 做一次。返回做完以后等多少毫秒让画面跟上
fn once(job: &Job, eye: &mut Eye, what: &str, a: &Args) -> Done<u64> {
    let id = a.get("ref");
    if matches!(what, "focus" | "close") {
        let id = a.get("ref").or(a.get("text")).unwrap_or_default();
        let w = if id.contains('.') { Win::find(&id)?.open()? } else { eye.get(&id)?.1 };
        if job.aside.get() && wins::in_front(w.hwnd) {
            return Err(super::trouble("front", ""));
        }
        if what == "focus" {
            wins::bring(job, w.hwnd)?;
            eye.last = Some(w.id());
        } else {
            wins::close(w.hwnd)?;
            eye.last = None;
        }
        return Ok(400);
    }
    let (seen, w) = match &id {
        Some(id) if id.contains('.') => (None, Win::find(id)?.open()?),
        Some(id) => eye.get(id).map(|(s, w)| (Some(s), w))?,
        None => (None, eye.here()?),
    };
    if job.aside.get() && wins::in_front(w.hwnd) {
        return Err(super::trouble("front", ""));
    }
    eye.last = Some(w.id());
    if a.get("place").is_some_and(|p| p != w.place()) {
        return Err(changed(tr("窗口已经变了，没有动。重新看一下再说。", "The window has changed, so nothing was done. Look at it again first.")));
    }
    if let Some(why) = fence::command_window(&w).filter(|_| what != "scroll") {
        return Err(blocked(why));
    }
    if what == "scroll" {
        let e = seen.and_then(|s| if let What::Element(e) = s.what { Some(e) } else { None });
        return scroll(job, eye, &w, e, &a.text("text"));
    }
    wins::covered(&w)?;
    let Some(seen) = seen else {
        return if what == "press" { press(job, eye, &w, None, a) } else { Err(bad("要说清楚是哪一个，填 ref。")) };
    };
    let e = match &seen.what {
        What::Element(e) => e,
        What::Words(_) if matches!(what, "click" | "double" | "right") => return words(job, eye, &w, &seen, what),
        What::Words(_) => return Err(bad(tr("这个程序读不出输入框。先点一下那个位置，再用 press 或者请用户来。", "The text box in this app cannot be read. Click the spot first, then use press, or have it filled in by hand."))),
    };
    let (e, f) = eye.now(e)?;
    eye.same(&seen, &f)?;
    if !f.enabled {
        return Err(bad(tf!("「{}」现在是灰的，用不了。", "“{}” is greyed out right now.", seen.name)));
    }
    match what {
        "click" | "double" | "right" => {
            let (e, f) = eye.actual(e, f);
            let name = if f.name.is_empty() { &seen.name } else { &f.name };
            may_click(&w, &f, name, what)?;
            if pastes(name) {
                may_paste(eye)?;
            }
            if what == "click" && eye.last_quiet.as_deref() != id.as_deref() && quietly(job, eye, &w, &e, &f)? {
                eye.last_quiet = id;
                return Ok(300);
            }
            eye.last_quiet = None;
            let p = reach(job, eye, &w, &e)?;
            job.still()?;
            tap(p, what == "right", if what == "double" { 2 } else { 1 })?;
            Ok(300)
        }
        "type" => write(job, eye, &w, &e, &f, a),
        "press" => press(job, eye, &w, Some(&e), a),
        _ => Err(bad(format!("不会「{what}」这一步。"))),
    }
}

/// 点下去就等于运行程序的，不点
fn may_click(w: &Win, f: &Face, name: &str, what: &str) -> Done<()> {
    if fence::elevates(name) {
        fence::deny("不用管理员身份打开程序。要的话请用户自己来。")?;
    }
    let files = w.exe == "explorer.exe";
    if let Some(why) = fence::secret_file(name).filter(|_| files || w.class == "#32770") {
        return Err(blocked(why));
    }
    if !files {
        return Ok(());
    }
    let n = name.to_lowercase();
    let opens = f.kind == UIA_MenuItemControlTypeId.0 && ["打开", "開啟", "运行", "安装", "open", "run", "install"].iter().any(|x| n.starts_with(x)) || f.real() && ["运行", "run"].iter().any(|x| n.starts_with(x));
    if what == "double" || opens {
        fence::deny("在这里打开文件，就可能是在运行程序。要打开文件或文件夹用 open。")?;
    }
    if ["清空回收站", "永久删除", "empty recycle", "permanently"].iter().any(|x| n.contains(x)) {
        fence::deny("只能把东西放进回收站，不能彻底删掉。")?;
    }
    Ok(())
}

/// 不动鼠标，直接告诉那个控件。它不支持，或者说了没有用，就返回 false
fn quietly(job: &Job, eye: &Eye, w: &Win, e: &Element, f: &Face) -> Done<bool> {
    job.still()?;
    let kind = UIA_CONTROLTYPE_ID(f.kind);
    // 收起来的窗口里按钮也能按，但是你看不到它在做什么
    if wins::minimized(w.hwnd) {
        wins::bring(job, w.hwnd)?;
    }
    unsafe {
        // 老程序按下去要等它做完才回来，要是弹出对话框，整个程序就都不再回答了。
        // 自己就是一个小窗口的按钮，发一个「按」就走；其他的真的点
        let own = e.CurrentNativeWindowHandle().unwrap_or_default();
        if !own.is_invalid() && f.class.to_lowercase().contains("button") && matches!(kind, UIA_ButtonControlTypeId | UIA_CheckBoxControlTypeId | UIA_RadioButtonControlTypeId) {
            return Ok(PostMessageW(Some(own), BM_CLICK, WPARAM(0), LPARAM(0)).is_ok());
        }
        if e.CurrentProviderDescription().is_ok_and(|d| d.to_string().contains("MSAA")) {
            return Ok(false);
        }
        if matches!(kind, UIA_CheckBoxControlTypeId | UIA_ButtonControlTypeId)
            && let Some(t) = eye.pattern::<IUIAutomationTogglePattern>(e, UIA_TogglePatternId)
        {
            let was = t.CurrentToggleState();
            return Ok(ask(job, e, |e| e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?.Toggle())? && soon(job, || t.CurrentToggleState() != was)?);
        }
        if matches!(kind, UIA_RadioButtonControlTypeId | UIA_TabItemControlTypeId)
            && let Some(s) = eye.pattern::<IUIAutomationSelectionItemPattern>(e, UIA_SelectionItemPatternId)
        {
            return Ok(ask(job, e, |e| e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select())? && soon(job, || s.CurrentIsSelected().is_ok_and(|x| x.as_bool()))?);
        }
        if matches!(kind, UIA_ComboBoxControlTypeId | UIA_MenuItemControlTypeId | UIA_SplitButtonControlTypeId)
            && let Some(x) = eye.pattern::<IUIAutomationExpandCollapsePattern>(e, UIA_ExpandCollapsePatternId)
            && let Ok(was @ (ExpandCollapseState_Collapsed | ExpandCollapseState_Expanded)) = x.CurrentExpandCollapseState()
        {
            let done = ask(job, e, move |e| {
                let x = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)?;
                if was == ExpandCollapseState_Collapsed { x.Expand() } else { x.Collapse() }
            })?;
            return Ok(done && soon(job, || x.CurrentExpandCollapseState() != Ok(was))?);
        }
        // 列表里的一项：有的程序「按下」等于打开，和点一下不一样，所以真的点
        if (f.real() || !matches!(kind, UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId | UIA_EditControlTypeId | UIA_DocumentControlTypeId)) && eye.pattern::<IUIAutomationInvokePattern>(e, UIA_InvokePatternId).is_some() {
            return ask(job, e, |e| e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke());
        }
    }
    Ok(false)
}

/// 网页和 Electron 程序过一会儿才改过来。等一等再说没有用，不然又真的点一下，勾上的又去掉了
fn soon(job: &Job, ok: impl Fn() -> bool) -> Done<bool> {
    for _ in 0..12 {
        if ok() {
            return Ok(true);
        }
        job.rest(40)?;
    }
    Ok(ok())
}

/// 弹出对话框的按钮，要等对话框关了才会回来，所以在另一条线程上按，等一会儿就当作按到了
fn ask(job: &Job, e: &Element, f: impl FnOnce(&Element) -> windows::core::Result<()> + Send + 'static) -> Done<bool> {
    struct Carry(Element);
    // 界面自动化的对象可以在多线程的套间之间随便拿
    unsafe impl Send for Carry {}
    let e = Carry(e.clone());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let e = e;
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED).ok();
            let r = f(&e.0);
            drop(e);
            _ = tx.send(r);
            CoUninitialize();
        }
    });
    for _ in 0..30 {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Ok(())) => return Ok(true),
            // 不支持的就真的点。东西不在了，点也没有用
            Ok(Err(e)) => return if word(e.clone()).code == "gone" { Err(word(e)) } else { Ok(false) },
            Err(_) => job.go()?,
        }
    }
    Ok(true)
}

/// 找到一个真的点得到它的位置：窗口在前面，那个点上就是它或者它里面的东西
fn reach(job: &Job, eye: &Eye, w: &Win, e: &Element) -> Done<POINT> {
    wins::bring(job, w.hwnd)?;
    // 有的菜单说不出那个点上是哪一项，只说「这里是菜单」。位置是那一项自己报的，菜单又在最上面，就是它
    let mute = |hit: &Element| unsafe {
        let is = |e: &Element, k: UIA_CONTROLTYPE_ID| e.CurrentControlType().is_ok_and(|x| x == k);
        is(e, UIA_MenuItemControlTypeId) && is(hit, UIA_MenuControlTypeId) && eye.uia.RawViewWalker().is_ok_and(|w| w.GetFirstChildElement(hit).is_err())
    };
    unsafe {
        let mut r = e.CurrentBoundingRectangle().map_err(word)?;
        let room = wins::frame(handle(w.hwnd));
        let mid = middle(&r);
        if e.CurrentIsOffscreen().is_ok_and(|x| x.as_bool()) || mid.y < room.top || mid.y > room.bottom {
            if let Some(s) = eye.pattern::<IUIAutomationScrollItemPattern>(e, UIA_ScrollItemPatternId) {
                _ = s.ScrollIntoView();
                job.rest(250)?;
                r = e.CurrentBoundingRectangle().map_err(word)?;
            }
        }
        if r.right <= r.left || r.bottom <= r.top {
            return Err(bad(tr("看不到它在哪里，先滚动到它那里。", "It is out of view. Scroll to it first.")));
        }
        let mid = middle(&r);
        let mut points = vec![mid, POINT { x: r.left + (r.right - r.left) / 4, y: mid.y }, POINT { x: r.left + (r.right - r.left).min(24) / 2, y: mid.y }, POINT { x: mid.x, y: r.top + (r.bottom - r.top).min(16) / 2 }];
        let mut p = POINT::default();
        if e.GetClickablePoint(&mut p).is_ok_and(|x| x.as_bool()) {
            points.insert(1, p);
        }
        for p in points {
            if !wins::owns(w, p) {
                continue;
            }
            // 点到里面的字也算；点到的是它外面的东西，就是被挡住了
            if let Ok(hit) = eye.uia.ElementFromPoint(p)
                && (eye.within(&hit, e) || mute(&hit))
            {
                return Ok(p);
            }
        }
    }
    Err(bad(tr("它被别的东西挡住了，点不到。先把挡着的关掉，或者滚动一下。", "Something is covering it. Close what is in the way, or scroll a little.")))
}

/// 认出来的字：重新认一遍，还在才点
fn words(job: &Job, eye: &Eye, w: &Win, seen: &super::uia::Seen, what: &str) -> Done<u64> {
    let text = seen.name.as_str();
    may_click(w, &Face::default(), text, what)?;
    if pastes(text) {
        may_paste(eye)?;
    }
    wins::bring(job, w.hwnd)?;
    let lines = screen::read(job, eye, w)?;
    // 好几行写着一样的字（一排「领取」），要的是当时看到的那个位置上的
    let room = wins::frame(wins::handle(w.hwnd));
    let was = if let What::Words(r) = &seen.what { middle(r) } else { Default::default() };
    let far = |r: &RECT| (middle(r).x - room.left - was.x).pow(2) + (middle(r).y - room.top - was.y).pow(2);
    let (_, r) = lines.iter().filter(|l| l.0 == text).min_by_key(|l| far(&l.1)).ok_or_else(|| gone(tr("这行字已经不在了，重新看一下窗口。", "This text is gone. Look at the window again.")))?;
    let p = middle(r);
    if !wins::owns(w, p) {
        return Err(bad(tr("它被别的窗口挡住了，点不到。", "Another window is covering it.")));
    }
    job.still()?;
    tap(p, what == "right", if what == "double" { 2 } else { 1 })?;
    Ok(300)
}

// ---------- 打字 ----------

fn value(eye: &Eye, e: &Element) -> Option<String> {
    let v = eye.pattern::<IUIAutomationValuePattern>(e, UIA_ValuePatternId).and_then(|v| unsafe { v.CurrentValue() }.ok()).map(|b| b.to_string());
    // 空的格子，有的网页会把它的名字当成里面的字
    let name = || unsafe { e.CurrentName() }.map(|n| n.to_string()).unwrap_or_default();
    v.filter(|v| !v.is_empty()).or_else(|| written(e, 20_000).map(|t| if t == name() { String::new() } else { t }))
}
/// 只比字母、数字和汉字：有的格子会自己加空格、横线
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// 格子里现在的字，是不是要写的那些。`old` 是写以前的
fn wrote(now: &str, text: &str, old: &str) -> bool {
    let want = plain(text);
    if !want.is_empty() {
        return plain(now).starts_with(&want);
    }
    // 只有标点和表情的，没有字可以比；有的网页还会把表情换成图片
    let (now, text) = (now.trim(), text.trim());
    if text.is_empty() { now.is_empty() } else { now.contains(text) || !now.is_empty() && now != old.trim() }
}

/// 光标在它里面，而且按键真的会到这个窗口
fn holds(eye: &Eye, w: &Win, e: &Element) -> bool {
    wins::in_front(w.hwnd) && eye.focused(w).is_some_and(|(at, f)| !f.secret && (eye.within(&at, e) || eye.within(e, &at)))
}
/// 搜索框一出结果，网页就说光标在第一条结果上，其实字还是进搜索框：刚打的字都在里面，就算没跑
fn keeps(eye: &Eye, w: &Win, e: &Element, sofar: &str) -> bool {
    holds(eye, w, e) || !sofar.trim().is_empty() && wins::in_front(w.hwnd) && eye.focused(w).is_some_and(|(_, f)| f.offered()) && value(eye, e).is_some_and(|v| wrote(&v, sofar, ""))
}
fn focus(job: &Job, eye: &Eye, w: &Win, e: &Element) -> Done<()> {
    wins::bring(job, w.hwnd)?;
    _ = unsafe { e.SetFocus() };
    let mut clicked = false;
    for i in 0..10 {
        // 说在结果上的，可能是另一个框的结果：真的点过这个框才算
        if holds(eye, w, e) || clicked && wins::in_front(w.hwnd) && eye.focused(w).is_some_and(|(_, f)| f.offered()) {
            return Ok(());
        }
        job.rest(40)?;
        // 不听话的就点它一下
        if i == 4 {
            let p = reach(job, eye, w, e)?;
            job.still()?;
            tap(p, false, 1)?;
            clicked = true;
        }
    }
    Err(bad(tr("光标放不进这个格子里。", "The cursor could not be placed in this box.")))
}

fn write(job: &Job, eye: &Eye, w: &Win, e: &Element, f: &Face, a: &Args) -> Done<u64> {
    let text = a.text("text");
    let no = |f: &Face| fence::launcher(w).or_else(|| fence::command_box(&f.class, &f.name)).or(f.secret.then_some("这是密码框，只能用户自己填。"));
    // 替你登记应用时要填的那个地址：只能填进网页的格子里，也不按回车
    let back = !a.yes("enter") && fence::browser(&w.exe) && fence::callback(&text, job.server()) && eye.in_page(job, e);
    if let Some(why) = no(f).or_else(|| fence::typed(&text, job.server()).filter(|_| !back)) {
        return Err(blocked(why));
    }
    // 放行以后，往命令行、「运行」框和启动器里打的字就是命令
    if fence::open() && !back && let Some(why) = fence::typed_command(&text, job.server()) {
        return Err(blocked(why));
    }
    if !f.writes() {
        return Err(bad(tr("这不是能打字的地方。", "This is not a place to type.")));
    }
    // 资源管理器的地址栏里打一个程序的名字，回车就运行了
    if w.exe == "explorer.exe" && !fence::search_box(&f.name) {
        fence::deny("不往这里打字。要打开文件夹用 open。")?;
    }
    if ["文件名", "檔案名稱", "file name"].iter().any(|x| f.name.to_lowercase().contains(x)) {
        fence::file_box(&text)?;
    }
    let old = value(eye, e).unwrap_or_default();
    if old.chars().count() > LONG {
        return Err(bad(tr("里面已经写了很多字，不能整个清空重写。用 press 移动光标，或者请用户来改。", "There is a lot of text in here already, so it was not cleared and rewritten. Move the cursor with press, or have it changed by hand.")));
    }
    let same = |now: Option<String>| now.is_none_or(|n| wrote(&n, &text, &old));
    job.still()?;
    let direct = eye.pattern::<IUIAutomationValuePattern>(e, UIA_ValuePatternId).filter(|v| unsafe { !v.CurrentIsReadOnly().is_ok_and(|r| r.as_bool()) } && !rich(e));
    let set = direct.is_some_and(|v| unsafe { v.SetValue(&BSTR::from(text.as_str())) }.is_ok());
    if set {
        job.rest(60)?;
    }
    let by_hand = !set || value(eye, e).is_none() || !same(value(eye, e));
    if by_hand {
        focus(job, eye, w, e)?;
        job.still()?;
        if !value(eye, e).unwrap_or_default().is_empty() {
            send(&Combo { hold: vec![VK_CONTROL], key: VIRTUAL_KEY(b'A' as u16) }.inputs())?;
            send(&Combo { hold: vec![], key: VK_BACK }.inputs())?;
            job.rest(30)?;
        }
        let all: Vec<char> = text.replace("\r\n", "\n").chars().collect();
        for (i, part) in letters(&text).into_iter().enumerate() {
            job.still()?;
            // 每打几个字看一次：焦点跑了，后面的字就会打进别的地方
            if !keeps(eye, w, e, &all[..all.len().min(i * 12)].iter().collect::<String>()) {
                return Err(changed(tr("打字的时候光标被移走了，只写了一部分。重新看一下。", "The cursor moved away while typing, so only part was written. Look again.")));
            }
            send(&part)?;
            job.rest(12)?;
        }
        job.rest(80)?;
        let now = value(eye, e);
        if !same(now.clone()) {
            return Err(bad(tf!("写完看了一下，里面是「{}」，和要写的不一样。", "After typing, the box reads “{}”, which is not what was meant.", super::uia::tidy(&now.unwrap_or_default(), 100))));
        }
    }
    if a.yes("enter") {
        if !(by_hand && keeps(eye, w, e, &text)) {
            focus(job, eye, w, e)?;
        }
        job.still()?;
        send(&Combo { hold: vec![], key: VK_RETURN }.inputs())?;
        return Ok(400);
    }
    Ok(80)
}
/// 网页里带格式的编辑框：直接改它的值，网页自己不知道，发出去会是空的
fn rich(e: &Element) -> bool {
    let web = unsafe { e.CurrentFrameworkId() }.is_ok_and(|f| matches!(f.to_string().as_str(), "Chrome" | "Gecko"));
    web && unsafe { e.CurrentAriaProperties() }.is_ok_and(|a| a.to_string().contains("multiline=true"))
}

fn press(job: &Job, eye: &mut Eye, w: &Win, on: Option<&Element>, a: &Args) -> Done<u64> {
    let c = Combo::parse(&a.text("text"))?;
    if let Some(e) = on {
        focus(job, eye, w, e)?;
    } else {
        wins::bring(job, w.hwnd)?;
    }
    let (at, f) = eye.focused(w).map_or((None, Face::default()), |(e, f)| (Some(e), f));
    // 看的时候光标在这里，按的时候已经在别处了
    if on.is_none()
        && let Some((place, was)) = eye.aimed.take()
        && place == w.place()
        && !at.as_ref().is_some_and(|e| eye.is(e, &was))
    {
        return Err(changed(tr("光标已经换了地方，没有按。重新看一下。", "The cursor has moved, so nothing was pressed. Look again.")));
    }
    let (ctrl, shift) = (c.hold.contains(&VK_CONTROL), c.hold.contains(&VK_SHIFT));
    let moves = matches!(c.key, VK_TAB | VK_ESCAPE | VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT);
    if ctrl && c.key.0 == b'V' as u16 || shift && c.key == VK_INSERT {
        may_paste(eye)?;
    }
    if f.secret && !moves && !c.is(VK_RETURN) {
        return Err(blocked("光标在密码框里，只能用户自己填。"));
    }
    if let Some(why) = fence::launcher(w).or_else(|| fence::command_box(&f.class, &f.name)).filter(|_| !moves) {
        return Err(blocked(why));
    }
    if w.exe == "explorer.exe" && matches!(c.key, VK_RETURN) && !fence::search_box(&f.name) {
        fence::deny("在这里按回车，就可能是在运行程序。要打开文件或文件夹用 open。")?;
    }
    // 在文件上，这两个一个是彻底删掉，一个是不问就删
    let files = w.exe == "explorer.exe" || w.class == "#32770";
    if files && !f.writes() && (shift && c.key == VK_DELETE || ctrl && c.key.0 == b'D' as u16) {
        fence::deny("只能把东西放进回收站，不能彻底删掉。")?;
    }
    if fence::browser(&w.exe) && (c.key == VK_F12 || ctrl && shift && matches!(c.key.0 as u8, b'I' | b'J' | b'C' | b'K')) {
        fence::deny("不打开浏览器的开发者工具。")?;
    }
    if fence::elevates(&f.name) {
        fence::deny("不用管理员身份打开程序。要的话请用户自己来。")?;
    }
    job.still()?;
    if !wins::in_front(w.hwnd) {
        return Err(changed(tr("前面换成了别的窗口，没有按。", "Another window came to the front, so nothing was pressed.")));
    }
    send(&c.inputs())?;
    Ok(300)
}

// ---------- 滚动 ----------

fn scroller(eye: &Eye, e: &Element) -> Option<IUIAutomationScrollPattern> {
    eye.pattern::<IUIAutomationScrollPattern>(e, UIA_ScrollPatternId).filter(|s| unsafe { s.CurrentVerticallyScrollable() }.is_ok_and(|x| x.as_bool()))
}

fn scroll(job: &Job, eye: &Eye, w: &Win, mut from: Option<Element>, text: &str) -> Done<u64> {
    let root = unsafe { eye.uia.ElementFromHandle(handle(w.hwnd)) }.map_err(word)?;
    let window = wins::frame(handle(w.hwnd));
    // 名字里有这些字的，要最像的那个，也就是名字最短的
    let find = || unsafe {
        let named = eye.uia.CreatePropertyConditionEx(UIA_NamePropertyId, &VARIANT::from(BSTR::from(text)), PropertyConditionFlags(PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0)).ok()?;
        let all = root.FindAllBuildCache(TreeScope_Descendants, &named, &eye.one).ok()?;
        (0..all.Length().ok()?).filter_map(|i| all.GetElement(i).ok()).min_by_key(|e| Face::of(e).name.chars().count())
    };
    let into = |e: &Element| eye.pattern::<IUIAutomationScrollItemPattern>(e, UIA_ScrollItemPatternId).is_some_and(|s| unsafe { s.ScrollIntoView() }.is_ok());
    // 老式的列表不会自己滚过来，露出来了就算到了
    let shown = |e: &Element| {
        let Ok((e, f)) = eye.now(e) else { return false };
        !f.away && overlap(&f.rect, &window) && eye.parent(&e).is_none_or(|(_, p)| overlap(&f.rect, &p.rect))
    };
    let arrive = |e: &Element| into(e) || shown(e);
    let (up, down) = (matches!(text, "up" | "上"), matches!(text, "down" | "下" | ""));
    let goal = if up || down { None } else { find() };
    // 只说了是哪一个，就滚到它那里
    if text.is_empty() && from.as_ref().is_some_and(into) || goal.as_ref().is_some_and(arrive) {
        return Ok(250);
    }
    from = from.or(goal.clone());
    // 从它开始往外找能滚的，顺便记下它在哪一块里；没说是哪个，就找窗口里最大的那块
    let (mut at, mut s, mut spot) = (from.clone(), None, None);
    while let Some(e) = at {
        s = scroller(eye, &e);
        spot = spot.or_else(|| eye.now(&e).ok().filter(|(_, f)| f.holds() && overlap(&f.rect, &window)).map(|(_, f)| f.rect));
        at = if s.is_none() { eye.parent(&e).map(|x| x.0) } else { None };
    }
    if from.is_none() {
        s = unsafe {
            let can = eye.uia.CreatePropertyCondition(UIA_ScrollVerticallyScrollablePropertyId, &VARIANT::from(true)).map_err(word)?;
            let all = root.FindAllBuildCache(TreeScope_Subtree, &can, &eye.one).map_err(word)?;
            let area = |r: RECT| (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
            (0..all.Length().unwrap_or(0)).filter_map(|i| all.GetElement(i).ok()).max_by_key(|e| e.CachedBoundingRectangle().map_or(0, area)).and_then(|e| scroller(eye, &e))
        };
    }
    // 翻一页。到头了是 false
    let page = |up: bool| -> Done<bool> {
        let Some(s) = &s else {
            // 没有滚动条可以问的，把鼠标放上去滚
            wins::bring(job, w.hwnd)?;
            let p = middle(&spot.unwrap_or(window));
            if !wins::owns(w, p) {
                return Err(bad("它被别的窗口挡住了，滚不了。"));
            }
            job.still()?;
            tap(p, false, 0)?;
            send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, if up { 360 } else { -360 })])?;
            return Ok(true);
        };
        let was = unsafe { s.CurrentVerticalScrollPercent() }.unwrap_or(0.0);
        unsafe { s.Scroll(ScrollAmount_NoAmount, if up { ScrollAmount_LargeDecrement } else { ScrollAmount_LargeIncrement }) }.map_err(word)?;
        // 忙的时候慢一点才动
        for _ in 0..12 {
            job.rest(40)?;
            if unsafe { s.CurrentVerticalScrollPercent() }.unwrap_or(0.0) != was {
                return Ok(true);
            }
        }
        Ok(false)
    };
    if up || down {
        return if page(up)? { Ok(200) } else { Err(bad(if up { "已经在最上面了。" } else { "已经到底了。" })) };
    }
    // 很长的列表，没滚到的那些还不存在，一页一页找。先往下，再往上
    for (up, most) in [(false, 20), (true, 40)] {
        for _ in 0..most {
            job.still()?;
            if !page(up)? {
                break;
            }
            job.rest(60)?;
            // 已经找到的那个只看它露出来没有；还不存在的，每一页都重新找
            if goal.as_ref().map_or_else(|| find().is_some_and(|e| arrive(&e)), shown) {
                return Ok(250);
            }
        }
    }
    Err(gone(format!("上上下下都滚过了，没有找到「{text}」。")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written() {
        assert!(wrote("+66 81 234 5678", "+66812345678", "") && wrote("你好。", "你好", "") && !wrote("旧的", "你好", "旧的"));
        assert!(wrote("", "", "旧的") && !wrote("旧的", "", "旧的"));
        // 只有表情和标点的
        assert!(wrote("👍", "👍", "") && wrote("thumbs up", "👍", "") && !wrote("", "👍", "") && !wrote("旧的", "？", "旧的"));
    }

    #[test]
    fn keys() {
        let p = |s: &str| Combo::parse(s).unwrap();
        assert_eq!(p("Enter"), Combo { hold: vec![], key: VK_RETURN });
        assert_eq!(p("Ctrl+S"), Combo { hold: vec![VK_CONTROL], key: VIRTUAL_KEY(b'S' as u16) });
        assert_eq!(p("ctrl + shift + t"), Combo { hold: vec![VK_CONTROL, VK_SHIFT], key: VIRTUAL_KEY(b'T' as u16) });
        assert_eq!((p("F5").key, p("F12").key), (VK_F5, VK_F12));
        assert_eq!((p("PageDown").key, p("空格").key, p(" ").key), (VK_NEXT, VK_SPACE, VK_SPACE));
        assert!(p("Ctrl++").hold.contains(&VK_CONTROL));
        for s in ["Win+R", "Meta", "Alt+Tab", "Ctrl+Esc", "Ctrl+Shift+Esc", "Ctrl+Alt+Delete", "alt+space"] {
            assert_eq!(Combo::parse(s).unwrap_err().code, "blocked", "{s}");
        }
        for s in ["", "你好", "Hyper+A", "F99", "Ctrl+你"] {
            assert_eq!(Combo::parse(s).unwrap_err().code, "bad", "{s}");
        }
    }

    /// 每个按下去的都有松开，不会把 Ctrl 留在那里
    #[test]
    fn nothing_stays_down() {
        for all in [Combo::parse("Ctrl+Shift+Home").unwrap().inputs(), letters("a你😀\nb\tc\u{7}").concat()] {
            let mut down: Vec<(u16, u16)> = Vec::new();
            for i in &all {
                let k = unsafe { i.Anonymous.ki };
                assert_eq!(k.dwExtraInfo, watch::OURS);
                let me = (k.wVk.0, k.wScan);
                if k.dwFlags.contains(KEYEVENTF_KEYUP) {
                    let at = down.iter().position(|d| *d == me).expect("松开了没按过的");
                    down.remove(at);
                } else {
                    down.push(me);
                }
            }
            assert!(down.is_empty(), "{down:?}");
        }
        assert_eq!(letters(&"字".repeat(100)).len(), 9, "分成一小段一小段，中间能停");
    }

    #[test]
    fn values_that_count_as_the_same() {
        assert_eq!(plain("138-0013 8000"), "13800138000");
        assert!(plain("Example.com/a").starts_with(&plain("example.com")));
    }
}
