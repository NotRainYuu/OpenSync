//! 真的打开这台电脑上装的官方程序，走一遍到「能用哪些模型」为止。不发消息，不花额度。
//! 要装好、登录好，所以平时不跑：`cargo test --test account_real -- --ignored --nocapture`
//! 加上 `SAY=1` 会真的各说一句，花一点点额度。
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use opensync::core::client::{Client, Server};
use opensync::core::pc::Hub;
use serde_json::{Value, json};

struct Mine(Child);
impl Drop for Mine {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

type Call = Box<dyn Fn(&str, &str, Value) -> Result<Value, String>>;
fn start() -> (Mine, Client, std::sync::Arc<Hub>, Call, Value) {
    let mut node = Command::new("node");
    node.arg("../windows/tests/account-play.mts").current_dir("../server").stdout(Stdio::piped());
    for k in ["DEEPSEEK_API_KEY", "TAVILY_API_KEY", "AI_API_KEY", "AI_PRESET", "AI_BASE_URL"] {
        node.env_remove(k);
    }
    let mut node = Mine(node.spawn().unwrap());
    let mut url = String::new();
    BufReader::new(node.0.stdout.take().unwrap()).read_line(&mut url).unwrap();
    let client = Client::new(Server { url: url.trim().into(), token: "uitest".into() }).patient();
    let hub = Hub::start(client.clone(), false, false, |_| {});
    let c = client.clone();
    let call: Call = Box::new(move |m, p, b| c.call(m, p, Some(&b)).map(|r| serde_json::from_slice(&r).unwrap()).map_err(|e| e.message));
    let start = Instant::now();
    let ai = loop {
        match call("POST", "/v1/ai/accounts", json!({})) {
            Ok(v) => break v,
            Err(e) => assert!(start.elapsed() < Duration::from_secs(40), "{e}"),
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    println!("看了一遍，{:.1} 秒", start.elapsed().as_secs_f32());
    (node, client, hub, call, ai)
}
/// 说一句，等它说完，拿到最后的回答
fn say(client: &Client, call: &Call, id: &str, text: &str) -> Vec<String> {
    let t = Instant::now();
    call("POST", "/v1/messages", json!({ "id": id, "text": text })).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let state = loop {
        let s: Value = client.get("/v1/state").unwrap();
        if s["run"]["state"] == "idle" || t.elapsed() > Duration::from_secs(90) {
            break s;
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    println!("  {:.1} 秒", t.elapsed().as_secs_f32());
    state["items"].as_array().unwrap().iter().skip_while(|i| i["id"] != id).skip(1).map(|i| i["text"].as_str().unwrap_or_default().to_string()).collect()
}

#[test]
#[ignore]
fn the_official_programs_answer() {
    let (_node, client, hub, call, ai) = start();
    let mut fine = true;
    for a in ai["accounts"].as_array().unwrap() {
        println!("{} {} {}", a["name"], a["state"], a["plan"]);
        if a["state"] != "in" {
            continue;
        }
        let t = Instant::now();
        let r = call("PUT", "/v1/ai/account", json!({ "id": a["id"] }));
        println!("  {:.1} 秒 {}", t.elapsed().as_secs_f32(), match &r {
            Ok(v) => v["accounts"].as_array().unwrap().iter().find(|x| x["id"] == a["id"]).unwrap()["models"].to_string(),
            Err(e) => e.clone(),
        });
        fine &= r.is_ok();
        if std::env::var("SAY").is_ok() && r.is_ok() {
            let id = format!("u_{}", a["id"].as_str().unwrap());
            println!("  {:?}", say(&client, &call, &id, "用一句话打个招呼，再看看我现在有哪些提醒。"));
        }
    }
    hub.close();
    assert!(fine);
}
