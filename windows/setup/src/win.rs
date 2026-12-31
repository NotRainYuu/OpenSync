//! 和 Windows 打交道：对话框、正在运行的程序、快捷方式、「已安装的应用」里的那一条。
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, S_FALSE, S_OK, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW};
use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SLGP_RAWPATH, ShellLink};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{HICON, IDCANCEL, IDOK, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, SendMessageW, WM_USER};
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, PWSTR};

/// 界面用中文还是英文：先看 OpenSync 里选过的，没选过就跟着 Windows
pub fn chinese(home: &Path) -> bool {
    match std::fs::read_to_string(home.join("language.txt")).unwrap_or_default().trim() {
        "zh" => true,
        "en" => false,
        _ => (unsafe { GetUserDefaultUILanguage() }) & 0x3ff == 4,
    }
}

// ---------- 对话框 ----------

/// 带上我们的标志。标志在程序自己的资源里，编号是 1
fn logo(c: &mut TASKDIALOGCONFIG) {
    unsafe {
        let Ok(me) = GetModuleHandleW(None) else { return };
        if let Ok(i) = LoadImageW(Some(me.into()), PCWSTR(1 as _), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED) {
            c.dwFlags = c.dwFlags | TDF_USE_HICON_MAIN;
            c.Anonymous1.hMainIcon = HICON(i.0);
        }
    }
}

pub struct Ask<'a> {
    pub title: &'a str,
    pub text: &'a str,
    /// 确定的那个按钮写什么；不要第二个按钮时 `cancel` 是空的
    pub ok: &'a str,
    pub cancel: &'a str,
    /// 下面可以勾的一项，和它一开始勾没勾
    pub check: Option<(&'a str, bool)>,
    pub warning: bool,
}
/// 返回点了确定没有，和勾没勾
pub fn ask(a: &Ask) -> (bool, bool) {
    let [window, title, text, ok, cancel, check] = ["OpenSync", a.title, a.text, a.ok, a.cancel, a.check.map_or("", |c| c.0)].map(HSTRING::from);
    let all = [TASKDIALOG_BUTTON { nButtonID: IDOK.0, pszButtonText: PCWSTR(ok.as_ptr()) }, TASKDIALOG_BUTTON { nButtonID: IDCANCEL.0, pszButtonText: PCWSTR(cancel.as_ptr()) }];
    let mut c = TASKDIALOGCONFIG { cbSize: size_of::<TASKDIALOGCONFIG>() as u32, pszWindowTitle: PCWSTR(window.as_ptr()), pszMainInstruction: PCWSTR(title.as_ptr()), pszContent: PCWSTR(text.as_ptr()), cButtons: if a.cancel.is_empty() { 1 } else { 2 }, pButtons: all.as_ptr(), nDefaultButton: IDOK.0, ..Default::default() };
    c.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT;
    if let Some((_, on)) = a.check {
        c.pszVerificationText = PCWSTR(check.as_ptr());
        if on {
            c.dwFlags = c.dwFlags | TDF_VERIFICATION_FLAG_CHECKED;
        }
    }
    if a.warning {
        c.Anonymous1.pszMainIcon = TD_WARNING_ICON;
    } else {
        logo(&mut c);
    }
    let (mut hit, mut on) = (0, windows::core::BOOL(0));
    let done = unsafe { TaskDialogIndirect(&c, Some(&mut hit), None, Some(&mut on)) };
    (done.is_ok() && hit == IDOK.0, on.as_bool())
}

/// 后台的活做到哪了
#[derive(Default)]
pub struct Work {
    /// 0 到 1000
    pub at: AtomicU32,
    pub over: AtomicBool,
    pub stop: AtomicBool,
    /// 过了这一步就停不下来了
    pub firm: AtomicBool,
}
const SET_POS: u32 = WM_USER + 106;
const CLICK: u32 = WM_USER + 102;
const ENABLE: u32 = WM_USER + 111;

/// 边做边显示进度条，做完自己关掉
pub fn progress<T: Send>(title: &str, cancel: &str, f: impl FnOnce(&Work) -> T + Send) -> T {
    unsafe extern "system" fn tick(w: HWND, what: TASKDIALOG_NOTIFICATIONS, _: WPARAM, _: LPARAM, data: isize) -> HRESULT {
        let work = unsafe { &*(data as *const Work) };
        let send = |m: u32, a: usize, b: isize| unsafe { _ = SendMessageW(w, m, Some(WPARAM(a)), Some(LPARAM(b))) };
        match what {
            TDN_TIMER => {
                send(SET_POS, work.at.load(Relaxed) as usize / 10, 0);
                if work.firm.load(Relaxed) && !work.over.load(Relaxed) {
                    send(ENABLE, IDCANCEL.0 as usize, 0);
                }
                if work.over.load(Relaxed) {
                    send(ENABLE, IDCANCEL.0 as usize, 1);
                    send(CLICK, IDCANCEL.0 as usize, 0);
                }
            }
            // 点了取消：先等后台停下来，再关
            TDN_BUTTON_CLICKED if !work.over.load(Relaxed) => {
                work.stop.store(true, Relaxed);
                return S_FALSE;
            }
            _ => {}
        }
        S_OK
    }
    let work = Work::default();
    std::thread::scope(|s| {
        let job = s.spawn(|| {
            let r = f(&work);
            work.over.store(true, Relaxed);
            r
        });
        let [window, title, cancel] = ["OpenSync", title, cancel].map(HSTRING::from);
        let one = [TASKDIALOG_BUTTON { nButtonID: IDCANCEL.0, pszButtonText: PCWSTR(cancel.as_ptr()) }];
        let mut c = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            dwFlags: TDF_SHOW_PROGRESS_BAR | TDF_CALLBACK_TIMER | TDF_ALLOW_DIALOG_CANCELLATION,
            pszWindowTitle: PCWSTR(window.as_ptr()),
            pszMainInstruction: PCWSTR(title.as_ptr()),
            cButtons: 1,
            pButtons: one.as_ptr(),
            pfCallback: Some(tick),
            lpCallbackData: &work as *const Work as isize,
            ..Default::default()
        };
        logo(&mut c);
        // 对话框出不来也照样做完
        _ = unsafe { TaskDialogIndirect(&c, None, None, None) };
        job.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

// ---------- 正在运行的 ----------

/// 从这个文件夹里跑起来的程序
fn running(dir: &Path) -> Vec<u32> {
    let root = dir.to_string_lossy().to_lowercase() + "\\";
    let mut out = Vec::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                let (mut name, mut n) = ([0u16; 1024], 1024);
                if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n).is_ok() && String::from_utf16_lossy(&name[..n as usize]).to_lowercase().starts_with(&root) && e.th32ProcessID != std::process::id() {
                    out.push(e.th32ProcessID);
                }
                _ = CloseHandle(p);
            }
            more = Process32NextW(all, &mut e).is_ok();
        }
        _ = CloseHandle(all);
    }
    out
}
/// 请它自己退出，等到这个文件夹里没有程序在跑。不强行结束：它可能正在存东西
pub fn close_app(dir: &Path, secs: u64) -> bool {
    let start = Instant::now();
    while !running(dir).is_empty() {
        unsafe {
            if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(crate::names::quit_event(dir))) {
                _ = SetEvent(e);
                _ = CloseHandle(e);
            }
        }
        if start.elapsed() > Duration::from_secs(secs) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    true
}
pub fn wait_for(pid: u32, secs: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            _ = WaitForSingleObject(p, secs * 1000) == WAIT_OBJECT_0;
            _ = CloseHandle(p);
        }
    }
}

// ---------- 快捷方式、已安装的应用 ----------

pub fn desktop() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
pub fn shortcut(at: &Path, to: &Path) -> windows::core::Result<()> {
    unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(to))?;
        l.SetWorkingDirectory(&HSTRING::from(to.parent().unwrap_or(to)))?;
        l.SetDescription(&HSTRING::from("OpenSync"))?;
        _ = at.parent().map(std::fs::create_dir_all);
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}
/// 这个快捷方式指的是不是它
pub fn leads_to(at: &Path, to: &Path) -> bool {
    let read = || unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistFile>()?.Load(&HSTRING::from(at), STGM_READ)?;
        let mut name = [0u16; 1024];
        l.GetPath(&mut name, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        let n = name.iter().position(|c| *c == 0).unwrap_or(0);
        windows::core::Result::Ok(String::from_utf16_lossy(&name[..n]))
    };
    read().is_ok_and(|p| p.eq_ignore_ascii_case(&to.to_string_lossy()))
}

const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenSync";
/// 写进「设置 → 应用」，从那里能卸载
pub fn register(dir: &Path, version: &str, kb: u32) {
    let exe = |name: &str, more: &str| format!("\"{}\"{more}", dir.join(name).display());
    let words = [
        ("DisplayName", "OpenSync".to_string()),
        ("DisplayVersion", version.into()),
        ("Publisher", "NotRainYuu".into()),
        ("DisplayIcon", dir.join("OpenSync.exe").display().to_string()),
        ("InstallLocation", dir.display().to_string()),
        ("UninstallString", exe("Uninstall.exe", "")),
        ("QuietUninstallString", exe("Uninstall.exe", " /S")),
        ("URLInfoAbout", "https://github.com/NotRainYuu/OpenSync".into()),
    ];
    unsafe {
        let mut k = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(LIST), None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut k, None).is_err() {
            return;
        }
        for (name, v) in &words {
            let v: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            _ = RegSetValueExW(k, &HSTRING::from(*name), None, REG_SZ, Some(&v));
        }
        for (name, v) in [("EstimatedSize", kb), ("NoModify", 1), ("NoRepair", 1)] {
            _ = RegSetValueExW(k, &HSTRING::from(name), None, REG_DWORD, Some(&v.to_le_bytes()));
        }
        _ = RegCloseKey(k);
    }
}
pub fn unregister() {
    unsafe {
        _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(LIST));
    }
}
