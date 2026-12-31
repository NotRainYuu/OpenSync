//! 只开一个：再点一次图标时，把已经在时钟旁边的那个叫出来。
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use synex_ui::prelude::Ui;

/// 第一个打开的那个拿着它
pub struct First {
    #[cfg(windows)]
    event: isize,
    called: Arc<AtomicBool>,
    /// 安装程序请这个退出，好换新版
    quit: Arc<AtomicBool>,
    waiting: bool,
}

/// 已经开着一个时返回空，并且把那一个叫到前面
#[cfg(windows)]
pub fn only_one() -> Option<First> {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // 便携版和装好的各是各的，数据也不在一起
    let own = crate::core::update::portable_home().map(|h| format!(".{}", crate::core::update::names::mark(&h))).unwrap_or_default();
    let name: Vec<u16> = format!("Local\\OpenSync.Show{own}\0").encode_utf16().collect();
    unsafe {
        let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            AllowSetForegroundWindow(ASFW_ANY);
            SetEvent(event);
            return None;
        }
        Some(First { event: event as isize, called: Arc::default(), quit: Arc::default(), waiting: false })
    }
}
#[cfg(not(windows))]
pub fn only_one() -> Option<First> {
    Some(First { called: Arc::default(), quit: Arc::default(), waiting: false })
}

impl First {
    /// 又点了一次图标
    pub fn called(&mut self, ui: &mut Ui) -> bool {
        #[cfg(windows)]
        if !self.waiting && self.event != 0 {
            use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
            self.waiting = true;
            let listen = |event: isize, flag: Arc<AtomicBool>| {
                let w = ui.waker();
                std::thread::spawn(move || {
                    while unsafe { WaitForSingleObject(event as _, INFINITE) } == 0 {
                        flag.store(true, Relaxed);
                        w.wake();
                    }
                });
            };
            listen(self.event, self.called.clone());
            if let Some(dir) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf())) {
                let name: Vec<u16> = (crate::core::update::names::quit_event(&dir) + "\0").encode_utf16().collect();
                let e = unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
                if !e.is_null() {
                    listen(e as isize, self.quit.clone());
                }
            }
        }
        self.called.swap(false, Relaxed)
    }
    /// 安装程序、卸载程序请它退出
    pub fn asked_to_quit(&self) -> bool {
        self.quit.load(Relaxed)
    }
}
