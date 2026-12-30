//! 连真的服务器（演示模式）从头走一遍。要有 Node 和 ../server，所以平时不跑：
//! cargo test --test real -- --ignored
mod common;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use opensync::core::client::{Client, Server};
use opensync::core::pc::notices;
use opensync::core::*;
use opensync::core::{store, system};
use opensync::ui::theme::Look;
use opensync::ui::{App, Page};
use common::*;
use synex_ui::prelude::{Id, Key, Modifiers, Vec2, vec2};

/// 服务器、地址、用完要删的资料
struct Real(Child, Server, Option<PathBuf>);
impl Drop for Real {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
        if let Some(d) = &self.2 {
            _ = std::fs::remove_dir_all(d);
        }
    }
}

fn server_dir() -> PathBuf {
    std::env::var_os("AGENT_SERVER_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../server"))
}

fn start(name: &str) -> Real {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("real-{name}-{}", std::process::id()));
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = Command::new("node")
        .arg("src/main.ts")
        .current_dir(server_dir())
        .envs([("AGENT_DEMO", "1"), ("AGENT_TOKEN", "uitest"), ("HOST", "127.0.0.1")])
        .env("PORT", port.to_string())
        .env("AGENT_DATA", &data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .expect("要先装 Node");
    let mut r = ready(child, port);
    r.2 = Some(data);
    r
}
fn ready(child: Child, port: u16) -> Real {
    let real = Real(child, Server { url: format!("http://127.0.0.1:{port}"), token: "uitest".into() }, None);
    let begun = Instant::now();
    while Client::new(real.1.clone()).call("GET", "/v1/prefs", None).is_err() {
        assert!(begun.elapsed() < Duration::from_secs(15), "服务器没起来");
        std::thread::sleep(Duration::from_millis(100));
    }
    real
}

/// 真的 Chrome、假的网站、假的 AI。端口用 PLAY_PORT，不写就是 8792
struct Play(Real);
impl Drop for Play {
    fn drop(&mut self) {
        // 先让它自己关掉 Chrome，直接结束 node 的话 Chrome 会留下来
        _ = Client::new(self.0.1.clone()).call("POST", "/v1/browser/close", None);
    }
}
fn play() -> Play {
    let port = std::env::var("PLAY_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8792);
    assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok(), "{port} 已经有人在用");
    let child = Command::new("node").args(["test/play.ts", &port.to_string()]).current_dir(server_dir()).stdin(Stdio::null()).stdout(Stdio::null()).spawn().expect("要先装 Node");
    Play(ready(child, port))
}

fn open(r: &Real, size: (f32, f32)) -> Stage {
    let mut s = Stage::with(App::with(Store::with_server(r.1.clone()), Look::fixed(true)), size);
    until(&mut s, "连上", |s| s.app.store.link == Link::Online && s.app.store.ready);
    s
}

fn until(s: &mut Stage, what: &str, ok: impl Fn(&Stage) -> bool) {
    let begun = Instant::now();
    while !ok(s) {
        if begun.elapsed() > Duration::from_secs(20) {
            s.shot("real-stuck.png");
            panic!("等不到「{what}」。看得到的有：{:?}", s.h.semantics().iter().map(|x| x.label.to_string()).collect::<Vec<_>>());
        }
        std::thread::sleep(Duration::from_millis(8));
        s.run(0.016);
    }
}
fn said(s: &Stage, text: &str) -> bool {
    s.app.store.state.items.iter().any(|i| i.kind == ItemKind::Agent && !i.streaming && i.text.contains(text))
}
fn say(s: &mut Stage, text: &str) {
    until(s, "空下来", |s| !s.app.store.state.run.busy());
    s.click("发消息");
    s.type_text(text);
    s.key(Modifiers::NONE, Key::Enter);
}
/// 出现了就点。卡片会先动一下，等它停
fn press(s: &mut Stage, label: &str) {
    until(s, label, |s| s.has(label));
    s.rest();
    s.click(label);
}

/// 点抽屉里的连接，在演示授权页上点「允许」或「拒绝」
fn log_in(s: &mut Stage, agree: bool) {
    s.rest();
    s.h.commands.clear();
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    until(s, "打开登录页", |s| s.h.commands.iter().any(|c| format!("{c:?}").contains("/demo/authorize")));
    let all = s.h.commands.iter().map(|c| format!("{c:?}")).find(|c| c.contains("/demo/authorize")).unwrap();
    let url = all.split('"').find(|p| p.starts_with("http")).unwrap().to_string();
    // 点拒绝时那一页是 400，也算正常
    let get = |u: &str| ureq::get(u).config().http_status_as_error(false).build().call().unwrap().into_body().read_to_string().unwrap();
    let html = get(&url);
    let part = |a: &str| html.split(a).nth(1).unwrap().split('"').next().unwrap().replace("&amp;", "&");
    let answer = if agree { "code=demo" } else { "error=access_denied" };
    s.run(0.5);
    get(&format!("{}?state={}&{answer}", part("action=\""), part("name=\"state\" value=\"")));
}

#[test]
#[ignore]
fn from_a_question_to_a_phone_call() {
    let r = start("call");
    let mut s = open(&r, WIDE);
    say(&mut s, "看看我明天有什么安排");
    press(&mut s, "连接 Google 日历");
    // 先拒绝一次：留在抽屉里说原因，还能再来
    log_in(&mut s, false);
    until(&mut s, "拒绝的原因", |s| s.app.store.connecting.get("googlecalendar").is_some_and(|t| !t.busy()));
    s.rest();
    s.shot("real-refused.png");
    log_in(&mut s, true);
    until(&mut s, "日程", |s| said(s, "上午两件会撞上"));
    assert!(s.has("Google 日历 已连接"), "连好后自己接着做");
    s.rest();
    s.shot("real-agenda.png");
    press(&mut s, "把牙医改到下午 3 点半");
    until(&mut s, "确认卡片", |s| s.app.store.state.items.iter().any(|i| matches!(&i.card, Some(Card::Approval(a)) if a.status == ApprovalStatus::Waiting)));
    s.rest();
    s.shot("real-approve.png");
    let confirm = s.app.store.state.items.iter().rev().find_map(|i| if let Some(Card::Approval(a)) = &i.card { Some(a.confirm.clone()) } else { None }).unwrap();
    press(&mut s, &confirm);
    until(&mut s, "打电话", |s| said(s, "我打个电话过去"));
    press(&mut s, "连接网络电话");
    s.rest();
    s.shot("real-phone-setup.png");
    let fields: Vec<String> = s.app.store.connector("phone").unwrap().setup.iter().flat_map(|x| &x.fields).map(|f| f.id.clone()).collect();
    for f in fields {
        s.focus(Id::new("auth-field").with(&f));
        s.type_text("123456");
    }
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, "通话卡片", |s| s.app.store.state.items.iter().any(|i| matches!(&i.card, Some(Card::Call(_)))));
    s.rest();
    s.shot("real-call.png");
    press(&mut s, "拨打");
    until(&mut s, "接通", |s| s.app.store.state.items.iter().any(|i| matches!(&i.card, Some(Card::Call(c)) if c.status == CallStatus::Live && c.lines.len() > 1)));
    s.run(0.8);
    s.shot("real-live.png");
    until(&mut s, "打完了", |s| said(s, "诊所也同意了"));
    s.rest();
    s.shot("real-done.png");
}

#[test]
#[ignore]
fn mail_can_be_taken_back_and_food_ends_in_grab() {
    let r = start("mail");
    let mut s = open(&r, NARROW);
    say(&mut s, "看看我的邮件");
    press(&mut s, "连接 Gmail");
    log_in(&mut s, true);
    until(&mut s, "邮件", |s| said(s, "要紧的有两封"));
    press(&mut s, "回房东说周四在家");
    press(&mut s, "发送");
    until(&mut s, "撤销", |s| s.h.semantics().iter().any(|x| x.label.starts_with("撤销")));
    let undo = s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with("撤销")).unwrap();
    s.click(&undo);
    press(&mut s, "发送");
    until(&mut s, "发出去了", |s| said(s, "发出去了"));
    s.rest();
    s.shot("real-mail.png");
    say(&mut s, "给我点个食物");
    until(&mut s, "选店", |s| s.h.semantics().iter().any(|x| x.label.starts_with("海边便利店")));
    s.rest();
    s.shot("real-choices.png");
    let shop = s.h.semantics().iter().map(|x| x.label.to_string()).find(|l| l.starts_with("海边便利店")).unwrap();
    s.click(&shop);
    press(&mut s, "就买这些");
    until(&mut s, "去 Grab", |s| said(s, "清单记下了"));
    s.rest();
    s.shot("real-grab.png");
}

#[test]
#[ignore]
fn reminders_settings_and_a_restart_of_the_stream() {
    let r = start("rest");
    let mut s = open(&r, WIDE);
    say(&mut s, "明早 9:30 提醒我出门");
    until(&mut s, "定好了", |s| said(s, "定好了"));
    s.open(Page::Upcoming);
    s.shot("real-upcoming.png");
    assert_eq!(s.app.store.state.reminders.len(), 1);
    // 只改文字，时间不动
    let was = s.app.store.state.reminders[0].at;
    s.click("改");
    s.rest();
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.type_text("出门看牙");
    s.click("保存");
    until(&mut s, "改好", |s| s.app.store.state.reminders[0].text == "出门看牙");
    assert_eq!(s.app.store.state.reminders[0].at, was);

    // 配对一台手机，再取消它
    let c = Client::new(r.1.clone());
    let code = c.send::<serde_json::Value>("POST", "/v1/pair/code", &serde_json::json!({})).unwrap()["code"].as_str().unwrap().to_string();
    let phone = Client::pair(&r.1.url, &code).unwrap();
    s.open(Page::Settings);
    until(&mut s, "手机", |s| s.has("取消配对 Windows"));
    s.scroll_all();
    s.shot("real-settings.png");
    s.click("取消配对 Windows");
    s.rest();
    s.click("取消配对");
    until(&mut s, "没有了", |s| s.app.store.devices.is_empty());
    assert_eq!(Client::new(phone).call("GET", "/v1/prefs", None).unwrap_err().code, "auth");

    // 事件流不能 40 秒就断：断了会重新取状态，seq 之外的东西都会重来
    let n = s.app.store.arrivals;
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(44) {
        std::thread::sleep(Duration::from_millis(200));
        s.run(0.016);
    }
    assert_eq!(s.app.store.arrivals, n, "中间断开过");
    assert_eq!(s.app.store.link, Link::Online);
}

/// 网页上的一点在窗口的哪里
fn on_page(s: &Stage, x: f32, y: f32) -> Vec2 {
    let f = s.app.store.live.as_ref().unwrap().frame.as_ref().unwrap();
    let r = s.h.ui.rect_of(Id::new("live-stage")).unwrap();
    let k = (r.w / f.w).min(r.h / f.h);
    center(r) + vec2(x - f.w * 0.5, y - f.h * 0.5) * k
}
fn job(s: &Stage) -> Option<&BrowserCard> {
    s.app.store.state.items.iter().rev().find_map(|i| if let Some(Card::Browser(b)) = &i.card { Some(b) } else { None })
}
fn waits(s: &Stage, kind: &str) -> bool {
    job(s).is_some_and(|b| b.status != BrowserStatus::Working && b.block.as_ref().is_some_and(|x| x.kind == kind))
}
fn live(s: &mut Stage) {
    until(s, "画面", |s| s.app.store.live.as_ref().is_some_and(|l| l.frame.is_some()));
}

/// 随便逛：打字、粘贴、网页的确认框、新窗口
#[test]
#[ignore]
fn browsing_by_hand() {
    let r = play();
    let mut s = open(&r.0, WIDE);
    say(&mut s, "逛逛");
    until(&mut s, "看完", |s| said(s, "看好了"));
    s.open(Page::Browser);
    live(&mut s);
    s.rest();
    s.shot("play-shop.png");
    let picture = |s: &Stage| s.app.store.live.as_ref().unwrap().frame.as_ref().map(|f| (f.w, f.h)).unwrap();
    s.click("接管");
    until(&mut s, "接管", |s| s.app.store.state.browser.control == Hand::User);
    until(&mut s, "合适的大小", |s| picture(s) != (1280.0, 800.0));
    s.rest();
    // 搜索框：点一下、打字、点两下选中、换掉
    let at = on_page(&s, 90.0, 187.0);
    s.click_at(at);
    until(&mut s, "光标在搜索框", |s| s.app.store.live.as_ref().unwrap().scene.focus.is_some());
    s.type_text("abc");
    s.h.ui.copy_text("，粘贴的");
    s.key(Modifiers::COMMAND, Key::Char('v'));
    s.key(Modifiers::COMMAND, Key::Char('a'));
    s.type_text("fish");
    let at = on_page(&s, 200.0, 187.0);
    s.click_at(at);
    s.run(0.3);
    std::thread::sleep(Duration::from_millis(500));
    s.run(0.1);
    s.shot("play-search.png");
    // 「清空」会问一句
    let at = on_page(&s, 114.0, 212.0);
    s.click_at(at);
    until(&mut s, "确认框", |s| s.has("真的要清空吗"));
    s.rest();
    s.shot("play-dialog.png");
    s.click("确定");
    until(&mut s, "清空了", |s| s.app.store.live.as_ref().unwrap().scene.title == "清空了");
    s.rest();
    // 在新窗口里打开，再关掉
    let at = on_page(&s, 51.0, 413.0);
    s.click_at(at);
    until(&mut s, "两个标签页", |s| s.has("关掉 新窗口"));
    let n = s.app.store.live.as_ref().unwrap().frames;
    until(&mut s, "新窗口的画面", |s| s.app.store.live.as_ref().unwrap().frames > n);
    s.rest();
    s.shot("play-tabs.png");
    s.click("关掉 新窗口");
    until(&mut s, "剩一个", |s| s.app.store.live.as_ref().unwrap().scene.tabs.len() == 1);
    // 改网址
    s.rest();
    let url = format!("{}signin", s.app.store.state.browser.url.split_inclusive('/').take(3).collect::<String>());
    s.click("网址");
    s.type_text(&url);
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, "换了网页", |s| s.app.store.state.browser.url == url);
    // 走的时候还给它
    s.rest();
    s.click("关闭");
    until(&mut s, "还给它了", |s| s.app.store.state.browser.control == Hand::Agent);
    // 正看着，在别的设备上关掉了：回到没开的样子，不会又打开
    s.open(Page::Browser);
    live(&mut s);
    Client::new(r.0.1.clone()).call("POST", "/v1/browser/close", None).unwrap();
    until(&mut s, "关了", |s| s.has("打开浏览器"));
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(7) {
        std::thread::sleep(Duration::from_millis(20));
        s.run(0.02);
        assert!(!s.app.store.state.browser.open && s.has("打开浏览器"));
    }
    s.shot("play-closed.png");
}

/// 不打开浏览器，在卡片里填六个格子的验证码
#[test]
#[ignore]
fn a_code_from_the_chat() {
    let r = play();
    let mut s = open(&r.0, NARROW);
    say(&mut s, "验证");
    until(&mut s, "要验证码", |s| waits(s, "code"));
    s.rest();
    s.shot("play-six.png");
    s.click("验证码");
    s.type_text("135790");
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, "看完", |s| said(s, "看好了"));
    s.rest();
    s.shot("play-six-done.png");
    assert_eq!(job(&s).unwrap().status, BrowserStatus::Done);
}

/// 编的通知中心：只有一条，装作是网站发来的验证码
static ARRIVED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
struct Pretend;
impl notices::Center for Pretend {
    fn ids(&mut self) -> Option<Vec<u32>> {
        Some(if ARRIVED.load(std::sync::atomic::Ordering::SeqCst) { vec![7] } else { vec![] })
    }
    fn read(&mut self, id: u32) -> Option<notices::Notice> {
        Some(notices::Notice { id: id.to_string(), app: "手机连接".into(), title: "小店".into(), text: "你的验证码是 135790，5 分钟内有效".into(), at: system::now_ms() })
    }
}

/// 从头到尾：连「电脑通知」，让它自己等验证码，来了一条，认一下，填进去接着做。再看看「点子」和「做好的东西」
#[test]
#[ignore]
fn a_code_it_reads_from_a_notice() {
    let r = play();
    let mut s = open(&r.0, WIDE);
    s.app.store.toasts = Some(notices::Source { open: || Box::new(Pretend), every: Duration::from_millis(100) });
    s.app.store.control(false);
    s.app.authorize("notices", None);
    s.rest();
    s.focus(Id::new("auth-go"));
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, "连上电脑通知", |s| s.app.store.connector("notices").unwrap().status == ConnectorStatus::On && s.app.store.connecting.is_empty());
    s.rest();
    say(&mut s, "验证");
    until(&mut s, "要验证码", |s| waits(s, "code"));
    let state = |s: &Stage| job(s).and_then(|b| b.block.clone()?.auto).map(|a| a.state);
    until(&mut s, "能自己填", |s| state(s) == Some(AutoState::Ask));
    assert_eq!(job(&s).unwrap().block.as_ref().unwrap().auto.as_ref().unwrap().from, "电脑通知");
    s.rest();
    s.shot("play-auto-ask.png");
    s.click("让 OpenSync 自己填");
    until(&mut s, "正在等", |s| state(s) == Some(AutoState::Looking));
    s.rest();
    s.shot("play-auto-looking.png");
    ARRIVED.store(true, std::sync::atomic::Ordering::SeqCst);
    until(&mut s, "收到一个", |s| state(s) == Some(AutoState::Found) || said(s, "看好了"));
    if state(&s) == Some(AutoState::Found) {
        let text = job(&s).unwrap().block.as_ref().unwrap().auto.as_ref().unwrap().text.clone().unwrap();
        assert!(text.contains("••••••") && !text.contains("135790"), "码要盖住");
        s.rest();
        s.shot("play-auto-found.png");
        s.click("就用这个");
    }
    until(&mut s, "看完", |s| said(s, "看好了"));
    assert_eq!(job(&s).unwrap().status, BrowserStatus::Done);

    // 假的 AI 想不出点子：要说清楚，不能一直转
    s.open(Page::Ideas);
    until(&mut s, "想完", |s| matches!(&s.app.store.ideas, store::Task::Done(i) if !i.making && i.error.is_some()));
    s.rest();
    s.shot("play-ideas.png");
    s.open(Page::Memory);
    s.click("做好的东西");
    until(&mut s, "空的", |s| s.has("还没有做过东西"));
}

/// 大事：列计划、点开始、停下来等你选、你说了接着办完
#[test]
#[ignore]
fn a_plan_from_start_to_finish() {
    let r = play();
    let mut s = open(&r.0, WIDE);
    say(&mut s, "帮我安排去东京");
    until(&mut s, "计划", |s| s.app.store.state.goals.len() == 1 && s.has("开始"));
    assert_eq!(s.app.store.state.goals[0].state, GoalState::Draft);
    s.rest();
    s.shot("play-plan.png");
    press(&mut s, "开始");
    until(&mut s, "等你选", |s| said(s, "酒店等你选"));
    let g = s.app.store.state.goals[0].clone();
    assert_eq!((g.state, g.steps[0].state, g.steps[1].you), (GoalState::Active, GoalStepState::Done, true));
    s.rest();
    s.shot("play-plan-waits.png");
    say(&mut s, "第一家");
    until(&mut s, "办完", |s| said(s, "办好了") && s.app.store.state.goals[0].state == GoalState::Done);
    s.rest();
    s.shot("play-plan-done.png");
}

/// 花钱的那一步要先问。你正在操作时点同意不行，交还以后就可以
#[test]
#[ignore]
fn an_order_is_asked_about_by_hand() {
    let r = play();
    let mut s = open(&r.0, NARROW);
    say(&mut s, "下单");
    let ask = |s: &Stage| s.app.store.state.items.iter().find_map(|i| if let Some(Card::Approval(a)) = &i.card { Some(a.clone()) } else { None });
    until(&mut s, "问一句", |s| ask(s).is_some());
    s.rest();
    s.shot("play-order.png");
    let go = ask(&s).unwrap().confirm;
    s.open(Page::Browser);
    live(&mut s);
    s.rest();
    s.shot("play-order-live.png");
    s.click("接管");
    until(&mut s, "接管", |s| s.app.store.state.browser.control == Hand::User);
    s.open(Page::Chat);
    press(&mut s, &go);
    until(&mut s, "说为什么", |s| s.has("你正在操作浏览器。先交还给它，再点同意。"));
    s.rest();
    s.shot("play-order-refused.png");
    press(&mut s, "交还给它");
    until(&mut s, "交还", |s| s.app.store.state.browser.control == Hand::Agent);
    press(&mut s, &go);
    until(&mut s, "下好了", |s| said(s, "下好了"));
    until(&mut s, "收起来", |s| job(s).is_some_and(|b| b.status == BrowserStatus::Done));
    s.rest();
    s.shot("play-ordered.png");
}

/// 从对话里登录一个网站：接管、打字、验证码，然后它自己接着做
#[test]
#[ignore]
fn logging_in_to_a_site_by_hand() {
    let r = play();
    let mut s = open(&r.0, WIDE);
    say(&mut s, "登录");
    until(&mut s, "要登录", |s| waits(s, "login"));
    s.rest();
    s.shot("play-login-card.png");
    s.click("打开浏览器");
    until(&mut s, "接管", |s| s.app.store.state.browser.control == Hand::User);
    live(&mut s);
    // 网页按这里的形状重新排好，正好铺满
    until(&mut s, "合适的大小", |s| {
        let (l, r) = (s.app.store.live.as_ref().unwrap(), s.h.ui.rect_of(Id::new("live-stage")).unwrap());
        l.frame.as_ref().is_some_and(|f| (f.w / f.h - r.w / r.h).abs() < 0.01)
    });
    s.rest();
    s.shot("play-login-page.png");
    let at = on_page(&s, 90.0, 32.0);
    s.click_at(at);
    until(&mut s, "光标在邮箱里", |s| s.app.store.live.as_ref().unwrap().scene.focus.is_some());
    s.type_text("me.you@example.com");
    s.key(Modifiers::NONE, Key::Tab);
    until(&mut s, "光标在密码里", |s| s.app.store.live.as_ref().unwrap().scene.focus.as_ref().is_some_and(|f| f.kind == "password"));
    s.type_text("right");
    s.run(0.5);
    std::thread::sleep(Duration::from_millis(500));
    s.run(0.2);
    s.shot("play-typed.png");
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, "要验证码", |s| waits(s, "code") && s.has("填进去"));
    s.rest();
    s.shot("play-code.png");
    // 先填错一次
    for (code, name) in [("111111", "play-wrong.png"), ("123456", "play-right.png")] {
        s.click("验证码");
        s.type_text(code);
        s.key(Modifiers::NONE, Key::Enter);
        if code == "111111" {
            until(&mut s, "说不对", |s| job(s).is_some_and(|b| b.block.as_ref().is_some_and(|x| x.error.is_some() && !x.sending)));
        } else {
            until(&mut s, "接着做", |s| s.has("好了，它接着做"));
        }
        s.run(0.4);
        s.shot(name);
    }
    until(&mut s, "回到对话", |s| s.app.page == Page::Chat);
    until(&mut s, "办完了", |s| said(s, "A-1024"));
    until(&mut s, "收起来", |s| job(s).is_some_and(|b| b.status == BrowserStatus::Done));
    s.rest();
    s.shot("play-done.png");
    assert!(s.app.store.live.is_none());
}
