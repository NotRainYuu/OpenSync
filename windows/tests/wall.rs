//! 有图片、场景当背景时的样子，和换背景这件事本身。
mod common;
use opensync::core::voice::{Call, Eye, Now, Stage as Phase};
use opensync::ui::theme::Look;
use opensync::ui::{App, Page};
use common::*;
use synex_ui::prelude::*;

/// 一打开就有这张背景
fn on(wall: Background, dark: bool, size: (f32, f32)) -> Stage {
    let mut app = App::preview(dark);
    app.look = Look::fixed(dark).on(wall);
    Stage::with(app, size)
}

/// 只用来看：`WALLS` 是几张图片的路径，用分号隔开
#[test]
#[ignore]
fn look_at_pictures() {
    for (n, f) in std::env::var("WALLS").unwrap_or_default().split(';').enumerate() {
        for (dark, name) in [(true, "dark"), (false, "light")] {
            let bytes = std::fs::read(f).unwrap();
            let wall = Look::calm(Background::image(Image::decode(&bytes).unwrap()));
            let mut s = on(wall.clone(), dark, WIDE);
            s.shot(&format!("wall-{n}-chat-{name}.png"));
            s.to("i8");
            s.shot(&format!("wall-{n}-up-{name}.png"));
            s.open(Page::Settings);
            s.shot(&format!("wall-{n}-settings-{name}.png"));
            s.open(Page::Connectors);
            s.shot(&format!("wall-{n}-connectors-{name}.png"));
            let mut s = on(wall.clone(), dark, NARROW);
            s.shot(&format!("wall-{n}-narrow-{name}.png"));
            s.click("菜单");
            s.rest();
            s.shot(&format!("wall-{n}-menu-{name}.png"));
            // 盖在上面的：登录、写提醒、开始页，还有忙的时候
            let mut s = on(wall.clone(), dark, WIDE);
            s.app.authorize("gmail", Some("看你明天的安排"));
            s.rest();
            s.shot(&format!("wall-{n}-auth-{name}.png"));
            s.key(Modifiers::NONE, Key::Escape);
            s.rest();
            s.app.new_reminder();
            s.rest();
            s.shot(&format!("wall-{n}-reminder-{name}.png"));
            s.key(Modifiers::NONE, Key::Escape);
            s.rest();
            for (page, file) in [(Page::Upcoming, "upcoming"), (Page::Activity, "activity"), (Page::Memory, "memory")] {
                s.open(page);
                s.shot(&format!("wall-{n}-{file}-{name}.png"));
            }
            let mut app = App::preview(dark);
            app.look = Look::fixed(dark).on(wall);
            app.store.ready = false;
            app.store.link = opensync::core::store::Link::Unpaired("这台电脑上没有找到服务器。".into());
            let mut s = Stage::with(app, WIDE);
            s.rest();
            s.shot(&format!("wall-{n}-start-{name}.png"));
        }
    }
}

/// 一张自己画的图片：整张一个颜色，或者很花
fn paper(f: impl Fn(u32, u32) -> [u8; 3]) -> Background {
    let px = (0..90u32).flat_map(|y| (0..160u32).map(move |x| (x, y))).flat_map(|(x, y)| {
        let [r, g, b] = f(x, y);
        [r, g, b, 255]
    });
    Look::calm(Background::image(Image::from_rgba(160, 90, px.collect::<Vec<u8>>()).unwrap()))
}

/// 相对亮度
fn light(c: [f32; 3]) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// 每一处文字：它的字最亮（最暗）的像素和它周围的底差多少
fn contrast(img: &Image, r: Rect, dark: bool) -> f32 {
    let w = img.width() as i32;
    let px = img.pixels();
    let (mut ink, mut ground) = (None::<f32>, Vec::new());
    for y in r.y as i32..r.bottom() as i32 {
        for x in r.x as i32..r.right() as i32 {
            let i = ((y * w + x) * 4) as usize;
            let l = light([0, 1, 2].map(|k| px[i + k] as f32 / 255.0));
            ink = Some(ink.map_or(l, |o| if dark { o.max(l) } else { o.min(l) }));
            ground.push(l);
        }
    }
    ground.sort_by(f32::total_cmp);
    // 底：从对比最弱的那一头取，避开字的边
    let g = ground[(ground.len() as f32 * if dark { 0.62 } else { 0.38 }) as usize];
    let ink = ink.unwrap();
    (ink.max(g) + 0.05) / (ink.min(g) + 0.05)
}

/// 全白、全黑、很花的图片上，浮着的和直接在图片上的字都要看得清
fn words_can_be_read(name: &str, wall: Background) {
    let mut bad = Vec::new();
    {
        for dark in [true, false] {
            let mut s = on(wall.clone(), dark, WIDE);
            // 正说着话，对话里是通话条，别的页面上是小条
            let now = Now { stage: Phase::On, eye: Eye::Screen, me: "三点以后雨会小一些。".into(), mine: true, ..Default::default() };
            s.app.store.talk = Some(Call::still(now, None));
            for page in Page::ALL {
                s.open(page);
                if page == Page::Settings {
                    s.reveal("填上密钥以后就能测试和保存。");
                }
                s.h.move_to(vec2(700.0, 2.0));
                s.run(0.3);
                let img = s.h.snapshot();
                s.shot(&format!("read-{name}-{}-{}.png", page.name(), if dark { "dark" } else { "light" }));
                let mut words = vec!["对话", "连接器", "演示模式"];
                words.extend(match page {
                    Page::Chat => vec!["演示模式，没有接真的 AI", "先连上 Notion，我接着记。", "发消息", "它看得到屏幕", "三点以后雨会小一些。"],
                    Page::Settings => vec!["服务商", "填上密钥以后就能测试和保存。"],
                    Page::Connectors => vec!["要重新连接", "管理待办清单"],
                    Page::Browser => vec!["在操作", "演示模式没有真的浏览器"],
                    _ => vec!["和小满通话"],
                });
                for w in words {
                    if !s.has(w) {
                        bad.push(format!("{page:?} 里没有「{w}」"));
                        continue;
                    }
                    let r = s.h.find(w);
                    let k = contrast(&img, r, dark);
                    if k < 4.5 {
                        bad.push(format!("{name} {} {page:?}「{w}」{k:.2}", if dark { "深" } else { "浅" }));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn words_can_be_read_on_white() {
    words_can_be_read("white", paper(|_, _| [255; 3]));
}
#[test]
fn words_can_be_read_on_black() {
    words_can_be_read("black", paper(|_, _| [0; 3]));
}
#[test]
fn words_can_be_read_on_grey() {
    words_can_be_read("grey", paper(|_, _| [128; 3]));
}
#[test]
fn words_can_be_read_on_a_busy_picture() {
    words_can_be_read("busy", paper(|x, y| if (x / 5 + y / 5) % 2 == 0 { [255, 230, 60] } else { [20, 40, 160] }));
}

/// 打开设置，翻到「背景」
fn settings_at_the_background(s: &mut Stage) {
    s.open(Page::Settings);
    s.h.move_to(vec2(s.h.ui.window_size().x * 0.6, 500.0));
    for _ in 0..60 {
        let y = s.h.ui.rect_of(Id::new("theme")).unwrap().y;
        if y < 140.0 {
            break;
        }
        s.h.event(Event::Wheel(vec2(0.0, -(y - 110.0).min(300.0))));
        s.run(0.3);
    }
    s.rest();
}

#[test]
fn a_background_is_chosen_in_settings() {
    for (size, dark, name) in [(WIDE, true, "wide-dark"), (NARROW, false, "narrow-light")] {
        let mut s = Stage::new(size, dark);
        settings_at_the_background(&mut s);
        s.shot(&format!("wall-choose-{name}.png"));
        s.click("极光");
        s.rest();
        s.shot(&format!("wall-chosen-{name}.png"));
        let plain = s.app.look.plain();
        assert_ne!(s.app.look.background(), plain);
        assert_eq!(*s.h.ui.background(), s.app.look.background());
        // 场景先不动，窗口静止时不用显卡
        s.idle(30.0);
        assert_eq!(s.idle(60.0), 0, "选了场景以后停不下来");
        // 「纯色」在场景下面
        s.h.event(Event::Wheel(vec2(0.0, -400.0)));
        s.rest();
        s.click("纯色");
        s.rest();
        assert_eq!(s.app.look.background(), plain);
        assert_eq!(*s.h.ui.background(), plain);
    }
}

/// 自己的图片：从对话框里选，换掉，选过的留在列表里
#[test]
fn a_picture_of_your_own() {
    let file = shots("own.png");
    paper_file(&file);
    let mut s = Stage::new(WIDE, true);
    settings_at_the_background(&mut s);
    s.h.event(Event::FileDropped(file.clone()));
    for _ in 0..40 {
        s.run(0.05);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.app.look.background().path(), Some(file.as_path()));
    assert_eq!(s.app.look.recent, [file.clone()]);
    s.rest();
    s.shot("wall-own.png");
    // 换深浅色，背景还是它
    s.click("浅色");
    s.rest();
    assert_eq!(s.h.ui.background().path(), Some(file.as_path()));
    s.shot("wall-own-light.png");
}

fn paper_file(to: &std::path::Path) {
    let mut h = synex_ui::testing::Harness::new(320.0, 180.0);
    h.background(Background::scene(Scene::Hills).speed(0.0));
    h.run(0.1, &mut |_| {});
    h.save_png(to);
}

/// 图片被删了：用纯色，在设置里说清楚，不会灰一块
#[test]
fn a_picture_that_is_gone() {
    let mut s = on(Background::file("Z:/没有这张.jpg"), true, WIDE);
    for _ in 0..40 {
        s.run(0.05);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.app.look.broken);
    assert_eq!(*s.h.ui.background(), s.app.look.plain());
    settings_at_the_background(&mut s);
    assert!(s.has("原来的背景打不开了，先用纯色。换一张，或者把文件放回原处，再重新打开。"));
    s.click("极光");
    s.rest();
    assert!(!s.app.look.broken);
    assert_ne!(s.app.look.background(), s.app.look.plain());
}

/// 头像和名字在对话正上方，宽窗口窄窗口都是；伸进标题栏的那一截也点得到
#[test]
fn the_name_is_above_the_chat() {
    for size in [WIDE, NARROW, (900.0, 600.0), (380.0, 560.0)] {
        let mut s = Stage::new(size, true);
        // 下面压着对话时名字收起来，头像还在正中间，也还点得到
        assert!(s.h.ui.rect_of(Id::new("name-plate").with("pill")).is_none());
        let all = std::mem::take(&mut s.app.store.state.items);
        let small = s.h.ui.rect_of(Id::new("avatar")).unwrap();
        s.rest();
        let chat = s.h.ui.rect_of(Id::new("chat-view")).unwrap();
        let face = s.h.ui.rect_of(Id::new("avatar")).unwrap();
        assert!((face.center().x - chat.center().x).abs() < 1.0, "{size:?} {face:?} {chat:?}");
        assert!(s.h.ui.rect_of(Id::new("name-plate").with("pill")).unwrap().right() < size.0 - 138.0 || size.0 < 900.0);
        s.app.store.state.items = all;
        s.rest();
        assert!((small.center().x - face.center().x).abs() < 1.0);
        s.click_at(vec2(small.center().x, small.y + 6.0));
        s.rest();
        assert_eq!(s.app.page, Page::Settings, "{size:?}");
        if size.0 >= 900.0 {
            // 侧栏第一行也伸进了标题栏那一条
            s.click_at(vec2(100.0, 24.0));
            s.rest();
            assert_eq!(s.app.page, Page::Chat, "{size:?}");
        }
    }
}

/// 还没连上时的开始页，字也要在蒙着的那层上面
#[test]
fn the_start_page_can_be_read() {
    for (wall, dark) in [([255; 3], true), ([0; 3], false)] {
        let mut app = App::preview(dark);
        app.look = Look::fixed(dark).on(paper(move |_, _| wall));
        app.store.ready = false;
        app.store.link = opensync::core::store::Link::Unpaired("这台电脑上没有找到服务器。".into());
        let mut s = Stage::with(app, WIDE);
        s.rest();
        let img = s.h.snapshot();
        for w in ["还没有连上", "这台电脑上没有找到服务器。", "手动连接"] {
            // 大字的笔画占满了自己的框，多取一圈才量得到底
            let k = contrast(&img, s.h.find(w).expand(5.0), dark);
            println!("「{w}」{k:.2}");
            assert!(k >= 4.5, "「{w}」{k:.2}");
        }
    }
}

/// 标题栏空着的地方还能拖动窗口
#[test]
fn the_window_can_be_dragged_by_its_top() {
    for size in [WIDE, NARROW] {
        let mut s = Stage::new(size, true);
        for page in [Page::Chat, Page::Settings] {
            s.open(page);
            let x = if size.0 >= 900.0 { 420.0 } else { 90.0 };
            s.h.move_to(vec2(x, 16.0));
            s.run(0.05);
            s.h.press();
            s.run(0.05);
            s.h.move_to(vec2(x + 30.0, 20.0));
            s.run(0.1);
            s.h.release();
            s.run(0.1);
            let n = s.h.commands.iter().filter(|c| format!("{c:?}").contains("StartDrag")).count();
            assert!(n > 0, "{size:?} {page:?} {:?}", s.h.commands);
            s.h.commands.clear();
        }
    }
}
