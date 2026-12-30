//! 和服务器说话。全部是阻塞调用，只在后台线程里用。
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::Agent;

use super::lang::tr;
use super::model::Stamped;
use crate::tf;

#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub code: String,
    /// 能直接给用户看的中文
    pub message: String,
}

impl Failure {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Failure { code: code.into(), message: message.into() }
    }
    /// 已经没有了；或者是老的服务器，没有这个地址
    pub(super) fn missing(&self) -> bool {
        self.code == "http404" || self.code == "not_found"
    }
    pub(super) fn offline() -> Self {
        Failure::new("offline", tr("连不上服务器，看看它开着没有。", "The server cannot be reached. Check that it is running."))
    }
    /// 服务器不肯时回的 `{"error":{code,message}}`
    pub(super) fn said(status: u16, body: &[u8]) -> Self {
        let v: Value = serde_json::from_slice(body).unwrap_or_default();
        let text = |k: &str| v.pointer(&format!("/error/{k}")).and_then(Value::as_str).map(str::to_string);
        Failure {
            code: text("code").unwrap_or_else(|| format!("http{status}")),
            message: text("message").unwrap_or_else(|| tf!("服务器出错了（{status}）。", "Something went wrong on the server ({status}).")),
        }
    }
    fn from(e: ureq::Error) -> Self {
        match e {
            // 连上了，只是一直没等到回答
            ureq::Error::Timeout(t) if t != ureq::Timeout::Connect => Failure::new("timeout", tr("等了太久没有回应，再试一次。", "No answer after a long wait. Try again.")),
            _ => Failure::offline(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Server {
    pub url: String,
    pub token: String,
}

#[derive(Clone)]
pub struct Client {
    pub server: Server,
    http: Agent,
    stream: Agent,
}

fn agent(total: u64) -> Agent {
    let limit = Some(Duration::from_secs(total));
    Agent::config_builder().http_status_as_error(false).timeout_connect(Some(Duration::from_secs(6))).timeout_global(limit).build().into()
}

/// 一直开着的，不限总时间。`quiet` 秒没动静就是断了
fn stream(quiet: u64) -> Agent {
    let quiet = Some(Duration::from_secs(quiet));
    Agent::config_builder().http_status_as_error(false).timeout_connect(Some(Duration::from_secs(6))).timeout_per_read(quiet).build().into()
}

impl Client {
    pub fn new(server: Server) -> Self {
        // 服务器每 15 秒发一次心跳
        Client { server, http: agent(60), stream: stream(40) }
    }

    /// 给很慢的请求用，例如检查 AI：服务器要真的问它两次
    pub fn patient(mut self) -> Self {
        self.http = agent(200);
        self
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.server.url, path)
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.server.token)
    }

    pub fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Vec<u8>, Failure> {
        let bytes = body.map(|b| b.to_string().into_bytes());
        self.raw(method, path, bytes.as_deref(), "application/json")
    }

    pub fn raw(&self, method: &str, path: &str, body: Option<&[u8]>, mime: &str) -> Result<Vec<u8>, Failure> {
        let mut b = ureq::http::Request::builder().method(method).uri(self.url(path)).header("Authorization", self.auth());
        if body.is_some() {
            b = b.header("Content-Type", mime);
        }
        let reply = match body {
            Some(d) => self.http.run(b.body(d).map_err(|_| Failure::offline())?),
            None => self.http.run(b.body(()).map_err(|_| Failure::offline())?),
        };
        read(reply)
    }

    /// 看看这个地址还在不在。不读内容，也不带授权
    pub fn there(&self, path: &str) -> Result<(), Failure> {
        let reply = self.http.get(self.url(path)).call().map_err(Failure::from)?;
        if reply.status().is_success() { Ok(()) } else { read(Ok(reply)).map(|_| ()) }
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
        decode(&self.call("GET", path, None)?)
    }

    pub fn send<T: DeserializeOwned>(&self, method: &str, path: &str, body: &Value) -> Result<T, Failure> {
        decode(&self.call(method, path, Some(body))?)
    }

    /// 读事件流，直到断开或 `each` 返回 false。接通了先调用 `open`。
    /// 心跳也会调用 `each`（没有内容），这样换了服务器以后，旧的那条很快就能关掉
    pub fn events(&self, since: i64, open: impl FnOnce(), mut each: impl FnMut(Option<Stamped>) -> bool) -> Result<(), Failure> {
        let body = self.listen(&self.stream, &format!("/v1/events?since={since}"), "text/event-stream")?;
        open();
        for line in BufReader::new(body).lines() {
            let line = line.map_err(|_| Failure::offline())?;
            if !each(line.strip_prefix("data:").and_then(Stamped::parse)) {
                break;
            }
        }
        Ok(())
    }

    /// 读浏览器的实时画面，一段一段交给 `each`：种类和内容。它返回 false 或者断开就停。
    /// 网页没变也每 10 秒有一段空的
    pub fn live(&self, path: &str, mut each: impl FnMut(u8, Vec<u8>) -> bool) -> Result<(), Failure> {
        let mut body = BufReader::with_capacity(1 << 16, self.listen(&stream(25), path, "*/*")?);
        let mut head = [0; 5];
        loop {
            body.read_exact(&mut head).map_err(|_| Failure::offline())?;
            let long = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
            // 不会有这么大的一段，是读错位了
            if long > 1 << 26 {
                return Err(Failure::offline());
            }
            let mut part = vec![0; long as usize];
            body.read_exact(&mut part).map_err(|_| Failure::offline())?;
            if !each(head[4], part) {
                return Ok(());
            }
        }
    }

    /// 等服务器派事情来，一行一件交给 `each`，空行是心跳。它返回 false 或者断开就停
    pub fn jobs(&self, path: &str, mut each: impl FnMut(&str) -> bool) -> Result<(), Failure> {
        for line in BufReader::new(self.listen(&self.stream, path, "application/x-ndjson")?).lines() {
            if !each(&line.map_err(|_| Failure::offline())?) {
                break;
            }
        }
        Ok(())
    }

    fn listen(&self, by: &Agent, path: &str, accept: &str) -> Result<impl Read + use<>, Failure> {
        let reply = by.get(self.url(path)).header("Authorization", self.auth()).header("Accept", accept).call().map_err(|_| Failure::offline())?;
        if reply.status().as_u16() != 200 {
            return Err(read(Ok(reply)).err().unwrap_or_else(|| Failure::new("http", tr("服务器没有接受连接。", "The server did not accept the connection."))));
        }
        Ok(reply.into_body().into_reader())
    }

    pub fn pair(address: &str, code: &str) -> Result<Server, Failure> {
        let url = normalize(address)?;
        let body = json!({ "code": code, "device": "Windows" }).to_string();
        let reply = agent(12)
            .post(format!("{url}/v1/pair"))
            .header("Content-Type", "application/json")
            .send(body.as_bytes());
        let v: Value = decode(&read(reply)?)?;
        let token = v.get("token").and_then(Value::as_str).unwrap_or_default().to_string();
        Ok(Server { url, token })
    }
}

fn read(reply: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Vec<u8>, Failure> {
    let reply = reply.map_err(Failure::from)?;
    let status = reply.status().as_u16();
    let mut out = Vec::new();
    reply.into_body().into_reader().read_to_end(&mut out).map_err(|_| Failure::offline())?;
    if (200..300).contains(&status) {
        return Ok(out);
    }
    Err(Failure::said(status, &out))
}

fn decode<T: DeserializeOwned>(b: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(b).map_err(|_| Failure::new("decode", tr("服务器的回复读不懂，可能客户端和服务器的版本不一样。", "The server sent something this version cannot read. The app and the server may be different versions.")))
}

/// 把随手填的地址补全。公网地址必须用 https，密钥和对话不能明文过公网
pub fn normalize(text: &str) -> Result<String, Failure> {
    let s = text.trim().trim_end_matches('/');
    let bad = || Failure::new("url", tr("这个地址不对，应该像 192.168.1.5:8787 或 https://agent.example.com。", "This address does not look right. It should be like 192.168.1.5:8787 or https://agent.example.com."));
    let (scheme, rest) = match s.split_once("://") {
        Some((a, b)) => (Some(a.to_ascii_lowercase()), b),
        None => (None, s),
    };
    let host = rest.split(['/', ':']).next().unwrap_or("").to_string();
    if host.is_empty() || rest.contains(char::is_whitespace) {
        return Err(bad());
    }
    let private = is_private(&host);
    match scheme.as_deref() {
        None if private => Ok(format!("http://{rest}")),
        None | Some("https") => Ok(format!("https://{rest}")),
        Some("http") if private => Ok(format!("http://{rest}")),
        Some("http") => Err(Failure::new("insecure", tr("公网地址要用 https 开头，不然对话会明文传输。", "A public address has to start with https. Without it, your chats would travel unencrypted."))),
        Some(_) => Err(bad()),
    }
}

fn is_private(host: &str) -> bool {
    if host == "localhost" || host.ends_with(".local") {
        return true;
    }
    let Ok(p) = host.split('.').map(str::parse::<u8>).collect::<Result<Vec<_>, _>>() else { return false };
    // 100.64–127 是 Tailscale 用的地址段，本身已加密
    matches!(p[..], [10 | 127, _, _, _] | [192, 168, _, _] | [172, 16..=31, _, _] | [169, 254, _, _] | [100, 64..=127, _, _])
}

/// 地址里的参数
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(normalize(" 192.168.1.5:8787/ ").unwrap(), "http://192.168.1.5:8787");
        assert_eq!(normalize("agent.example.com").unwrap(), "https://agent.example.com");
        assert_eq!(normalize("localhost:8787").unwrap(), "http://localhost:8787");
        assert_eq!(normalize("http://example.com").unwrap_err().code, "insecure");
        assert_eq!(normalize("http://10.evil.com").unwrap_err().code, "insecure");
        assert_eq!(normalize("http://10.1.2.3.evil.com").unwrap_err().code, "insecure");
        assert!(normalize("").is_err());
        assert!(normalize("ftp://a").is_err());
        assert_eq!(encode("改 a/b"), "%E6%94%B9%20a%2Fb");
    }
}
