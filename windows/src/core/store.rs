//! 界面唯一的数据来源。每帧先调用 `poll`，然后只读 `state`、只调这里的方法；界面不直接碰网络。
//!
//! 所有方法都马上返回，网络在后台线程里跑，有结果时叫醒窗口。
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::client::{Client, Failure, Server, encode};
use super::lang::tr;
use super::live::{self, Frame, Input, Line, News, Order, Scene, Size, Wire};
use super::model::*;
use super::pc::{self, Hub, notices};
use super::system::{self, Owned};
use super::thanks::Thanks;
use super::update::{self, Update};
use super::voice::{self, Call};
use crate::tf;

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// 正在找或启动本机服务器
    Starting,
    /// 本机没有服务器，也没有配对过别处的。文字是原因
    Unpaired(String),
    Connecting,
    Online,
    Offline(String),
}

/// 要弹给用户看的一句话
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub title: String,
    pub text: String,
    pub error: bool,
    /// 该弹系统通知（窗口不在前面时），而不是窗口里的提示条
    pub system: bool,
    pub item_id: Option<String>,
}

/// 选好但还没发出去的文件
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub name: String,
    pub mime: String,
    pub path: PathBuf,
}

/// 一次性的后台操作进行到哪了
#[derive(Clone, Debug, PartialEq)]
pub enum Task<T> {
    Idle,
    Busy,
    Done(T),
    Failed(String),
}

impl<T> Task<T> {
    pub fn busy(&self) -> bool {
        matches!(self, Task::Busy)
    }
}

/// 设置页里正在填的 AI 信息
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiForm {
    pub preset: String,
    pub model: String,
    pub base_url: String,
    /// 空表示不改原来的密钥
    pub api_key: String,
    pub effort: String,
}

impl AiForm {
    fn json(&self) -> Value {
        let mut v = json!({ "preset": self.preset, "model": self.model, "baseUrl": self.base_url, "effort": self.effort });
        if !self.api_key.is_empty() {
            v["apiKey"] = json!(self.api_key);
        }
        v
    }
}

/// 给手机用的地址和配对码，10 分钟内有效
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct PairCode {
    pub url: String,
    pub code: String,
    /// 二维码，一行一个字符串，1 是黑的
    #[serde(default)]
    pub qr: Vec<String>,
}

/// 现在连的服务器是从哪来的
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// 这台电脑上的，没开着就能启动它
    Here,
    /// 配对过、存下来的
    Saved,
    /// 测试里直接给的
    Given,
}

/// 一张卡片上点过、还没有结果的几件事。做完一件再做下一件，快点几下也不会乱
struct Doing {
    flying: CardAction,
    next: VecDeque<CardAction>,
    /// 服务器最后给的样子，没做成就退回去
    real: Option<Card>,
}

enum Msg {
    Link(Link),
    /// 第几次找到的服务器。中途改连了别处的就不算
    Found(u64, Result<(Server, Option<Owned>, Place), String>),
    Paired(Result<Server, String>),
    /// 这台设备被取消了配对
    Removed(String),
    /// 这台电脑上的服务器连着几次没有回应
    Down,
    Revived(Option<(Server, Option<Owned>)>),
    State(Box<State>),
    Event(Box<Stamped>),
    Sent(String, Option<Failure>),
    Acted(String, Option<Failure>),
    /// 排着队的一件做完了
    Next(String, Option<Failure>),
    Older(Option<Page>),
    Hits(String, Task<Vec<Found>>),
    /// 时区没有告诉成，下次连上再说
    ZoneFailed,
    /// 权限没改成，原来是这一档
    ModeFailed(String),
    /// 请求有结果了：登录页的网址（不用登录就是 None），或者没连上的原因
    Connect(String, Result<Option<String>, (String, Option<String>)>),
    /// 它自己去连了，还没有结果
    Connecting(String),
    /// 数字是问的时候填的是第几版，改过以后才到的不算
    AiTest(u64, Task<AiTest>),
    AiSaved(u64, Task<()>),
    Account(Task<()>),
    Models(u64, Task<Vec<String>>),
    Own(Task<OwnFiles>),
    Update(Update),
    Library(Task<Vec<Entry>>),
    Learned(Task<usize>),
    Ideas(Task<Ideas>),
    Made(Task<Vec<Made>>),
    /// 要打开的做好的东西：编号、文件的编号，和结果
    Ready(String, String, Result<Opened, Failure>),
    Voices(Task<Voices>),
    /// 试听放完了，或者没放成。数字是第几次
    Sampled(u64, Task<()>),
    ServiceAdded(Result<Box<Connector>, String>),
    PairCode(Task<PairCode>),
    Devices(Vec<Device>),
    Image(String, Task<Vec<u8>>),
    /// 实时画面。数字是第几次连接，旧的不算；操作的结果不分第几次
    Live(u64, News),
    /// 操控这台电脑的线程说的
    Pc(pc::News),
    /// 通话的线程说的
    Voice(voice::News),
    /// 这张浏览器卡片过了一会儿也没有新的来顶替，真的去掉
    Gone(String),
    /// 对话里的文件下载好了
    File(String, Result<PathBuf, Failure>),
    Notice(Notice),
}

/// 做好的东西可以打开了
enum Opened {
    Link(String),
    File(PathBuf),
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// 「这台电脑」的连接器编号
pub const PC: &str = "pc";

/// 浏览器卡片挪了地方：服务器去掉旧的，在最下面加一条新的
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub old: String,
    pub new: String,
    /// 旧的排在第几条
    pub at: usize,
}

/// 正在看它的浏览器。离开那一页就整个丢掉，线程跟着停
#[derive(Default)]
pub struct Live {
    pub scene: Scene,
    pub frame: Option<Frame>,
    pub line: Line,
    /// 收到过几张画面
    pub frames: u64,
    /// 点了接管或交还，还没有结果
    pub asking: Option<Hand>,
    /// 是在这里接管的
    pub mine: bool,
    size: Size,
    wire: Option<Arc<Wire>>,
    orders: Option<Sender<Order>>,
    pipe: live::Pipe,
}

impl Live {
    fn stop(&mut self) {
        if let Some(w) = self.wire.take() {
            w.stop();
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 让它操控这台电脑
#[derive(Default)]
pub struct Pc {
    /// 总开关
    pub allow: bool,
    /// 在这台电脑上确认过 No rejection
    pub loose: bool,
    /// 正在问你同不同意
    pub asking: bool,
    /// 正在操作，和在办什么
    pub doing: Option<String>,
    /// 你在用电脑，它等着
    pub paused: bool,
    hub: Option<(Server, Arc<Hub>)>,
}

impl Drop for Pc {
    fn drop(&mut self) {
        if let Some((_, h)) = &self.hub {
            h.close();
        }
    }
}

/// 在浏览器里登录，等结果
struct Login {
    /// 点之前就连着的话，是什么时候连上的。变了才是这次连好的
    before: Option<Millis>,
    /// 服务器说过「正在连」。之后不再是「正在连」，就是有结果了
    begun: bool,
    /// 打开了网页，剩下的在那里做
    opened: bool,
}

#[derive(Clone)]
struct Post {
    tx: Sender<(u64, Msg)>,
    wake: Arc<Mutex<Wake>>,
    /// 是连着第几个服务器时发的。换了服务器，之前的都不算；0 是和服务器无关的
    era: u64,
}

impl Post {
    fn send(&self, m: Msg) {
        _ = self.tx.send((self.era, m));
        let w = self.wake.lock().unwrap().clone();
        w();
    }
    fn fail(&self, f: Failure) {
        self.send(Msg::Notice(Notice { title: String::new(), text: f.message, error: true, system: false, item_id: None }));
    }
    fn say(&self, text: &str) {
        self.send(Msg::Notice(Notice { title: String::new(), text: text.into(), error: false, system: false, item_id: None }));
    }
}

pub struct Store {
    pub state: State,
    pub link: Link,
    /// 已经拿到过一次数据，可以显示对话
    pub ready: bool,
    /// 还没被服务器确认的消息
    pub sending: HashSet<String>,
    /// 没发出去的消息，可以重发
    pub unsent: HashSet<String>,
    /// 刚点过、正在等服务器回应的卡片
    pub acting: HashSet<String>,
    /// 在这台电脑上点的连接：`Busy` 是还没有结果，`Failed` 里是原因，连好就没有了。
    /// 别的设备连到一半的不算，不能因此锁住这里的按钮
    pub connecting: HashMap<String, Task<()>>,
    pub ai_test: Task<AiTest>,
    pub ai_saved: Task<()>,
    /// 正在看、登录或者换用哪个账号
    pub account: Task<()>,
    pub models: Task<Vec<String>>,
    /// 可以选的声音
    pub voices: Task<Voices>,
    /// 资料库里的每一页，新的在前面。打开那一页才去取
    pub library: Task<Vec<Entry>>,
    /// 正在整理；好了是改了几页
    /// SOUL.md 和 MEMORY.md，打开看时才取
    pub own: Task<OwnFiles>,
    /// 有没有新版，下到哪了
    pub update: Update,
    updater: Option<Sender<()>>,
    lang_checked: bool,
    /// 用了多久，请没请过你点星。测试里没有
    pub thanks: Option<Thanks>,
    pub learning: Task<usize>,
    /// 「点子」页。打开那一页才去取
    pub ideas: Task<Ideas>,
    /// 搜以前的对话找到的，和正在找的字
    pub found: Task<Vec<Found>>,
    finding: String,
    /// 它做过的东西，新的在前面。打开那一页才去取
    pub made: Task<Vec<Made>>,
    /// 做好的东西里，已经删掉了的
    pub deleted: HashSet<String>,
    /// 下载到哪了，按文件的编号
    saved: HashMap<String, PathBuf>,
    /// 正在试听
    pub sample: Task<()>,
    sampling: Arc<std::sync::atomic::AtomicU64>,
    /// 成功时是新连接器的 id
    pub service_added: Task<String>,
    pub pairing: Task<()>,
    /// 被别的设备取消了配对，或者令牌不对了
    pub removed: bool,
    pub pair_code: Task<PairCode>,
    /// 配对过的设备，打开设置页时取一次
    pub devices: Vec<Device>,
    /// 要弹的提示，界面取走后清空
    pub notices: Vec<Notice>,
    /// 要在浏览器里打开的网址（登录页），界面取走后用 `ui.open_url` 打开
    pub open_urls: Vec<String>,
    /// 哪个服务的哪一格填错了
    pub wrong: Option<(String, String)>,
    /// 正在下载的文件
    pub fetching: HashSet<String>,
    /// 下载好、要打开的文件，界面取走
    pub open_files: Vec<PathBuf>,
    /// 它做好的、要打开的文件，界面取走
    pub open_made: Vec<PathBuf>,
    /// 做好的东西下载到哪个文件夹。没有写就是系统的「下载」
    pub downloads: Option<PathBuf>,
    /// 从哪里看电脑上的通知，测试里换成编的
    pub toasts: Option<notices::Source>,
    /// 每来一条新消息加一，界面用来决定要不要滚到底
    pub arrivals: u64,
    /// 从上面挪到最下面的浏览器卡片，界面取走
    pub moved: Vec<Moved>,
    /// 正在看的实时画面
    pub live: Option<Live>,
    /// 从网页里复制的字，界面放进剪贴板
    pub copied: Option<String>,
    pub pc: Pc,
    /// 正在和它说话
    pub talk: Option<Call>,
    /// 它正用你的电脑替你打电话。结束了还留一会儿，好让你看到最后一句
    pub bridge: Option<Call>,
    /// 没有虚拟声卡，要带着装
    pub no_cable: bool,

    server: Option<Server>,
    place: Place,
    owned: Option<Owned>,
    /// 正在把这台电脑上的服务器重新启动
    reviving: bool,
    post: Post,
    rx: Receiver<(u64, Msg)>,
    /// 第几个服务器、第几次找
    era: u64,
    search: u64,
    images: HashMap<String, Task<Vec<u8>>>,
    /// 没取到的是什么时候。常常只是断网了一下，过一会儿再取
    missed: HashMap<String, Instant>,
    logins: HashMap<String, Login>,
    drafts: HashMap<String, (String, Vec<Draft>, bool)>,
    generation: Arc<AtomicU64>,
    /// 实时画面连了几次
    lives: u64,
    /// 刚被去掉的浏览器卡片，多半马上有一张新的在最下面顶替它
    going: Option<String>,
    doing: HashMap<String, Doing>,
    loading_older: bool,
    older_failed: Option<Instant>,
    /// 设置里填的 AI 是第几版
    test_no: u64,
    models_no: u64,
    /// 服务器的钟：它说是几点，是什么时候说的
    clock: Option<(Millis, Instant)>,
    /// 上次和服务器对过的时区
    zone: Option<String>,
    /// 没有服务器，只看样子（测试和预览）
    offline: bool,
    /// 把配对过的服务器记在这台电脑上。测试里不记
    keep: bool,
}

impl Store {
    /// `wake` 在后台有新东西时被调用，传 `ui.waker()` 的 `wake`
    pub fn new() -> Self {
        let mut s = Self::empty(false);
        s.keep = true;
        s.thanks = Some(Thanks::load());
        if update::can() && let Some(from) = update::Source::official() {
            let post = s.post.clone();
            s.update = Update::Idle;
            s.updater = Some(update::watch(from, move |u| post.send(Msg::Update(u))));
        }
        s.find_server();
        s
    }

    /// 直接连指定的服务器，给测试用
    pub fn with_server(server: Server) -> Self {
        let mut s = Self::empty(false);
        s.link = Link::Connecting;
        s.server = Some(server);
        s.downloads = Some(std::env::temp_dir().join("PersonalAgent").join("downloads"));
        s.sync();
        s
    }

    /// 用 shared/fixtures 里的假数据，不联网。界面是英文时用英文的那份
    pub fn preview() -> Self {
        let mut s = Self::empty(true);
        let sample = super::lang::tr(include_str!("../../../shared/fixtures/state.json"), include_str!("../../../shared/fixtures/state.en.json"));
        s.state = serde_json::from_str(sample).expect("样例数据");
        s.link = Link::Online;
        s.ready = true;
        s
    }

    fn empty(offline: bool) -> Self {
        let (tx, rx) = channel();
        Store {
            state: State::default(),
            link: Link::Starting,
            ready: false,
            sending: HashSet::new(),
            unsent: HashSet::new(),
            acting: HashSet::new(),
            connecting: HashMap::new(),
            ai_test: Task::Idle,
            ai_saved: Task::Idle,
            account: Task::Idle,
            models: Task::Idle,
            voices: Task::Idle,
            library: Task::Idle,
            learning: Task::Idle,
            own: Task::Idle,
            update: Update::Off,
            updater: None,
            lang_checked: false,
            thanks: None,
            ideas: Task::Idle,
            found: Task::Idle,
            finding: String::new(),
            made: Task::Idle,
            deleted: HashSet::new(),
            saved: HashMap::new(),
            sample: Task::Idle,
            sampling: Default::default(),
            service_added: Task::Idle,
            pairing: Task::Idle,
            removed: false,
            pair_code: Task::Idle,
            devices: Vec::new(),
            notices: Vec::new(),
            open_urls: Vec::new(),
            wrong: None,
            fetching: HashSet::new(),
            open_files: Vec::new(),
            open_made: Vec::new(),
            downloads: None,
            toasts: None,
            arrivals: 0,
            moved: Vec::new(),
            live: None,
            copied: None,
            pc: Pc::default(),
            talk: None,
            bridge: None,
            no_cable: false,
            server: None,
            place: Place::Given,
            owned: None,
            reviving: false,
            post: Post { tx, wake: Arc::new(Mutex::new(Arc::new(|| {}))), era: 0 },
            rx,
            era: 1,
            search: 0,
            images: HashMap::new(),
            missed: HashMap::new(),
            logins: HashMap::new(),
            drafts: HashMap::new(),
            generation: Arc::new(AtomicU64::new(0)),
            lives: 0,
            going: None,
            doing: HashMap::new(),
            loading_older: false,
            older_failed: None,
            test_no: 0,
            models_no: 0,
            clock: None,
            zone: None,
            offline,
            keep: false,
        }
    }

    /// 窗口准备好以后设置一次：`store.on_news(move || waker.wake())`
    pub fn on_news(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.post.wake.lock().unwrap() = Arc::new(f);
    }

    /// 每帧最前面调用，把后台的新消息收进来。返回有没有变化
    pub fn poll(&mut self) -> bool {
        let mut any = false;
        while let Ok((era, m)) = self.rx.try_recv() {
            any = true;
            if era == 0 || era == self.era {
                self.take(m);
            }
        }
        any
    }

    // ---------- 读 ----------

    pub fn connector(&self, id: &str) -> Option<&Connector> {
        self.state.connectors.iter().find(|c| c.id == id)
    }
    pub fn reminder(&self, id: &str) -> Option<&Reminder> {
        self.state.reminders.iter().find(|r| r.id == id)
    }
    pub fn goal(&self, id: &str) -> Option<&Goal> {
        self.state.goals.iter().find(|g| g.id == id)
    }
    /// 显示用的名字，没取名时叫「Agent」
    pub fn display_name(&self) -> &str {
        if self.state.persona.name.is_empty() { "OpenSync" } else { &self.state.persona.name }
    }
    /// 建议回答只在最后一条是它说的话、而且没有在忙的时候显示
    pub fn active_replies(&self) -> Option<(&str, &[String])> {
        if self.state.run.busy() {
            return None;
        }
        let last = self.state.items.iter().rev().find(|i| i.kind != ItemKind::Card)?;
        (last.kind == ItemKind::Agent && !last.replies.is_empty()).then_some((last.id.as_str(), &last.replies[..]))
    }
    /// 有连接过期了
    pub fn needs_attention(&self) -> bool {
        self.state.connectors.iter().any(|c| c.status == ConnectorStatus::Expired)
    }
    /// 头像或附件的原始内容。第一次调用时开始下载，之后每帧再问，取到后返回
    pub fn image(&mut self, path: &str) -> Option<&[u8]> {
        if self.missed.get(path).is_some_and(|t| t.elapsed() > Duration::from_secs(30)) {
            self.missed.remove(path);
            self.images.remove(path);
        }
        if !self.images.contains_key(path) {
            self.images.insert(path.to_string(), Task::Busy);
            let p = path.to_string();
            self.background(move |c, post| {
                let d = c.call("GET", &p, None).map_or_else(|e| Task::Failed(e.message), Task::Done);
                post.send(Msg::Image(p, d));
            });
        }
        if let Some(Task::Done(d)) = self.images.get(path) { Some(d) } else { None }
    }
    /// 测试用：当成已经取到了
    #[doc(hidden)]
    pub fn put_image(&mut self, path: &str, bytes: Vec<u8>) {
        self.images.insert(path.into(), Task::Done(bytes));
    }
    /// 取过了，但是没有取到
    pub fn no_image(&self, path: &str) -> bool {
        matches!(self.images.get(path), Some(Task::Failed(_)))
    }
    /// 换掉了，不用再留着
    pub fn drop_image(&mut self, path: &str) {
        self.images.remove(path);
    }
    /// 把对话里的文件下载到临时文件夹，好了以后出现在 `open_files`
    pub fn open_file(&mut self, f: &FileRef) {
        if !self.fetching.insert(f.id.clone()) {
            return;
        }
        let f = f.clone();
        self.background(move |c, post| {
            let folder = std::env::temp_dir().join("PersonalAgent").join(plain_name(&f.id));
            let file = folder.join(plain_name(&f.name));
            let got = if file.exists() {
                Ok(file)
            } else {
                c.patient().raw("GET", &f.url, None, "").and_then(|d| {
                    std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&file, d)).map_err(|_| Failure::new("file", tr("文件存不下来，看看磁盘满了没有。", "The file could not be saved. Check that the disk is not full.")))?;
                    Ok(file)
                })
            };
            post.send(Msg::File(f.id, got));
        });
    }

    pub fn server_url(&self) -> &str {
        self.server.as_ref().map_or("", |s| &s.url)
    }
    /// 连的是配对过的别处的服务器
    pub fn elsewhere(&self) -> bool {
        self.place == Place::Saved
    }
    /// 服务器那边现在几点。倒计时要按它的钟，两边差几秒是常事
    pub fn server_now(&self) -> Millis {
        self.clock.map_or_else(system::now_ms, |(t, at)| t + at.elapsed().as_millis() as f64)
    }

    // ---------- 连接服务器 ----------

    /// 重新找服务器：先用配对过的，再找本机的
    pub fn find_server(&mut self) {
        self.link = Link::Starting;
        self.removed = false;
        self.search += 1;
        let (n, post) = (self.search, self.post.clone());
        std::thread::spawn(move || {
            post.send(Msg::Found(n, match system::load_server() {
                Some(s) => Ok((s, None, Place::Saved)),
                None => system::find_or_start().map(|(s, o)| (s, o, Place::Here)),
            }))
        });
    }

    fn remember(&self, s: Option<&Server>) {
        if self.keep {
            system::save_server(s);
        }
    }

    /// 连上这一个。换成了另一个的话，原来那个的东西都不留
    fn join(&mut self, s: Server, owned: Option<Owned>, place: Place) {
        if self.server.as_ref().is_some_and(|x| x.url != s.url) {
            self.forget();
        }
        self.link = Link::Connecting;
        self.server = Some(s);
        (self.owned, self.place) = (owned, place);
        self.removed = false;
        self.zone = if self.keep { system::load_zone(self.server_url()) } else { None };
        self.images.clear();
        self.sync();
        if self.keep {
            self.pc.allow = system::load_pc(self.server_url());
            self.pc.loose = system::load_loose(self.server_url());
            self.control(true);
        }
    }

    /// 和现在的服务器断开，它那边的东西一样都不留在这里
    fn forget(&mut self) {
        self.era += 1;
        self.generation.fetch_add(1, Relaxed);
        (self.ready, self.reviving, self.loading_older) = (false, false, false);
        self.state = State::default();
        (self.server, self.owned, self.wrong, self.clock, self.zone, self.older_failed) = (None, None, None, None, None, None);
        for s in [&mut self.sending, &mut self.unsent, &mut self.acting, &mut self.fetching] {
            s.clear();
        }
        self.doing.clear();
        self.connecting.clear();
        self.logins.clear();
        self.drafts.clear();
        self.images.clear();
        self.devices.clear();
        self.moved.clear();
        (self.going, self.live, self.pc) = (None, None, Pc::default());
        (self.talk, self.bridge) = (None, None);
        (self.service_added, self.pair_code) = (Task::Idle, Task::Idle);
        (self.library, self.learning) = (Task::Idle, Task::Idle);
        (self.ideas, self.made) = (Task::Idle, Task::Idle);
        self.deleted.clear();
        self.saved.clear();
        self.forget_test();
        self.forget_models();
    }

    /// 连接别处的服务器
    pub fn pair(&mut self, address: &str, code: &str) {
        self.pairing = Task::Busy;
        let (a, c, post) = (address.to_string(), code.to_string(), self.post.clone());
        std::thread::spawn(move || post.send(Msg::Paired(Client::pair(&a, &c).map_err(|e| e.message))));
    }

    /// 忘掉别处的服务器，改回本机
    pub fn unpair(&mut self) {
        self.remember(None);
        self.forget();
        self.find_server();
    }

    fn sync(&mut self) {
        let Some(server) = self.server.clone() else { return };
        let mine = self.generation.fetch_add(1, Relaxed) + 1;
        let (generation, post, place) = (self.generation.clone(), self.mine(), self.place);
        std::thread::spawn(move || {
            let client = Client::new(server);
            let current = || generation.load(Relaxed) == mine;
            // 收到过的最后一条。断线后从它接着听，中间到点的提醒才不会漏；None 是要重新取整个状态
            let mut seq = None;
            let (mut wait, mut down) = (500, 0);
            while current() {
                let mut open = false;
                let r = match seq {
                    None => client.get::<State>("/v1/state").map(|s| {
                        seq = Some(s.seq);
                        if current() {
                            post.send(Msg::State(Box::new(s)));
                        }
                    }),
                    Some(from) => {
                        let (mut last, mut gap) = (from, false);
                        let up = || {
                            open = true;
                            if current() {
                                post.send(Msg::Link(Link::Online));
                            }
                        };
                        let r = client.events(from, up, |e| {
                            let Some(e) = e else { return current() };
                            // 漏了事件，或者服务器要求重取
                            gap = e.seq > last + 1 || matches!(e.event, Event::Reset);
                            if gap || !current() {
                                return false;
                            }
                            if e.seq > last {
                                last = e.seq;
                                post.send(Msg::Event(Box::new(e)));
                            }
                            true
                        });
                        seq = (!gap).then_some(last);
                        if gap { Ok(()) } else { r.and(Err(Failure::new("closed", ""))) }
                    }
                };
                if !current() {
                    return;
                }
                if open {
                    (wait, down) = (500, 0);
                }
                match r {
                    Ok(()) => continue,
                    Err(e) if e.code == "auth" => return post.send(Msg::Removed(e.message)),
                    // 听到一半断的，先接一次，接不上再说断线了
                    Err(_) if open => {}
                    Err(e) => {
                        post.send(Msg::Link(Link::Offline(e.message)));
                        down += 1;
                        if place == Place::Here && down % 4 == 3 {
                            post.send(Msg::Down);
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(wait));
                wait = (wait * 2).min(15_000);
            }
        });
    }

    // ---------- 对话 ----------

    /// 发消息：先显示，再上传。`from_reply` 表示点的是建议回答
    pub fn send(&mut self, text: &str, files: Vec<Draft>, from_reply: bool) {
        let text = text.trim();
        if text.is_empty() && files.is_empty() {
            return;
        }
        let id = new_id();
        self.state.items.push(Item {
            id: id.clone(),
            at: system::now_ms(),
            kind: ItemKind::User,
            text: text.into(),
            files: vec![],
            streaming: false,
            replies: vec![],
            event: None,
            error: None,
            card: None,
            voice: false,
        });
        self.arrivals += 1;
        self.deliver(id, text.to_string(), files, from_reply);
    }

    fn deliver(&mut self, id: String, text: String, files: Vec<Draft>, from_reply: bool) {
        if self.offline {
            return;
        }
        self.unsent.remove(&id);
        self.sending.insert(id.clone());
        self.drafts.insert(id.clone(), (text.clone(), files.clone(), from_reply));
        self.background(move |c, post| {
            // 传大文件，一分钟常常不够
            let slow = c.clone().patient();
            let upload = |f: &Draft| -> Result<String, Failure> {
                let d = std::fs::read(&f.path).map_err(|_| Failure::new("file", tf!("读不了「{}」。", "“{}” could not be read.", f.name)))?;
                let path = format!("/v1/files?name={}&mime={}", encode(&f.name), encode(&f.mime));
                let r: FileRef = serde_json::from_slice(&slow.raw("POST", &path, Some(&d), &f.mime)?).map_err(|_| Failure::new("file", tr("没有传上去。", "The file was not uploaded.")))?;
                Ok(r.id)
            };
            let r = files.iter().map(upload).collect::<Result<Vec<_>, _>>().and_then(|ids| {
                c.call("POST", "/v1/messages", Some(&json!({ "id": id, "text": text, "files": ids, "fromReply": from_reply })))
            });
            post.send(Msg::Sent(id, r.err()));
        });
    }

    pub fn resend(&mut self, id: &str) {
        if let Some((t, f, r)) = self.drafts.get(id).cloned() {
            self.deliver(id.to_string(), t, f, r);
        }
    }

    pub fn stop_run(&self) {
        self.fire("POST", "/v1/run/stop", None);
    }
    pub fn retry(&self, id: &str) {
        self.fire("POST", &format!("/v1/items/{id}/retry"), None);
    }

    pub fn act(&mut self, id: &str, action: CardAction) {
        let card = self.state.items.iter_mut().find(|i| i.id == id).and_then(|i| i.card.as_mut());
        let real = card.as_deref().cloned();
        // 数量和开关先在本地变，不等服务器
        if let Some(c) = card {
            foresee(c, &action);
        }
        if self.offline {
            return;
        }
        let small = matches!(action, CardAction::Qty { .. } | CardAction::Share { .. });
        if !small {
            self.acting.insert(id.into());
        }
        // 改数量、开关和接着的「确认」有先后，要排队；撤销、挂断这些不能等
        if !small && !matches!(action, CardAction::Confirm | CardAction::Call) {
            let id = id.to_string();
            return self.background(move |c, post| {
                let r = c.call("POST", &format!("/v1/items/{id}/action"), serde_json::to_value(&action).ok().as_ref());
                post.send(Msg::Acted(id, r.err()));
            });
        }
        if let Some(d) = self.doing.get_mut(id) {
            // 同一行改了好几次，只要最后一次
            d.next.retain(|a| !matches!((a, &action), (CardAction::Qty { id: x, .. }, CardAction::Qty { id: y, .. }) | (CardAction::Share { id: x, .. }, CardAction::Share { id: y, .. }) if x == y));
            d.next.push_back(action);
        } else {
            self.doing.insert(id.into(), Doing { flying: action.clone(), next: VecDeque::new(), real });
            self.send_next(id.into(), action);
        }
    }

    fn send_next(&self, id: String, action: CardAction) {
        self.background(move |c, post| {
            let r = c.call("POST", &format!("/v1/items/{id}/action"), serde_json::to_value(&action).ok().as_ref());
            post.send(Msg::Next(id, r.err()));
        });
    }

    /// 再往前取一页。没有了，或者现在取不到，返回 false
    pub fn load_older(&mut self) -> bool {
        let Some(first) = self.state.items.first().map(|i| i.id.clone()) else { return false };
        // 刚失败过就等一会儿，不能每一帧都去试
        let rest = self.older_failed.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        if self.offline || !self.state.has_more || self.link != Link::Online || rest {
            return false;
        }
        if !std::mem::replace(&mut self.loading_older, true) {
            self.background(move |c, post| post.send(Msg::Older(c.get(&format!("/v1/items?before={first}")).ok())));
        }
        true
    }

    /// 搜以前的对话。结果在 `found`；打字时一直叫，只有最后一次的算数
    pub fn find(&mut self, words: &str) {
        self.finding = words.trim().to_string();
        if self.finding.is_empty() {
            self.found = Task::Idle;
            return;
        }
        if self.offline {
            let all: Vec<String> = self.finding.to_lowercase().split_whitespace().map(str::to_string).collect();
            let hit = |t: &str| all.iter().all(|w| t.to_lowercase().contains(w));
            self.found = Task::Done(self.state.items.iter().rev().filter(|i| !i.text.is_empty() && hit(&i.text)).map(|i| Found { id: i.id.clone(), at: i.at, mine: i.kind == ItemKind::User, text: i.text.replace('*', "").replace('\n', " ") }).collect());
            return;
        }
        // 上次找到的先留着，不闪；上次是空的就不能留，会以为这次也没有
        if !matches!(&self.found, Task::Done(l) if !l.is_empty()) {
            self.found = Task::Busy;
        }
        let q = self.finding.clone();
        self.background(move |c, post| {
            #[derive(serde::Deserialize)]
            struct All {
                found: Vec<Found>,
            }
            let r = c.get::<All>(&format!("/v1/items/search?q={}", crate::core::client::encode(&q)));
            post.send(Msg::Hits(q, match r {
                Ok(a) => Task::Done(a.found),
                Err(e) => Task::Failed(if e.missing() { tr("服务器是旧的版本，还不能搜。", "The server is an older version that cannot search yet.").into() } else { e.message }),
            }));
        });
    }

    // ---------- 连接器 ----------

    /// 开始连接。需要登录时登录页的网址会出现在 `open_urls`；进度看 `connecting[id]`。
    /// 加权限时服务一直是「已连接」，所以不能看状态判断连好没有
    pub fn connect(&mut self, id: &str, granted: Vec<String>, fields: HashMap<String, String>) {
        self.link(id, json!({ "granted": granted, "fields": fields }));
    }
    /// 你点了「同意」：它去对方网站把要的弄好，自己连上。做到哪了会在对话里说
    pub fn connect_itself(&mut self, id: &str, granted: Vec<String>) {
        self.link(id, json!({ "granted": granted, "auto": true }));
    }
    fn link(&mut self, id: &str, body: Value) {
        // 坐在这台电脑前点了「连接」，就是同意，不用再弹窗问一遍
        if let (PC, Some((_, h))) = (id, &self.pc.hub) {
            h.agree();
        }
        self.connecting.insert(id.into(), Task::Busy);
        self.wrong = None;
        self.logins.insert(id.into(), Login { before: self.connector(id).filter(|c| c.status == ConnectorStatus::On).and_then(|c| c.since), begun: false, opened: false });
        let id = id.to_string();
        self.background(move |c, post| {
            match c.send::<ConnectResult>("POST", &format!("/v1/connectors/{id}/connect"), &body) {
                Ok(r) if r.ok && r.auth_url.is_none() && r.status == "connecting" => post.send(Msg::Connecting(id)),
                Ok(r) if r.ok => post.send(Msg::Connect(id, Ok(r.auth_url))),
                Ok(r) => post.send(Msg::Connect(id, Err((r.error.unwrap_or_else(|| tr("没有连上，再试一次。", "It did not connect. Try again.").into()), r.field)))),
                Err(e) => post.send(Msg::Connect(id, Err((e.message, None)))),
            }
        });
    }

    /// 正在打开的网页里登录
    pub fn in_browser(&self, id: &str) -> bool {
        self.logins.get(id).is_some_and(|l| l.opened)
    }
    /// 放弃这次授权
    pub fn cancel_connect(&mut self, id: &str) {
        self.connecting.remove(id);
        self.logins.remove(id);
        self.fire("POST", &format!("/v1/connectors/{id}/cancel"), None);
    }
    pub fn disconnect(&self, id: &str) {
        self.fire("POST", &format!("/v1/connectors/{id}/disconnect"), None);
    }
    /// 例如 `json!({ "ask": "always" })`，可以有 granted、ask、events
    pub fn update_connector(&self, id: &str, change: Value) {
        self.fire("PATCH", &format!("/v1/connectors/{id}"), Some(change));
    }
    pub fn add_service(&mut self, name: &str, url: &str, token: &str) {
        self.service_added = Task::Busy;
        let mut b = json!({ "name": name, "url": url });
        if !token.is_empty() {
            b["token"] = json!(token);
        }
        self.background(move |c, post| {
            post.send(Msg::ServiceAdded(c.send("POST", "/v1/connectors", &b).map_err(|e| e.message)))
        });
    }
    pub fn remove_service(&self, id: &str) {
        self.fire("DELETE", &format!("/v1/connectors/{id}"), None);
    }

    // ---------- 提醒、记忆、权限 ----------

    pub fn add_reminder(&self, text: &str, at: Millis, repeat: Option<Repeat>) {
        self.fire("POST", "/v1/reminders", Some(json!({ "text": text, "at": at, "repeat": repeat })));
    }
    /// 可以有 text、at、repeat（或 null）、paused
    pub fn update_reminder(&self, id: &str, change: Value) {
        self.fire("PATCH", &format!("/v1/reminders/{id}"), Some(change));
    }
    pub fn delete_reminder(&self, id: &str) {
        self.fire("DELETE", &format!("/v1/reminders/{id}"), None);
    }
    /// 改计划：可以有 title、aim、steps（要给全）、state
    pub fn update_goal(&self, id: &str, change: Value) {
        self.fire("PATCH", &format!("/v1/goals/{id}"), Some(change));
    }
    pub fn delete_goal(&self, id: &str) {
        self.fire("DELETE", &format!("/v1/goals/{id}"), None);
    }
    pub fn add_memory(&self, text: &str) {
        self.fire("POST", "/v1/memories", Some(json!({ "text": text })));
    }
    pub fn update_memory(&self, id: &str, text: &str) {
        self.fire("PATCH", &format!("/v1/memories/{id}"), Some(json!({ "text": text })));
    }
    pub fn delete_memory(&self, id: &str) {
        self.fire("DELETE", &format!("/v1/memories/{id}"), None);
    }
    pub fn revoke_grant(&self, key: &str) {
        self.fire("DELETE", &format!("/v1/grants/{}", encode(key)), None);
    }

    // ---------- 设置 ----------

    /// 可以有 name、tone、callMe
    pub fn update_persona(&self, change: Value) {
        self.fire("PATCH", "/v1/persona", Some(change));
    }
    /// `None` 用回默认头像
    pub fn set_avatar(&self, file: Option<PathBuf>) {
        let Some(f) = file else { return self.fire("DELETE", "/v1/persona/avatar", None) };
        self.background(move |c, post| {
            let mime = mime_of(&f);
            let r = std::fs::read(&f)
                .map_err(|_| Failure::new("file", tr("这张图片读不了，换一张试试。", "This picture could not be read. Try another one.")))
                .and_then(|d| c.raw("POST", "/v1/persona/avatar", Some(&d), mime));
            if let Err(e) = r {
                post.fail(e);
            }
        });
    }
    /// 用一张现成的图当头像
    pub fn use_avatar(&self, jpg: &'static [u8]) {
        self.background(move |c, post| {
            if let Err(e) = c.raw("POST", "/v1/persona/avatar", Some(jpg), "image/jpeg") {
                post.fail(e);
            }
        });
    }
    pub fn update_prefs(&self, change: Value) {
        self.fire("PATCH", "/v1/prefs", Some(change));
    }
    /// 重新看这个程序的通知。名单要给全
    pub fn unmute(&mut self, app: &str) {
        self.state.prefs.mute.retain(|a| a != app);
        self.update_prefs(json!({ "mute": self.state.prefs.mute }));
    }
    pub fn set_demo(&self, on: bool) {
        self.fire("POST", "/v1/demo", Some(json!({ "on": on })));
    }
    pub fn load_devices(&self) {
        self.background(|c, post| {
            if let Ok(d) = devices(&c) {
                post.send(Msg::Devices(d));
            }
        });
    }
    /// 取消配对，那台设备马上就进不来了
    pub fn remove_device(&self, id: &str) {
        let path = format!("/v1/devices/{}", encode(id));
        self.background(move |c, post| match c.call("DELETE", &path, None).and_then(|_| devices(&c)) {
            Ok(d) => post.send(Msg::Devices(d)),
            Err(e) => post.fail(e),
        });
    }
    /// 要一个新的配对码，给手机用
    pub fn ask_pair_code(&mut self) {
        self.pair_code = Task::Busy;
        self.background(|c, post| {
            post.send(Msg::PairCode(match c.send("POST", "/v1/pair/code", &json!({})) {
                Ok(p) => Task::Done(p),
                Err(e) => Task::Failed(e.message),
            }))
        });
    }
    pub fn clear_chat(&self) {
        self.fire("POST", "/v1/reset", None);
    }
    /// 填的内容变了：正在测、正在存的结果说的是以前那一份，不要了
    pub fn forget_test(&mut self) {
        self.test_no += 1;
        (self.ai_test, self.ai_saved) = (Task::Idle, Task::Idle);
    }
    /// 换了服务商或者地址，模型列表也不一样了
    pub fn forget_models(&mut self) {
        self.models_no += 1;
        self.models = Task::Idle;
    }
    pub fn save_ai(&mut self, form: &AiForm) {
        self.ai_saved = Task::Busy;
        let (n, b) = (self.test_no, form.json());
        self.background(move |c, post| {
            post.send(Msg::AiSaved(n, match c.call("PUT", "/v1/ai", Some(&b)) {
                Ok(_) => Task::Done(()),
                Err(e) => Task::Failed(e.message),
            }))
        });
    }
    fn account_call(&mut self, method: &'static str, path: &'static str, b: Value) {
        if self.account.busy() {
            return;
        }
        self.account = Task::Busy;
        // 第一次要真的打开官方的程序，慢一些
        self.background(move |c, post| {
            post.send(Msg::Account(match c.patient().call(method, path, Some(&b)) {
                Ok(_) => Task::Done(()),
                Err(e) => Task::Failed(e.message),
            }))
        });
    }
    /// 看看电脑上装了哪几个官方程序、登录了没有
    pub fn look_accounts(&mut self) {
        // 没有连着服务器，或者还没更新的服务器，等不来
        if self.server.is_some() && !self.state.ai.accounts.is_empty() {
            self.account_call("POST", "/v1/ai/accounts", json!({}));
        }
    }
    pub fn login_account(&mut self, id: &str) {
        self.account_call("POST", "/v1/ai/login", json!({ "id": id }));
    }
    /// 聊天改用这个账号；`None` 是换回密钥
    pub fn use_account(&mut self, id: Option<&str>, model: Option<&str>, effort: Option<&str>) {
        let mut b = json!({ "id": id });
        for (k, v) in [("model", model), ("effort", effort)] {
            if let Some(v) = v {
                b[k] = v.into();
            }
        }
        self.account_call("PUT", "/v1/ai/account", b);
    }
    pub fn test_ai(&mut self, form: &AiForm) {
        self.ai_test = Task::Busy;
        let (n, b) = (self.test_no, form.json());
        self.background(move |c, post| {
            post.send(Msg::AiTest(n, match c.patient().send::<AiTest>("POST", "/v1/ai/test", &b) {
                Ok(r) => Task::Done(r),
                Err(e) => Task::Failed(e.message),
            }))
        });
    }
    pub fn list_models(&mut self, form: &AiForm) {
        #[derive(serde::Deserialize)]
        struct Reply {
            models: Vec<String>,
        }
        self.models = Task::Busy;
        let (n, b) = (self.models_no, form.json());
        self.background(move |c, post| {
            post.send(Msg::Models(n, match c.send::<Reply>("POST", "/v1/ai/models", &b) {
                Ok(r) => Task::Done(r.models),
                Err(e) => Task::Failed(e.message),
            }))
        });
    }

    /// 真的在用，不是截图和测试
    pub fn is_real(&self) -> bool {
        self.keep
    }
    /// 取资料库
    pub fn ask_library(&mut self) {
        // 没有连着服务器，等不来
        if self.server.is_none() {
            if !matches!(self.library, Task::Done(_)) {
                self.library = Task::Done(vec![]);
            }
            return;
        }
        if !matches!(self.library, Task::Done(_)) {
            self.library = Task::Busy;
        }
        self.background(|c, post| {
            #[derive(serde::Deserialize)]
            struct All {
                pages: Vec<Entry>,
            }
            post.send(Msg::Library(match c.get::<All>("/v1/library") {
                Ok(v) => Task::Done(v.pages),
                Err(e) => Task::Failed(if e.missing() { tr("服务器是旧的版本，还没有资料库。", "The server is an older version without a library.").into() } else { e.message }),
            }))
        });
    }
    /// 把刚才聊的现在就整理进去
    pub fn learn(&mut self) {
        self.learning = Task::Busy;
        self.background(|c, post| {
            post.send(Msg::Learned(match c.call("POST", "/v1/library/learn", Some(&json!({}))) {
                Ok(b) => Task::Done(serde_json::from_slice::<Value>(&b).unwrap_or_default()["changed"].as_u64().unwrap_or(0) as usize),
                Err(e) => Task::Failed(e.message),
            }))
        });
    }
    /// 现在就看有没有新版
    pub fn check_update(&mut self) {
        if let Some(u) = &self.updater {
            self.update = Update::Checking;
            _ = u.send(());
        }
    }

    // ---------- 它自己的两个文件 ----------

    pub fn ask_own(&mut self) {
        if self.server.is_none() {
            // 只看样子的时候没有服务器，照手上的数据拼一份
            self.own = Task::Done(self.sample_own());
            return;
        }
        if !matches!(self.own, Task::Done(_)) {
            self.own = Task::Busy;
        }
        self.background(|c, post| post.send(Msg::Own(own(c.get("/v1/self")))));
    }
    /// 存一份。`was` 是打开时的样子：改的时候它又记了新的，也不会丢
    pub fn save_own(&mut self, which: OwnFile, text: String, was: String) {
        if self.server.is_none() {
            return;
        }
        let (path, now) = match which {
            OwnFile::Soul => ("/v1/self/soul", json!({ "text": text })),
            OwnFile::Memory => ("/v1/self/memory", json!({ "text": text, "was": was })),
        };
        self.background(move |c, post| match c.send("PUT", path, &now) {
            Ok(v) => post.send(Msg::Own(Task::Done(v))),
            Err(e) => post.fail(e),
        });
    }
    fn sample_own(&self) -> OwnFiles {
        let s = &self.state;
        let part = |head: &str, want: Option<&str>| {
            let list: Vec<String> = s.memories.iter().filter(|m| m.group.as_deref() == want).map(|m| format!("- {}", m.text)).collect();
            (!list.is_empty()).then(|| format!("\n\n## {head}\n{}", list.join("\n")))
        };
        let parts = [part(tr("关于你", "About you"), None), part(tr("喜好", "Preferences"), Some("likes")), part(tr("还没完的事", "Open items"), Some("open"))];
        let at = s.memories.iter().map(|m| m.at).fold(0.0, f64::max);
        OwnFiles { soul: s.soul.clone(), memory: FileText { text: format!("# MEMORY.md{}", parts.into_iter().flatten().collect::<String>()), at }, folder: String::new() }
    }

    /// 编号空着就是新的一页
    pub fn save_entry(&self, e: &Entry) {
        let b = json!({ "title": e.title.trim(), "text": e.text.trim(), "kind": e.kind });
        match e.id.as_str() {
            "" => self.fire("POST", "/v1/library", Some(b)),
            id => self.fire("PATCH", &format!("/v1/library/{id}"), Some(b)),
        }
    }
    pub fn delete_entry(&self, id: &str) {
        self.fire("DELETE", &format!("/v1/library/{id}"), None);
    }
    // ---------- 点子 ----------

    /// 取点子。太久没换过的，服务器会自己想新的
    pub fn ask_ideas(&mut self) {
        self.fetch_ideas("GET");
    }
    /// 换一批
    pub fn more_ideas(&mut self) {
        if let Task::Done(i) = &mut self.ideas {
            (i.making, i.error) = (true, None);
        }
        self.fetch_ideas("POST");
    }
    fn fetch_ideas(&mut self, method: &'static str) {
        if !matches!(self.ideas, Task::Done(_)) {
            // 没有连着服务器，等不来
            self.ideas = if self.server.is_some() { Task::Busy } else { Task::Done(Ideas::default()) };
        }
        self.background(move |c, post| {
            let r = c.call(method, "/v1/ideas", (method == "POST").then(|| json!({})).as_ref());
            post.send(Msg::Ideas(match r.map(|b| serde_json::from_slice(&b)) {
                Ok(Ok(v)) => Task::Done(v),
                Ok(Err(_)) => Task::Failed(tr("服务器的回复读不懂，可能客户端和服务器的版本不一样。", "The server sent something this version cannot read. The app and the server may be different versions.").into()),
                Err(e) => Task::Failed(if e.missing() { tr("服务器是旧的版本，还没有点子。", "The server is an older version without ideas.").into() } else { e.message }),
            }))
        });
    }
    /// 就做这个：服务器替你把话发出去，对话里那一条从事件来
    pub fn use_idea(&mut self, id: &str) {
        self.take_idea(id, "POST", "/use");
    }
    /// 不要这条
    pub fn drop_idea(&mut self, id: &str) {
        self.take_idea(id, "DELETE", "");
    }
    fn take_idea(&mut self, id: &str, method: &'static str, end: &str) {
        if let Task::Done(i) = &mut self.ideas {
            i.ideas.retain(|x| x.id != id);
        }
        let path = format!("/v1/ideas/{}{end}", encode(id));
        self.background(move |c, post| {
            if let Err(e) = c.call(method, &path, None) {
                post.fail(e);
                // 没做成，那一条还在
                if let Ok(v) = c.get("/v1/ideas") {
                    post.send(Msg::Ideas(Task::Done(v)));
                }
            }
        });
    }

    // ---------- 做好的东西 ----------

    pub fn ask_made(&mut self) {
        if !matches!(self.made, Task::Done(_)) {
            self.made = if self.server.is_some() { Task::Busy } else { Task::Done(vec![]) };
        }
        self.background(|c, post| {
            #[derive(serde::Deserialize)]
            struct All {
                #[serde(deserialize_with = "list")]
                made: Vec<Made>,
            }
            post.send(Msg::Made(match c.get::<All>("/v1/made") {
                Ok(v) => Task::Done(v.made),
                Err(e) => Task::Failed(if e.missing() { tr("服务器是旧的版本，还没有这一页。", "The server is an older version without this page.").into() } else { e.message }),
            }))
        });
    }
    pub fn delete_made(&self, id: &str) {
        self.fire("DELETE", &format!("/v1/made/{}", encode(id)), None);
    }
    /// 小工具的完整地址，在别的设备上也能打开
    pub fn made_link(&self, m: &Made) -> Option<String> {
        // 只接这个服务器自己的地址
        let link = m.link.as_deref().filter(|l| m.kind == MadeKind::App && l.starts_with('/') && !l.starts_with("//"))?;
        Some(format!("{}{link}", self.server_url().trim_end_matches('/')))
    }
    /// 下载过、现在还在的
    pub fn made_file(&self, m: &Made) -> Option<&PathBuf> {
        self.saved.get(&m.file.id)
    }
    pub fn opening(&self, m: &Made) -> bool {
        self.fetching.contains(&made_key(&m.id))
    }
    /// 小工具在浏览器里打开；别的下载到「下载」再打开
    pub fn open_made(&mut self, m: &Made) {
        if let Some(p) = self.saved.get(&m.file.id).filter(|p| p.exists()) {
            return self.open_made.push(p.clone());
        }
        let url = self.made_link(m);
        if self.server.is_none() || !self.fetching.insert(made_key(&m.id)) {
            return;
        }
        let (m, folder) = (m.clone(), self.downloads.clone());
        self.background(move |c, post| {
            let got = match (url, &m.link) {
                // 先看看还在不在，免得打开一页看不懂的错误
                (Some(url), Some(l)) => c.there(l).map(|_| Opened::Link(url)),
                _ => c.patient().raw("GET", &m.file.url, None, "").and_then(|d| {
                    let kept = folder.or_else(system::downloads).map(|f| system::keep_file(&f, &plain_name(&m.file.name), &d));
                    kept.and_then(|r| r.ok()).map(Opened::File).ok_or_else(|| Failure::new("file", tr("文件存不下来，看看磁盘满了没有。", "The file could not be saved. Check that the disk is not full.")))
                }),
            };
            post.send(Msg::Ready(m.id, m.file.id, got));
        });
    }

    /// 问有哪些声音
    pub fn ask_voices(&mut self) {
        if !matches!(self.voices, Task::Done(_)) {
            self.voices = Task::Busy;
        }
        self.background(|c, post| {
            post.send(Msg::Voices(match c.get("/v1/voices") {
                Ok(v) => Task::Done(v),
                Err(e) => Task::Failed(e.message),
            }))
        });
    }
    /// 用这个样子念一句听听。又点一次就停
    pub fn hear_voice(&mut self, look: Value) {
        use std::sync::atomic::Ordering::Relaxed;
        let n = self.sampling.fetch_add(1, Relaxed) + 1;
        if self.sample.busy() {
            self.sample = Task::Idle;
            return;
        }
        self.sample = Task::Busy;
        let (now, real) = (self.sampling.clone(), self.keep);
        self.background(move |c, post| {
            #[derive(serde::Deserialize)]
            struct Reply {
                pcm: String,
            }
            let on = || now.load(Relaxed) == n;
            post.send(Msg::Sampled(n, match c.send::<Reply>("POST", "/v1/voice/sample", &look) {
                Ok(r) => {
                    if real && on() {
                        voice::listen(&super::pc::unbase64(&r.pcm), on);
                    }
                    Task::Idle
                }
                Err(e) => Task::Failed(e.message),
            }));
        });
    }

    // ---------- 它自己的浏览器 ----------

    /// 它正在办的那张卡片
    pub fn browsing(&self) -> Option<(&str, &BrowserCard)> {
        let id = self.state.browser.item_id.as_deref()?;
        match &self.state.items.iter().rev().find(|i| i.id == id)?.card {
            Some(Card::Browser(b)) => Some((id, b)),
            _ => None,
        }
    }
    /// 它停在要你点头的那一步，审批卡片在对话里
    pub fn nodding(&self) -> bool {
        let Some(id) = self.state.run.waiting_item_id.as_deref() else { return false };
        self.browsing().is_some_and(|(_, b)| b.status == BrowserStatus::Working) && self.state.items.iter().rev().any(|i| i.id == id && matches!(i.card, Some(Card::Approval(_))))
    }
    /// 看实时画面，每帧都可以叫，换了大小就重新连。
    /// 浏览器没开着时不连：一连上服务器就会把它打开
    pub fn watch(&mut self, size: Size) {
        let user = self.state.browser.control == Hand::User;
        let on = self.link == Link::Online && self.state.browser.open;
        let (Some(server), post) = (self.server.clone(), self.mine()) else { return };
        let l = self.live.get_or_insert_default();
        let resized = std::mem::replace(&mut l.size, size) != size;
        if !on {
            if !self.state.browser.open {
                (l.frame, l.scene) = (None, Scene::default());
            }
            l.stop();
            l.line = if l.frame.is_some() { Line::Lost } else { Line::Connecting };
        } else if l.wire.is_none() || resized {
            l.stop();
            self.lives += 1;
            let n = self.lives;
            l.wire = Some(Wire::start(Client::new(server), size, l.pipe.clone(), move |m| post.send(Msg::Live(n, m))));
            // 网页也跟着排成这么大
            if resized && user && l.mine {
                self.order(Order::Hand(Hand::User, size));
            }
        }
    }
    /// 窗口收起来了，先不收画面
    pub fn pause(&mut self) {
        if let Some(l) = &mut self.live {
            l.stop();
        }
    }
    /// 不看了。在这里接管了、又没有事在等你的话，走的时候就还给它
    pub fn unwatch(&mut self) {
        let mine = self.state.browser.control == Hand::User && self.live.as_ref().is_some_and(|l| l.mine);
        if mine && self.browsing().is_none_or(|(_, b)| b.over()) {
            self.hand(Hand::Agent);
        }
        self.live = None;
    }
    /// 看不了的时候再试一次
    pub fn watch_again(&mut self) {
        if let Some(l) = &mut self.live {
            l.stop();
            l.line = Line::Connecting;
        }
    }
    /// 接管，或者交还给它
    pub fn hand(&mut self, to: Hand) {
        let Some(l) = &mut self.live else { return };
        l.asking = Some(to);
        l.mine = to == Hand::User;
        let size = l.size;
        self.order(Order::Hand(to, size));
    }
    /// 不用打开画面，直接在卡片上交还
    pub fn give_back(&self) {
        self.fire("POST", "/v1/browser/control", Some(json!({ "to": Hand::Agent })));
    }
    /// 在画面上点的、打的
    pub fn touch(&mut self, e: Input) {
        self.order(Order::Input(e));
    }
    /// 去这个网址，不是网址就去搜。没接管的话先接管
    pub fn browse(&mut self, url: &str) {
        if self.state.browser.control == Hand::Agent {
            self.hand(Hand::User);
        }
        self.touch(Input::Goto { url: url.into() });
    }
    /// 退出所有网站的登录
    pub fn forget_sites(&self) {
        self.background(|c, post| match c.call("POST", "/v1/browser/forget", None) {
            Ok(_) => post.say(tr("所有网站都退出登录了。", "Signed out of every site.")),
            Err(e) => post.fail(e),
        });
    }

    fn order(&mut self, o: Order) {
        let (Some(server), post) = (self.server.clone(), self.mine()) else { return };
        let Some(l) = &mut self.live else { return };
        let pipe = l.pipe.clone();
        let to = l.orders.get_or_insert_with(|| {
            let (tx, rx) = channel();
            std::thread::spawn(move || live::deliver(Client::new(server), rx, pipe, |m| post.send(Msg::Live(0, m))));
            tx
        });
        _ = to.send(o);
    }

    fn live_news(&mut self, n: u64, m: News) {
        let failed = match m {
            News::Browser(r) => {
                if let Some(l) = &mut self.live {
                    l.asking = None;
                }
                match r {
                    Ok(b) => return self.state.browser = b,
                    Err(e) => e,
                }
            }
            News::Failed(e) => e,
            News::Copied(s) => return self.copied = Some(s),
            _ if n != self.lives => return,
            m => {
                let Some(l) = &mut self.live else { return };
                match m {
                    News::Open => l.line = Line::Open,
                    News::Scene(s) => l.scene = s,
                    News::Frame => {
                        if let Some(f) = l.wire.as_ref().and_then(|w| w.take()) {
                            l.frame = Some(f);
                            l.frames += 1;
                        }
                    }
                    News::Lost => l.line = Line::Lost,
                    News::Closed => self.state.browser.open = false,
                    News::Refused(why) => l.line = Line::Refused(why),
                    _ => {}
                }
                return;
            }
        };
        self.post.fail(failed);
    }

    // ---------- 操控这台电脑 ----------

    /// 连上服务器，等它派事情来。`live` 是真的看着键盘鼠标，测试里不看
    pub fn control(&mut self, live: bool) {
        let Some(server) = self.server.clone() else { return };
        if self.pc.hub.as_ref().is_some_and(|(s, _)| *s == server) {
            return;
        }
        let (post, allow, loose) = (self.mine(), self.pc.allow, self.pc.loose);
        self.pc = Pc::default();
        (self.pc.allow, self.pc.loose) = (allow, loose);
        let hub = Hub::start(Client::new(server.clone()), allow, live, move |n| post.send(Msg::Pc(n)));
        hub.here(self.keep && system::load_here(self.server_url()));
        self.pc.hub = Some((server, hub));
        self.mind_mode();
        if live {
            self.toasts.get_or_insert_with(notices::Source::real);
        }
        self.mind_notices(false);
    }
    /// 连着「电脑通知」时才看电脑上的通知，断开就停。演示里的「已连接」不算
    fn mind_notices(&self, again: bool) {
        let on = !self.state.demo && self.connector("notices").is_some_and(|c| c.status == ConnectorStatus::On);
        if let Some((_, h)) = &self.pc.hub {
            h.notices(self.toasts.filter(|_| on), again);
        }
    }
    /// 拨总开关
    pub fn allow_pc(&mut self, on: bool) {
        self.pc.allow = on;
        if let Some((_, h)) = &self.pc.hub {
            h.set(on);
        }
        if self.keep {
            system::save_pc(self.server_url(), on);
        }
    }
    /// 事情在哪里做：auto 它看着办，cloud 云端，pc 这台电脑。选了后两种以外的，就是同意它在这台电脑的后台开浏览器
    pub fn work_at(&mut self, place: &str) {
        let here = place != "cloud";
        if let Some((_, h)) = &self.pc.hub {
            h.here(here);
        }
        if self.keep {
            system::save_here(self.server_url(), here);
        }
        self.state.prefs.place = place.into();
        self.update_prefs(json!({ "place": place }));
    }
    /// 换一档权限。选 open 就是在这台电脑上也确认了，围栏才跟着放行
    pub fn set_mode(&mut self, mode: &str) {
        self.pc.loose = mode == "open";
        if self.keep {
            system::save_loose(self.server_url(), self.pc.loose);
        }
        let old = std::mem::replace(&mut self.state.prefs.mode, mode.into());
        let b = json!({ "mode": mode });
        // 没改成就换回来：不能这里写着 Ask，服务器上还是 Full
        self.background(move |c, post| {
            if let Err(e) = c.call("PATCH", "/v1/prefs", Some(&b)) {
                post.send(Msg::ModeFailed(old));
                post.fail(e);
            }
        });
        self.mind_mode();
    }
    /// 围栏放不放行：选了 open，而且是在这台电脑上确认的。别处换成了别的档，这里的确认就作废
    fn mind_mode(&mut self) {
        if self.state.prefs.mode != "open" && !self.state.prefs.mode.is_empty() && std::mem::take(&mut self.pc.loose) && self.keep {
            system::save_loose(self.server_url(), false);
        }
        if let Some((_, h)) = &self.pc.hub {
            h.loose(self.pc.loose && self.state.prefs.mode == "open");
        }
    }
    /// 回答「让它操控这台电脑？」
    pub fn answer_pc(&mut self, yes: bool) {
        self.pc.asking = false;
        if let Some((_, h)) = &self.pc.hub {
            h.answer(yes);
        }
    }
    /// 停下，手上的也不做了
    pub fn stop_pc(&mut self) {
        match &self.pc.hub {
            Some((_, h)) if self.pc.doing.is_some() => h.stop(),
            // 在别的电脑上做，或者只是想停
            _ => self.stop_run(),
        }
    }

    /// 就当你碰了一下键盘鼠标，测试里用
    pub fn touch_pc(&self) {
        if let Some((_, h)) = &self.pc.hub {
            h.touch();
        }
    }

    fn pc_news(&mut self, n: pc::News) {
        match n {
            pc::News::Ask(on) => self.pc.asking = on,
            pc::News::Doing(what) => (self.pc.doing, self.pc.paused) = (what, false),
            pc::News::Paused(on) => self.pc.paused = on,
            pc::News::Allowed => self.allow_pc(true),
            pc::News::Call(id, op, args) => {
                let (real, tell) = (self.keep, self.tell());
                self.background(move |c, _| voice::bridge::job(c, &id, &op, args, real, tell));
            }
        }
    }

    // ---------- 通话 ----------

    fn tell(&self) -> voice::Tell {
        let post = Mutex::new(self.mine());
        Arc::new(move |n| post.lock().unwrap().send(Msg::Voice(n)))
    }
    /// 开始和它说话。能不能说先看 `state.ai.voice`
    pub fn start_talk(&mut self) {
        if let Some(server) = self.server.clone() {
            self.talk = Some(Call::talk(Client::new(server), self.keep, self.tell()));
        }
    }
    fn voice_news(&mut self, n: voice::News) {
        let over = |c: &mut Call| c.now().stage == voice::Stage::Over;
        match n {
            voice::News::Changed => {}
            // 麦克风和喇叭只有一套，和它说着的先挂断
            voice::News::Bridge(c) => (self.talk, self.bridge) = (None, Some(c)),
            voice::News::Unbridge(item) => _ = self.bridge.take_if(|c| !over(c) && c.bridge.as_ref().is_some_and(|b| b.item == item)),
            voice::News::NoCable => self.no_cable = true,
        }
        // 自己结束的，说一声为什么
        if let Some(why) = self.talk.take_if(over).and_then(|c| c.now().note()) {
            self.notices.push(Notice { title: String::new(), text: why, error: false, system: false, item_id: None });
        }
    }

    // ---------- 内部 ----------

    fn background(&self, f: impl FnOnce(Client, Post) + Send + 'static) {
        let (Some(server), post) = (self.server.clone(), self.mine()) else { return };
        std::thread::spawn(move || f(Client::new(server), post));
    }
    /// 换了服务器以后就作废的信箱
    fn mine(&self) -> Post {
        Post { era: self.era, ..self.post.clone() }
    }

    /// 服务器记的时区和这台电脑不一样就告诉它，「早上 8 点」才是这里的 8 点。
    /// 每次连上看一次；这里没变过就不再说，免得和另一个时区的设备来回改
    fn check_zone(&mut self) {
        let Some(z) = system::timezone().filter(|z| self.zone.as_ref() != Some(z)) else { return };
        if self.state.prefs.timezone != z {
            let b = json!({ "timezone": z });
            let (keep, url, said) = (self.keep, self.server_url().to_string(), z.clone());
            self.background(move |c, post| match c.call("PATCH", "/v1/prefs", Some(&b)) {
                Ok(_) if keep => system::save_zone(&url, &said),
                Ok(_) => {}
                Err(_) => post.send(Msg::ZoneFailed),
            });
        } else if self.keep {
            system::save_zone(self.server_url(), &z);
        }
        self.zone = Some(z);
    }

    /// 服务器自己也写字（卡片、提醒、错误），第一次连上时告诉它用哪种语言。已经有人定过的不改
    fn check_lang(&mut self) {
        // 这台电脑上的服务器跟着窗口走：自动选的结果变了，不能窗口中文、卡片英文。
        // 只在刚打开时看一次，之后在别的设备上换了就听那边的
        let first = !std::mem::replace(&mut self.lang_checked, true);
        let ours = first && super::lang::auto() && self.server_url().starts_with("http://127.0.0.1") && self.state.prefs.lang.as_deref() != Some(super::lang::code());
        if self.keep && (self.state.prefs.lang.is_none() || ours) {
            self.say_lang();
        }
    }
    /// 在设置里换了语言
    pub fn say_lang(&mut self) {
        self.state.prefs.lang = Some(super::lang::code().into());
        self.update_prefs(json!({ "lang": super::lang::code() }));
    }

    fn fire(&self, method: &'static str, path: &str, body: Option<Value>) {
        let path = path.to_string();
        self.background(move |c, post| {
            if let Err(e) = c.call(method, &path, body.as_ref()) {
                post.fail(e);
            }
        });
    }

    fn take(&mut self, m: Msg) {
        match m {
            Msg::Link(l) => {
                self.link = l;
                if self.link == Link::Online {
                    // 刚才断着，没取到的图现在就能取了
                    self.missed.clear();
                    self.images.retain(|_, d| !matches!(d, Task::Failed(_)));
                }
                if self.link == Link::Online && self.ready {
                    self.check_zone();
                    self.check_lang();
                }
            }
            Msg::Found(n, _) if n != self.search => {}
            Msg::Found(_, Ok((s, owned, place))) => self.join(s, owned, place),
            Msg::Found(_, Err(e)) => {
                self.forget();
                self.link = Link::Unpaired(e);
            }
            Msg::Paired(Ok(s)) => {
                let here = system::is_here(&s);
                self.remember((!here).then_some(&s));
                // 还在找的本机服务器不要了
                self.search += 1;
                self.pairing = Task::Done(());
                // 就是自己启动的那个，别把它停了
                let owned = self.owned.take().filter(|_| here);
                self.join(s, owned, if here { Place::Here } else { Place::Saved });
            }
            Msg::Paired(Err(e)) => self.pairing = Task::Failed(e),
            Msg::Removed(why) => {
                if self.place == Place::Saved {
                    self.remember(None);
                }
                self.forget();
                self.removed = true;
                self.link = Link::Unpaired(why);
            }
            Msg::Down => {
                if !std::mem::replace(&mut self.reviving, true) {
                    // 自己启动的那个没有回应了，先停掉才能再开
                    self.owned = None;
                    self.background(|_, post| post.send(Msg::Revived(system::find_or_start().ok())));
                }
            }
            Msg::Revived(found) => {
                self.reviving = false;
                if let Some((s, owned)) = found {
                    self.join(s, owned, Place::Here);
                }
            }
            Msg::ZoneFailed => self.zone = None,
            Msg::ModeFailed(old) => {
                self.state.prefs.mode = old;
                self.pc.loose = false;
                if self.keep {
                    system::save_loose(self.server_url(), false);
                }
                self.mind_mode();
            }
            Msg::State(mut s) => {
                // 还没发出去的消息留着
                let local = std::mem::take(&mut self.state.items);
                let waiting = |i: &Item| self.sending.contains(&i.id) || self.unsent.contains(&i.id);
                s.items.extend(local.into_iter().filter(waiting).filter(|i| !s.items.iter().any(|x| x.id == i.id)).collect::<Vec<_>>());
                // 其实已经收到了，只是回执没到
                for i in &s.items {
                    self.sending.remove(&i.id);
                    self.unsent.remove(&i.id);
                }
                self.state = *s;
                self.going = None;
                for i in &mut self.state.items {
                    hold(&mut self.doing, i);
                }
                self.clock = (self.state.now > 0.0).then(|| (self.state.now, Instant::now()));
                self.ready = true;
                self.arrivals += 1;
                self.settle();
                self.mind_notices(true);
                self.mind_mode();
            }
            Msg::Event(e) => {
                self.state.seq = e.seq;
                let about_login = matches!(e.event, Event::Connector { .. } | Event::Item { .. });
                let about_notices = matches!(e.event, Event::Connector { .. } | Event::ConnectorRemoved { .. } | Event::Demo { .. });
                self.event(e.event);
                if about_notices {
                    self.mind_notices(false);
                }
                if about_login {
                    self.settle();
                }
            }
            Msg::Sent(id, None) => {
                self.sending.remove(&id);
                self.drafts.remove(&id);
            }
            // 不在 sending 里，就是服务器已经收到了，只是回执没到
            Msg::Sent(id, Some(why)) => {
                if self.sending.remove(&id) {
                    self.unsent.insert(id);
                    self.post.fail(why);
                }
            }
            Msg::Acted(id, failed) => {
                self.acting.remove(&id);
                if let Some(e) = failed {
                    self.post.fail(e);
                }
            }
            Msg::Next(id, None) => {
                let next = self.doing.get_mut(&id).and_then(|d| d.next.pop_front().inspect(|a| d.flying = a.clone()));
                match next {
                    Some(a) => self.send_next(id, a),
                    None => {
                        self.doing.remove(&id);
                        self.acting.remove(&id);
                    }
                }
            }
            // 一件没做成，后面排着的也不做：数量不对时不能照样下单
            Msg::Next(id, Some(e)) => {
                self.acting.remove(&id);
                if let Some(d) = self.doing.remove(&id)
                    && let Some(i) = self.state.items.iter_mut().find(|i| i.id == id)
                {
                    i.card = d.real;
                }
                self.post.fail(e);
            }
            Msg::Hits(q, t) => {
                if q == self.finding {
                    self.found = t;
                }
            }
            Msg::Older(None) => (self.loading_older, self.older_failed) = (false, Some(Instant::now())),
            Msg::Older(Some(p)) => {
                self.loading_older = false;
                let have: HashSet<_> = self.state.items.iter().map(|i| i.id.clone()).collect();
                let mut items: Vec<_> = p.items.into_iter().filter(|i| !have.contains(&i.id)).collect();
                items.append(&mut self.state.items);
                self.state.items = items;
                self.state.has_more = p.has_more;
            }
            // 进度从推送里来，见 settle
            Msg::Connecting(id) => {
                // 推送可能先到，已经有结果了
                self.settle();
                if let Some(l) = self.logins.get_mut(&id) {
                    l.begun |= self.state.connectors.iter().any(|c| c.id == id && c.linking);
                }
            }
            // 等的时候点了取消，晚到的结果不要
            Msg::Connect(id, _) if !self.logins.contains_key(&id) => {}
            Msg::Connect(id, Ok(Some(url))) => {
                self.open_urls.push(url);
                _ = self.logins.get_mut(&id).map(|l| l.opened = true);
                self.settle();
            }
            Msg::Connect(id, Ok(None)) => {
                // 有几台电脑时，服务器问的可能是另一台
                if id == PC && self.pc.hub.is_some() && !self.pc.allow && !self.state.demo {
                    self.allow_pc(true);
                }
                self.finish_login(&id, None);
            }
            Msg::Connect(id, Err((why, field))) => {
                self.wrong = field.map(|f| (id.clone(), f));
                self.finish_login(&id, Some(why));
            }
            Msg::AiTest(n, t) => {
                if n == self.test_no {
                    self.ai_test = t;
                }
            }
            Msg::Account(t) => self.account = t,
            Msg::AiSaved(n, t) => {
                if n == self.test_no {
                    self.ai_saved = t;
                } else if let Task::Failed(why) = t {
                    self.post.fail(Failure::new("ai", why));
                }
            }
            Msg::Models(n, t) => {
                if n == self.models_no {
                    self.models = t;
                }
            }
            Msg::Voices(v) => self.voices = v,
            Msg::Library(v) => self.library = v,
            Msg::Own(v) => self.own = v,
            Msg::Update(v) => self.update = v,
            Msg::Learned(v) => self.learning = v,
            // 换一批没成，原来那些照样能用
            Msg::Ideas(Task::Failed(e)) if matches!(self.ideas, Task::Done(_)) => {
                if let Task::Done(i) = &mut self.ideas {
                    (i.making, i.error) = (false, Some(e));
                }
            }
            Msg::Ideas(v) => self.ideas = v,
            Msg::Made(v) => self.made = v,
            Msg::Ready(id, file, r) => {
                self.fetching.remove(&made_key(&id));
                match r {
                    Ok(Opened::Link(url)) => self.open_urls.push(url),
                    Ok(Opened::File(p)) => {
                        self.saved.insert(file, p.clone());
                        self.open_made.push(p);
                    }
                    Err(e) if e.missing() => self.made_gone(id),
                    Err(e) => self.post.fail(e),
                }
            }
            Msg::Sampled(n, t) => {
                if n == self.sampling.load(std::sync::atomic::Ordering::Relaxed) {
                    self.sample = t;
                }
            }
            Msg::ServiceAdded(Ok(c)) => {
                // 推送来的那一条可能还没到，先放进去，下一步才找得到它
                self.service_added = Task::Done(c.id.clone());
                upsert(&mut self.state.connectors, *c, |c| &c.id);
            }
            Msg::ServiceAdded(Err(e)) => self.service_added = Task::Failed(e),
            Msg::PairCode(t) => self.pair_code = t,
            Msg::Devices(d) => self.devices = d,
            Msg::Image(p, d) => {
                if matches!(d, Task::Failed(_)) {
                    self.missed.insert(p.clone(), Instant::now());
                }
                self.images.insert(p, d);
            }
            Msg::Live(n, m) => self.live_news(n, m),
            Msg::Pc(n) => self.pc_news(n),
            Msg::Voice(n) => self.voice_news(n),
            Msg::Gone(id) => {
                self.going.take_if(|g| *g == id);
                self.state.items.retain(|i| i.id != id);
            }
            Msg::File(id, r) => {
                self.fetching.remove(&id);
                match r {
                    Ok(p) => self.open_files.push(p),
                    Err(e) => self.post.fail(e),
                }
            }
            Msg::Notice(n) => self.notices.push(n),
        }
    }

    fn made_gone(&mut self, id: String) {
        if let Task::Done(l) = &mut self.made {
            l.retain(|m| m.id != id);
        }
        self.deleted.insert(id);
    }

    fn finish_login(&mut self, id: &str, failed: Option<String>) {
        self.logins.remove(id);
        match failed {
            Some(why) => _ = self.connecting.insert(id.into(), Task::Failed(why)),
            None => _ = self.connecting.remove(id),
        }
    }

    /// 看看登录有没有结果
    fn settle(&mut self) {
        let mut over = Vec::new();
        for (id, l) in &mut self.logins {
            let Some(c) = self.state.connectors.iter().find(|c| &c.id == id) else { continue };
            if c.status == ConnectorStatus::On && (l.before.is_none() || c.since != l.before) {
                over.push((id.clone(), None));
                continue;
            }
            // 加权限时服务一直是「已连接」，进度只写在卡片上
            let card = self.state.items.iter().rev().find_map(|i| match &i.card {
                Some(Card::Connect(k)) if &k.connector_id == id => Some(k),
                _ => None,
            });
            let going = c.linking || c.status == ConnectorStatus::Connecting || card.is_some_and(|k| k.status == ConnectStatus::Connecting);
            if going {
                l.begun = true;
            } else if l.begun {
                let why = c.error.clone().or_else(|| card.and_then(|k| k.error.clone()));
                over.push((id.clone(), Some(why.unwrap_or_else(|| tr("登录没有完成，再试一次。", "Sign-in did not finish. Try again.").into()))));
            }
        }
        for (id, why) in over {
            self.finish_login(&id, why);
        }
    }

    fn event(&mut self, e: Event) {
        let mut changed = false;
        let s = &mut self.state;
        match e {
            Event::Item { mut item } => {
                hold(&mut self.doing, &mut item);
                if matches!(item.card, Some(Card::Browser(_)))
                    && let Some(old) = self.going.take()
                {
                    let at = s.items.iter().position(|i| i.id == old).unwrap_or(s.items.len());
                    s.items.retain(|i| i.id != old);
                    self.moved.push(Moved { old, new: item.id.clone(), at });
                }
                self.sending.remove(&item.id);
                self.unsent.remove(&item.id);
                if upsert(&mut s.items, item, |i| &i.id) {
                    self.arrivals += 1;
                }
            }
            Event::Delta { id, text } => {
                if let Some(i) = s.items.iter_mut().rev().find(|i| i.id == id) {
                    i.text.push_str(&text);
                }
            }
            // 浏览器卡片挪到最下面时，先去掉旧的，马上来一条新的。旧的留到新的来了再去掉，中间不会空一下
            Event::ItemRemoved { id } if s.items.iter().any(|i| i.id == id && matches!(i.card, Some(Card::Browser(_)))) => {
                self.going = Some(id.clone());
                self.background(move |_, post| {
                    std::thread::sleep(Duration::from_millis(400));
                    post.send(Msg::Gone(id));
                });
            }
            Event::ItemRemoved { id } => s.items.retain(|i| i.id != id),
            Event::Run { run } => s.run = run,
            Event::Connector { connector } => _ = upsert(&mut s.connectors, connector, |c| &c.id),
            Event::ConnectorRemoved { id } => s.connectors.retain(|c| c.id != id),
            Event::Reminder { reminder } => _ = upsert(&mut s.reminders, reminder, |r| &r.id),
            Event::ReminderRemoved { id } => s.reminders.retain(|r| r.id != id),
            Event::Goal { goal } => _ = upsert(&mut s.goals, goal, |g| &g.id),
            Event::GoalRemoved { id } => s.goals.retain(|g| g.id != id),
            Event::Activity { activity } => s.activities.insert(0, activity),
            Event::Memory { memory } => {
                upsert(&mut s.memories, memory, |m| &m.id);
                changed = true;
            }
            Event::MemoryRemoved { id } => {
                s.memories.retain(|m| m.id != id);
                changed = true;
            }
            Event::Page { page } => {
                if let Task::Done(l) = &mut self.library {
                    l.retain(|e| e.id != page.id);
                    l.insert(0, page);
                }
            }
            Event::PageRemoved { id } => {
                if let Task::Done(l) = &mut self.library {
                    l.retain(|e| e.id != id);
                }
            }
            Event::Made { made } => {
                self.deleted.remove(&made.id);
                if let Task::Done(l) = &mut self.made {
                    l.retain(|m| m.id != made.id);
                    l.insert(0, made);
                }
            }
            Event::MadeRemoved { id } => self.made_gone(id),
            Event::Ideas(ideas) => self.ideas = Task::Done(ideas),
            Event::Grants { grants } => s.grants = grants,
            Event::Persona { persona } => s.persona = persona,
            Event::Soul { soul } => {
                s.soul = soul;
                changed = true;
            }
            Event::Prefs { prefs } => {
                s.prefs = prefs;
                self.mind_mode();
            }
            Event::Pc { pc } => s.pc = pc,
            Event::Ai { ai } => s.ai = ai,
            Event::Demo { demo } => s.demo = demo,
            Event::Browser { browser } => {
                if browser.control == Hand::Agent
                    && let Some(l) = self.live.as_mut().filter(|l| l.asking.is_none())
                {
                    l.mine = false;
                }
                s.browser = browser;
            }
            Event::Notify { title, body, item_id } => {
                self.notices.push(Notice { title, text: body, error: false, system: true, item_id });
            }
            Event::Reset | Event::Unknown => {}
        }
        // 正开着看的，跟着换成新的
        if changed && matches!(self.own, Task::Done(_)) {
            self.ask_own();
        }
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

/// 正在下载的名单里，做好的东西和对话里的文件分开记
fn made_key(id: &str) -> String {
    format!("made/{id}")
}

fn own(r: Result<OwnFiles, Failure>) -> Task<OwnFiles> {
    match r {
        Ok(v) => Task::Done(v),
        Err(e) => Task::Failed(if e.missing() { tr("服务器是旧的版本，还没有这两个文件。", "The server is an older version without these files.").into() } else { e.message }),
    }
}
fn devices(c: &Client) -> Result<Vec<Device>, Failure> {
    #[derive(serde::Deserialize)]
    struct Reply {
        devices: Vec<Device>,
    }
    Ok(c.get::<Reply>("/v1/devices")?.devices)
}

/// 点了以后卡片会变成的样子
fn foresee(card: &mut Card, action: &CardAction) {
    match (card, action) {
        (Card::Basket(b), CardAction::Qty { id, qty }) => {
            if let Some(l) = b.items.iter_mut().find(|l| &l.id == id) {
                l.qty = (*qty).clamp(0, 99);
            }
        }
        (Card::Call(c), CardAction::Share { id, on }) => {
            if let Some(s) = c.shares.iter_mut().find(|s| &s.id == id) {
                s.on = *on;
            }
        }
        _ => {}
    }
}

/// 服务器说的是前几下的结果，后面点的还没轮到：记下它说的，显示仍然按你点的
fn hold(doing: &mut HashMap<String, Doing>, item: &mut Item) {
    let (Some(d), Some(card)) = (doing.get_mut(&item.id), item.card.as_mut()) else { return };
    d.real = Some(card.clone());
    for a in std::iter::once(&d.flying).chain(&d.next) {
        foresee(card, a);
    }
}

/// 有就替换，没有就加在最后。返回是不是新加的
fn upsert<T>(v: &mut Vec<T>, x: T, key: impl Fn(&T) -> &str) -> bool {
    match v.iter().rposition(|y| key(y) == key(&x)) {
        Some(i) => {
            v[i] = x;
            false
        }
        None => {
            v.push(x);
            true
        }
    }
}

fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    static N: AtomicU64 = AtomicU64::new(0);
    // RandomState 的种子来自系统随机数
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(N.fetch_add(1, Relaxed));
    h.write_u64(system::now_ms() as u64);
    format!("u{:016x}", h.finish())
}

/// 只留 Windows 文件名里能用的字，也不会跑到别的文件夹去
pub fn plain_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let t = t.trim_matches(|c: char| c == '.' || c.is_whitespace());
    // 太长的留下后面，扩展名才在
    let n = t.chars().count();
    let t: String = t.chars().skip(n.saturating_sub(120)).collect();
    // CON、NUL 这些是系统占用的名字
    let stem = t.split('.').next().unwrap_or("").to_uppercase();
    let taken = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if t.is_empty() || taken { tf!("文件{t}", "File {t}") } else { t }
}

pub fn mime_of(p: &std::path::Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "pdf" => "application/pdf",
        "txt" | "md" | "csv" | "json" => "text/plain",
        _ => "application/octet-stream",
    }
}
