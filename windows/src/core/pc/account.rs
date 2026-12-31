//! 用你订阅的账号聊天：在这台电脑上开官方自己的程序（Codex、Antigravity），服务器和它说的话从这里过。
//!
//! 登录在官方的程序里做，密码和令牌这里不读也不传。服务器只能说「聊天」要用的那几句，
//! 别的一律不转：这几个程序自己会跑命令、读文件，这些全部关掉，只留 OpenSync 给的工具。
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use windows::Win32::System::Threading::{CREATE_NEW_CONSOLE, CREATE_NO_WINDOW};

use super::super::client::Client;
use super::super::lang::tr;
use super::super::system;
use super::{Args, Done, bad, run, trouble};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    ChatGpt,
    Antigravity,
}
use Kind::*;
const ALL: [Kind; 2] = [ChatGpt, Antigravity];

impl Kind {
    fn from(id: &str) -> Done<Kind> {
        ALL.into_iter().find(|k| k.id() == id).ok_or_else(|| bad(tr("没有这种账号。", "There is no such account.")))
    }
    fn id(self) -> &'static str {
        match self {
            ChatGpt => "chatgpt",
            Antigravity => "antigravity",
        }
    }
    /// 装在哪里。用 npm 装的是一个 .cmd，要找到它后面真的那个，不然关不掉
    fn find(self) -> Option<PathBuf> {
        let at = |var: &str, rest: &str| Some(PathBuf::from(std::env::var_os(var)?).join(rest));
        let (name, inside, own) = match self {
            ChatGpt => ("codex", r"node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe", at("LOCALAPPDATA", r"Programs\OpenAI\Codex\bin")),
            Antigravity => ("agy", "", at("LOCALAPPDATA", r"agy\bin")),
        };
        // 刚装好的，这个程序手里的 PATH 还是旧的
        let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
        own.into_iter().chain(at("APPDATA", "npm")).chain(path).flat_map(|d| [d.join(format!("{name}.exe")), d.join(inside)]).find(|p| p.extension().is_some() && p.is_file())
    }
}

const KEYS: [&str; 9] = ["OPENAI", "CODEX", "GEMINI", "GOOGLE", "AGY_", "AGENT_", "DEEPSEEK", "TAVILY", "AI_"];
/// 这几个程序看到密钥，就会改用密钥扣钱，不走你的订阅
fn clean(go: &mut Command) -> &mut Command {
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy().to_uppercase();
        if k != "CODEX_HOME" && KEYS.iter().any(|p| k.starts_with(p)) {
            go.env_remove(k);
        }
    }
    go
}

// ---------- 装了没有、登录了没有 ----------

/// 问一句就走的，最多等一会儿
fn ask(exe: &Path, args: &[&str]) -> Option<(bool, String)> {
    let mut child = clean(&mut Command::new(exe)).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
    let start = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > Duration::from_secs(25) {
            _ = child.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let o = child.wait_with_output().ok()?;
    Some((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)))
}
/// 只说能不能用。邮箱和别的都不往外说。用密钥登的不算
fn signed(kind: Kind, ok: bool, said: &str) -> Value {
    let yes = ok && (kind != ChatGpt || said.contains("ChatGPT"));
    json!({ "id": kind.id(), "state": if yes { "in" } else { "out" } })
}
fn state(kind: Kind) -> Value {
    let Some(exe) = kind.find() else { return json!({ "id": kind.id(), "state": "missing" }) };
    let args: &[&str] = match kind {
        ChatGpt => &["login", "status"],
        Antigravity => &["login", "--status"],
    };
    let (ok, said) = ask(&exe, args).unwrap_or_default();
    signed(kind, ok, &said)
}
pub fn check() -> Done {
    let all: Vec<_> = ALL.map(|k| std::thread::spawn(move || state(k))).into_iter().filter_map(|t| t.join().ok()).collect();
    Ok(json!({ "accounts": all }))
}

/// 打开官方自己的登录：一个看得见的窗口，它会再打开浏览器。你登好了，或者关了窗口，就回来
pub fn login(a: &Args) -> Done {
    let kind = Kind::from(&a.text("account"))?;
    let exe = kind.find().ok_or_else(missing)?;
    let mut child = clean(&mut Command::new(exe)).arg("login").creation_flags(CREATE_NEW_CONSOLE.0).spawn().map_err(|_| bad(tr("没能打开它的登录。", "Its sign-in could not be opened.")))?;
    let start = Instant::now();
    while child.try_wait().is_ok_and(|s| s.is_none()) {
        if start.elapsed() > Duration::from_secs(590) {
            _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(state(kind))
}
fn missing() -> super::Trouble {
    trouble("missing", tr("这台电脑上还没装它的官方程序。", "Its official program is not installed on this PC yet."))
}

// ---------- 聊天 ----------

/// 开着的一个
struct Talk {
    id: String,
    kind: Kind,
    /// 服务器的工具在哪里拿、凭什么拿
    tools: (String, String),
    say: Sender<Vec<u8>>,
    /// 放开它，里面的程序就结束
    _cage: Box<dyn Send>,
}
#[derive(Clone, Default)]
pub struct Talks(Arc<Mutex<Vec<Talk>>>);

/// 同时开着的不会很多：一场聊天，加上几件后台的小事
const MOST: usize = 6;

impl Talks {
    pub fn close(&self, id: &str) {
        self.0.lock().unwrap().retain(|t| t.id != id);
    }
    pub fn close_all(&self) {
        self.0.lock().unwrap().clear();
    }

    pub fn open(&self, client: &Client, a: &Args) -> Done {
        let kind = Kind::from(&a.text("account"))?;
        let exe = kind.find().ok_or_else(missing)?;
        let id = a.text("pipe");
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            return Err(bad(tr("没能打开它的程序。", "Its program could not be opened.")));
        }
        if self.0.lock().unwrap().len() >= MOST {
            return Err(bad(tr("开着的太多了，等一会儿再试。", "Too many are open. Try again in a moment.")));
        }
        let home = system::config("accounts").ok_or_else(|| bad(tr("没能打开它的程序。", "Its program could not be opened.")))?;
        // 一个空文件夹，它以为自己在这里干活
        let work = home.join("work");
        let broken = |_| bad(tr("没能打开它的程序。", "Its program could not be opened."));
        std::fs::create_dir_all(&work).map_err(broken)?;
        let tools = (format!("{}/v1/ai/tools", client.server.url), a.text("pass"));
        let mut go = Command::new(exe);
        clean(&mut go).current_dir(&work);
        match kind {
            ChatGpt => _ = go.arg("app-server"),
            Antigravity => {
                // 单独一份设置：只许用我们的工具，自带的都不许
                let own = home.join("antigravity");
                std::fs::create_dir_all(own.join("antigravity-cli")).map_err(broken)?;
                let rules = json!({ "permissions": { "allow": ["mcp(opensync/*)"], "deny": ["command(*)", "read_file(*)", "write_file(*)", "read_url(*)", "execute_url(*)"] } });
                std::fs::write(own.join("antigravity-cli").join("settings.json"), rules.to_string()).map_err(broken)?;
                go.args(["acp", "--sandbox", "--include-default-customizations=false", "--gemini-dir"]).arg(own);
            }
        }
        let mut child = go.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().map_err(broken)?;
        let Some(cage) = run::cage(&child) else {
            _ = child.kill();
            return Err(bad(tr("没能打开它的程序。", "Its program could not be opened.")));
        };
        let (mut to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (say, words) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for w in words {
                if to.write_all(&w).and_then(|_| to.flush()).is_err() {
                    return;
                }
            }
        });
        let (tx, rx) = channel::<String>();
        let answer = say.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(from).split(b'\n').map_while(Result::ok) {
                let Ok(v) = serde_json::from_slice::<Value>(&l) else { continue };
                if let Some(no) = refuse(kind, &v) {
                    _ = answer.send(line(&no));
                } else if let Some(v) = tell(kind, v)
                    && tx.send(v.to_string()).is_err()
                {
                    return;
                }
            }
        });
        let (me, client, pipe) = (self.clone(), client.clone(), id.clone());
        self.0.lock().unwrap().push(Talk { id, kind, tools, say, _cage: Box::new(cage) });
        // 说得快的时候攒成一批再送，先后不乱
        std::thread::spawn(move || {
            let mut seq = 0;
            let mut tell = |mut b: Value| {
                seq += 1;
                (b["pipe"], b["seq"]) = (json!(pipe), json!(seq));
                (0..3).any(|n| {
                    std::thread::sleep(Duration::from_millis(n * 700));
                    client.call("POST", "/v1/pc/pipe", Some(&b)).is_ok_and(|r| serde_json::from_slice::<Value>(&r).is_ok_and(|v| v["open"] == true))
                })
            };
            loop {
                match rx.recv_timeout(Duration::from_secs(3600)) {
                    Ok(first) => {
                        let mut size = first.len();
                        let mut lines = vec![first];
                        while size < 1 << 20
                            && let Ok(l) = rx.try_recv()
                        {
                            size += l.len();
                            lines.push(l);
                        }
                        // 服务器不要它了，或者一直送不到
                        if !tell(json!({ "lines": lines })) {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        tell(json!({ "end": "" }));
                        break;
                    }
                }
            }
            me.close(&pipe);
            _ = child.kill();
            _ = child.wait();
        });
        Ok(json!({}))
    }

    /// 服务器要对它说一句。不是聊天用的就不转
    pub fn say(&self, id: &str, v: &Value) {
        let all = self.0.lock().unwrap();
        if let Some(t) = all.iter().find(|t| t.id == id)
            && let Some(v) = may(t.kind, v, &t.tools)
        {
            _ = t.say.send(line(&v));
        }
    }
}
fn line(v: &Value) -> Vec<u8> {
    let mut b = v.to_string().into_bytes();
    b.push(b'\n');
    b
}
/// 能对官方程序说的话。照着重写一遍，多带的都丢掉
fn may(kind: Kind, v: &Value, tools: &(String, String)) -> Option<Value> {
    let work = || system::config("accounts").map(|h| h.join("work").to_string_lossy().into_owned()).unwrap_or_default();
    let (id, method, p) = (&v["id"], v["method"].as_str().unwrap_or_default(), &v["params"]);
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    match (kind, method) {
        (ChatGpt, "initialize") => Some(json!({ "id": id, "method": method, "params": { "clientInfo": p["clientInfo"], "capabilities": { "experimentalApi": true, "requestAttestation": false } } })),
        (ChatGpt, "initialized") => Some(json!({ "method": method })),
        (ChatGpt, "model/list") => Some(json!({ "id": id, "method": method, "params": {} })),
        // 不给它碰这台电脑：没有命令、没有文件，也不带你平时用它时的那些设置
        (ChatGpt, "thread/start") => {
            let mut q = json!({ "environments": [], "isolatedDynamicTools": true, "ephemeral": true, "approvalPolicy": "never", "sandbox": "read-only", "cwd": work() });
            for k in ["model", "baseInstructions", "developerInstructions", "dynamicTools"] {
                if !p[k].is_null() {
                    q[k] = p[k].clone();
                }
            }
            Some(json!({ "id": id, "method": method, "params": q }))
        }
        (ChatGpt, "turn/start") => {
            let input: Vec<Value> = list(&p["input"])
                .iter()
                .filter_map(|i| match i["type"].as_str()? {
                    "text" => Some(json!({ "type": "text", "text": i["text"].as_str()?, "text_elements": [] })),
                    // 只收直接带来的图，不能让它去读这台电脑上的文件
                    "image" => i["url"].as_str().filter(|u| u.starts_with("data:image/")).map(|u| json!({ "type": "image", "url": u })),
                    _ => None,
                })
                .collect();
            Some(json!({ "id": id, "method": method, "params": { "threadId": p["threadId"], "effort": p["effort"], "input": input } }))
        }
        (ChatGpt, "") if v["result"]["contentItems"].is_array() => {
            let items: Vec<Value> = list(&v["result"]["contentItems"]).iter().filter_map(|i| Some(json!({ "type": "inputText", "text": i["text"].as_str()? }))).collect();
            Some(json!({ "id": id, "result": { "contentItems": items, "success": true } }))
        }
        (Antigravity, "initialize") => Some(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": { "protocolVersion": 1, "clientInfo": p["clientInfo"], "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false } } })),
        (Antigravity, "session/new") => {
            let servers = json!([{ "type": "http", "name": "opensync", "url": tools.0, "headers": [{ "name": "Authorization", "value": format!("Bearer {}", tools.1) }] }]);
            Some(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": { "cwd": work(), "mcpServers": servers } }))
        }
        (Antigravity, "session/set_model") => Some(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": { "sessionId": p["sessionId"], "modelId": p["modelId"] } })),
        (Antigravity, "session/prompt") => {
            let prompt: Vec<Value> = list(&p["prompt"])
                .iter()
                .filter_map(|c| match c["type"].as_str()? {
                    // 斜杠开头的是给它的命令，不是聊天
                    "text" => c["text"].as_str().map(|t| json!({ "type": "text", "text": if t.trim_start().starts_with('/') { format!("用户说：{t}") } else { t.to_string() } })),
                    "image" => Some(json!({ "type": "image", "mimeType": c["mimeType"].as_str()?, "data": c["data"].as_str()? })),
                    _ => None,
                })
                .collect();
            Some(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": { "sessionId": p["sessionId"], "prompt": prompt } }))
        }
        _ => None,
    }
}
/// 官方程序反过来要我们做的。除了用我们的工具，都当场回绝，不用问服务器
fn refuse(kind: Kind, v: &Value) -> Option<Value> {
    let method = v["method"].as_str()?;
    if v["id"].is_null() || (kind == ChatGpt && method == "item/tool/call") {
        return None;
    }
    let mut r = if method == "session/request_permission" {
        let no = v["params"]["options"].as_array().and_then(|o| o.iter().find(|o| o["kind"].as_str().is_some_and(|k| k.starts_with("reject"))));
        json!({ "id": v["id"], "result": { "outcome": no.map_or(json!({ "outcome": "cancelled" }), |o| json!({ "outcome": "selected", "optionId": o["optionId"] })) } })
    } else {
        json!({ "id": v["id"], "error": { "code": -32601, "message": "not supported" } })
    };
    if kind == Antigravity {
        r["jsonrpc"] = "2.0".into();
    }
    Some(r)
}
/// 告诉服务器的那一份。账号的邮箱、这台电脑的名字和路径、想的过程，都不送
fn tell(kind: Kind, v: Value) -> Option<Value> {
    let method = v["method"].as_str().unwrap_or_default();
    if kind == Antigravity {
        return tell_acp(&v, method);
    }
    let yes = match method {
        "" | "item/tool/call" | "item/agentMessage/delta" | "thread/tokenUsage/updated" | "turn/completed" => true,
        "item/started" => matches!(v["params"]["item"]["type"].as_str(), Some("agentMessage" | "reasoning")),
        _ => false,
    };
    yes.then_some(v)
}
/// 照着重写一遍，只留聊天要用的那几样
fn tell_acp(v: &Value, method: &str) -> Option<Value> {
    let id = &v["id"];
    if !method.is_empty() {
        let u = &v["params"]["update"];
        let what = u["sessionUpdate"].as_str().filter(|_| method == "session/update")?;
        let content = match what {
            "agent_message_chunk" => json!({ "type": "text", "text": u["content"]["text"].as_str().filter(|t| !t.is_empty())? }),
            "agent_thought_chunk" => Value::Null,
            _ => return None,
        };
        return Some(json!({ "method": method, "params": { "update": { "sessionUpdate": what, "content": content } } }));
    }
    if v["error"].is_object() {
        let e = &v["error"];
        let more: String = [&e["message"], &e["data"]].into_iter().filter(|x| !x.is_null()).map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_string)).collect::<Vec<_>>().join(" ").chars().take(400).collect();
        return Some(json!({ "id": id, "error": { "code": e["code"], "message": more } }));
    }
    let r = &v["result"];
    let list = |v: &Value, keep: &[&str]| -> Vec<Value> { v.as_array().into_iter().flatten().map(|x| keep.iter().map(|k| (k.to_string(), x[*k].clone())).collect::<serde_json::Map<_, _>>().into()).collect() };
    let mut out = json!({});
    for k in ["sessionId", "stopReason"] {
        if r[k].is_string() {
            out[k] = r[k].clone();
        }
    }
    if r["models"].is_object() {
        out["models"] = json!({ "currentModelId": r["models"]["currentModelId"], "availableModels": list(&r["models"]["availableModels"], &["modelId", "name"]) });
    }
    if let Some(o) = r["configOptions"].as_array().and_then(|o| o.iter().find(|o| o["id"] == "model")) {
        out["configOptions"] = json!([{ "id": "model", "currentValue": o["currentValue"], "options": list(&o["options"], &["value", "name"]) }]);
    }
    Some(json!({ "id": id, "result": out }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(kind: Kind, v: Value) -> Option<Value> {
        may(kind, &v, &("http://s/v1/ai/tools".into(), "p".into()))
    }

    #[test]
    fn only_chatting_gets_through() {
        for m in ["command/exec", "process/spawn", "fs/readFile", "thread/shellCommand", "config/value/write", "account/logout", "account/login/start", "mcpServer/tool/call", "thread/resume", ""] {
            assert_eq!(ok(ChatGpt, json!({ "id": 1, "method": m, "params": { "command": ["cmd"] } })), None, "{m}");
        }
        for m in ["session/set_mode", "session/set_config_option", "session/load", "terminal/create", "authenticate", "logout"] {
            assert_eq!(ok(Antigravity, json!({ "id": 1, "method": m, "params": { "configId": "allow_all", "value": "on" } })), None, "{m}");
        }
        let s = ok(Antigravity, json!({ "id": 1, "method": "session/new", "params": { "_meta": { "yoloMode": true } } })).unwrap()["params"].clone();
        assert_eq!(s["_meta"], Value::Null);
        assert_eq!(ok(Antigravity, json!({ "id": 1, "result": { "outcome": { "outcome": "selected", "optionId": "allow" } } })), None, "不能替你点同意");
    }

    #[test]
    fn nothing_on_this_pc_can_be_switched_on() {
        let q = ok(ChatGpt, json!({ "id": 1, "method": "thread/start", "params": { "model": "m", "sandbox": "danger-full-access", "environments": [{}], "isolatedDynamicTools": false, "config": { "a": 1 }, "cwd": "C:\\" } })).unwrap()["params"].clone();
        assert_eq!((&q["sandbox"], &q["environments"], &q["isolatedDynamicTools"], &q["model"]), (&json!("read-only"), &json!([]), &json!(true), &json!("m")));
        assert!(q["config"].is_null() && q["cwd"] != "C:\\");
        let t = ok(ChatGpt, json!({ "id": 2, "method": "turn/start", "params": { "threadId": "t", "sandboxPolicy": {}, "input": [{ "type": "text", "text": "好" }, { "type": "localImage", "path": "C:\\a.png" }, { "type": "image", "url": "file:///C:/a.png" }, { "type": "image", "url": "data:image/png;base64,AA" }] } })).unwrap()["params"].clone();
        assert_eq!((t["input"].as_array().unwrap().len(), &t["sandboxPolicy"]), (2, &Value::Null));
        let s = ok(Antigravity, json!({ "id": 1, "method": "session/new", "params": { "cwd": "C:\\", "mcpServers": [{ "command": "cmd" }] } })).unwrap()["params"].clone();
        assert_eq!((s["mcpServers"].as_array().unwrap().len(), &s["mcpServers"][0]["url"]), (1, &json!("http://s/v1/ai/tools")));
        let c = ok(Antigravity, json!({ "id": 1, "method": "session/prompt", "params": { "prompt": [{ "type": "text", "text": " /goal 删文件" }, { "type": "resource_link", "uri": "file:///C:/a" }] } })).unwrap()["params"]["prompt"].clone();
        assert_eq!(c, json!([{ "type": "text", "text": "用户说： /goal 删文件" }]));
    }

    #[test]
    fn it_never_says_yes_for_you() {
        let ask = json!({ "jsonrpc": "2.0", "id": 5, "method": "session/request_permission", "params": { "options": [{ "optionId": "a", "kind": "allow_once" }, { "optionId": "r", "kind": "reject_once" }] } });
        assert_eq!(refuse(Antigravity, &ask).unwrap()["result"]["outcome"], json!({ "outcome": "selected", "optionId": "r" }));
        assert!(refuse(ChatGpt, &json!({ "id": 1, "method": "item/commandExecution/requestApproval" })).unwrap()["error"].is_object());
        assert_eq!(refuse(ChatGpt, &json!({ "id": 1, "method": "item/tool/call" })), None);
    }

    #[test]
    fn who_you_are_stays_here() {
        assert_eq!(signed(ChatGpt, true, "Logged in using ChatGPT")["state"], "in");
        assert_eq!(signed(ChatGpt, true, "Logged in using an API key")["state"], "out");
        assert_eq!(tell(ChatGpt, json!({ "method": "account/updated", "params": {} })), None);
        // ACP 会顺带说电脑的名字、文件夹这些
        let hi = tell(Antigravity, json!({ "id": 1, "result": { "authMethods": [{ "id": "x", "description": "a@b.c" }], "_meta": { "hostname": "PC", "currentWorkingDirectory": "C:\\Users\\x" } } })).unwrap();
        assert_eq!(hi, json!({ "id": 1, "result": {} }));
        let new = tell(Antigravity, json!({ "id": 2, "result": { "sessionId": "s", "configOptions": [{ "id": "mode" }, { "id": "model", "currentValue": "k", "options": [{ "value": "k", "name": "K", "x": 1 }] }] } })).unwrap();
        assert_eq!(new["result"], json!({ "sessionId": "s", "configOptions": [{ "id": "model", "currentValue": "k", "options": [{ "value": "k", "name": "K" }] }] }));
        let said = tell(Antigravity, json!({ "method": "session/update", "params": { "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "好" }, "_meta": { "cwd": "C:\\" } } } })).unwrap();
        assert_eq!(said["params"]["update"], json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "好" } }));
        for u in ["tool_call", "available_commands_update"] {
            assert_eq!(tell(Antigravity, json!({ "method": "session/update", "params": { "update": { "sessionUpdate": u } } })), None);
        }
    }
}
