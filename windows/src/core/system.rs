//! 和 Windows 打交道的小事：找到并启动本机服务器、语音输入、保存连接信息、本地时间。
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::client::{Client, Server};
use super::lang::{en, tr};

/// 这个程序存东西的地方。便携版的在它自己旁边，别的都在用户自己的文件夹里
pub fn home() -> Option<PathBuf> {
    super::update::portable_home().or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("PersonalAgent")))
}
pub(crate) fn config(name: &str) -> Option<PathBuf> {
    Some(home()?.join(name))
}
/// 这个程序存东西的文件夹：连着哪台服务器、钥匙、这台电脑上的几个开关
pub fn folder() -> Option<PathBuf> {
    config("")
}
fn config_file() -> Option<PathBuf> {
    config("server.json")
}

pub fn load_server() -> Option<Server> {
    serde_json::from_slice(&std::fs::read(config_file()?).ok()?).ok().filter(|s| !is_here(s))
}

/// 这个地址就是这台电脑自己的服务器。手动填了它也不能当成别处的存下来，不然下次没人启动它
pub fn is_here(s: &Server) -> bool {
    local_server().is_some_and(|x| own_port(&x.url).is_some_and(|p| own_port(&s.url) == Some(p)))
}

/// 指着这台电脑自己的地址，端口是多少
fn own_port(url: &str) -> Option<u16> {
    let rest = url.strip_prefix("http://")?;
    let at = rest.split('/').next()?;
    let (host, port) = at.rsplit_once(':').filter(|x| !x.1.ends_with(']')).unwrap_or((at, "80"));
    ["127.0.0.1", "localhost", "[::1]"].contains(&host).then(|| port.parse().ok())?
}

/// 上次告诉这台服务器的时区。重开窗口后不用再说一遍，免得改掉手机在外地刚报的
pub fn load_zone(url: &str) -> Option<String> {
    let (u, z): (String, String) = serde_json::from_slice(&std::fs::read(config("zone.json")?).ok()?).ok()?;
    (u == url).then_some(z)
}

pub fn save_zone(url: &str, zone: &str) {
    let Some(f) = config("zone.json") else { return };
    _ = f.parent().map(std::fs::create_dir_all);
    _ = std::fs::write(&f, serde_json::to_vec(&(url, zone)).unwrap_or_default());
}

/// 「让它操控这台电脑」。只对点头时连着的那台服务器算数
pub fn load_pc(url: &str) -> bool {
    let read = || serde_json::from_slice::<(String, bool)>(&std::fs::read(config("pc.json")?).ok()?).ok();
    read().is_some_and(|(u, on)| on && u == url)
}

pub fn save_pc(url: &str, on: bool) {
    let Some(f) = config("pc.json") else { return };
    _ = f.parent().map(std::fs::create_dir_all);
    _ = std::fs::write(&f, serde_json::to_vec(&(url, on)).unwrap_or_default());
}

/// 你同意过在这台电脑的后台开浏览器。只对选的时候连着的那台服务器算数
pub fn load_here(url: &str) -> bool {
    let read = || serde_json::from_slice::<(String, bool)>(&std::fs::read(config("here.json")?).ok()?).ok();
    read().is_some_and(|(u, on)| on && u == url)
}

pub fn save_here(url: &str, on: bool) {
    let Some(f) = config("here.json") else { return };
    _ = f.parent().map(std::fs::create_dir_all);
    _ = std::fs::write(&f, serde_json::to_vec(&(url, on)).unwrap_or_default());
}

/// 你在这台电脑上确认过 No rejection。只对确认时连着的那台服务器算数
pub fn load_loose(url: &str) -> bool {
    let read = || serde_json::from_slice::<(String, bool)>(&std::fs::read(config("loose.json")?).ok()?).ok();
    read().is_some_and(|(u, on)| on && u == url)
}

pub fn save_loose(url: &str, on: bool) {
    let Some(f) = config("loose.json") else { return };
    if on {
        _ = f.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(&f, serde_json::to_vec(&(url, on)).unwrap_or_default());
    } else {
        _ = std::fs::remove_file(&f);
    }
}

pub fn save_server(s: Option<&Server>) {
    let Some(f) = config_file() else { return };
    match s {
        Some(s) => {
            _ = f.parent().map(std::fs::create_dir_all);
            _ = std::fs::write(&f, serde_json::to_vec(s).unwrap_or_default());
        }
        None => _ = std::fs::remove_file(&f),
    }
}

/// 从程序所在的文件夹往上找 `server/src/main.ts`
pub fn server_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("AGENT_SERVER_DIR") {
        return Some(PathBuf::from(d));
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().map(|a| a.join("server")).find(|d| d.join("src/main.ts").is_file())
}

/// 服务器的数据放哪里：指定过的，或者旁边已经有的（从源码跑的），不然就在用户自己的文件夹里，换新版时不会丢
fn data_dir() -> Option<PathBuf> {
    let beside = || server_dir().map(|d| d.join("data")).filter(|d| d.is_dir());
    std::env::var_os("AGENT_DATA").map(PathBuf::from).or_else(beside).or_else(|| config("data"))
}

/// 下载版自带一份 Node，放在 server 旁边的 runtime 里；没有就用装在电脑上的
fn node(server: &std::path::Path) -> PathBuf {
    Some(server.with_file_name("runtime").join("node.exe")).filter(|n| n.is_file()).unwrap_or_else(|| "node".into())
}

/// 本机服务器启动后会写下自己的地址和令牌，只有这台电脑上的这个用户读得到
fn local_server() -> Option<Server> {
    let data = data_dir()?;
    serde_json::from_slice(&std::fs::read(data.join("local.json")).ok()?).ok()
}

fn alive(s: &Server) -> bool {
    Client::new(s.clone()).call("GET", "/v1/prefs", None).is_ok()
}

/// 由这个窗口启动的服务器，窗口退出时一起停掉
pub struct Owned(Child);

impl Drop for Owned {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

/// 平常的端口空着就不用换；被占了就找下一个空的
fn free_port() -> Option<u16> {
    // 只在本机听的那种，绑 0.0.0.0 试不出来
    let free = |p: u16| ["0.0.0.0", "127.0.0.1"].iter().all(|a| std::net::TcpListener::bind((*a, p)).is_ok());
    if free(8787) { None } else { (8788..8808).find(|p| free(*p)) }
}

/// 找到正在运行的本机服务器；没有就启动一个
pub fn find_or_start() -> Result<(Server, Option<Owned>), String> {
    if let Some(s) = local_server().filter(alive) {
        return Ok((s, None));
    }
    let dir = server_dir().ok_or_else(|| tr("没找到服务器程序。可以改为连接别处的服务器。", "The server that comes with OpenSync is missing. You can connect to one somewhere else instead.").to_string())?;
    let mut cmd = Command::new(node(&dir));
    if let Some(d) = data_dir() {
        _ = std::fs::create_dir_all(&d);
        cmd.env("AGENT_DATA", d);
    }
    // 另一个 OpenSync（装的和便携的）占着平常的端口：换一个。自己在 .env 里定过的不动
    let fixed = std::env::var_os("PORT").is_some() || std::fs::read_to_string(dir.join(".env")).is_ok_and(|e| e.lines().any(|l| l.trim_start().starts_with("PORT")));
    if let Some(p) = (!fixed).then(free_port).flatten() {
        cmd.env("PORT", p.to_string());
    }
    cmd.arg("src/main.ts").env("AGENT_LANG", super::lang::code()).current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // 不弹出控制台窗口
    }
    let child = cmd.spawn().map_err(|_| tr("没找到 Node.js。先安装 Node 24，再打开这个程序。", "Node.js is missing. Install Node 24, then open OpenSync again.").to_string())?;
    let mut owned = Owned(child);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(150));
        if let Ok(Some(_)) = owned.0.try_wait() {
            return Err(tr("服务器启动后马上退出了。在 server 文件夹里运行 npm start 能看到原因。", "The server stopped right after it started. Run npm start in the server folder to see why.").into());
        }
        if let Some(s) = local_server().filter(alive) {
            return Ok((s, Some(owned)));
        }
    }
    Err(tr("服务器 20 秒还没启动好，再试一次。", "The server was not ready after 20 seconds. Try again.").into())
}

/// 用默认的程序打开文件。不认识的类型（尤其是程序和脚本）不直接运行，只在文件夹里指给你看
pub fn open_file(p: &std::path::Path) {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let safe = ["pdf", "txt", "md", "csv", "tsv", "log", "json", "docx", "xlsx", "pptx", "doc", "xls", "ppt", "odt", "ods", "odp", "rtf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "mp3", "m4a", "wav", "mp4", "mov", "epub"];
    explorer(p, !safe.contains(&ext.as_str()));
}
/// 打开它做好的文件。只认它会做的这几种，别的都只在文件夹里指给你看
pub fn open_made(p: &std::path::Path) {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    explorer(p, !["pdf", "docx", "xlsx", "csv", "txt", "md", "html", "wav", "mp3"].contains(&ext.as_str()));
}
/// 在文件夹里指给你看
pub fn show_file(p: &std::path::Path) {
    explorer(p, true);
}
fn explorer(p: &std::path::Path, select: bool) {
    let mut c = Command::new("explorer.exe");
    // 引号自己加：路径里有逗号时，不加引号它只认得前半截
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut c, format!("{}\"{}\"", if select { "/select," } else { "" }, p.display()));
    _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// 系统的「下载」文件夹
pub fn downloads() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

/// 存进这个文件夹。不盖掉原来的：重名就在后面加数字；一模一样的已经在，就用那个
pub fn keep_file(folder: &std::path::Path, name: &str, data: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind, Write};
    std::fs::create_dir_all(folder)?;
    let (stem, ext) = name.rsplit_once('.').filter(|x| !x.0.is_empty()).map_or((name, String::new()), |(a, b)| (a, format!(".{b}")));
    for i in 1..1000 {
        let p = folder.join(if i == 1 { name.to_string() } else { format!("{stem} ({i}){ext}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => {
                return f.write_all(data).map(|_| p.clone()).inspect_err(|_| {
                    // 磁盘满了：写了一半的不留
                    _ = std::fs::remove_file(&p);
                });
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                let same = std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() == data.len() as u64) && std::fs::read(&p).is_ok_and(|d| d == data);
                if same {
                    return Ok(p);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(Error::from(ErrorKind::AlreadyExists))
}

/// 窗口缩到任务栏里了。只能在界面线程里问
pub fn minimized() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, IsIconic};
        unsafe extern "system" fn look(w: HWND, found: LPARAM) -> i32 {
            unsafe {
                if IsIconic(w) != 0 {
                    *(found as *mut bool) = true;
                }
            }
            1
        }
        let mut found = false;
        EnumThreadWindows(GetCurrentThreadId(), Some(look), &raw mut found as LPARAM);
        found
    }
    #[cfg(not(windows))]
    false
}

/// 轮到你了，把窗口放到最上面。只放上去，不抢键盘：你正在别处打的字不会落进来，也不会替你按到什么。
/// 你在全屏玩游戏、看视频时不盖上去，只让任务栏上的图标闪一下；`over` 是它刚才在操控电脑，照样放上去。
/// 返回放上去了没有。只能在界面线程里叫
pub fn rise(over: bool) -> bool {
    #[cfg(windows)]
    let up = unsafe {
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        // 屏幕边上的光、托盘也是这个线程的窗口，它们都是工具窗口
        unsafe extern "system" fn look(w: HWND, found: LPARAM) -> i32 {
            unsafe {
                let (style, kind) = (GetWindowLongW(w, GWL_STYLE) as u32, GetWindowLongW(w, GWL_EXSTYLE) as u32);
                let main = style & WS_VISIBLE != 0 && kind & WS_EX_TOOLWINDOW == 0 && GetWindow(w, GW_OWNER).is_null();
                if main {
                    *(found as *mut HWND) = w;
                }
                !main as i32
            }
        }
        let mut w: HWND = std::ptr::null_mut();
        EnumThreadWindows(GetCurrentThreadId(), Some(look), &raw mut w as LPARAM);
        let mut state = 0;
        let full = SHQueryUserNotificationState(&mut state) >= 0 && [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&state);
        if full && !over {
            if !w.is_null() {
                FlashWindowEx(&FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: w, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 });
            }
            return false;
        }
        // 收在时钟旁边：由界面把它显示出来，再叫一次
        if w.is_null() {
            return true;
        }
        if IsIconic(w) != 0 {
            // 收起来以前是最大化的，回来也要是最大化的。那样显示会拿走键盘，马上还回去
            let mut at = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..std::mem::zeroed() };
            if GetWindowPlacement(w, &mut at) != 0 && at.flags & WPF_RESTORETOMAXIMIZED != 0 {
                let before = GetForegroundWindow();
                ShowWindow(w, SW_RESTORE);
                SetForegroundWindow(before);
            } else {
                ShowWindow(w, SW_SHOWNOACTIVATE);
            }
        }
        super::pc::wins::RISEN.store(w as isize, std::sync::atomic::Ordering::SeqCst);
        // 后台的程序换不了最前面的窗口，但可以先置顶、再取消，就停在别的窗口上面
        for after in [HWND_TOPMOST, HWND_NOTOPMOST] {
            SetWindowPos(w, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
        true
    };
    #[cfg(not(windows))]
    let up = over || true;
    up
}
/// 现在你在用的窗口
pub fn in_use() -> isize {
    #[cfg(windows)]
    let h = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize;
    #[cfg(not(windows))]
    let h = 0;
    h
}
/// 把键盘还给刚才那个窗口
pub fn give_back(h: isize) {
    #[cfg(windows)]
    if h != 0 {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h as _) };
    }
    #[cfg(not(windows))]
    let _ = h;
}

/// 打开 Windows 自带的语音输入（Win+H），说的话会打进当前的输入框
pub fn voice_typing() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        let key = |vk: u16, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
            },
        };
        let h = b'H' as u16;
        let keys = [key(VK_LWIN, false), key(h, false), key(h, true), key(VK_LWIN, true)];
        SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32);
    }
}

/// 这台电脑的时区，用服务器认得的名字，例如 Asia/Bangkok
pub fn timezone() -> Option<String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::*;
        let (mut name, mut err) = ([0u16; 128], 0);
        let size = name.len() as i32;
        // 先问 Windows 现在是哪个时区：ucal_getDefaultTimeZone 只在第一次看，带着电脑出门以后就不对了
        let n = unsafe {
            let mut now = std::mem::zeroed();
            windows_sys::Win32::System::Time::GetDynamicTimeZoneInformation(&mut now);
            // 同一个 Windows 时区在各国名字不同，所以要说是哪一国
            let mut geo = [0u16; 16];
            GetUserDefaultGeoName(geo.as_mut_ptr(), geo.len() as i32);
            let geo = geo.map(|c| c as u8);
            let n = ucal_getTimeZoneIDForWindowsID(now.TimeZoneKeyName.as_ptr(), -1, geo.as_ptr(), name.as_mut_ptr(), size, &mut err);
            if err <= 0 && n > 0 {
                n
            } else {
                err = 0;
                ucal_getDefaultTimeZone(name.as_mut_ptr(), size, &mut err)
            }
        };
        // 小于等于 0 是成功，负数只是提醒
        return (err <= 0 && n > 0).then(|| String::from_utf16_lossy(&name[..n as usize]));
    }
    #[cfg(not(windows))]
    None
}

/// 本地时间，按 Windows 的时区和夏令时算
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Local {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    /// 0 是周日
    pub weekday: u32,
}

const EPOCH: i64 = 11_644_473_600_000; // 1601 到 1970 的毫秒数

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

#[cfg(windows)]
pub fn local(ms: f64) -> Local {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let t = ((ms as i64 + EPOCH) * 10_000) as u64;
    let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut l = utc;
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut l);
    }
    Local { year: l.wYear as i32, month: l.wMonth as u32, day: l.wDay as u32, hour: l.wHour as u32, minute: l.wMinute as u32, weekday: l.wDayOfWeek as u32 }
}

#[cfg(windows)]
pub fn from_local(l: Local) -> f64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};
    let s = SYSTEMTIME { wYear: l.year as u16, wMonth: l.month as u16, wDayOfWeek: 0, wDay: l.day as u16, wHour: l.hour as u16, wMinute: l.minute as u16, wSecond: 0, wMilliseconds: 0 };
    let mut utc = s;
    let mut ft: FILETIME = unsafe { std::mem::zeroed() };
    unsafe {
        TzSpecificLocalTimeToSystemTime(std::ptr::null(), &s, &mut utc);
        SystemTimeToFileTime(&utc, &mut ft);
    }
    let t = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
    ((t / 10_000) as i64 - EPOCH) as f64
}

impl Local {
    /// 从公元元年数起的天数，用来比较两天差几天
    pub fn days(&self) -> i64 {
        let (y, m) = if self.month <= 2 { (self.year as i64 - 1, self.month as i64 + 9) } else { (self.year as i64, self.month as i64 - 3) };
        365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + self.day as i64 - 1
    }
}

/// 14:05
pub fn clock(ms: f64) -> String {
    let l = local(ms);
    format!("{:02}:{:02}", l.hour, l.minute)
}

/// 今天、明天、昨天，或 12 月 27 日
pub fn day_label(ms: f64, now: f64) -> String {
    let (a, b) = (local(ms), local(now));
    match a.days() - b.days() {
        0 => tr("今天", "Today").into(),
        1 => tr("明天", "Tomorrow").into(),
        2 if !en() => "后天".into(),
        -1 => tr("昨天", "Yesterday").into(),
        _ if a.year == b.year => if en() { format!("{} {}", month(a.month), a.day) } else { format!("{} 月 {} 日", a.month, a.day) },
        _ => if en() { format!("{} {}, {}", month(a.month), a.day, a.year) } else { format!("{} 年 {} 月 {} 日", a.year, a.month, a.day) },
    }
}

/// 英文的月份，三个字母
pub fn month(m: u32) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m.clamp(1, 12) - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timezone_has_the_name_servers_know() {
        let z = timezone().unwrap();
        assert!(z == "UTC" || z.contains('/'), "{z}");
    }
    #[test]
    fn knows_its_own_address() {
        for u in ["http://127.0.0.1:8787", "http://localhost:8787/", "http://[::1]:8787"] {
            assert_eq!(own_port(u), Some(8787), "{u}");
        }
        assert_eq!(own_port("http://localhost"), Some(80));
        assert_eq!(own_port("http://[::1]"), Some(80));
        for u in ["http://192.168.1.8:8787", "https://agent.example.com", "http://127.0.0.1.example.com:8787"] {
            assert_eq!(own_port(u), None, "{u}");
        }
    }
    #[test]
    fn time_round_trip() {
        let l = Local { year: 2026, month: 12, day: 26, hour: 16, minute: 53, weekday: 6 };
        let ms = from_local(l);
        assert_eq!(local(ms), l);
        assert_eq!(clock(ms), "16:53");
        assert_eq!(day_label(ms + 86_400_000.0, ms), "明天");
        assert_eq!(day_label(ms + 6.0 * 86_400_000.0, ms), "2027 年 1 月 1 日");
        assert_eq!(day_label(ms + 3.0 * 86_400_000.0, ms), "12 月 29 日");
    }

    #[test]
    fn a_file_is_kept_without_covering_another() {
        let d = std::env::temp_dir().join(format!("agent-keep-{}", std::process::id()));
        let name = |r: std::io::Result<PathBuf>| r.unwrap().file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name(keep_file(&d, "12 月开销.xlsx", b"a")), "12 月开销.xlsx");
        assert_eq!(name(keep_file(&d, "12 月开销.xlsx", b"a")), "12 月开销.xlsx", "一样的不再存一份");
        assert_eq!(name(keep_file(&d, "12 月开销.xlsx", b"b")), "12 月开销 (2).xlsx");
        assert_eq!(name(keep_file(&d, "12 月开销.xlsx", b"c")), "12 月开销 (3).xlsx");
        assert_eq!(std::fs::read(d.join("12 月开销.xlsx")).unwrap(), b"a");
        assert_eq!((name(keep_file(&d, "x", b"1")), name(keep_file(&d, "x", b"2"))), ("x".into(), "x (2)".into()));
        std::fs::remove_dir_all(d).unwrap();
        assert!(downloads().unwrap().is_absolute());
    }
}
