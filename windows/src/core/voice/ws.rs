//! WebSocket 客户端，只有通话用得上的部分。一条线程读，别的线程随时能写，互相不等。
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::os::windows::io::{AsRawSocket, RawSocket};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use serde_json::Value;

use super::super::client::{Client, Failure};

/// 连不上、写不出去，最多等这么久
const PATIENCE: Duration = Duration::from_secs(6);
/// 这么久什么都没收到就问一声，再没有回应就是断了
const QUIET: Duration = Duration::from_secs(3);
/// 不会有这么大的一条，是读错位了
const MOST: u64 = 1 << 24;

#[derive(Debug, PartialEq)]
pub enum Got {
    Text(String),
    Binary(Vec<u8>),
}

/// 写的这一半
pub struct Sender {
    tcp: TcpStream,
    tls: Mutex<Option<ClientConnection>>,
}

/// 读的这一半
pub struct Receiver {
    line: Arc<Sender>,
    tcp: TcpStream,
    /// 读到了还没用的
    buf: Vec<u8>,
}

// 只用这一个，不值得为它让整个 windows 库多开一块
unsafe extern "system" {
    fn CancelIoEx(on: RawSocket, one: *const std::ffi::c_void) -> i32;
}

fn lost<E>(_: E) -> Failure {
    Failure::offline()
}

/// 随机数。只是给每条消息换个样子，不用来保密
fn dice() -> u64 {
    RandomState::new().build_hasher().finish()
}

impl Sender {
    /// 发一条，`kind` 1 是文字，2 是二进制
    fn frame(&self, kind: u8, body: &[u8]) -> io::Result<()> {
        let mut out = Vec::with_capacity(body.len() + 14);
        out.push(0x80 | kind);
        match body.len() {
            n @ 0..126 => out.push(0x80 | n as u8),
            n @ 126..=0xffff => {
                out.push(0x80 | 126);
                out.extend((n as u16).to_be_bytes());
            }
            n => {
                out.push(0x80 | 127);
                out.extend((n as u64).to_be_bytes());
            }
        }
        let mask = (dice() as u32).to_be_bytes();
        out.extend(mask);
        out.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.write(&out)
    }
    pub fn text(&self, v: &Value) -> io::Result<()> {
        self.frame(1, v.to_string().as_bytes())
    }
    /// 已经写好的文字，原样发
    pub fn raw(&self, s: &[u8]) -> io::Result<()> {
        self.frame(1, s)
    }
    pub fn binary(&self, b: &[u8]) -> io::Result<()> {
        self.frame(2, b)
    }
    /// 说一声再断。对方不回也不等
    pub fn close(&self) {
        _ = self.frame(8, &1000u16.to_be_bytes());
        self.cut();
    }
    /// 直接断。Windows 上断了以后，正在等着读的那条线程不一定醒，要另外叫它一声
    pub fn cut(&self) {
        _ = self.tcp.shutdown(Shutdown::Both);
        unsafe { CancelIoEx(self.tcp.as_raw_socket(), std::ptr::null()) };
    }

    fn write(&self, b: &[u8]) -> io::Result<()> {
        // 锁着写，两条线程的消息才不会混在一起
        let mut tls = self.tls.lock().unwrap();
        let r = match &mut *tls {
            Some(c) => c.writer().write_all(b).and_then(|_| pour(c, &self.tcp)),
            None => (&self.tcp).write_all(b),
        };
        // 写了一半的话后面全乱了，不能再用
        if r.is_err() {
            self.cut();
        }
        r
    }
}

fn pour(c: &mut ClientConnection, mut tcp: &TcpStream) -> io::Result<()> {
    while c.wants_write() {
        c.write_tls(&mut tcp)?;
    }
    Ok(())
}

impl Receiver {
    /// 多读一点进来
    fn more(&mut self) -> io::Result<()> {
        let mut b = [0; 1 << 14];
        let n = self.tcp.read(&mut b)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut tls = self.line.tls.lock().unwrap();
        let Some(c) = &mut *tls else {
            self.buf.extend(&b[..n]);
            return Ok(());
        };
        let mut b = &b[..n];
        while !b.is_empty() {
            c.read_tls(&mut b)?;
            let s = c.process_new_packets().map_err(io::Error::other)?;
            let at = self.buf.len();
            self.buf.resize(at + s.plaintext_bytes_to_read(), 0);
            c.reader().read_exact(&mut self.buf[at..])?;
        }
        pour(c, &self.line.tcp)
    }

    /// 攒够 `n` 个字节再取走
    fn exact(&mut self, n: usize) -> io::Result<Vec<u8>> {
        let mut asked = false;
        while self.buf.len() < n {
            match self.more() {
                Ok(()) => asked = false,
                Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) && !asked => {
                    self.line.frame(9, b"")?;
                    asked = true;
                }
                Err(e) => return Err(e),
            }
        }
        let rest = self.buf.split_off(n);
        Ok(std::mem::replace(&mut self.buf, rest))
    }

    /// 等下一条。断了就是错误
    pub fn next(&mut self) -> io::Result<Got> {
        let (mut kind, mut all) = (0, Vec::new());
        loop {
            let head = self.exact(2)?;
            let long = match head[1] & 127 {
                126 => self.exact(2)?.iter().fold(0, |n, b| n << 8 | *b as u64),
                127 => self.exact(8)?.iter().fold(0, |n, b| n << 8 | *b as u64),
                n => n as u64,
            };
            // 服务器发来的不许盖掩码
            if head[1] & 128 != 0 || head[0] & 0x70 != 0 || all.len() as u64 + long > MOST {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let body = self.exact(long as usize)?;
            match head[0] & 15 {
                0 => {}
                k @ (1 | 2) => kind = k,
                8 => return Err(io::ErrorKind::ConnectionAborted.into()),
                9 => {
                    self.line.frame(10, &body)?;
                    continue;
                }
                10 => continue,
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
            all.extend(body);
            if head[0] & 128 != 0 {
                return match kind {
                    1 => Ok(Got::Text(String::from_utf8(all).map_err(io::Error::other)?)),
                    2 => Ok(Got::Binary(all)),
                    _ => Err(io::ErrorKind::InvalidData.into()),
                };
            }
        }
    }
}

/// 接通。服务器不肯的话，把它说的原因带回来
pub fn connect(client: &Client, path: &str) -> Result<(Arc<Sender>, Receiver), Failure> {
    static TLS: LazyLock<Arc<ClientConfig>> = LazyLock::new(|| {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let by = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        Arc::new(ClientConfig::builder_with_provider(by).with_safe_default_protocol_versions().unwrap().with_root_certificates(roots).with_no_client_auth())
    });
    let url = &client.server.url;
    let (scheme, rest) = url.split_once("://").ok_or(()).map_err(lost)?;
    let (host, base) = rest.split_once('/').map_or((rest, String::new()), |(h, b)| (h, format!("/{b}")));
    let safe = scheme == "https";
    let name = host.split(':').next().unwrap_or(host);
    let full = if host.contains(':') { host.to_string() } else { format!("{host}:{}", if safe { 443 } else { 80 }) };

    let start = Instant::now();
    let mut found = Err(());
    for a in full.to_socket_addrs().map_err(lost)? {
        let left = PATIENCE.saturating_sub(start.elapsed()).max(Duration::from_millis(300));
        if let Ok(t) = TcpStream::connect_timeout(&a, left) {
            found = Ok(t);
            break;
        }
    }
    let tcp = found.map_err(lost)?;
    // 声音一小段一小段地发，不能攒着
    _ = tcp.set_nodelay(true);
    _ = tcp.set_write_timeout(Some(PATIENCE));
    _ = tcp.set_read_timeout(Some(PATIENCE));
    let tls = match safe {
        true => Some(ClientConnection::new(TLS.clone(), ServerName::try_from(name.to_string()).map_err(lost)?).map_err(lost)?),
        false => None,
    };
    let line = Arc::new(Sender { tcp: tcp.try_clone().map_err(lost)?, tls: Mutex::new(tls) });
    let mut read = Receiver { line: line.clone(), tcp, buf: Vec::new() };

    // 16 个随机字节的 base64：十六进制的字正好都在里面
    let key = format!("{:016x}{:05x}A==", dice(), dice() >> 44);
    let ask = format!("GET {base}{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer {}\r\n\r\n", client.server.token);
    line.write(ask.as_bytes()).map_err(lost)?;
    let end = loop {
        if let Some(i) = read.buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if read.buf.len() > 1 << 16 {
            return Err(lost(()));
        }
        read.more().map_err(lost)?;
    };
    let head = String::from_utf8_lossy(&read.exact(end).map_err(lost)?).to_lowercase();
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    if status != 101 {
        let long = head.lines().find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok()).unwrap_or(0usize);
        let body = read.exact(long.min(1 << 16)).unwrap_or_default();
        return Err(Failure::said(status, &body));
    }
    _ = read.tcp.set_read_timeout(Some(QUIET));
    Ok((line, read))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::core::client::Server;
    use std::net::TcpListener;

    /// 一问一答的对方：读完请求头，交给 `f`
    fn against(f: impl FnOnce(TcpStream) + Send + 'static) -> Client {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut head, mut b) = (Vec::new(), [0]);
            while !head.ends_with(b"\r\n\r\n") {
                s.read_exact(&mut b).unwrap();
                head.push(b[0]);
            }
            let head = String::from_utf8(head).unwrap();
            assert!(head.starts_with("GET /v1/voice?kind=talk HTTP/1.1\r\n") && head.contains("Authorization: Bearer t\r\n"));
            let key = head.lines().find_map(|l| l.strip_prefix("Sec-WebSocket-Key: ")).unwrap();
            assert!(key.len() == 24 && key.ends_with("A=="));
            f(s);
        });
        Client::new(Server { url, token: "t".into() })
    }
    const YES: &[u8] = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n";
    fn open(c: &Client) -> (Arc<Sender>, Receiver) {
        connect(c, "/v1/voice?kind=talk").unwrap_or_else(|e| panic!("{e:?}"))
    }
    /// 客户端发来的一条，去掉掩码
    pub fn read(s: &mut TcpStream) -> (u8, Vec<u8>) {
        let mut h = [0; 2];
        s.read_exact(&mut h).unwrap();
        assert!(h[1] & 128 != 0, "客户端发的一定要盖掩码");
        let mut big = vec![0; match h[1] & 127 { 126 => 2, 127 => 8, _ => 0 }];
        s.read_exact(&mut big).unwrap();
        let n = if big.is_empty() { (h[1] & 127) as u64 } else { big.iter().fold(0, |n, b| n << 8 | *b as u64) };
        let (mut m, mut b) = ([0; 4], vec![0; n as usize]);
        s.read_exact(&mut m).unwrap();
        s.read_exact(&mut b).unwrap();
        b.iter_mut().enumerate().for_each(|(i, x)| *x ^= m[i % 4]);
        (h[0], b)
    }

    #[test]
    fn messages_of_every_size_go_out_whole() {
        let sizes = [0, 5, 125, 126, 641, 65_535, 65_536, 200_000];
        let (tx, rx) = std::sync::mpsc::channel();
        let c = against(move |mut s| {
            s.write_all(YES).unwrap();
            for _ in sizes {
                tx.send(read(&mut s)).unwrap();
            }
            tx.send(read(&mut s)).unwrap();
        });
        let (line, _r) = open(&c);
        for n in sizes {
            let b: Vec<u8> = (0..n).map(|i| i as u8).collect();
            line.binary(&b).unwrap();
            assert_eq!(rx.recv().unwrap(), (0x82, b));
        }
        line.text(&serde_json::json!({ "t": "bye" })).unwrap();
        assert_eq!(rx.recv().unwrap(), (0x81, br#"{"t":"bye"}"#.to_vec()));
    }

    #[test]
    fn split_messages_and_pings_are_put_together() {
        let c = against(|mut s| {
            // 和回答挤在一起来的第一条也不能丢；中间夹着一个 ping
            let mut b = YES.to_vec();
            b.extend([0x81, 2, b'h', b'i', 0x02, 2, 1, 2, 0x89, 1, 7, 0x80, 1, 3]);
            s.write_all(&b).unwrap();
            assert_eq!(read(&mut s), (0x8a, vec![7]));
            let mut long = vec![0x82, 127];
            long.extend(70_000u64.to_be_bytes());
            long.extend(vec![9; 70_000]);
            for part in long.chunks(1000) {
                s.write_all(part).unwrap();
            }
            s.write_all(&[0x88, 0]).unwrap();
        });
        let (_l, mut r) = open(&c);
        assert_eq!(r.next().unwrap(), Got::Text("hi".into()));
        assert_eq!(r.next().unwrap(), Got::Binary(vec![1, 2, 3]));
        assert_eq!(r.next().unwrap(), Got::Binary(vec![9; 70_000]));
        assert!(r.next().is_err());
    }

    #[test]
    fn a_refusal_keeps_the_servers_words() {
        let c = against(|mut s| {
            let b = r#"{"error":{"code":"no_key","message":"还没填密钥。"}}"#;
            write!(s, "HTTP/1.1 400 Bad\r\nContent-Length: {}\r\n\r\n{b}", b.len()).unwrap();
        });
        let e = connect(&c, "/v1/voice?kind=talk").err().unwrap();
        assert_eq!(e, Failure::new("no_key", "还没填密钥。"));
    }

    /// 走一遍真的 https：随便一个网站都不会答应升级，但是得说得上话
    #[test]
    #[ignore = "要上网"]
    fn it_speaks_tls() {
        let c = Client::new(Server { url: "https://www.example.com".into(), token: "t".into() });
        let e = connect(&c, "/").err().unwrap();
        assert!(e.code.starts_with("http"), "{e:?}");
    }

    #[test]
    fn a_dead_line_is_noticed() {
        let c = against(|mut s| {
            s.write_all(YES).unwrap();
            assert_eq!(read(&mut s).0, 0x89, "先问一声");
            // 不回应，也不断开
            std::thread::sleep(Duration::from_secs(8));
        });
        let (_l, mut r) = open(&c);
        let t = Instant::now();
        assert!(r.next().is_err());
        assert!(t.elapsed() < Duration::from_secs(7), "{:?}", t.elapsed());
    }

    #[test]
    fn hanging_up_ends_the_reader_even_if_nobody_answers() {
        let c = against(|mut s| {
            s.write_all(YES).unwrap();
            _ = s.read(&mut [0; 9]);
            std::thread::sleep(Duration::from_secs(5));
        });
        let (l, mut r) = open(&c);
        let t = Instant::now();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            l.close();
        });
        assert!(r.next().is_err());
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    }
}
