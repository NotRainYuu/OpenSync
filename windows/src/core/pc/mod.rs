//! 让它操控这台电脑。服务器发来一件一件的事，这里做；做之前都过一遍围栏。约定见 shared/PROTOCOL.md。
//!
//! 一条线程连着服务器收事情，一条线程做，一次一件。你一碰键盘鼠标就等着，按 Esc 就全部停下。
mod account;
mod act;
mod apps;
mod browse;
mod code;
pub mod fence;
mod files;
pub mod notices;
mod run;
pub(super) mod screen;
mod uia;
mod watch;
pub(super) mod wins;

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};

use super::client::{Client, encode};
use super::lang::{self, tr};
use uia::Eye;
use watch::{Hands, Watch};

/// 没做成的原因。`message` 会给 AI 看，要说清楚接下来能怎么办；你点过头的那一步没做成，卡片上写的也是它，所以跟着界面的语言
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub code: &'static str,
    pub message: String,
}
pub type Done<T = Value> = Result<T, Trouble>;
impl Trouble {
    /// 界面是英文时换成这一句。带着文件名的原因，表里写不下
    fn en(mut self, m: impl FnOnce() -> String) -> Self {
        if lang::en() {
            self.message = m();
        }
        self
    }
}

fn trouble(code: &'static str, m: impl Into<String>) -> Trouble {
    Trouble { code, message: m.into() }
}
fn bad(m: impl Into<String>) -> Trouble {
    trouble("bad", m)
}
/// 围栏拦下的。`never` 是放行了也不做的
fn blocked(m: impl Into<String>) -> Trouble {
    let m = m.into();
    // 放不放行照中文的原话判断，判断完再换成界面的语言
    let code = if fence::always(&m) { "never" } else { "blocked" };
    trouble(code, if lang::en() { fence::english(&m).map_or(m, Into::into) } else { m })
}
fn gone(m: impl Into<String>) -> Trouble {
    trouble("gone", m)
}
fn changed(m: impl Into<String>) -> Trouble {
    trouble("changed", m)
}
/// 做到一半你动了键盘鼠标。只在这里面用，等你停手再重来
fn again() -> Trouble {
    trouble("again", "")
}

/// 告诉界面的事
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// 问坐在电脑前的人同不同意。`false` 是不用问了
    Ask(bool),
    /// 正在操作，和在办什么。`None` 是停了
    Doing(Option<String>),
    /// 你在用电脑，它等着
    Paused(bool),
    /// 点了同意，总开关打开了
    Allowed,
    /// 替你打电话的几件：编号、做什么、参数。不用总开关，也不等手上的，所以不排队
    Call(String, String, Value),
}

/// 服务器发来的一件事
#[derive(Deserialize)]
struct Order {
    id: String,
    #[serde(default)]
    op: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    ms: u64,
    #[serde(default)]
    cancel: bool,
}

/// 参数。AI 有时把数字写成字、把字写成数字，都认
struct Args(Value);
impl Args {
    fn get(&self, k: &str) -> Option<String> {
        match &self.0[k] {
            Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
    /// 没有就是空的。要写的字原样给，里面全是空格也算
    fn text(&self, k: &str) -> String {
        self.0[k].as_str().map(Into::into).or_else(|| self.get(k)).unwrap_or_default()
    }
    fn num(&self, k: &str) -> u64 {
        self.get(k).and_then(|s| s.trim().parse::<f64>().ok()).map_or(0, |n| n.max(0.0) as u64)
    }
    fn yes(&self, k: &str) -> bool {
        self.0[k].as_bool().unwrap_or_else(|| self.get(k).is_some_and(|s| s == "true" || s == "1"))
    }
}

/// 这么久没有新的事，就当作办完了
const IDLE: Duration = Duration::from_secs(90);
/// 你一直在用电脑，等这么久
const PATIENCE: Duration = Duration::from_secs(60);

pub struct Hub {
    client: Client,
    name: String,
    /// 真的看着键盘鼠标。测试里不看：开发的人正在用这台电脑
    live: bool,
    allow: AtomicBool,
    /// 你选过在这台电脑上做：它可以在后台开浏览器
    here: AtomicBool,
    /// 你在这台电脑上确认过 No rejection：点过「还是做」的那一件，围栏放行
    loose: AtomicBool,
    /// 换一条连接就加一，旧的那条看到就停
    line: AtomicU64,
    /// 按了几次停。做着的那件看到变了就停手
    stops: AtomicU64,
    /// 按了停，服务器还不知道。这时候来的都不做
    halt: AtomicBool,
    /// 正在点、正在打字
    moving: AtomicBool,
    cancelled: Mutex<String>,
    hands: Arc<Hands>,
    doing: Mutex<Option<String>>,
    watch: Mutex<Option<Watch>>,
    /// 正等着你回答同不同意
    answer: Mutex<Option<Sender<bool>>>,
    /// 你刚在这个窗口里点了「连接」，那一下就是同意
    agreed: Mutex<Option<Instant>>,
    todo: Sender<Option<Order>>,
    /// 在后台跑着的命令
    tasks: Mutex<Vec<Arc<run::Task>>>,
    /// 用你账号聊天的官方程序，开着的几个
    talks: account::Talks,
    /// 连着「电脑通知」时才有
    notices: Mutex<Option<notices::Watcher>>,
    tell: Box<dyn Fn(News) + Send + Sync>,
}

impl Hub {
    pub fn start(client: Client, allow: bool, live: bool, tell: impl Fn(News) + Send + Sync + 'static) -> Arc<Hub> {
        let (todo, rx) = channel();
        let hub = Arc::new(Hub {
            client,
            name: std::env::var("COMPUTERNAME").unwrap_or_else(|_| tr("电脑", "PC").into()),
            live,
            allow: AtomicBool::new(allow),
            here: AtomicBool::new(false),
            loose: AtomicBool::new(false),
            line: AtomicU64::new(0),
            stops: AtomicU64::new(0),
            halt: AtomicBool::new(false),
            moving: AtomicBool::new(false),
            cancelled: Mutex::default(),
            hands: Arc::new(Hands::new(live)),
            doing: Mutex::default(),
            watch: Mutex::default(),
            answer: Mutex::default(),
            agreed: Mutex::default(),
            todo,
            tasks: Mutex::default(),
            talks: account::Talks::default(),
            notices: Mutex::default(),
            tell: Box::new(tell),
        });
        let me = hub.clone();
        std::thread::spawn(move || me.work(rx));
        hub.dial();
        hub
    }
    /// 换服务器或者退出时关掉
    pub fn close(&self) {
        self.line.fetch_add(1, SeqCst);
        self.stops.fetch_add(1, SeqCst);
        self.end();
        self.notices.lock().unwrap().take();
        self.talks.close_all();
        self.tasks.lock().unwrap().drain(..).for_each(|t| t.kill());
        _ = self.todo.send(None);
    }

    /// 拨总开关。开关要告诉服务器，所以重连一次
    pub fn set(self: &Arc<Self>, on: bool) {
        if self.allow.swap(on, SeqCst) == on {
            return;
        }
        if !on {
            self.end();
        }
        self.dial();
    }
    /// 同不同意它在这台电脑的后台开浏览器
    pub fn here(&self, on: bool) {
        self.here.store(on, SeqCst);
    }
    /// 选没选 No rejection
    pub fn loose(&self, on: bool) {
        self.loose.store(on, SeqCst);
    }
    /// 你在这个窗口里点了「连接」，接下来那一问不用再弹出来
    pub fn agree(&self) {
        *self.agreed.lock().unwrap() = Some(Instant::now());
    }
    pub fn answer(&self, yes: bool) {
        if let Some(a) = self.answer.lock().unwrap().take() {
            _ = a.send(yes);
        }
    }
    /// 停下：手上的不做了，这一轮后面的也不做。钩子里会叫它，所以马上返回
    pub fn stop(self: &Arc<Self>) {
        self.halted("button");
    }
    /// `by`：Esc 常常是在别的窗口里顺手按的，服务器要在对话里说一声
    fn halted(self: &Arc<Self>, by: &'static str) {
        self.halt.store(true, SeqCst);
        self.stops.fetch_add(1, SeqCst);
        let me = self.clone();
        std::thread::spawn(move || {
            me.end();
            // 网断了就多试一会儿。一直没说上，或者已经开始做新的事了，就不再拦着
            for wait in [0, 500, 2000, 5000, 10_000, 20_000, 30_000] {
                std::thread::sleep(Duration::from_millis(wait));
                if !me.halt.load(SeqCst) {
                    return;
                }
                if me.client.call("POST", "/v1/run/stop", Some(&json!({ "by": by }))).is_ok() {
                    // 服务器知道了，再来的就是新的一轮
                    me.halt.store(false, SeqCst);
                    return;
                }
            }
            me.halt.store(false, SeqCst);
        });
    }
    /// 看不看电脑上的通知。`again`：服务器的状态重新取过，之前交的它可能不记得了
    pub fn notices(&self, from: Option<notices::Source>, again: bool) {
        let mut now = self.notices.lock().unwrap();
        match (from, now.as_ref()) {
            (None, _) => *now = None,
            (Some(_), Some(w)) => {
                if again {
                    w.again();
                }
            }
            (Some(from), None) => {
                let (client, name, hands) = (self.client.clone(), self.name.clone(), self.hands.clone());
                *now = Some(notices::Watcher::start(from, move |mut b| {
                    (b["name"], b["idle"]) = (json!(name), json!(hands.idle()));
                    client.call("POST", "/v1/pc/notices", Some(&b)).is_ok()
                }));
            }
        }
    }
    /// 你碰了一下。测试里用它代替真的鼠标
    pub fn touch(&self) {
        self.hands.touch();
    }

    // ---------- 连着服务器 ----------

    fn dial(self: &Arc<Self>) {
        let me = self.clone();
        let line = self.line.fetch_add(1, SeqCst) + 1;
        std::thread::spawn(move || {
            let path = format!("/v1/pc/jobs?name={}&allow={}", encode(&me.name), me.allow.load(SeqCst) as u8);
            let on = || me.line.load(SeqCst) == line;
            while on() {
                let r = me.client.jobs(&path, |l| {
                    if let Ok(o) = serde_json::from_str::<Order>(l) {
                        me.take(o);
                    }
                    on()
                });
                if !on() {
                    return;
                }
                // 断了，做到一半的先放下。看着键盘的钩子要拆了，手上正点着、打着的那一步也要停，不然按 Esc 都停不下来
                if me.moving.load(SeqCst) {
                    me.stops.fetch_add(1, SeqCst);
                }
                me.end();
                me.talks.close_all();
                // 老的服务器没有这一条，隔久一点再问
                std::thread::sleep(Duration::from_secs(if r.is_err_and(|e| e.code == "http404") { 60 } else { 2 }));
            }
        });
    }
    fn take(&self, o: Order) {
        if o.cancel {
            *self.cancelled.lock().unwrap() = o.id;
        } else if o.op.starts_with("call_") {
            (self.tell)(News::Call(o.id, o.op, o.args));
        } else if o.op == "acc_say" {
            self.talks.say(&o.id, &o.args["line"]);
        } else if o.op == "acc_close" {
            self.talks.close(&o.id);
        } else if let "acc_check" | "acc_login" | "acc_open" = o.op.as_str() {
            // 只开官方的聊天程序，不碰这台电脑，所以不用总开关；登录要等你，不能挡着别的
            let (client, talks) = (self.client.clone(), self.talks.clone());
            std::thread::spawn(move || {
                let a = Args(o.args);
                let r = match o.op.as_str() {
                    "acc_check" => account::check(),
                    "acc_login" => account::login(&a),
                    _ => talks.open(&client, &a),
                };
                reply(&client, &r.map_or_else(|e| json!({ "id": o.id, "ok": false, "code": e.code, "message": e.message }), |v| json!({ "id": o.id, "ok": true, "value": v })));
            });
        } else if o.op == "notices" {
            // 可能要等你在系统的窗口里点「允许」，不能挡着别的
            let (client, live) = (self.client.clone(), self.live);
            std::thread::spawn(move || reply(&client, &json!({ "id": o.id, "ok": true, "value": { "allowed": notices::allowed(live) } })));
        } else {
            _ = self.todo.send(Some(o));
        }
    }

    // ---------- 一件一件做 ----------

    fn work(self: Arc<Self>, rx: Receiver<Option<Order>>) {
        unsafe {
            // 位置都按真的像素算，几个屏幕缩放不一样也对得上
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            _ = CoInitializeEx(None, COINIT_MULTITHREADED).ok();
        }
        let mut eye = None;
        loop {
            let busy = self.doing.lock().unwrap().is_some();
            let o = match rx.recv_timeout(if busy { IDLE } else { Duration::MAX }) {
                Ok(Some(o)) => o,
                Ok(None) | Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    self.end();
                    continue;
                }
            };
            let was = self.allow.load(SeqCst);
            let job = Job { hub: &self, id: &o.id, stops: self.stops.load(SeqCst), end: Cell::new(Instant::now() + Duration::from_millis(if o.ms == 0 { 20_000 } else { o.ms })), needs: Cell::new(true), aside: Cell::new(false) };
            let args = Args(o.args.clone());
            let open = args.yes("force") && self.loose.load(SeqCst);
            self.moving.store(matches!(o.op.as_str(), "step" | "open"), SeqCst);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fence::with(open, || self.act(&job, &mut eye, &o.op, &args)))).unwrap_or_else(|_| {
                eye = None;
                Err(bad(tr("这一步出错了，没做成。", "Something went wrong and this step was not done.")))
            });
            self.moving.store(false, SeqCst);
            let said = match r {
                Err(e) if e.code == "cancel" => continue,
                Ok(value) => json!({ "id": o.id, "ok": true, "value": value }),
                Err(e) => json!({ "id": o.id, "ok": false, "code": if e.code == "time" { "bad" } else { e.code }, "message": e.message }),
            };
            reply(&self.client, &said);
            // 刚同意的：先回答，再带着新的开关重连。反过来的话，回答就丢了
            if o.op == "allow" && !was && said["value"]["allowed"] == true {
                self.set(true);
                (self.tell)(News::Allowed);
            }
        }
    }

    fn act(self: &Arc<Self>, job: &Job, eye: &mut Option<Eye>, op: &str, a: &Args) -> Done {
        let locked = fence::locked();
        // 这几件不用总开关
        job.needs.set(false);
        match op {
            "windows" => {
                let all: Vec<Value> = if locked { Vec::new() } else { wins::list().iter().map(wins::Win::json).collect() };
                return Ok(json!({ "windows": all, "idle": self.hands.idle(), "locked": locked }));
            }
            "end" => {
                self.end();
                return Ok(json!({}));
            }
            "allow" if !locked => return self.ask(job),
            // 后台的浏览器：碰不到这台电脑上的东西，锁着屏也能开。你选了「这台电脑」就算同意
            "browser" if self.here.load(SeqCst) || self.allow.load(SeqCst) => return browse::open(&self.client, a),
            "browser" => return Err(trouble("here", tr("这台电脑还没同意开后台浏览器。请用户在电脑上的 OpenSync 里，把输入框旁边的开关选成「这台电脑」或「自动」。", "This PC has not been allowed to open a background browser yet. In OpenSync on the PC, set the switch next to the message box to This PC or Auto."))),
            "browser_forget" => return browse::forget(),
            _ => {}
        }
        job.needs.set(true);
        if op == "begin" && self.allow.load(SeqCst) {
            self.halt.store(false, SeqCst);
        }
        job.go()?;
        if locked {
            return Err(blocked(fence::LOCKED));
        }
        // 只要动手，屏幕上就一定看得到
        if matches!(op, "step" | "open") && self.doing.lock().unwrap().is_none() {
            self.begin(tr("操控电脑", "Using this PC"))?;
        }
        // 剩下的四件要看得到窗口里有什么
        match op {
            "begin" => return self.begin(&a.text("title")).map(|_| json!({})),
            "find_app" => return apps::find(a),
            "open" => {
                // 接下来说的是新开的那个窗口
                _ = eye.as_mut().map(|e| e.last = None);
                return apps::open(job, a);
            }
            "stat" => return files::stat(a),
            "list" => return files::list(job, a),
            "find" => return files::find(job, a),
            "read" => return files::read(a),
            "file" => return files::change(job, a),
            "grep" => return files::grep(job, a),
            "run" => return run::run(self, job, a),
            "quiet" => return Ok(json!({ "ok": run::harmless(a) })),
            "task" => return run::task(self, a),
            "code" => return code::start(self, job, a),
            "look" | "aim" | "step" | "shot" => {}
            _ => return Err(bad(tr("这个版本的程序还不会做这件事，要更新一下。", "This version of the app cannot do that yet. It needs an update."))),
        }
        let eye = match eye {
            Some(e) => e,
            None => {
                // 系统刚开始准备这个的时候，偶尔会说不行，再问一次就好
                let first = Eye::new().or_else(|_| job.rest(300).and_then(|_| Eye::new()))?;
                eye.insert(first)
            }
        };
        let window = || a.get("window").map(|id| wins::Win::find(&id)?.open()).transpose();
        let front = || window()?.map_or_else(|| wins::top()?.open(), Ok);
        match op {
            "look" => eye.look(job, front()?, &a.text("find"), a.num("max") as usize),
            "aim" => eye.aim(job, a.get("ref").as_deref(), window()?),
            "shot" => screen::shot(job, eye, &front()?, a.num("w")),
            _ => act::step(job, eye, a),
        }
    }

    fn begin(self: &Arc<Self>, title: &str) -> Done<()> {
        let mut watch = self.watch.lock().unwrap();
        if self.live && watch.is_none() {
            let me = Arc::downgrade(self);
            // 看不到你有没有在用电脑，就不开始
            *watch = Some(Watch::start(self.hands.clone(), move || _ = me.upgrade().map(|h| h.halted("esc")))?);
        }
        *self.doing.lock().unwrap() = Some(title.into());
        (self.tell)(News::Doing(Some(title.into())));
        Ok(())
    }
    fn end(&self) {
        self.watch.lock().unwrap().take();
        if self.doing.lock().unwrap().take().is_some() {
            (self.tell)(News::Doing(None));
        }
    }

    /// 弹窗问坐在电脑前的人，最多等 60 秒
    fn ask(&self, job: &Job) -> Done {
        let agreed = self.agreed.lock().unwrap().take().is_some_and(|t| t.elapsed() < PATIENCE);
        if agreed || self.allow.load(SeqCst) {
            return Ok(json!({ "allowed": true }));
        }
        let (tx, rx) = channel();
        *self.answer.lock().unwrap() = Some(tx);
        (self.tell)(News::Ask(true));
        let start = Instant::now();
        let r = loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(yes) => break Ok(yes),
                Err(_) if start.elapsed() > PATIENCE => break Ok(false),
                Err(_) => {}
            }
            if let Err(e) = job.go() {
                break Err(e);
            }
        };
        self.answer.lock().unwrap().take();
        (self.tell)(News::Ask(false));
        Ok(json!({ "allowed": r? }))
    }
}

/// 告诉服务器做成了没有。一次没说到就再说一次
fn reply(client: &Client, said: &Value) {
    if client.call("POST", "/v1/pc/result", Some(said)).is_err() {
        std::thread::sleep(Duration::from_millis(500));
        _ = client.call("POST", "/v1/pc/result", Some(said));
    }
}

/// 正在做的这一件
pub struct Job<'a> {
    hub: &'a Hub,
    id: &'a str,
    stops: u64,
    end: Cell<Instant>,
    /// 要总开关开着才能做
    needs: Cell<bool>,
    /// 你正在用别的窗口：只做不用鼠标键盘、不换前面窗口的
    aside: Cell<bool>,
}
impl Job<'_> {
    fn server(&self) -> &str {
        &self.hub.client.server.url
    }
    /// 还能不能接着做
    fn go(&self) -> Done<()> {
        let h = self.hub;
        if *h.cancelled.lock().unwrap() == self.id {
            Err(trouble("cancel", ""))
        } else if h.halt.load(SeqCst) || h.stops.load(SeqCst) != self.stops {
            Err(trouble("stopped", tr("用户按了停。不要再动电脑，问问用户接下来怎么办。", "Stop was pressed. Leave the PC alone and ask what to do next.")))
        } else if self.needs.get() && !h.allow.load(SeqCst) {
            Err(trouble("off", tr("电脑上的「让它操控这台电脑」关着。", "“Let it use this PC” is off on the PC.")))
        } else if Instant::now() > self.end.get() {
            Err(trouble("time", tr("太久没做完，停下了。", "It took too long and was stopped.")))
        } else {
            Ok(())
        }
    }
    /// 等一会儿，中间随时能停
    fn rest(&self, ms: u64) -> Done<()> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            self.go()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(Duration::from_millis(30)));
        }
    }
    /// 等你松开正按着的键，最多等一会儿
    fn loose(&self) -> Done<()> {
        for _ in 0..50 {
            if !self.hub.hands.holding() {
                break;
            }
            self.rest(30)?;
        }
        self.go()
    }
    /// 轮到它动手了吗：等你停手两秒
    fn turn(&self) -> Done<()> {
        self.go()?;
        if !self.hub.hands.busy() {
            return Ok(());
        }
        let start = Instant::now();
        (self.hub.tell)(News::Paused(true));
        let r = loop {
            if !self.hub.hands.busy() {
                break Ok(());
            }
            if start.elapsed() > PATIENCE {
                break Err(trouble("user", tr("用户正在用电脑，等了一分钟也没停手。", "The PC was in use for more than a minute, so this step was not done.")));
            }
            // 等的时候不算在时间里
            self.end.set(self.end.get() + Duration::from_millis(50));
            if let Err(e) = self.rest(50) {
                break Err(e);
            }
        };
        (self.hub.tell)(News::Paused(false));
        r
    }
    /// 马上要动手了，再看一眼你有没有在用
    fn still(&self) -> Done<()> {
        self.go()?;
        if self.hub.hands.busy() && !self.aside.get() { Err(again()) } else { Ok(()) }
    }
}

pub(super) fn unbase64(s: &str) -> Vec<u8> {
    const ALL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let six: Vec<u32> = s.bytes().filter_map(|c| ALL.iter().position(|a| *a == c)).map(|i| i as u32).collect();
    let three = |g: &[u32]| {
        let n = g.iter().fold(0, |n, v| n << 6 | v) << (6 * (4 - g.len()));
        [(n >> 16) as u8, (n >> 8) as u8, n as u8].into_iter().take(g.len().saturating_sub(1)).collect::<Vec<_>>()
    };
    six.chunks(4).flat_map(three).collect()
}
fn base64(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_numbers() {
        for (a, b) in [("", ""), ("M", "TQ=="), ("Ma", "TWE="), ("Man", "TWFu"), ("你好", "5L2g5aW9")] {
            assert_eq!(base64(a.as_bytes()), b);
            assert_eq!(unbase64(b), a.as_bytes());
        }
    }

    #[test]
    fn arguments_come_in_all_shapes() {
        let a = Args(json!({ "text": 1500, "max": "80", "enter": "true", "ref": null, "name": "  ", "w": 900.0, "body": " \n" }));
        assert_eq!((a.text("text").as_str(), a.num("text"), a.num("max"), a.num("w"), a.yes("enter")), ("1500", 1500, 80, 900, true));
        assert_eq!((a.get("ref"), a.get("name"), a.get("没有"), a.num("没有")), (None, None, None, 0));
        assert_eq!(a.text("body"), " \n", "要写的字原样给");
        let o: Order = serde_json::from_str(r#"{"id":"j1","cancel":true}"#).unwrap();
        assert!(o.cancel && o.op.is_empty());
        assert!(serde_json::from_str::<Order>("").is_err(), "心跳是空行");
    }
}
