#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use opensync::core::{lang, update};
use opensync::ui::{self, theme};
use synex_ui::prelude::*;

fn main() {
    // 安装程序换好以后先试一下：能走到这里，就是能打开
    if std::env::args().nth(1).as_deref() == Some("--check") {
        return;
    }
    let Some(mut first) = ui::only_one() else { return };
    lang::load();
    // 上次下好了、还没来得及换的新版
    if update::change(true) {
        return;
    }
    let mut app = ui::App::new();
    let background = app.look.background();
    let scheme = if app.look.dark() { Scheme::Dark } else { Scheme::Light };
    let done = App::new("OpenSync")
        .size(1120.0, 800.0)
        .min_size(theme::MIN.x, theme::MIN.y)
        .background(background)
        .scheme(scheme)
        .frameless()
        .icon(ui::icons::app())
        .run(move |ui| {
            if first.called(ui) {
                ui.show_window();
            }
            app.show(ui);
            if first.asked_to_quit() {
                ui.window_command(WindowCommand::Close);
            }
        });
    if let Err(e) = done {
        eprintln!("窗口打不开：{e}");
        std::process::exit(1);
    }
    update::leave();
}
