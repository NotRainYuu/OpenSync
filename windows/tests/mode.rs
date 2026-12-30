//! 权限：Ask、Auto、Full、No rejection。在输入框旁边和设置里换。
mod common;
#[path = "common/server.rs"]
mod server;
use opensync::ui::Page;
use opensync::ui::theme::Look;
use common::*;
use serde_json::json;
use server::*;

fn mode(s: &Stage) -> &str {
    &s.app.store.state.prefs.mode
}

#[test]
fn choose_how_much_to_be_asked() {
    let (mut s, f) = connected(WIDE);
    assert_eq!(mode(&s), "auto");
    s.rest();
    s.shot("mode-auto.png");
    s.click("权限");
    s.rest();
    s.shot("mode-menu.png");
    s.click("Full");
    assert_eq!(f.wait("PATCH", "/v1/prefs")["mode"], "full");
    s.rest();
    assert_eq!(mode(&s), "full");
    // 最后一档先说后果；没点打开就还是原来的
    s.click("权限");
    s.rest();
    s.click("No rejection（危险）");
    s.rest();
    s.shot("mode-ask.png");
    s.click("先不");
    s.rest();
    assert_eq!((mode(&s), s.app.store.pc.loose), ("full", false));
    s.click("权限");
    s.rest();
    s.click("No rejection（危险）");
    s.rest();
    s.click("打开");
    until(&mut s, |_| f.got.lock().unwrap().iter().any(|r| r.method == "PATCH" && r.body == json!({ "mode": "open" })));
    s.rest();
    assert_eq!((mode(&s), s.app.store.pc.loose), ("open", true));
    s.shot("mode-open.png");
    s.click("权限");
    s.rest();
    s.click("Ask");
    s.rest();
    assert_eq!((mode(&s), s.app.store.pc.loose), ("ask", false));
}

/// 服务器没改成：显示的换回原来那档，不能让你以为已经收紧了
#[test]
fn a_failed_change_goes_back() {
    let (mut s, f) = connected(WIDE);
    f.push(json!({ "type": "prefs", "prefs": { "mode": "full", "proactive": "all" } }));
    until(&mut s, |s| mode(s) == "full");
    f.reply("/v1/prefs", 500, json!({ "error": { "code": "x", "message": "没改成" } }), 0);
    s.app.store.set_mode("ask");
    assert_eq!(mode(&s), "ask");
    until(&mut s, |s| mode(s) == "full");
}

/// 在手机上选了最后一档：设置里请你在这台电脑上再确认一次
#[test]
fn the_pc_asks_again() {
    for (size, dark) in [(WIDE, true), (NARROW, false)] {
        let (mut s, f) = join_as(size, Fake::start(), Look::fixed(dark));
        f.push(json!({ "type": "prefs", "prefs": { "mode": "open", "proactive": "important" } }));
        until(&mut s, |s| s.app.store.state.prefs.mode == "open");
        assert!(!s.app.store.pc.loose);
        s.rest();
        s.shot(if dark { "mode-phone.png" } else { "mode-phone-narrow.png" });
        s.open(Page::Settings);
        s.reveal("这台电脑也不拦");
        s.shot(if dark { "mode-settings.png" } else { "mode-settings-narrow.png" });
        s.click("这台电脑也不拦");
        s.rest();
        s.click("打开");
        s.rest();
        assert!(s.app.store.pc.loose && !s.has("这台电脑也不拦"));
    }
}
