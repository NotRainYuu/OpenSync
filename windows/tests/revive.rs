//! 这台电脑上的服务器被关掉以后，窗口自己把它重新启动。要有 Node，所以平时不跑：
//! cargo test --test revive -- --ignored
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use opensync::core::*;

#[test]
#[ignore]
fn a_stopped_server_comes_back() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let data = here.join("target").join(format!("revive-{}", std::process::id()));
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::create_dir_all(&data).unwrap();
    // 只有这一个测试，没有别的线程在读
    unsafe {
        for (k, v) in [("AGENT_DEMO", "1".into()), ("HOST", "127.0.0.1".into()), ("PORT", port.to_string()), ("AGENT_DATA", data.display().to_string()), ("LOCALAPPDATA", data.display().to_string()), ("AGENT_SERVER_DIR", here.join("../server").display().to_string())] {
            std::env::set_var(k, v);
        }
    }
    let mut console = Command::new("node").arg("src/main.ts").current_dir(here.join("../server")).stdin(Stdio::null()).stdout(Stdio::null()).spawn().expect("要先装 Node");
    let wait = |s: &mut Store, what: &str, ok: &dyn Fn(&Store) -> bool| {
        let start = Instant::now();
        while !ok(s) {
            assert!(start.elapsed() < Duration::from_secs(40), "等不到 {what}：{:?}", s.link);
            s.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let start = Instant::now();
    while !data.join("local.json").exists() {
        assert!(start.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut s = Store::new();
    wait(&mut s, "连上", &|s| s.link == Link::Online && s.ready);
    let n = s.state.items.len();
    console.kill().unwrap();
    console.wait().unwrap();
    wait(&mut s, "断线", &|s| matches!(s.link, Link::Offline(_)));
    assert!(s.ready, "对话还在，不退回开始页");
    wait(&mut s, "重新连上", &|s| s.link == Link::Online);
    assert_eq!(s.state.items.len(), n);
    // 新启动的服务器要过一下才交到它手上，太早退出会留在后台
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        s.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(s);
    _ = std::fs::remove_dir_all(data);
}
