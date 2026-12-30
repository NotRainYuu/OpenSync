//! 你有没有在碰键盘鼠标。钩子只在它操作的时候装着，自己发出去的按键不算。
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_LWIN, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::super::lang::tr;
use super::{Done, bad, wins};

/// 自己发出去的输入都带着它
pub const OURS: usize = 0x5043_4147;
/// 停手以后等这么久才接着做
const QUIET: Duration = Duration::from_secs(2);
/// 桌子震一下鼠标动几个点不算
const JITTER: i32 = 4;

/// 最后一次自己发输入，是系统的第几毫秒
static SENT: AtomicU32 = AtomicU32::new(0);
pub fn sent() {
    SENT.store(unsafe { GetTickCount() }, Relaxed);
}

/// 从程序打开算起的毫秒数，加上一天，减去几秒也不会变成负的
fn now() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64 + 86_400_000
}

/// 你的手
pub struct Hands {
    /// 最后一次碰是什么时候
    touched: AtomicU64,
    /// 真的去看键盘鼠标。测试里不看
    live: bool,
}
impl Hands {
    pub fn new(live: bool) -> Self {
        Hands { touched: AtomicU64::new(0), live }
    }
    pub fn touch(&self) {
        self.touched.store(now(), Relaxed);
    }
    /// 正按着什么键
    pub fn holding(&self) -> bool {
        const HOLD: [VIRTUAL_KEY; 7] = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_LBUTTON, VK_RBUTTON];
        self.live && HOLD.iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
    }
    /// 正按着什么也算在用：这时候打字会变成快捷键
    pub fn busy(&self) -> bool {
        // 管理员身份的窗口在前面时，钩子看不到你在按什么，只能问系统
        let blind = || wins::info(wins::handle(wins::front_now())).is_some_and(|w| w.above) && self.idle() < QUIET.as_millis() as u64;
        if self.live && (self.holding() || blind()) {
            self.touch();
        }
        now() - self.touched.load(Relaxed).min(now()) < QUIET.as_millis() as u64
    }
    /// 多少毫秒没人碰了。系统记的时间里，自己发的也算在内，所以两边对着看
    pub fn idle(&self) -> u64 {
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        _ = unsafe { GetLastInputInfo(&mut i) };
        let since = unsafe { GetTickCount() }.wrapping_sub(i.dwTime) as u64;
        let mine = i.dwTime.wrapping_sub(SENT.load(Relaxed)) as i32;
        if SENT.load(Relaxed) != 0 && mine <= 50 { now() - self.touched.load(Relaxed).min(now()) } else { since }
    }
}

/// 装着钩子的那条线程。丢掉就拆
pub struct Watch(u32);
impl Drop for Watch {
    fn drop(&mut self) {
        _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

struct Eyes {
    hands: Arc<Hands>,
    esc: Box<dyn Fn()>,
    at: POINT,
    pressed: bool,
}
thread_local! {
    static EYES: RefCell<Option<Eyes>> = const { RefCell::new(None) };
}

impl Eyes {
    /// 返回要不要吃掉这个键：停它的那一下 Esc 不该再去关掉别的窗口
    fn key(&mut self, vk: u32, up: bool, injected: bool, ours: bool) -> bool {
        // 远程控制软件送来的按键也算「注入」，用它按 Esc 一样要能停
        if ours || injected && vk != VK_ESCAPE.0 as u32 {
            return false;
        }
        self.hands.touch();
        if vk != VK_ESCAPE.0 as u32 {
            return false;
        }
        if !up && !std::mem::replace(&mut self.pressed, true) {
            (self.esc)();
        }
        self.pressed &= !up;
        true
    }
    fn mouse(&mut self, moved: bool, at: POINT, injected: bool) {
        let far = (at.x - self.at.x).abs().max((at.y - self.at.y).abs()) >= JITTER;
        if injected {
            self.at = at;
        } else if !moved || far {
            self.at = at;
            self.hands.touch();
        }
    }
}

unsafe extern "system" fn on_key(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n == HC_ACTION as i32 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        let (up, injected) = (matches!(w.0 as u32, WM_KEYUP | WM_SYSKEYUP), k.flags.contains(LLKHF_INJECTED));
        if EYES.with_borrow_mut(|e| e.as_mut().is_some_and(|e| e.key(k.vkCode, up, injected, k.dwExtraInfo == OURS))) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, n, w, l) }
}
unsafe extern "system" fn on_mouse(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n == HC_ACTION as i32 {
        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        EYES.with_borrow_mut(|e| _ = e.as_mut().map(|e| e.mouse(w.0 as u32 == WM_MOUSEMOVE, m.pt, m.flags & LLMHF_INJECTED != 0)));
    }
    unsafe { CallNextHookEx(None, n, w, l) }
}

impl Watch {
    /// 从现在开始看着。`esc` 要马上返回：钩子慢了，整台电脑的鼠标都会卡
    pub fn start(hands: Arc<Hands>, esc: impl Fn() + Send + 'static) -> Done<Watch> {
        // 刚说完「帮我做」，手可能还没离开键盘
        hands.touched.store(now().saturating_sub(hands.idle()), Relaxed);
        let (tx, rx) = channel();
        std::thread::spawn(move || unsafe {
            let mut at = POINT::default();
            _ = GetCursorPos(&mut at);
            EYES.set(Some(Eyes { hands, esc: Box::new(esc), at, pressed: false }));
            _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let me = GetModuleHandleW(None).ok().map(Into::into);
            let hooks = [SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), me, 0), SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), me, 0)];
            let ok = hooks.iter().all(|h| h.is_ok());
            _ = tx.send(ok.then(|| GetCurrentThreadId()));
            let mut m = MSG::default();
            while ok && GetMessageW(&mut m, None, 0, 0).0 > 0 {}
            // 还按着 Esc 就等松开再拆，不然后面的重复会落到别的窗口上
            for _ in 0..50 {
                if GetAsyncKeyState(VK_ESCAPE.0 as i32) >= 0 {
                    break;
                }
                _ = PeekMessageW(&mut m, None, 0, 0, PM_REMOVE);
                std::thread::sleep(Duration::from_millis(20));
            }
            for h in hooks.into_iter().flatten() {
                _ = UnhookWindowsHookEx(h);
            }
        });
        rx.recv().ok().flatten().map(Watch).ok_or_else(|| bad(tr("看不到你有没有在用电脑，先不动手。", "It cannot tell whether you are using the PC, so it is holding off.")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn only_your_hands_count() {
        let hands = Arc::new(Hands::new(false));
        let stops = Arc::new(AtomicUsize::new(0));
        let n = stops.clone();
        let mut e = Eyes { hands: hands.clone(), esc: Box::new(move || _ = n.fetch_add(1, Relaxed)), at: POINT { x: 100, y: 100 }, pressed: false };
        let touched = |what: &str, yes: bool| assert_eq!(hands.touched.swap(0, Relaxed) != 0, yes, "{what}");
        let (a, esc) = (b'A' as u32, VK_ESCAPE.0 as u32);
        assert!(!e.key(a, false, true, true) && !e.key(esc, false, true, true));
        touched("自己打的字、自己按的 Esc", false);
        assert!(!e.key(a, false, true, false));
        touched("别的程序送来的键", false);
        assert!(!e.key(a, false, false, false));
        touched("你按的键", true);
        assert_eq!(stops.load(Relaxed), 0);
        for up in [false, false, false, true] {
            assert!(e.key(esc, up, false, false), "停它的 Esc 不传给别的窗口");
        }
        assert_eq!(stops.load(Relaxed), 1, "按住不放也只停一次");
        assert!(e.key(esc, false, true, false));
        assert_eq!(stops.load(Relaxed), 2, "远程控制软件按的也算");
        touched("Esc", true);
        e.mouse(true, POINT { x: 102, y: 101 }, false);
        touched("鼠标抖了一下", false);
        e.mouse(true, POINT { x: 500, y: 500 }, true);
        touched("自己挪的鼠标", false);
        e.mouse(true, POINT { x: 501, y: 500 }, false);
        touched("挪完以后又抖了一下", false);
        e.mouse(true, POINT { x: 520, y: 500 }, false);
        touched("你动了鼠标", true);
        e.mouse(false, POINT { x: 520, y: 500 }, false);
        touched("你点了一下", true);
    }

    #[test]
    fn two_quiet_seconds() {
        let h = Hands::new(false);
        assert!(!h.busy());
        h.touch();
        assert!(h.busy());
        h.touched.fetch_sub(2100, Relaxed);
        assert!(!h.busy());
    }
}
