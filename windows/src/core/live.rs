//! 它自己的浏览器的实时画面：收画面、解图、按顺序发操作各一条线程，只在开着看的时候有。
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;
use synex_ui::prelude::Image;

use super::client::{Client, Failure};
use super::model::{Browser, Hand};
use super::voice::ws::{self, Got};

/// 正连着的那条线，操作从这里发。没有的话用普通的请求发
pub type Pipe = Arc<Mutex<Option<Arc<ws::Sender>>>>;

/// 操作攒这么久一起发
const GATHER: Duration = Duration::from_millis(16);
/// 画面最快这么久换一张，来不及的旧画面直接丢掉
const BEAT: Duration = Duration::from_millis(33);

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Tab {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub on: bool,
}

/// 网页里光标所在的输入框
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Focus {
    pub kind: String,
}

/// 网页弹出来的确认框
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Dialog {
    pub message: String,
}

/// 网页现在的情况
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub tabs: Vec<Tab>,
    pub focus: Option<Focus>,
    pub dialog: Option<Dialog>,
}

/// 一张画面。`w`、`h` 是网页有多大（CSS 像素），鼠标位置按它换算
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub image: Image,
    pub w: f32,
    pub h: f32,
}

/// 画面在窗口里有多大，一个单位是几个像素
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub w: f32,
    pub h: f32,
    pub dpr: f32,
}

/// 你在画面上做的。位置是 CSS 像素
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Input {
    Click {
        x: f32,
        y: f32,
        #[serde(skip_serializing_if = "Option::is_none")]
        n: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        b: Option<&'static str>,
    },
    Down { x: f32, y: f32 },
    Move { x: f32, y: f32 },
    Up { x: f32, y: f32 },
    Wheel { x: f32, y: f32, dx: f32, dy: f32 },
    Text { s: String },
    Key { k: String, mods: u8 },
    Back,
    Forward,
    Reload,
    Goto { url: String },
    Tab { id: String },
    Close { id: String },
    Dialog { ok: bool },
}

/// 要服务器做的，一件接一件
pub enum Order {
    Input(Input),
    Hand(Hand, Size),
}

pub enum News {
    /// 接通了
    Open,
    Scene(Scene),
    /// 有新画面，在 `Wire` 里
    Frame,
    Lost,
    /// 浏览器刚被关掉，不用再连
    Closed,
    /// 服务器说看不了，不用再试
    Refused(String),
    /// 接管、交还有结果了
    Browser(Result<Browser, Failure>),
    Failed(Failure),
    /// 从网页里复制的字
    Copied(String),
}
#[derive(Deserialize)]
struct Copied {
    copied: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Line {
    #[default]
    Connecting,
    Open,
    Lost,
    Refused(String),
}

/// 一次连接。换大小就换一条新的，旧的收到下一段时自己停
#[derive(Default)]
pub struct Wire {
    off: AtomicBool,
    jpeg: Mutex<Option<Vec<u8>>>,
    bell: Condvar,
    done: Mutex<Option<Frame>>,
    line: Mutex<Option<Arc<ws::Sender>>>,
}

impl Wire {
    pub fn stop(&self) {
        // 拿着锁改，解图的线程才不会刚看完就睡过去
        let _held = self.jpeg.lock();
        self.off.store(true, Relaxed);
        self.bell.notify_all();
        // 正等着读的那条线程不会自己醒
        if let Some(l) = self.line.lock().unwrap().take() {
            l.cut();
        }
    }
    pub fn take(&self) -> Option<Frame> {
        self.done.lock().unwrap().take()
    }
    fn on(&self) -> bool {
        !self.off.load(Relaxed)
    }

    /// 开始看。`tell` 把新消息交给界面
    pub fn start(client: Client, size: Size, pipe: Pipe, tell: impl Fn(News) + Clone + Send + 'static) -> Arc<Wire> {
        let wire = Arc::new(Wire::default());
        let (w, t) = (wire.clone(), tell.clone());
        std::thread::spawn(move || w.decode(t));
        let w = wire.clone();
        std::thread::spawn(move || w.read(client, size, pipe, tell));
        wire
    }

    /// 看和操作走一条线。`each` 返回 false 或者断了就停
    fn wire(&self, client: &Client, path: &str, pipe: &Pipe, tell: &impl Fn(News), mut each: impl FnMut(u8, Vec<u8>) -> bool) -> Result<(), Failure> {
        let (line, mut from) = ws::connect(client, path)?;
        // 接的时候已经换成新的一条了：不能盖掉新的
        if !self.on() {
            line.cut();
            return Ok(());
        }
        *self.line.lock().unwrap() = Some(line.clone());
        *pipe.lock().unwrap() = Some(line.clone());
        while let Ok(m) = from.next() {
            let Got::Binary(mut b) = m else { continue };
            if b.is_empty() {
                continue;
            }
            let kind = b.remove(0);
            if kind == 1 {
                _ = line.raw(br#"{"seen":1}"#);
            }
            if kind == 3 {
                said(&b, tell);
            } else if !each(kind, b) {
                break;
            }
        }
        line.cut();
        // 可能已经换成新的一条了
        pipe.lock().unwrap().take_if(|l| Arc::ptr_eq(l, &line));
        Ok(())
    }

    fn read(&self, client: Client, size: Size, pipe: Pipe, tell: impl Fn(News)) {
        let path = format!("/v1/browser/live?w={:.0}&h={:.0}&dpr={}", size.w, size.h, size.dpr);
        let mut wait = 800;
        while self.on() {
            let mut open = false;
            let mut each = |kind: u8, body: Vec<u8>| {
                if !self.on() {
                    return false;
                }
                if !std::mem::replace(&mut open, true) {
                    tell(News::Open);
                }
                match kind {
                    1 => {
                        *self.jpeg.lock().unwrap() = Some(body);
                        self.bell.notify_one();
                    }
                    2 => _ = serde_json::from_slice(&body).map(|s| tell(News::Scene(s))),
                    _ => {}
                }
                true
            };
            let r = match self.wire(&client, &path, &pipe, &tell, &mut each) {
                // 老的服务器还没有这条线
                Err(e) if e.code.starts_with("http") => client.live(&path, each),
                r => r,
            };
            if !self.on() {
                return;
            }
            match r {
                Err(e) if e.code == "closed" => return tell(News::Closed),
                Err(e) if e.code != "offline" && !e.code.starts_with("http") => return tell(News::Refused(e.message)),
                _ => tell(News::Lost),
            }
            if open {
                wait = 800;
            }
            // 浏览器刚关掉的时候也会断。等一下再连，界面知道它关了就不连了，不然会又把它打开
            for _ in 0..wait / 100 {
                if self.on() {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            wait = (wait * 2).min(5000);
        }
    }

    fn decode(&self, tell: impl Fn(News)) {
        let mut last = Vec::new();
        loop {
            let body = {
                let mut next = self.jpeg.lock().unwrap();
                while next.is_none() && self.on() {
                    next = self.bell.wait(next).unwrap();
                }
                next.take()
            };
            let Some(body) = body.filter(|_| self.on()) else { return };
            // 有时网页没有变也会来一张
            if body == last {
                continue;
            }
            let start = Instant::now();
            if let Some(f) = picture(&body) {
                *self.done.lock().unwrap() = Some(f);
                tell(News::Frame);
            }
            last = body;
            std::thread::sleep(BEAT.saturating_sub(start.elapsed()));
        }
    }
}

/// 网页的宽、高各两个字节，后面是 JPEG
fn picture(b: &[u8]) -> Option<Frame> {
    let (head, jpeg) = b.split_at_checked(4)?;
    let n = |i: usize| u16::from_be_bytes([head[i], head[i + 1]]).max(1) as f32;
    Some(Frame { image: Image::decode(jpeg).ok()?, w: n(0), h: n(2) })
}

/// 挨着的滚动加在一起，移动只要最后的位置，打的字连起来
fn gather(list: &mut Vec<Input>, e: Input) {
    match (list.last_mut(), e) {
        (Some(Input::Move { x, y }), Input::Move { x: a, y: b }) => (*x, *y) = (a, b),
        (Some(Input::Wheel { dx, dy, .. }), Input::Wheel { dx: a, dy: b, .. }) => (*dx, *dy) = (*dx + a, *dy + b),
        (Some(Input::Text { s }), Input::Text { s: t }) => s.push_str(&t),
        (_, e) => list.push(e),
    }
}

/// 操作有结果了：复制的字，或者没做成
fn said(b: &[u8], tell: &impl Fn(News)) {
    if let Ok(c) = serde_json::from_slice::<Copied>(b) {
        return tell(News::Copied(c.copied));
    }
    match Failure::said(500, b) {
        // 刚被别处接管：画面上看得出来，不用再说
        e if e.code == "control" => {}
        e => tell(News::Failed(e)),
    }
}

/// 按先后发给服务器，一批发完才发下一批。画面关了、排着的都发完，就停
pub fn deliver(client: Client, orders: Receiver<Order>, pipe: Pipe, tell: impl Fn(News)) {
    // `wait`：等服务器收到了再做后面的
    let flush = |list: &mut Vec<Input>, wait: bool| {
        for part in std::mem::take(list).chunks(100) {
            let line = pipe.lock().unwrap().clone().filter(|_| !wait);
            if line.is_some_and(|l| l.text(&json!({ "events": part })).is_ok()) {
                continue;
            }
            match client.call("POST", "/v1/browser/input", Some(&json!({ "events": part }))) {
                // 断线、刚被别处接管：画面上看得出来，不用再说
                Err(e) if !matches!(e.code.as_str(), "offline" | "timeout" | "control") => tell(News::Failed(e)),
                Err(_) => {}
                // 按了 Ctrl+C：网页里选中的字
                Ok(b) => _ = serde_json::from_slice::<Copied>(&b).map(|c| tell(News::Copied(c.copied))),
            }
        }
    };
    let mut last: Option<Instant> = None;
    while let Ok(first) = orders.recv() {
        std::thread::sleep(last.map_or(Duration::ZERO, |t| GATHER.saturating_sub(t.elapsed())));
        last = Some(Instant::now());
        let mut list = Vec::new();
        for o in std::iter::once(first).chain(orders.try_iter()) {
            let body = match o {
                Order::Input(e) => {
                    gather(&mut list, e);
                    continue;
                }
                Order::Hand(Hand::User, s) => json!({ "to": "user", "w": s.w, "h": s.h, "dpr": s.dpr }),
                Order::Hand(to, _) => json!({ "to": to }),
            };
            flush(&mut list, true);
            tell(News::Browser(client.send("POST", "/v1/browser/control", &body)));
        }
        flush(&mut list, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_are_written_as_the_server_reads_them() {
        let j = |e: Input| serde_json::to_string(&e).unwrap();
        assert_eq!(j(Input::Click { x: 1.5, y: 2.0, n: None, b: None }), r#"{"t":"click","x":1.5,"y":2.0}"#);
        assert_eq!(j(Input::Click { x: 1.0, y: 2.0, n: Some(2), b: Some("right") }), r#"{"t":"click","x":1.0,"y":2.0,"n":2,"b":"right"}"#);
        assert_eq!(j(Input::Key { k: "a".into(), mods: 2 }), r#"{"t":"key","k":"a","mods":2}"#);
        assert_eq!(j(Input::Back), r#"{"t":"back"}"#);
        assert_eq!(j(Input::Dialog { ok: true }), r#"{"t":"dialog","ok":true}"#);
    }

    #[test]
    fn a_burst_becomes_a_few_events_in_the_same_order() {
        let text = |s: &str| Input::Text { s: s.into() };
        let mut l = Vec::new();
        for i in 0..5 {
            gather(&mut l, Input::Move { x: i as f32, y: 0.0 });
        }
        for _ in 0..3 {
            gather(&mut l, Input::Wheel { x: 9.0, y: 9.0, dx: 0.0, dy: 10.0 });
        }
        for s in ["你", "好"] {
            gather(&mut l, text(s));
        }
        gather(&mut l, Input::Key { k: "Enter".into(), mods: 0 });
        gather(&mut l, text("！"));
        let all = [Input::Move { x: 4.0, y: 0.0 }, Input::Wheel { x: 9.0, y: 9.0, dx: 0.0, dy: 30.0 }, text("你好"), Input::Key { k: "Enter".into(), mods: 0 }, text("！")];
        assert_eq!(l, all);
    }

    /// 看和操作走一条线：收到画面说一声，操作不等回话，停了就断
    #[test]
    fn watching_and_acting_share_one_line() {
        use super::super::client::Server;
        use super::super::voice::ws::tests::read;
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut head, mut b) = (Vec::new(), [0]);
            while !head.ends_with(b"\r\n\r\n") {
                s.read_exact(&mut b).unwrap();
                head.push(b[0]);
            }
            assert!(String::from_utf8_lossy(&head).starts_with("GET /v1/browser/live?w=800&h=500&dpr=1 "));
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
            let mut say = |kind: u8, body: &[u8]| {
                s.write_all(&[0x82, body.len() as u8 + 1, kind]).unwrap();
                s.write_all(body).unwrap();
            };
            say(2, br#"{"title":"a"}"#);
            say(1, b"not a picture");
            say(3, br#"{"copied":"b"}"#);
            say(3, br#"{"error":{"code":"control","message":"c"}}"#);
            say(3, br#"{"error":{"code":"bad","message":"d"}}"#);
            tx.send(read(&mut s)).unwrap();
            tx.send(read(&mut s)).unwrap();
            // 停了，这边马上读到头
            tx.send((s.read(&mut [0; 9]).unwrap_or(0) as u8, vec![])).unwrap();
        });
        let client = Client::new(Server { url, token: "t".into() });
        let (pipe, news) = (Pipe::default(), Arc::new(Mutex::new(Vec::new())));
        let n = news.clone();
        let wire = Wire::start(client.clone(), Size { w: 800.0, h: 500.0, dpr: 1.0 }, pipe.clone(), move |m| {
            n.lock().unwrap().push(match m {
                News::Open => "open".into(),
                News::Scene(s) => s.title,
                News::Copied(s) => s,
                News::Failed(e) => e.message,
                _ => "?".into(),
            })
        });
        let wait = Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(wait).unwrap().1, br#"{"seen":1}"#);
        let (go, orders) = std::sync::mpsc::channel();
        go.send(Order::Input(Input::Back)).unwrap();
        drop(go);
        deliver(client, orders, pipe.clone(), |_| panic!("没有别的话要说"));
        assert_eq!(rx.recv_timeout(wait).unwrap(), (0x81, br#"{"events":[{"t":"back"}]}"#.to_vec()));
        wire.stop();
        assert_eq!(rx.recv_timeout(wait).unwrap().0, 0);
        let end = Instant::now();
        while pipe.lock().unwrap().is_some() && end.elapsed() < wait {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(pipe.lock().unwrap().is_none());
        assert_eq!(*news.lock().unwrap(), ["open", "a", "b", "d"]);
    }

    #[test]
    fn a_broken_picture_is_skipped() {
        assert!(picture(&[0, 1]).is_none());
        assert!(picture(&[5, 0, 3, 32, 1, 2, 3]).is_none());
    }
}
