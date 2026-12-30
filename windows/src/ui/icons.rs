//! 图标：品牌用 `shared/icons` 的官方原图，其余用 SynexUI 的线条图标。
use std::collections::HashMap;
use std::sync::LazyLock;

use synex_ui::prelude::*;

macro_rules! brands {
    ($($name:literal),*) => { [$(($name, include_bytes!(concat!("../../../shared/icons/", $name, ".png")) as &[u8])),*] };
}

static BRANDS: LazyLock<HashMap<&'static str, Image>> = LazyLock::new(|| {
    brands!(
        "agoda", "airbnb", "airtable", "canva", "dropbox", "figma", "github", "gmail", "googlecalendar", "googledrive", "googlemaps", "grab", "homeassistant",
        "line", "linear", "notion", "shopee", "spotify", "telegram", "todoist", "uber", "whatsapp", "youtube"
    )
    .into_iter()
    .filter_map(|(n, b)| Some((n, Image::decode(b).ok()?)))
    .collect()
});

/// 解码一次。在画第一帧之前调用，帧里就只是取出来
pub fn load() {
    LazyLock::force(&BRANDS);
}

pub fn brand(name: &str) -> Option<&'static Image> {
    BRANDS.get(name)
}

/// 菜单圆按钮：两条横线
pub const PLUG: Icon = Icon::stroke("M9 2.5v5M15 2.5v5M6 7.5h12v3.5a6 6 0 0 1-12 0zM12 17v4.5");
pub const PHONE_DOWN: Icon = Icon::stroke("M3 14.2c0-1 .5-1.8 1.300-2.300C6.600 10.500 9.200 9.800 12 9.800s5.400.700 7.700 2.100c.800.500 1.300 1.300 1.300 2.300v1.300c0 .800-.800 1.400-1.600 1.200l-2.900-.700c-.600-.200-1-.700-1-1.300v-1.300a11 11 0 0 0-7 0v1.300c0 .600-.400 1.100-1 1.300l-2.900.700c-.800.200-1.600-.400-1.600-1.200z");
/// 话筒上划一道
pub const MIC_OFF: Icon = Icon::stroke("M2 2l20 20M18.890 13.230A7.120 7.120 0 0 0 19 12v-2M5 10v2a7 7 0 0 0 12 5M15 9.340V5a3 3 0 0 0-5.680-1.330M9 9v3a3 3 0 0 0 5.120 2.120M12 19v3");
/// 说出来的，不是打的字
pub const VOICE: Icon = Icon::stroke("M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4");

/// 灯泡：点子
pub const BULB: Icon = Icon::stroke("M9.300 17.500h5.400M10.300 20.500h3.400M12 3.500a6 6 0 0 0-3.900 10.600c.700.600 1.200 1.300 1.200 2.200v1.200h5.400v-1.200c0-.900.500-1.600 1.200-2.200A6 6 0 0 0 12 3.500z");
/// 表格
pub const TABLE: Icon = Icon::stroke("M5.700 4.500h12.600a2.200 2.200 0 0 1 2.200 2.200v10.600a2.200 2.200 0 0 1-2.200 2.200H5.700a2.200 2.200 0 0 1-2.200-2.200V6.700a2.200 2.200 0 0 1 2.200-2.200zM3.500 9.500h17M3.500 14.500h17M9.500 9.500v10");
/// 短信：气泡里三个点
const MESSAGE: Icon = Icon::mixed(
    "M5.500 4.500h13a2 2 0 0 1 2 2v8.500a2 2 0 0 1-2 2H12l-4.500 3.500V17h-2a2 2 0 0 1-2-2V6.500a2 2 0 0 1 2-2z",
    "M7.300 10.750a1.050 1.050 0 1 0 2.100 0a1.050 1.050 0 1 0-2.100 0zM10.950 10.750a1.050 1.050 0 1 0 2.100 0a1.050 1.050 0 1 0-2.100 0zM14.600 10.750a1.050 1.050 0 1 0 2.100 0a1.050 1.050 0 1 0-2.100 0z",
);

fn symbol(name: &str) -> Icon {
    match name {
        "mail" => icons::MAIL,
        "phone" => icons::PHONE,
        "globe" => icons::GLOBE,
        "chat" => icons::CHAT,
        "voice" => VOICE,
        "pc" => icons::MONITOR,
        "bell" => icons::BELL,
        "message" => MESSAGE,
        "key" => icons::KEY,
        _ => PLUG,
    }
}

/// 连接器的图标，`size` 见方。`icon` 形如 `brand:gmail` 或 `symbol:mail`
pub fn draw(p: &mut Painter, icon: &str, r: Rect, dark: f32) {
    let c = super::theme::pal_at(dark);
    let round = r.w * 0.224;
    match icon.strip_prefix("brand:").and_then(brand) {
        Some(img) => {
            p.image(img, r, round, Fit::Cover);
            if dark < 1.0 {
                p.stroke(r, round, 1.0, c.hairline.fade(1.0 - dark));
            }
        }
        None => {
            p.rect(r, round, c.bubble_control);
            p.icon(symbol(icon.strip_prefix("symbol:").unwrap_or("plug")), r.centered_square(r.w * 0.5), c.text);
        }
    }
}

pub fn show(ui: &mut Ui, icon: &str, size: f32) {
    let (dark, icon) = (ui.theme().dark, icon.to_string());
    let id = ui.make_id("service-icon");
    ui.leaf(Node::new(id, Style::row().size(size, size).shrink(0.0)).paint(move |p, r| draw(p, &icon, r, dark)));
}

/// 程序自己的图标，和 `assets/opensync.ico` 是同一张
pub fn app() -> Image {
    static ICON: std::sync::OnceLock<Image> = std::sync::OnceLock::new();
    ICON.get_or_init(|| Image::decode(include_bytes!("../../assets/icon.png")).expect("assets/icon.png")).clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_brand_icon_can_be_read() {
        assert_eq!(super::BRANDS.len(), 23);
        for c in crate::core::Store::preview().state.connectors {
            if let Some(b) = c.icon.strip_prefix("brand:") {
                assert!(super::brand(b).is_some(), "{b}");
            }
        }
    }
}
