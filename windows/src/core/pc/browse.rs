//! 服务器在云上时，它的浏览器可以开在这台电脑的后台：一个看不见的 Chrome，资料和你平时用的完全分开。
//!
//! 服务器说的每一句都先过一遍：只能做浏览网页用得上的那些事，碰不到这台电脑的文件；
//! 网页出门只有一道门，连不到家里的路由器和别的电脑。
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Value, json};
use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::super::client::{Client, encode};
use super::super::lang::tr;
use super::super::system;
use super::super::voice::ws;
use super::{Args, Done, bad, run, trouble};
use crate::tf;

/// 它的浏览器资料放在哪里
fn profile() -> Option<PathBuf> {
    system::config("browser")
}

fn find() -> Option<PathBuf> {
    ["Google\\Chrome\\Application\\chrome.exe", "Microsoft\\Edge\\Application\\msedge.exe"]
        .iter()
        .flat_map(|p| ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(move |d| Some(PathBuf::from(std::env::var_os(d)?).join(p))))
        .find(|p| p.is_file())
}

/// 开一根管子：给 Chrome 的那头它拿得到，自己这头别的程序拿不到
fn pipe(ours_reads: bool) -> io::Result<(std::fs::File, OwnedHandle)> {
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    let (mut r, mut w) = (HANDLE::default(), HANDLE::default());
    unsafe {
        CreatePipe(&mut r, &mut w, Some(&sa), 1 << 16)?;
        let (r, w) = (OwnedHandle::from_raw_handle(r.0), OwnedHandle::from_raw_handle(w.0));
        let (ours, theirs) = if ours_reads { (r, w) } else { (w, r) };
        SetHandleInformation(HANDLE(ours.as_raw_handle()), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
        Ok((ours.into(), theirs))
    }
}

/// 开一个，把它和服务器接起来。接好了就回来，后面的在自己的线程里走
pub fn open(client: &Client, a: &Args) -> Done {
    let dir = profile().ok_or_else(|| bad(tr("找不到放浏览器资料的地方。", "There is nowhere to keep the browser data.")))?;
    start(client, a, dir)
}
fn start(client: &Client, a: &Args, dir: PathBuf) -> Done {
    let exe = find().ok_or_else(|| bad(tr("这台电脑上没有 Chrome 或 Edge，请用户装一个，或者换成云端。", "This PC has no Chrome or Edge. Install one, or switch to Cloud.")))?;
    let oops = |e: io::Error| bad(tf!("这台电脑上的浏览器没有开起来：{e}", "The browser on this PC did not start: {e}"));
    std::fs::create_dir_all(&dir).map_err(oops)?;
    let door = guard().map_err(oops)?;
    let (mut say, their_in) = pipe(false).map_err(oops)?;
    let (hear, their_out) = pipe(true).map_err(oops)?;
    let mut child = Command::new(exe)
        .args([
            "--headless=new",
            "--remote-debugging-pipe",
            "--proxy-bypass-list=<-loopback>",
            "--disable-quic",
            "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--disable-background-networking",
            "--disable-component-update",
            "--mute-audio",
            "--hide-crash-restore-bubble",
        ])
        .arg(format!("--remote-debugging-io-pipes={},{}", their_in.as_raw_handle() as usize, their_out.as_raw_handle() as usize))
        .arg(format!("--proxy-server=http://127.0.0.1:{door}"))
        .arg(format!("--user-data-dir={}", dir.display()))
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(oops)?;
    drop((their_in, their_out));
    // 这个程序不管怎么没的，Chrome 都跟着退出
    let cage = run::cage(&child);
    let line = ws::connect(client, &format!("/v1/pc/browser?id={}", encode(&a.text("id"))));
    let (send, mut get) = match line {
        Ok(l) => l,
        Err(e) => {
            _ = child.kill();
            return Err(trouble("offline", e.message));
        }
    };
    let back = send.clone();
    std::thread::spawn(move || {
        let mut hear = BufReader::with_capacity(1 << 16, hear);
        let mut one = Vec::new();
        while hear.read_until(0, &mut one).is_ok_and(|n| n > 0) {
            if one.pop() != Some(0) || back.raw(&one).is_err() {
                break;
            }
            one.clear();
        }
        // 浏览器自己关了
        back.close();
    });
    std::thread::spawn(move || {
        let _cage = cage;
        while let Ok(ws::Got::Text(s)) = get.next() {
            let r = match allow(&s) {
                Ok(()) => say.write_all(s.as_bytes()).and_then(|_| say.write_all(&[0])),
                Err(no) => send.text(&no),
            };
            if r.is_err() {
                break;
            }
        }
        // 服务器那边断了：让它自己收好资料再退出，不肯就关掉
        _ = say.write_all(b"{\"id\":2147483647,\"method\":\"Browser.close\"}\0");
        drop(say);
        for _ in 0..50 {
            if !matches!(child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        _ = child.kill();
        _ = child.wait();
        send.cut();
    });
    Ok(json!({}))
}

/// 忘掉所有网站的登录
pub fn forget() -> Done {
    let Some(dir) = profile() else { return Ok(json!({})) };
    for _ in 0..10 {
        if !dir.exists() || std::fs::remove_dir_all(&dir).is_ok() {
            return Ok(json!({}));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err(bad(tr("浏览器的资料没有删干净，过一会儿再试。", "Some browser data could not be deleted. Try again in a moment.")))
}

// ---------- 服务器说的话 ----------

/// 浏览网页用得上的，只有这些
const WORDS: &str = " Browser.close Browser.getVersion DOM.getBoxModel DOM.getFrameOwner DOM.resolveNode DOM.scrollIntoViewIfNeeded Emulation.setDeviceMetricsOverride Emulation.setUserAgentOverride Input.dispatchKeyEvent Input.dispatchMouseEvent Input.insertText Inspector.enable Network.enable Page.captureScreenshot Page.createIsolatedWorld Page.enable Page.getFrameTree Page.getNavigationHistory Page.handleJavaScriptDialog Page.navigateToHistoryEntry Page.reload Page.screencastFrameAck Page.setLifecycleEventsEnabled Page.startScreencast Page.stopScreencast Runtime.callFunctionOn Runtime.evaluate Target.activateTarget Target.attachToTarget Target.closeTarget Target.getTargets Target.setAutoAttach Target.setDiscoverTargets ";

/// 不许的，回一句说不行，那边就不会一直等
fn allow(s: &str) -> Result<(), Value> {
    let v: Value = serde_json::from_str(s).unwrap_or_default();
    let m = v["method"].as_str().unwrap_or_default();
    let p = &v["params"];
    let ok = match m {
        // file:// 会读到这台电脑的文件
        "Page.navigate" | "Target.createTarget" => {
            let u = p["url"].as_str().unwrap_or_default().trim().to_ascii_lowercase();
            u == "about:blank" || u.starts_with("https://") || u.starts_with("http://")
        }
        // 只能关掉下载，不能打开
        "Browser.setDownloadBehavior" => p["behavior"] == "deny",
        _ => !m.is_empty() && !m.contains(' ') && WORDS.contains(&format!(" {m} ")),
    };
    if ok { Ok(()) } else { Err(json!({ "id": v["id"], "sessionId": v["sessionId"], "error": { "code": -32000, "message": "这台电脑不让做这件事" } })) }
}

// ---------- 出门的那道门 ----------

/// 家里和公司内部才有的地址。和服务器上的 util.ts 一样
fn inner(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [x, y, z, _] = a.octets();
            matches!((x, y, z), (0 | 10 | 127, ..) | (100, 64..=127, _) | (169, 254, _) | (172, 16..=31, _) | (192, 0, 0 | 2) | (192, 88, 99) | (192, 168, _) | (198, 18 | 19, _) | (198, 51, 100) | (203, 0, 113) | (224.., ..))
        }
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return inner(v4.into());
            }
            let s = a.segments();
            a == Ipv6Addr::UNSPECIFIED || a == Ipv6Addr::LOCALHOST || (s[0] == 0x64 && s[1] == 0xff9b) || (s[0] == 0x100 && s[1..4] == [0; 3]) || (s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8)) || s[0] == 0x2002 || s[0] & 0xfe00 == 0xfc00 || s[0] & 0xffc0 == 0xfe80 || s[0] & 0xffc0 == 0xfec0 || s[0] & 0xff00 == 0xff00
        }
    }
}
/// 有的代理软件会把每个网站都解析成 198.18 里的假地址，真的内部网络不会用它
fn reserved(ip: IpAddr) -> bool {
    let fake = |a: Ipv4Addr| a.octets()[0] == 198 && matches!(a.octets()[1], 18 | 19);
    inner(ip) && !matches!(ip, IpAddr::V4(a) if fake(a))
}
fn local_name(h: &str) -> bool {
    let h = h.trim_end_matches('.').to_ascii_lowercase();
    !h.contains('.') || ["localhost", "local", "lan", "internal", "intranet", "home", "corp", "home.arpa"].iter().any(|t| h.ends_with(&format!(".{t}")))
}

/// 查到的就是要连的，换 DNS 也绕不过去。`Err(true)` 是不让去，`Err(false)` 是连不上
fn dial(host: &str, port: u16) -> Result<TcpStream, bool> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let to: Vec<SocketAddr> = match bare.parse::<IpAddr>() {
        Ok(ip) if inner(ip) => return Err(true),
        Ok(ip) => vec![(ip, port).into()],
        Err(_) if local_name(bare) => return Err(true),
        Err(_) => (bare, port).to_socket_addrs().map_err(|_| false)?.collect(),
    };
    if to.iter().any(|a| reserved(a.ip())) {
        return Err(true);
    }
    to.iter().find_map(|a| TcpStream::connect_timeout(a, Duration::from_secs(5)).ok()).ok_or(false)
}

fn guard() -> io::Result<u16> {
    static PORT: OnceLock<u16> = OnceLock::new();
    if let Some(p) = PORT.get() {
        return Ok(*p);
    }
    let l = TcpListener::bind("127.0.0.1:0")?;
    let port = l.local_addr()?.port();
    thread("browser-door", move || {
        for c in l.incoming().flatten() {
            thread("browser-line", move || _ = serve(c));
        }
    });
    Ok(*PORT.get_or_init(|| port))
}
fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    _ = std::thread::Builder::new().name(name.into()).stack_size(256 << 10).spawn(f);
}

fn serve(mut c: TcpStream) -> io::Result<()> {
    _ = c.set_nodelay(true);
    c.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut buf = Vec::new();
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let mut b = [0; 4096];
        let n = c.read(&mut b)?;
        if n == 0 || buf.len() > 1 << 17 {
            return Ok(());
        }
        buf.extend(&b[..n]);
    };
    let rest = buf.split_off(end);
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut no = |code: &str| c.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    let split = |s: &str, or: u16| match s.rsplit_once(':').filter(|(h, _)| !h.contains(':') || h.ends_with(']')) {
        Some((h, p)) => p.parse().ok().map(|p| (h.to_string(), p)),
        None => Some((s.to_string(), or)),
    };
    // 普通网页：一条线只问一件事，不然下一件问的可能是别的网站
    let (to, start) = if method == "CONNECT" {
        (split(target, 443), String::new())
    } else {
        let Some(u) = target.strip_prefix("http://") else { return no("400 Bad Request") };
        let i = u.find(['/', '?']).unwrap_or(u.len());
        let path = if u[i..].starts_with('/') { u[i..].to_string() } else { format!("/{}", &u[i..]) };
        let keep: String = lines.filter(|l| !l.is_empty() && !["proxy-connection:", "connection:"].iter().any(|k| l.to_ascii_lowercase().starts_with(k))).map(|l| format!("{l}\r\n")).collect();
        (split(u[..i].rsplit('@').next().unwrap_or_default(), 80), format!("{method} {path} HTTP/1.1\r\n{keep}Connection: close\r\n\r\n"))
    };
    let Some((host, port)) = to else { return no("400 Bad Request") };
    let mut far = match dial(&host, port) {
        Ok(f) => f,
        Err(inside) => return no(if inside { "403 Forbidden" } else { "502 Bad Gateway" }),
    };
    _ = far.set_nodelay(true);
    if start.is_empty() {
        c.write_all(b"HTTP/1.1 200 OK\r\n\r\n")?;
    } else {
        far.write_all(start.as_bytes())?;
    }
    far.write_all(&rest)?;
    c.set_read_timeout(None)?;
    let (mut a, mut b) = (c.try_clone()?, far.try_clone()?);
    thread("browser-line", move || {
        _ = io::copy(&mut a, &mut b);
        _ = b.shutdown(Shutdown::Write);
    });
    _ = io::copy(&mut far, &mut c);
    // 对方说完了，这条线就不用了
    _ = c.shutdown(Shutdown::Both);
    _ = far.shutdown(Shutdown::Both);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_browsing_words_get_through() {
        let say = |m: &str, p: Value| allow(&json!({ "id": 7, "method": m, "params": p }).to_string());
        for (m, p) in [("Page.navigate", json!({ "url": "https://a.com" })), ("Target.createTarget", json!({ "url": "about:blank" })), ("Browser.setDownloadBehavior", json!({ "behavior": "deny" })), ("Runtime.evaluate", json!({})), ("Input.insertText", json!({}))] {
            assert!(say(m, p).is_ok(), "{m}");
        }
        for (m, p) in [
            ("Page.navigate", json!({ "url": "file:///C:/Users" })),
            ("Page.navigate", json!({ "url": " FILE:///C:/" })),
            ("Page.navigate", json!({ "url": "view-source:file:///C:/" })),
            ("Page.navigate", json!({ "url": "chrome://settings" })),
            ("Target.createTarget", json!({ "url": "file:///C:/" })),
            ("Browser.setDownloadBehavior", json!({ "behavior": "allow", "downloadPath": "C:\\" })),
            ("DOM.setFileInputFiles", json!({})),
            ("Page.setDownloadBehavior", json!({ "behavior": "allow" })),
            ("Storage.getCookies", json!({})),
            ("SystemInfo.getInfo", json!({})),
            ("Browser.close Browser.getVersion", json!({})),
            ("", json!({})),
        ] {
            assert_eq!(say(m, p).unwrap_err()["id"], 7, "{m}");
        }
        assert!(allow("not json").is_err());
    }

    /// 真的开一个，扮成服务器和它说话
    #[test]
    fn a_real_browser_runs_out_of_sight() {
        if find().is_none() {
            return;
        }
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(crate::core::client::Server { url: format!("http://{}", l.local_addr().unwrap()), token: "t".into() });
        let dir = std::env::temp_dir().join(format!("agent-browse-{}", std::process::id()));
        let (d, c) = (dir.clone(), client.clone());
        let opening = std::thread::spawn(move || start(&c, &Args(json!({ "id": "b1" })), d));
        let (mut s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let (mut head, mut b) = (Vec::new(), [0]);
        while !head.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut b).unwrap();
            head.push(b[0]);
        }
        assert!(head.starts_with(b"GET /v1/pc/browser?id=b1 "));
        s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n").unwrap();
        assert_eq!(opening.join().unwrap(), Ok(json!({})));
        let mut say = |id: u64, m: &str, p: Value, session: Option<&str>| -> Value {
            let mut v = json!({ "id": id, "method": m, "params": p });
            if let Some(x) = session {
                v["sessionId"] = x.into();
            }
            let b = v.to_string();
            let mut f = vec![0x81, 126];
            f.extend((b.len() as u16).to_be_bytes());
            f.extend(b.as_bytes());
            s.write_all(&f).unwrap();
            loop {
                let (k, b) = ws::tests::read(&mut s);
                if k == 0x81 {
                    let r: Value = serde_json::from_slice(&b).unwrap();
                    if r["id"] == id {
                        return r;
                    }
                }
            }
        };
        assert!(say(1, "Browser.getVersion", json!({}), None)["result"]["userAgent"].as_str().unwrap().contains("Headless"));
        let t = say(2, "Target.getTargets", json!({}), None);
        let page = t["result"]["targetInfos"].as_array().unwrap().iter().find(|t| t["type"] == "page").unwrap()["targetId"].clone();
        let on = say(3, "Target.attachToTarget", json!({ "targetId": page, "flatten": true }), None)["result"]["sessionId"].as_str().unwrap().to_string();
        assert_eq!(say(4, "Runtime.evaluate", json!({ "expression": "'你'+(1+1)" }), Some(&on))["result"]["result"]["value"], "你2");
        // 读这台电脑的文件，说一声不行就回来，不会到 Chrome 那里
        let no = say(5, "Page.navigate", json!({ "url": "file:///C:/Windows/win.ini" }), Some(&on));
        assert!(no["error"]["message"].as_str().unwrap().contains("不让") && no["sessionId"] == on.as_str());
        // 网页自己去连这台电脑里的东西，也出不去
        let shot = say(6, "Page.captureScreenshot", json!({ "format": "png" }), Some(&on));
        assert!(shot["result"]["data"].as_str().unwrap().len() > 1000);
        drop(s);
        // 服务器走了，它收好资料自己退出，文件夹才删得掉
        let start = std::time::Instant::now();
        while dir.exists() && start.elapsed() < Duration::from_secs(12) {
            _ = std::fs::remove_dir_all(&dir);
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!dir.exists(), "Chrome 没有退出");
    }

    #[test]
    fn pages_cannot_reach_the_house() {
        for a in ["127.0.0.1", "10.1.2.3", "192.168.1.1", "172.20.0.1", "169.254.169.254", "100.100.100.200", "0.0.0.0", "::1", "::", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "2002:c0a8:0101::", "64:ff9b::a00:1", "224.0.0.1"] {
            assert!(inner(a.parse().unwrap()), "{a}");
        }
        for a in ["1.1.1.1", "172.15.0.1", "172.32.0.1", "100.63.0.1", "192.169.0.1", "2606:4700::1111", "2001:4860:4860::8888"] {
            assert!(!inner(a.parse().unwrap()), "{a}");
        }
        assert!(!reserved("198.18.0.9".parse().unwrap()) && inner("198.18.0.9".parse().unwrap()));
        for h in ["localhost", "router", "nas.local", "x.localhost.", "tv.lan"] {
            assert!(local_name(h), "{h}");
        }
        assert!(!local_name("example.com"));
        // 真的走一遍这道门
        let door = guard().unwrap();
        let inside = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        for ask in [format!("GET http://127.0.0.1:{inside}/ HTTP/1.1\r\nHost: a\r\n\r\n"), format!("CONNECT localhost:{inside} HTTP/1.1\r\n\r\n"), "CONNECT [::1]:443 HTTP/1.1\r\n\r\n".into(), "GET http://user@192.168.1.1/ HTTP/1.1\r\n\r\n".into()] {
            let mut c = TcpStream::connect(("127.0.0.1", door)).unwrap();
            c.write_all(ask.as_bytes()).unwrap();
            let mut r = String::new();
            c.read_to_string(&mut r).unwrap();
            assert!(r.starts_with("HTTP/1.1 403"), "{ask} -> {r}");
        }
    }
}
