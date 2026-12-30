//! 电脑上的通知：连着「电脑通知」时，把 Windows 弹出来的交给服务器。约定见 shared/PROTOCOL.md。
//!
//! 没有打包的程序收不到「有新通知」的信号，只能隔几秒看一眼。通知写了什么，不进日志，交出去以后也不留。
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde_json::{Value, json};
use windows::Foundation::DateTime;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// 一次最多交多少条
const BATCH: usize = 50;
/// 看不出有变化时，隔这么久也真的读一遍
const SURE: Duration = Duration::from_secs(60);
/// 一直交不出去时，新来的最多留多少条，不见了的最多记多少条
const KEEP: usize = 200;
const LOST: usize = 1000;

/// 一条通知
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Notice {
    pub id: String,
    /// 程序的名字
    pub app: String,
    pub title: String,
    pub text: String,
    pub at: f64,
}

/// 通知中心。测试里换成编的
pub trait Center {
    /// 现在有哪些。读不到是 `None`，不能当成全都不见了
    fn ids(&mut self) -> Option<Vec<u32>>;
    /// 这一条写了什么。不该交出去的是 `None`
    fn read(&mut self, id: u32) -> Option<Notice>;
}

/// 去哪里看，隔多久看一眼
#[derive(Clone, Copy)]
pub struct Source {
    pub open: fn() -> Box<dyn Center>,
    pub every: Duration,
}
impl Source {
    pub fn real() -> Source {
        Source { open: || Box::new(Windows::default()), every: Duration::from_secs(3) }
    }
}

/// 看着通知的那条线程。丢掉它就停下
pub struct Watcher(Sender<()>);

impl Watcher {
    /// `post` 交给服务器，返回交到了没有
    pub fn start(from: Source, post: impl FnMut(Value) -> bool + Send + 'static) -> Watcher {
        let (tx, rx) = channel();
        std::thread::spawn(move || watch(from, rx, post));
        Watcher(tx)
    }
    /// 服务器可能重新启动过，之前交的它不记得了：再从头交一遍
    pub fn again(&self) {
        _ = self.0.send(());
    }
}

fn watch(from: Source, rx: Receiver<()>, mut post: impl FnMut(Value) -> bool) {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    let mut center = (from.open)();
    let mut book = Book::default();
    loop {
        book.look(&mut *center);
        while let Some(b) = book.next() {
            // 刚断开的，一条也不再交
            match rx.try_recv() {
                Err(TryRecvError::Disconnected) => return,
                Ok(()) => book.again(),
                Err(TryRecvError::Empty) => {}
            }
            if !post(json!({ "add": b.add, "gone": b.gone, "first": b.first })) {
                break;
            }
            book.done(&b);
        }
        match rx.recv_timeout(from.every) {
            Ok(()) => book.again(),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// 要交的一份
#[derive(Debug, PartialEq)]
struct Batch {
    add: Vec<Notice>,
    gone: Vec<String>,
    first: bool,
}

/// 哪些交过了，哪些还没有
struct Book {
    /// 看到过的。`false` 是不该交的，只记着不用再读
    seen: HashMap<u32, bool>,
    here: HashSet<u32>,
    /// 刚开始看时本来就在的，和后来新到的。都是还没交到的
    old: Vec<Notice>,
    new: Vec<Notice>,
    /// 下一眼是第一眼；「开始看了」还没有告诉到
    start: bool,
    fresh: bool,
}
impl Default for Book {
    fn default() -> Self {
        Book { seen: HashMap::new(), here: HashSet::new(), old: Vec::new(), new: Vec::new(), start: true, fresh: true }
    }
}

impl Book {
    fn look(&mut self, center: &mut dyn Center) {
        let Some(now) = center.ids() else { return };
        self.here = now.into_iter().collect();
        let mut add = Vec::new();
        for id in &self.here {
            self.seen.entry(*id).or_insert_with(|| {
                let n = center.read(*id);
                let mine = n.is_some();
                add.extend(n);
                mine
            });
        }
        add.sort_by(|a, b| a.at.total_cmp(&b.at));
        if std::mem::take(&mut self.start) { self.old = add } else { self.new.extend(add) }
        self.new.drain(..self.new.len().saturating_sub(KEEP));
        let (here, lost) = (&self.here, self.gone().len() > LOST);
        self.seen.retain(|id, told| here.contains(id) || *told && !lost);
    }
    /// 交过、现在不见了的
    fn gone(&self) -> Vec<String> {
        let waiting: HashSet<&str> = self.old.iter().chain(&self.new).map(|n| n.id.as_str()).collect();
        self.seen.iter().filter(|(id, told)| **told && !self.here.contains(id)).map(|x| x.0.to_string()).filter(|id| !waiting.contains(id.as_str())).collect()
    }
    fn next(&self) -> Option<Batch> {
        let some = |v: &[Notice]| v[..v.len().min(BATCH)].to_vec();
        if self.start {
            return None;
        }
        if self.fresh || !self.old.is_empty() {
            return Some(Batch { add: some(&self.old), gone: vec![], first: true });
        }
        let mut gone = self.gone();
        gone.truncate(BATCH);
        (!self.new.is_empty() || !gone.is_empty()).then(|| Batch { add: some(&self.new), gone, first: false })
    }
    /// 这一份交到了
    fn done(&mut self, b: &Batch) {
        let list = if b.first { &mut self.old } else { &mut self.new };
        list.retain(|n| !b.add.contains(n));
        self.fresh &= !b.first;
        for id in &b.gone {
            _ = id.parse().map(|id: u32| self.seen.remove(&id));
        }
    }
    /// 从头再来。新到的、还没交到的照样算新的
    fn again(&mut self) {
        let waiting: HashSet<&str> = self.new.iter().map(|n| n.id.as_str()).collect();
        self.seen.retain(|id, told| !*told || waiting.contains(id.to_string().as_str()));
        self.old.clear();
        (self.start, self.fresh) = (true, true);
    }
}

// ---------- 真的通知中心 ----------

/// Windows 让不让读。没问过的，`ask` 就问一次
pub fn allowed(ask: bool) -> bool {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    let status = || -> windows::core::Result<Access> {
        let l = UserNotificationListener::Current()?;
        match l.GetAccessStatus()? {
            Access::Unspecified if ask => l.RequestAccessAsync()?.join(),
            s => Ok(s),
        }
    };
    status().is_ok_and(|s| s == Access::Allowed)
}

/// 读一遍通知中心要几十毫秒，每 3 秒读一次太费。系统把通知记在一个文件里，
/// 多了少了都会写它：先看这个文件是什么时候写的（不看内容），没动过就不用读
fn stamp() -> Option<(SystemTime, u64)> {
    let f = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db-wal");
    // 要打开了问，直接问文件夹得到的时间可能是旧的
    let m = std::fs::File::open(f).ok()?.metadata().ok()?;
    Some((m.modified().ok()?, m.len()))
}

#[derive(Default)]
struct Windows {
    listener: Option<UserNotificationListener>,
    now: HashMap<u32, UserNotification>,
    ids: Vec<u32>,
    /// 上次真的读是什么时候，那时文件是什么样
    last: Option<(Instant, (SystemTime, u64))>,
}

impl Windows {
    fn all(&mut self) -> windows::core::Result<HashMap<u32, UserNotification>> {
        let l = match &self.listener {
            Some(l) => l,
            None => self.listener.insert(UserNotificationListener::Current()?),
        };
        let all = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
        let mut out = HashMap::new();
        for n in all {
            _ = n.Id().map(|id| out.insert(id, n));
        }
        // 关掉了权限时，系统给的也是空的，不能当成都不见了
        if out.is_empty() && l.GetAccessStatus()? != Access::Allowed {
            return Err(windows::core::Error::empty());
        }
        Ok(out)
    }
}

impl Center for Windows {
    fn ids(&mut self) -> Option<Vec<u32>> {
        let mark = stamp();
        self.now.clear();
        if self.last.is_some_and(|(at, m)| Some(m) == mark && at.elapsed() < SURE) {
            return Some(self.ids.clone());
        }
        match self.all() {
            Ok(now) => {
                self.now = now;
                self.ids = self.now.keys().copied().collect();
                self.last = mark.map(|m| (Instant::now(), m));
                Some(self.ids.clone())
            }
            Err(_) => {
                // 系统的服务重启过，下次重新拿
                (self.listener, self.last) = (None, None);
                None
            }
        }
    }
    fn read(&mut self, id: u32) -> Option<Notice> {
        let n = self.now.get(&id)?;
        let (aumid, name) = who(n);
        if off_limits(&aumid, &name) {
            return None;
        }
        let mut lines = lines(n).unwrap_or_default().into_iter();
        let title = lines.next()?;
        let text = lines.collect::<Vec<_>>().join("\n");
        if is_own(&title, &text) {
            return None;
        }
        let app = if name.is_empty() { plain(&aumid) } else { name };
        let at = n.CreationTime().map_or_else(|_| crate::core::system::now_ms(), millis);
        Some(Notice { id: id.to_string(), app: cut(&app, 80), title: cut(&title, 200), text: cut(&text, 1000), at })
    }
}

/// 这个程序自己刚弹的几条。系统不一定说得出是谁弹的，不认出来就会自己跟自己说话
static OWN: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '…').collect()
}
/// 弹之前记一下
pub fn own(title: &str, text: &str) {
    let mut all = OWN.lock().unwrap();
    all.push((squash(title), squash(text)));
    let more = all.len().saturating_sub(50);
    all.drain(..more);
}
/// 太长的会被系统截短，所以只比开头
fn is_own(title: &str, text: &str) -> bool {
    let (t, x) = (squash(title), squash(text));
    !t.is_empty() && OWN.lock().unwrap().iter().any(|(a, b)| a.starts_with(&t) && b.starts_with(&x))
}

/// 哪个程序弹的：编号和名字
fn who(n: &UserNotification) -> (String, String) {
    let Ok(app) = n.AppInfo() else { return Default::default() };
    let name = app.DisplayInfo().and_then(|d| d.DisplayName()).unwrap_or_default().to_string();
    (app.AppUserModelId().unwrap_or_default().to_string(), name.trim().to_string())
}

/// 上面的字，一行一条，空行不要
fn lines(n: &UserNotification) -> windows::core::Result<Vec<String>> {
    let v = n.Notification()?.Visual()?;
    let b = v.GetBinding(&KnownNotificationBindings::ToastGeneric()?).or_else(|_| v.Bindings()?.GetAt(0))?;
    Ok(b.GetTextElements()?.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string().trim().to_string()).filter(|t| !t.is_empty()).collect())
}

/// 从 1601 年算起的 100 纳秒，换成从 1970 年算起的毫秒
fn millis(t: DateTime) -> f64 {
    (t.UniversalTime / 10_000 - 11_644_473_600_000) as f64
}

/// 程序没有写名字时，编号里像名字的那一段
fn plain(aumid: &str) -> String {
    let last = aumid.rsplit(['\\', '/']).next().unwrap_or(aumid);
    last.strip_suffix(".exe").unwrap_or(last).to_string()
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.into() } else { s.chars().take(n - 1).chain(['…']).collect() }
}

/// 不交出去的：OpenSync 自己的、密码管理器和验证器的、Windows 安全中心的
fn off_limits(aumid: &str, name: &str) -> bool {
    const SECRET: [&str; 22] = [
        "1password", "bitwarden", "lastpass", "dashlane", "keepass", "keeper", "nordpass", "protonpass", "proton pass", "roboform", "enpass", "password", "密码", "authenticator", "authy", "验证器", "yubi",
        "windows.defender", "sechealth", "securityandmaintenance", "windows security", "安全中心",
    ];
    let own = std::env::current_exe().ok().and_then(|p| Some(p.file_stem()?.to_string_lossy().to_lowercase()));
    let (a, n) = (aumid.to_lowercase(), name.to_lowercase());
    let mine = |own: &str| n == own || plain(&a) == own;
    mine("opensync") || mine("agent") || own.is_some_and(|o| mine(&o)) || SECRET.iter().any(|s| a.contains(s) || n.contains(s)) || n == "windows 安全"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 编的通知中心
    #[derive(Default)]
    struct Made {
        now: Vec<u32>,
        reads: usize,
        broken: bool,
    }
    impl Center for Made {
        fn ids(&mut self) -> Option<Vec<u32>> {
            (!self.broken).then(|| self.now.clone())
        }
        fn read(&mut self, id: u32) -> Option<Notice> {
            self.reads += 1;
            (id != 99).then(|| Notice { id: id.to_string(), app: "聊天".into(), title: format!("第 {id} 条"), text: String::new(), at: id as f64 })
        }
    }
    fn ids(b: &Batch) -> (Vec<&str>, Vec<&str>, bool) {
        (b.add.iter().map(|n| n.id.as_str()).collect(), b.gone.iter().map(|s| s.as_str()).collect(), b.first)
    }

    #[test]
    fn only_what_changed_is_handed_over() {
        let (mut c, mut b) = (Made { now: vec![2, 1, 99], ..Default::default() }, Book::default());
        b.look(&mut c);
        let x = b.next().unwrap();
        assert_eq!(ids(&x), (vec!["1", "2"], vec![], true));
        b.done(&x);
        assert_eq!(b.next(), None);
        // 没有变化：不交，也不再读
        b.look(&mut c);
        assert_eq!((b.next(), c.reads), (None, 3));
        c.now = vec![2, 3];
        b.look(&mut c);
        let x = b.next().unwrap();
        assert_eq!(ids(&x), (vec!["3"], vec!["1"], false), "不该交的那条不见了也不说");
        // 没交到：下次还是这些，加上又来的
        c.now = vec![2, 4];
        b.look(&mut c);
        let x = b.next().unwrap();
        assert_eq!(ids(&x), (vec!["3", "4"], vec!["1"], false), "3 还没交到，先不说它不见了");
        b.done(&x);
        let x = b.next().unwrap();
        assert_eq!(ids(&x), (vec![], vec!["3"], false));
        b.done(&x);
        // 读不到的时候什么都不说
        c.broken = true;
        b.look(&mut c);
        assert_eq!(b.next(), None);
    }

    #[test]
    fn an_empty_start_is_said_once_and_starting_again_keeps_what_is_new() {
        let (mut c, mut b) = (Made::default(), Book::default());
        c.broken = true;
        b.look(&mut c);
        assert_eq!(b.next(), None, "还没读到就不说");
        c.broken = false;
        b.look(&mut c);
        let x = b.next().unwrap();
        assert_eq!(ids(&x), (vec![], vec![], true));
        b.done(&x);
        c.now = vec![1];
        b.look(&mut c);
        b.done(&b.next().unwrap());
        c.now = vec![1, 2];
        b.look(&mut c);
        b.again();
        assert_eq!(b.next(), None);
        b.look(&mut c);
        let x = b.next().unwrap();
        assert_eq!(ids(&x), (vec!["1"], vec![], true));
        b.done(&x);
        assert_eq!(ids(&b.next().unwrap()), (vec!["2"], vec![], false));
    }

    #[test]
    fn fifty_at_a_time_and_no_endless_pile() {
        let (mut c, mut b) = (Made { now: (1..=120).filter(|i| *i != 99).collect(), ..Default::default() }, Book::default());
        b.look(&mut c);
        let mut sizes = vec![];
        while let Some(x) = b.next() {
            assert!(x.first);
            sizes.push(x.add.len());
            b.done(&x);
        }
        assert_eq!(sizes, [50, 50, 19]);
        // 很久交不出去
        for i in 0..5000 {
            c.now = vec![1000 + i];
            b.look(&mut c);
        }
        assert!(b.new.len() <= KEEP && b.seen.len() <= LOST + KEEP + 2, "{} {}", b.new.len(), b.seen.len());
        assert_eq!(b.new.last().unwrap().id, "5999", "留下的是最近的");
        let x = b.next().unwrap();
        assert!(x.add.len() <= BATCH && x.gone.len() <= BATCH);
    }

    #[test]
    fn some_programs_are_never_read() {
        for (a, n) in [
            ("com.squirrel.Bitwarden", ""), ("1Password.Desktop", "1Password"), ("x", "Microsoft Authenticator"), ("Windows.Defender.SecurityCenter", ""), ("Windows.SystemToast.SecurityAndMaintenance", ""),
            ("Microsoft.Windows.SecHealthUI_x!SecHealthUI", "Windows 安全中心"), ("x", "Windows 安全"), (r"{6D809377-6AF0-444B-8957-A3773F02200E}\个人Agent\Agent.exe", ""), ("Microsoft.Explorer.Notification.{1}", "OpenSync"),
        ] {
            assert!(off_limits(a, n), "{a} {n}");
        }
        for (a, n) in [("5319275A.WhatsAppDesktop_x!App", "WhatsApp"), ("Chrome", "Google Chrome"), (r"C:\x\Telegram.exe", ""), ("Microsoft.YourPhone_x!App", "手机连接"), ("com.agent.mail", "Agent Mail")] {
            assert!(!off_limits(a, n), "{a} {n}");
        }
        assert_eq!(plain(r"{6D809377}\Telegram\Telegram.exe"), "Telegram");
        assert_eq!(cut("一二三四", 3), "一二…");
        assert_eq!(millis(DateTime { UniversalTime: 116_444_736_000_000_000 + 15_000 }), 1.0);
    }

    #[test]
    fn its_own_are_known_by_what_they_say() {
        own("小满", "该出门去看牙医了，\n路上要 25 分钟");
        assert!(is_own("小满", "该出门去看牙医了， 路上要…"));
        assert!(!is_own("小满", "在吗") && !is_own("", "") && !is_own("阿明", "该出门去看牙医了"));
        for i in 0..200 {
            own("x", &i.to_string());
        }
        assert!(OWN.lock().unwrap().len() <= 50);
    }

    /// 真的读一次。只数有几条，写了什么不看也不印
    #[test]
    #[ignore = "读这台电脑的通知中心，只数数"]
    fn the_real_center() {
        assert!(allowed(false));
        let mut c = Windows::default();
        let all = c.ids().unwrap();
        let ours = all.iter().filter(|id| who(&c.now[id]).0.starts_with("Microsoft.Explorer.Notification")).count();
        let named = all.iter().filter(|id| !who(&c.now[id]).1.is_empty()).count();
        let agent = all.iter().filter(|id| who(&c.now[id]).1.eq_ignore_ascii_case("agent")).count();
        let read = all.iter().filter(|id| c.read(**id).is_some()).count();
        println!("一共 {}，有程序名的 {named}，托盘弹的 {ours}，名字是 Agent 的 {agent}，交出去的 {read}", all.len());
        // 平常每 3 秒一次；这里连着看 200 次，看一次要多少处理器时间
        let used = || {
            use windows::Win32::Foundation::FILETIME;
            use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
            let mut t = [FILETIME::default(); 4];
            let [a, b, k, u] = &mut t;
            unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u) }.unwrap();
            [t[2], t[3]].iter().map(|t| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64).sum::<u64>() as f64 / 10_000.0
        };
        let mut book = Book::default();
        book.look(&mut c);
        while let Some(x) = book.next() {
            book.done(&x);
        }
        let (cpu, start) = (used(), std::time::Instant::now());
        for _ in 0..200 {
            book.look(&mut c);
        }
        println!("没有变化时看一眼：处理器 {:.3} 毫秒，一共 {:.3} 毫秒", (used() - cpu) / 200.0, start.elapsed().as_secs_f64() * 1000.0 / 200.0);
    }
}
