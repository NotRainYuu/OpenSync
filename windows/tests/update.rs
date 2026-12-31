//! 自动更新：只装签过名、比现在新、下完整了的；界面上怎么说。还有请人点星的那一次。
mod common;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use common::*;
use opensync::core::thanks::Thanks;
use opensync::core::update::{Release, Source, Update, once};
use opensync::core::Link;
use opensync::ui::Page;
use serde_json::{Value, json};
use synex_ui::prelude::Id;

const NOW: f64 = 1798278780000.0;
const DAY: f64 = 86_400_000.0;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
/// 假的 GitHub：几个地址，各给什么。返回它的地址
type Files = Arc<Mutex<Vec<(&'static str, Vec<u8>)>>>;
fn site() -> (String, Files) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let files: Files = Default::default();
    let f = files.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut r = BufReader::new(s);
            let mut first = String::new();
            _ = r.read_line(&mut first);
            let mut line = String::new();
            while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let path = first.split(' ').nth(1).unwrap_or("").to_string();
            let body = f.lock().unwrap().iter().find(|x| x.0 == path).map(|x| x.1.clone());
            let (code, body) = body.map_or((404, vec![]), |b| (200, b));
            let mut s = r.into_inner();
            _ = s.write_all(format!("HTTP/1.1 {code} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).as_bytes()).and_then(|_| s.write_all(&body));
        }
    });
    (url, files)
}
struct Shop {
    url: String,
    files: Files,
    key: Ed25519KeyPair,
    from: Source,
}
impl Shop {
    fn new(name: &str) -> Shop {
        let (url, files) = site();
        let key = Ed25519KeyPair::generate().unwrap();
        let dir = std::env::temp_dir().join(format!("opensync-update-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        let from = Source { feed: format!("{url}/update.json"), files: format!("{url}/download/"), key: hex(key.public_key().as_ref()), now: "1.1.0".into(), dir };
        Shop { url, files, key, from }
    }
    fn release(&self, version: &str, data: &[u8]) -> Value {
        json!({ "version": version, "url": format!("{}/download/setup.exe", self.url), "size": data.len(), "sha256": hex(digest(&SHA256, data).as_ref()), "notes": { "zh": "更快了。", "en": "Faster." } })
    }
    fn put(&self, signed: &Value, by: &Ed25519KeyPair, data: &[u8]) {
        let s = signed.to_string();
        let feed = json!({ "signed": s, "sig": hex(by.sign(s.as_bytes()).as_ref()) });
        *self.files.lock().unwrap() = vec![("/update.json", feed.to_string().into_bytes()), ("/download/setup.exe", data.to_vec())];
    }
    fn go(&self) -> (Update, Vec<Update>) {
        let said = RefCell::new(vec![]);
        let end = once(&self.from, true, &|u| said.borrow_mut().push(u));
        (end, said.into_inner())
    }
    fn exe(&self, v: &str) -> PathBuf {
        self.from.dir.join(format!("OpenSync-{v}.exe"))
    }
}
impl Drop for Shop {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.from.dir);
    }
}

#[test]
fn a_signed_newer_version_is_fetched_and_kept() {
    let s = Shop::new("good");
    let data = vec![9; 400_000];
    s.put(&s.release("1.2.0", &data), &s.key, &data);
    let (end, said) = s.go();
    let Update::Ready(r) = &end else { panic!("{end:?}") };
    assert_eq!((r.version.as_str(), r.notes.en.as_str()), ("1.2.0", "Faster."));
    assert_eq!(said[0], Update::Checking);
    assert!(matches!(said.last(), Some(Update::Fetching(_, k)) if *k == 1.0));
    assert_eq!(std::fs::read(s.exe("1.2.0")).unwrap(), data);
    assert_eq!(s.from.ready().unwrap().version, "1.2.0");
    // 已经下好的不再下一遍
    s.files.lock().unwrap()[1].1 = vec![];
    assert!(matches!(s.go().0, Update::Ready(_)));
    // 又出了新的：换成新的，旧的不留
    s.put(&s.release("1.3.0", &data), &s.key, &data);
    assert!(matches!(s.go().0, Update::Ready(r) if r.version == "1.3.0"));
    assert!(!s.exe("1.2.0").exists());
    // 下好以后被别的程序动过：不装
    std::fs::write(s.exe("1.3.0"), vec![8; 400_000]).unwrap();
    assert!(s.from.ready().is_none());
}

#[test]
fn anything_else_is_refused() {
    let s = Shop::new("bad");
    let data = vec![1; 5000];
    let good = s.release("1.2.0", &data);
    let none = |what: &str| {
        let end = s.go().0;
        assert!(matches!(end, Update::Failed(_)), "{what}：{end:?}");
        assert!(s.from.ready().is_none() && !s.exe("1.2.0").exists(), "{what}");
    };
    // 别人签的
    s.put(&good, &Ed25519KeyPair::generate().unwrap(), &data);
    none("别人签的");
    // 签完以后改过
    s.put(&good, &s.key, &data);
    let feed = String::from_utf8(s.files.lock().unwrap()[0].1.clone()).unwrap().replace("1.2.0", "1.2.9");
    s.files.lock().unwrap()[0].1 = feed.into_bytes();
    none("改过的");
    // 文件被换掉、没下完整、多出来
    for (what, d) in [("换掉的", vec![2; 5000]), ("少了一截", vec![1; 4000]), ("多出来的", vec![1; 6000])] {
        s.put(&good, &s.key, &d);
        none(what);
    }
    // 签过名，但是要去别处下、名字想跑到别的文件夹
    for (k, v) in [("url", "https://evil.example/setup.exe"), ("version", "..\\\\..\\\\1.2.0")] {
        let mut r = good.clone();
        r[k] = v.into();
        s.put(&r, &s.key, &data);
        none(k);
    }
    for junk in ["", "<html>", "{}", r#"{"signed":"{}","sig":"zz"}"#] {
        s.files.lock().unwrap()[0].1 = junk.as_bytes().to_vec();
        none(junk);
    }
    s.files.lock().unwrap().clear();
    none("没有这个地址");
    // 旧的、一样的、上次装坏过的：当作没有新版
    for v in ["1.0.0", "1.1.0", "1.1.0-beta"] {
        s.put(&s.release(v, &data), &s.key, &data);
        assert_eq!(s.go().0, Update::Latest, "{v}");
    }
    std::fs::create_dir_all(&s.from.dir).unwrap();
    std::fs::write(s.from.dir.join("bad.txt"), "1.2.0").unwrap();
    s.put(&good, &s.key, &data);
    assert_eq!(s.go().0, Update::Latest);
}

fn new() -> Update {
    Update::Ready(Release { version: "1.2.0".into(), notes: opensync::core::update::Notes { zh: "人设和记忆能自己改了。".into(), en: "You can edit its persona.".into() }, ..Default::default() })
}

#[test]
fn a_ready_version_says_so_without_getting_in_the_way() {
    for (name, size, dark) in [("wide-dark", WIDE, true), ("narrow-light", NARROW, false)] {
        let mut s = Stage::new(size, dark);
        s.app.store.update = new();
        s.rest();
        assert!(s.has("新版 1.2.0 好了"));
        s.shot(&format!("slip-update-{name}.png"));
        s.click("等会儿");
        s.rest();
        assert!(!s.has("新版 1.2.0 好了"));
        s.open(Page::Settings);
        s.reveal("在 GitHub 上看源代码");
        s.shot(&format!("about-ready-{name}.png"));
        assert!(s.has("现在换上") && s.has("自动更新"));
    }
}

#[test]
fn settings_tell_what_this_copy_does() {
    let mut s = Stage::new(WIDE, true);
    s.open(Page::Settings);
    s.reveal("在 GitHub 上看源代码");
    // 测试是从源码跑的
    assert!(s.has("看新版") && !s.has("自动更新"));
    s.shot("about-loose.png");
    for (u, has) in [(Update::Idle, "检查更新"), (Update::Latest, "检查更新"), (Update::Failed("连不上 GitHub，过一会儿再试。".into()), "检查更新")] {
        s.app.store.update = u;
        s.run(0.3);
        assert!(s.has(has));
    }
}

/// 用了半个月，每天都开
fn regular() -> Thanks {
    let mut t = Thanks::default();
    (0..16).rev().for_each(|d| t.seen(NOW - d as f64 * DAY));
    assert!(t.due());
    t
}
fn calm(s: &mut Stage) {
    let st = &mut s.app.store.state;
    (st.demo, st.ai.configured, s.app.store.link) = (false, true, Link::Online);
    st.items.retain(|i| i.card.is_none());
    st.run = Default::default();
    st.items.push(item("done", NOW, opensync::core::ItemKind::Agent, "办好了。", None));
}

#[test]
fn the_star_question_waits_for_a_quiet_moment_and_comes_once() {
    for (name, size, dark) in [("wide-dark", WIDE, true), ("narrow-light", NARROW, false)] {
        const SAYS: &str = "你用 OpenSync 有一阵子了，谢谢";
        let mut s = Stage::new(size, dark);
        s.app.store.thanks = Some(regular());
        s.rest();
        assert!(!s.has(SAYS), "演示里不问");
        calm(&mut s);
        s.app.draft().push_str("写到一半");
        s.rest();
        assert!(!s.has(SAYS), "正在打字不问");
        s.app.draft().clear();
        s.rest();
        assert!(s.has(SAYS));
        s.shot(&format!("slip-star-{name}.png"));
        assert!(!s.app.store.thanks.as_ref().unwrap().due(), "显示出来就算问过了");
        s.click("不用了");
        s.rest();
        assert!(!s.has(SAYS));
        assert!(s.h.ui.rect_of(Id::new("slip")).is_none());
        // 只想看看没用多久的
        let mut s = Stage::new(size, dark);
        s.app.store.thanks = Some(Thanks::default());
        calm(&mut s);
        s.rest();
        assert!(!s.has(SAYS));
    }
}
