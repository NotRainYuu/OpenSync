#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use opensync::core::lang;
use opensync::ui::{self, theme};
use synex_ui::prelude::*;

fn main() {
    let Some(mut first) = ui::only_one() else { return };
    lang::load();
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
        });
    if let Err(e) = done {
        eprintln!("窗口打不开：{e}");
    }
}
