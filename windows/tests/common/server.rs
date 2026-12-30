//! 假的服务器：给样例数据，记下收到的每个请求，也能往事件流里推东西。只听本机。
#![allow(dead_code)]
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use opensync::core::client::Server;
use opensync::core::{Link, Store};
use opensync::ui::App;
use opensync::ui::theme::Look;
use serde_json::{Value, json};

use super::common::Stage;

/// 连着假服务器的窗口
pub fn connected(size: (f32, f32)) -> (Stage, Fake) {
    join(size, Fake::start())
}
pub fn join(size: (f32, f32), f: Fake) -> (Stage, Fake) {
    join_as(size, f, Look::fixed(true))
}
pub fn join_as(size: (f32, f32), f: Fake, look: Look) -> (Stage, Fake) {
    let mut app = App::with(Store::with_server(f.server()), look);
    app.fixed_now = Some(1798278780000.0);
    app.voice = || {};
    let mut s = Stage::with(app, size);
    until(&mut s, |s| s.app.store.link == Link::Online && f.streaming());
    s.rest();
    (s, f)
}

/// 跑到成立为止；网络在别的线程，所以要等真的时间
#[track_caller]
pub fn until(s: &mut Stage, ok: impl Fn(&Stage) -> bool) {
    let start = Instant::now();
    while !ok(s) {
        assert!(start.elapsed() < Duration::from_secs(8), "等不到");
        std::thread::sleep(Duration::from_millis(2));
        s.run(0.02);
    }
}

pub const PAGE: &[u8] = include_bytes!("page.jpg");
pub const CODE: &[u8] = include_bytes!("code.jpg");

/// 一张画面：网页的大小，后面是 JPEG
pub fn frame(w: u16, h: u16, jpeg: &[u8]) -> Vec<u8> {
    [&w.to_be_bytes(), &h.to_be_bytes(), jpeg].concat()
}
/// 画面流里的一段：长度、种类、内容
fn part(s: &mut TcpStream, kind: u8, body: &[u8]) -> Option<()> {
    s.write_all(&(body.len() as u32).to_be_bytes()).and_then(|_| s.write_all(&[kind])).and_then(|_| s.write_all(body)).and_then(|_| s.flush()).ok()
}

/// 样例数据。时区用这台电脑的，不然一连上客户端就要改它
pub fn sample() -> Value {
    let mut v: Value = serde_json::from_str(include_str!("../../../shared/fixtures/state.json")).unwrap();
    if let Some(z) = opensync::core::system::timezone() {
        v["prefs"]["timezone"] = z.into();
    }
    v
}
pub fn card(id: &str) -> Value {
    sample()["items"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap().clone()
}

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub body: Value,
}

/// 通话时客户端发来的一条
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Text(Value),
    Binary(Vec<u8>),
}

#[derive(Clone, Default)]
pub struct Fake {
    pub url: String,
    pub got: Arc<Mutex<Vec<Request>>>,
    streams: Arc<Mutex<Vec<TcpStream>>>,
    /// 正在看浏览器画面的，和每次是用什么大小连的
    views: Arc<Mutex<Vec<TcpStream>>>,
    pub sizes: Arc<Mutex<Vec<String>>>,
    /// 一连上画面就给的几段
    pub first: Arc<Mutex<Vec<(u8, Vec<u8>)>>>,
    /// 等着操控电脑的那条连接，和每次连上时带的参数
    hands: Arc<Mutex<Option<TcpStream>>>,
    pub calls: Arc<Mutex<Vec<String>>>,
    /// 正在通话的那条线路，每次接上时带的参数，和它发来的每一条
    phone: Arc<Mutex<Option<TcpStream>>>,
    pub rings: Arc<Mutex<Vec<String>>>,
    pub said: Arc<Mutex<Vec<Said>>>,
    seq: Arc<Mutex<i64>>,
    /// 推过的事件，断线重连时补发
    log: Arc<Mutex<Vec<Value>>>,
    /// 取过几次整个状态
    pub states: Arc<Mutex<usize>>,
    /// 换掉某个地址的回答：状态码、正文、等多少毫秒
    pub say: Arc<Mutex<HashMap<String, (u16, String, u64)>>>,
    /// 关着：连上就断
    pub down: Arc<AtomicBool>,
}

impl Fake {
    pub fn start() -> Fake {
        Self::at("127.0.0.1")
    }
    /// 127.0.0.2 也是本机，但界面会把它当成别处的服务器
    pub fn at(host: &str) -> Fake {
        let l = TcpListener::bind((host, 0)).unwrap();
        let f = Fake { url: format!("http://{}", l.local_addr().unwrap()), seq: Arc::new(Mutex::new(1)), ..Default::default() };
        let me = f.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let me = me.clone();
                std::thread::spawn(move || me.answer(s));
            }
        });
        f
    }
    pub fn server(&self) -> Server {
        Server { url: self.url.clone(), token: "test".into() }
    }

    /// 以后问这个地址都这样回答
    pub fn reply(&self, path: &str, status: u16, body: Value, wait: u64) {
        self.say.lock().unwrap().insert(path.into(), (status, body.to_string(), wait));
    }

    fn answer(&self, s: TcpStream) -> Option<()> {
        if self.down.load(Relaxed) {
            return None;
        }
        let mut r = BufReader::new(s.try_clone().ok()?);
        let mut line = String::new();
        r.read_line(&mut line).ok()?;
        let mut first = line.split(' ');
        let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
        let (mut long, mut upgrade) = (0, false);
        loop {
            let mut h = String::new();
            r.read_line(&mut h).ok()?;
            if h.trim().is_empty() {
                break;
            }
            upgrade |= h.starts_with("Upgrade:");
            if let Some(n) = h.to_lowercase().strip_prefix("content-length:") {
                long = n.trim().parse().ok()?;
            }
        }
        let mut body = vec![0; long];
        r.read_exact(&mut body).ok()?;
        let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let mut s = s;
        // 假的服务器当作老的：看画面只有普通的那一种
        if upgrade && path.starts_with("/v1/browser/live?") {
            return s.write_all(b"HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok();
        }
        let mine = self.say.lock().unwrap().get(path.split('?').next()?).cloned();
        if let Some((status, reply, wait)) = mine {
            self.got.lock().unwrap().push(Request { method, path, body });
            std::thread::sleep(Duration::from_millis(wait));
            return write!(s, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).ok();
        }
        if let Some(since) = path.strip_prefix("/v1/events?since=") {
            let since: i64 = since.parse().ok()?;
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").ok()?;
            let mut streams = self.streams.lock().unwrap();
            for e in self.log.lock().unwrap().iter().filter(|e| e["seq"].as_i64() > Some(since)) {
                write!(s, "data: {e}\n\n").ok()?;
            }
            streams.push(s);
            return None;
        }
        if let Some(size) = path.strip_prefix("/v1/browser/live?") {
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n").ok()?;
            let mut views = self.views.lock().unwrap();
            for (kind, b) in self.first.lock().unwrap().iter() {
                part(&mut s, *kind, b)?;
            }
            views.push(s);
            self.sizes.lock().unwrap().push(size.into());
            return None;
        }
        if let Some(q) = path.strip_prefix("/v1/pc/jobs?") {
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close\r\n\r\n\n").ok()?;
            self.calls.lock().unwrap().push(q.into());
            // 后来的顶掉先来的
            if let Some(old) = self.hands.lock().unwrap().replace(s) {
                _ = old.shutdown(std::net::Shutdown::Both);
            }
            return None;
        }
        if let Some(q) = path.strip_prefix("/v1/voice?") {
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").ok()?;
            self.rings.lock().unwrap().push(q.into());
            *self.phone.lock().unwrap() = Some(s);
            return self.listen(r);
        }
        // 样例里的图
        if let Some(jpeg) = match path.as_str() {
            "/v1/files/page" => Some(PAGE),
            "/v1/files/code" => Some(CODE),
            _ => None,
        } {
            write!(s, "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", jpeg.len()).ok()?;
            return s.write_all(jpeg).ok();
        }
        let reply = match path.as_str() {
            "/v1/state" => sample().to_string(),
            "/v1/ai/test" => json!({ "ok": true, "message": "能用", "ms": 840, "checks": [] }).to_string(),
            "/v1/devices" => json!({ "devices": [{ "id": "d1", "name": "旧手机", "at": 1798100000000.0f64 }] }).to_string(),
            "/v1/ai/models" => json!({ "models": ["model-a", "model-b"] }).to_string(),
            "/v1/connectors/github/connect" => json!({ "ok": false, "error": "GitHub 不认这个令牌，重新复制一次。", "field": "token" }).to_string(),
            "/v1/files/f1" => "牙医：明天 11:00".to_string(),
            // 按了 Ctrl+C，网页里选中的是这几个字
            "/v1/browser/input" if body["events"].as_array().is_some_and(|l| l.iter().any(|e| e["k"] == "c" && e["mods"] == 2)) => json!({ "copied": "网页里的字" }).to_string(),
            p if p.ends_with("/connect") => json!({ "ok": true, "authUrl": "https://login.example.com/start" }).to_string(),
            _ => "{}".into(),
        };
        if path == "/v1/state" {
            *self.states.lock().unwrap() += 1;
        } else {
            self.got.lock().unwrap().push(Request { method, path, body });
        }
        write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).ok()
    }

    /// 往事件流里推一条
    pub fn push(&self, mut event: Value) {
        let mut streams = self.streams.lock().unwrap();
        let mut seq = self.seq.lock().unwrap();
        *seq += 1;
        event["seq"] = json!(*seq);
        self.log.lock().unwrap().push(event.clone());
        for s in streams.iter_mut() {
            _ = write!(s, "data: {event}\n\n");
            _ = s.flush();
        }
    }
    /// 给正在看画面的人一段：1 是画面，2 是网页的情况。后来连上的也先看到它
    pub fn show(&self, kind: u8, body: &[u8]) {
        let mut first = self.first.lock().unwrap();
        first.retain(|p| p.0 != kind);
        first.push((kind, body.to_vec()));
        drop(first);
        self.views.lock().unwrap().retain_mut(|s| part(s, kind, body).is_some());
    }
    pub fn watched(&self) -> bool {
        !self.views.lock().unwrap().is_empty()
    }
    pub fn drop_views(&self) {
        for s in self.views.lock().unwrap().drain(..) {
            _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
    /// 让电脑做一件事
    pub fn job(&self, id: &str, op: &str, args: Value) {
        self.line(json!({ "id": id, "op": op, "args": args, "ms": 20_000 }));
    }
    pub fn line(&self, v: Value) {
        let mut h = self.hands.lock().unwrap();
        let s = h.as_mut().expect("电脑连着");
        write!(s, "{v}\n").and_then(|_| s.flush()).unwrap();
    }
    pub fn drop_hands(&self) {
        if let Some(s) = self.hands.lock().unwrap().take() {
            _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
    /// 这件事的结果，还没有就是 None
    pub fn result(&self, id: &str) -> Option<Value> {
        self.got.lock().unwrap().iter().find(|r| r.path == "/v1/pc/result" && r.body["id"] == id).map(|r| r.body.clone())
    }
    /// 读通话的线路，一条一条拆开
    fn listen(&self, mut r: impl Read) -> Option<()> {
        loop {
            let mut h = [0; 2];
            r.read_exact(&mut h).ok()?;
            assert!(h[1] & 128 != 0, "客户端发的都要加掩码");
            let mut n = (h[1] & 127) as u64;
            if n > 125 {
                let mut b = [0; 8];
                r.read_exact(&mut b[if n == 126 { 6 } else { 0 }..]).ok()?;
                n = u64::from_be_bytes(b);
            }
            let (mut mask, mut b) = ([0; 4], vec![0; n as usize]);
            r.read_exact(&mut mask).ok()?;
            r.read_exact(&mut b).ok()?;
            b.iter_mut().zip(mask.iter().cycle()).for_each(|(b, m)| *b ^= m);
            match h[0] & 15 {
                1 => self.said.lock().unwrap().push(Said::Text(serde_json::from_slice(&b).unwrap())),
                2 => self.said.lock().unwrap().push(Said::Binary(b)),
                9 => self.frame(10, &b),
                8 => return self.phone.lock().unwrap().take().map(|_| ()),
                _ => {}
            }
        }
    }
    pub fn frame(&self, op: u8, b: &[u8]) {
        let n = b.len();
        let head = if n < 126 { vec![128 | op, n as u8] } else { [&[128 | op, 126][..], &(n as u16).to_be_bytes()].concat() };
        if let Some(s) = self.phone.lock().unwrap().as_mut() {
            _ = s.write_all(&[&head, b].concat());
        }
    }
    /// 在通话里说一句
    pub fn tell(&self, v: Value) {
        self.frame(1, v.to_string().as_bytes());
    }
    /// 放这么多毫秒的声音，每段 100 毫秒
    pub fn play(&self, ms: usize) {
        for _ in 0..ms / 100 {
            self.frame(2, &[vec![0], (0..2400).flat_map(|i| (((i as f32 * 0.1).sin() * 8000.0) as i16).to_le_bytes()).collect()].concat());
        }
    }
    /// 它发来的文字，按种类
    pub fn told(&self, t: &str) -> Vec<Value> {
        self.said.lock().unwrap().iter().filter_map(|m| if let Said::Text(v) = m { Some(v.clone()) } else { None }).filter(|v| v["t"] == t).collect()
    }
    /// 线路突然断了
    pub fn drop_phone(&self) {
        if let Some(s) = self.phone.lock().unwrap().take() {
            _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
    pub fn on_phone(&self) -> bool {
        self.phone.lock().unwrap().is_some()
    }
    /// 断开事件流，客户端会从最后一条接着听
    pub fn drop_streams(&self) {
        for s in self.streams.lock().unwrap().drain(..) {
            _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
    /// 推一条试试，还有没有人在听
    pub fn streaming_after_push(&self) -> bool {
        // 对方关了以后，第一次写还可能成功，所以多写几次
        (0..20).all(|_| {
            std::thread::sleep(Duration::from_millis(10));
            let mut l = self.streams.lock().unwrap();
            l.retain_mut(|s| write!(s, ": ping\n\n").and_then(|_| s.flush()).is_ok());
            !l.is_empty()
        })
    }
    pub fn streaming(&self) -> bool {
        !self.streams.lock().unwrap().is_empty()
    }
    /// 等到收到这个请求，返回里面的内容
    pub fn wait(&self, method: &str, path: &str) -> Value {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(r) = self.got.lock().unwrap().iter().rev().find(|r| r.method == method && r.path == path) {
                return r.body.clone();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("没有收到 {method} {path}，收到的是 {:#?}", self.got.lock().unwrap());
    }
}
