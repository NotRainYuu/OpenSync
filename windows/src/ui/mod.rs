//! 界面。`App::show` 画一帧，数据全部来自 `Store`。
mod avatar;
mod browser;
mod call;
mod cards;
mod chat;
mod clipboard;
mod composer;
mod connect;
mod goals;
mod ideas;
pub mod icons;
mod library;
mod links;
mod made;
mod mode;
mod own;
mod pages;
mod pair;
mod pc;
mod search;
mod settings;
mod shell;
mod single;
mod slip;
pub mod text;
pub mod theme;
pub mod widgets;

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};

use synex_ui::prelude::*;

use crate::core::lang::tr;
use crate::core::pc::notices;
use crate::core::system::{self, now_ms};
use crate::core::{Link, Millis, Notice, Store};
pub use single::only_one;
use theme::{Look, WIDE};
use widgets::spring;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Chat,
    Connectors,
    Upcoming,
    Goals,
    Ideas,
    Activity,
    Browser,
    Memory,
    Settings,
}

impl Page {
    pub const ALL: [Page; 9] = [Page::Chat, Page::Connectors, Page::Upcoming, Page::Goals, Page::Ideas, Page::Activity, Page::Browser, Page::Memory, Page::Settings];
    /// 侧栏里从上往下的几行。「即将发生」代表「安排」那三页；浏览器用到时才出现；设置在左下角
    const TABS: [Page; 6] = [Page::Chat, Page::Upcoming, Page::Ideas, Page::Memory, Page::Connectors, Page::Browser];
    /// 合在「安排」里的三页
    pub const PLANS: [Page; 3] = [Page::Upcoming, Page::Goals, Page::Activity];

    /// 在侧栏里算哪一行
    fn nav(self) -> Page {
        if Page::PLANS.contains(&self) { Page::Upcoming } else { self }
    }
    /// 侧栏里那一行写什么
    fn nav_name(self) -> &'static str {
        if self.nav() == Page::Upcoming { tr("安排", "Upcoming") } else { self.name() }
    }

    pub fn name(self) -> &'static str {
        match self {
            Page::Chat => tr("对话", "Chat"),
            Page::Connectors => tr("连接器", "Connectors"),
            Page::Upcoming => tr("即将发生", "Upcoming"),
            Page::Goals => tr("目标", "Goals"),
            Page::Ideas => tr("点子", "Ideas"),
            Page::Activity => tr("活动", "Activity"),
            Page::Browser => tr("浏览器", "Browser"),
            Page::Memory => tr("资料库", "Library"),
            Page::Settings => tr("设置", "Settings"),
        }
    }
    fn icon(self) -> Icon {
        match self {
            Page::Chat => synex_ui::icons::CHAT,
            Page::Connectors => icons::PLUG,
            Page::Upcoming => synex_ui::icons::CALENDAR,
            Page::Goals => synex_ui::icons::FLAG,
            Page::Ideas => icons::BULB,
            Page::Activity => synex_ui::icons::ACTIVITY,
            Page::Browser => synex_ui::icons::GLOBE,
            Page::Memory => synex_ui::icons::DATABASE,
            Page::Settings => synex_ui::icons::GEAR,
        }
    }
}

/// 图片在后台解码，好了再画
/// 对话里的图解出来最长留这么多像素。显示出来最大也就几百个点
const CLEAR: u32 = 900;
/// 解开的图最多留这么多张
const KEEP: usize = 40;
enum Picture {
    Loading(Receiver<Option<Image>>),
    Ready(Image),
    Broken,
}

/// 刚改过、服务器还没回应的值；几秒没有回应就退回去
struct Hope {
    value: String,
    since: f64,
}

pub struct App {
    pub store: Store,
    pub page: Page,
    pub menu_open: bool,
    pub look: Look,
    /// 打开系统的语音输入；测试里换成别的
    pub voice: fn(),
    /// 打开下载好的文件，测试时换成别的
    pub open_file: fn(&std::path::Path),
    /// 打开它做好的文件；在文件夹里指给你看
    pub open_made: fn(&std::path::Path),
    pub show_file: fn(&std::path::Path),
    /// 轮到你了，把窗口放到最上面；测试里换成别的
    pub rise: fn(bool) -> bool,
    /// 固定的「现在」，只在演示数据里用
    pub fixed_now: Option<Millis>,
    chat: chat::Chat,
    talk: call::Talk,
    input: composer::Composer,
    pasted: clipboard::Pasted,
    auth: connect::Auth,
    services: pages::Services,
    editor: pages::Editor,
    notes: pages::Notes,
    library: library::Library,
    own: own::Own,
    slips: slip::Slips,
    goals: goals::Goals,
    /// 上一次看「点子」时问过没有
    ideas_asked: bool,
    ask: pages::Ask,
    /// 正在问要不要打开 No rejection
    mode_ask: bool,
    viewer: browser::Viewer,
    shots: browser::Shots,
    covers: links::Covers,
    /// 搜以前的对话
    pub search: search::Search,
    face: shell::Face,
    /// 「安排」里上次看的是哪一页
    plans: Page,
    codes: browser::Codes,
    settings: settings::Settings,
    /// 菜单是用键盘打开的
    menu_keys: bool,
    pairing: bool,
    pictures: HashMap<String, (Picture, f64)>,
    hopes: HashMap<String, Hope>,
    logo: Image,
    /// 0 是窄窗口的样子，1 是宽窗口的
    wide: f32,
    /// 去设置页时直接到 AI 那一项
    to_top: bool,
    hooked: bool,
    hidden_before: bool,
    was_online: bool,
    was_ready: bool,
    /// 上一次轮到你是为了哪一条。空的是没轮到，外面那层空的是刚打开、还不知道
    called: Option<Option<String>>,
    /// 从时钟旁边出来，还要几帧才看得见；和出来以前你在用的窗口
    rising: Option<(u8, isize)>,
}

impl App {
    /// 真的用：找到或启动本机的服务器
    pub fn new() -> App {
        App::with(Store::new(), Look::load())
    }

    /// 样例数据，不联网，不碰这台电脑上的设置
    pub fn preview(dark: bool) -> App {
        let store = Store::preview();
        let now = store.state.now;
        App { fixed_now: Some(now), voice: || {}, rise: |_| true, ..App::with(store, Look::fixed(dark)) }
    }

    pub fn with(store: Store, look: Look) -> App {
        icons::load();
        App {
            store,
            page: Page::Chat,
            menu_open: false,
            look,
            voice: composer::dictate,
            open_file: crate::core::system::open_file,
            open_made: crate::core::system::open_made,
            show_file: crate::core::system::show_file,
            rise: crate::core::system::rise,
            fixed_now: None,
            chat: chat::Chat::new(),
            talk: Default::default(),
            input: Default::default(),
            pasted: Default::default(),
            auth: Default::default(),
            services: Default::default(),
            editor: Default::default(),
            notes: Default::default(),
            library: Default::default(),
            own: Default::default(),
            slips: Default::default(),
            goals: Default::default(),
            ideas_asked: false,
            ask: Default::default(),
            mode_ask: false,
            viewer: Default::default(),
            shots: Default::default(),
            covers: Default::default(),
            search: Default::default(),
            face: Default::default(),
            plans: Page::Upcoming,
            codes: Default::default(),
            settings: Default::default(),
            menu_keys: false,
            pairing: false,
            pictures: HashMap::new(),
            hopes: HashMap::new(),
            logo: pair::logo(),
            wide: 0.0,
            to_top: false,
            hooked: false,
            hidden_before: false,
            was_online: false,
            was_ready: false,
            called: None,
            rising: None,
        }
    }

    fn close_all(&mut self) {
        self.page = Page::Chat;
        (self.menu_open, self.pairing) = (false, false);
        self.chat = chat::Chat::new();
        self.talk = Default::default();
        self.auth = Default::default();
        self.services = Default::default();
        self.editor = Default::default();
        self.notes = Default::default();
        self.own = Default::default();
        self.goals = Default::default();
        self.ideas_asked = false;
        self.ask = Default::default();
        self.viewer = Default::default();
        self.shots.clear();
        self.covers.clear();
        self.search = Default::default();
        self.codes.clear();
        self.settings.reset();
        self.pictures.clear();
        self.hopes.clear();
    }

    pub fn now(&self) -> Millis {
        self.fixed_now.unwrap_or_else(now_ms)
    }
    /// 服务器的钟。它给的倒计时、通话时长要拿这个比
    pub fn server_now(&self) -> Millis {
        self.fixed_now.unwrap_or_else(|| self.store.server_now())
    }

    pub fn open(&mut self, page: Page) {
        self.page = page;
        if page.nav() == Page::Upcoming {
            self.plans = page;
        }
        self.menu_open = false;
        self.leave_library();
        self.ideas_asked = false;
        self.settings.leave();
        if page == Page::Settings {
            self.store.load_devices();
        }
    }

    /// 回到对话里的某一条
    pub fn show_item(&mut self, id: &str) {
        self.chat.jump = Some(id.into());
        self.open(Page::Chat);
    }

    /// 输入框里的文字
    pub fn draft(&mut self) -> &mut String {
        &mut self.input.text
    }

    /// 画一帧
    pub fn show(&mut self, ui: &mut Ui) {
        if !self.hooked {
            self.hooked = true;
            let w = ui.waker();
            self.store.on_news(move || w.wake());
        }
        if self.store.poll() {
            ui.request_repaint();
        }
        for m in std::mem::take(&mut self.store.moved) {
            self.chat.moved(m, &self.store.state.items, ui.time());
        }
        self.look.apply(ui);
        self.news(ui);
        self.your_turn(ui);
        self.tray(ui);
        self.talk_news(ui);

        let w = ui.window_size().x;
        let wide = w >= WIDE;
        let id = Id::new("wide");
        self.wide = ui.animate_from(id, wide as u8 as f32, wide as u8 as f32, spring(0.45, 0.0)).clamp(0.0, 1.0);
        // 提示放在内容上面居中，不挡底部的输入框和按钮
        let top = if self.page == Page::Chat { shell::head(self.wide) + 6.0 } else { theme::TITLE_BAR + 60.0 };
        let left = if wide { theme::SIDEBAR + (w - theme::SIDEBAR - 356.0) / 2.0 } else { 16.0 };
        ui.set_toast_options(ToastOptions { position: ToastPosition::TopCenter, margin: Edges::new(left, top, 16.0, 20.0), ..Default::default() });

        let menu = self.menu_open;
        ui.add(Node::new(Id::new("app"), Style::stack().fill()), |ui| {
            self.veil(ui);
            // 标题栏在前面画，头像和侧栏才点得到
            self.title_bar(ui);
            if self.store.ready {
                self.body(ui);
            } else {
                self.start_page(ui);
            }
        });
        if self.store.ready {
            // 这一帧刚点开的，下一帧才浮起来，不然同一次点击又把它关上
            if menu || !self.menu_open {
                self.menu_layer(ui);
            }
            self.auth_sheet(ui);
            self.leave_alert(ui);
            self.editor_sheet(ui);
            self.goal_sheet(ui);
            self.own_sheet(ui);
            self.ask_alert(ui);
            self.pair_sheet(ui);
            self.search_sheet(ui);
            self.pc_alert(ui);
            self.mode_alert(ui);
            self.call_dialogs(ui);
        }
        self.pc_glow(ui);
        self.call_strips(ui);
        self.after_browser(ui);
    }

    fn body(&mut self, ui: &mut Ui) {
        let k = self.wide;
        ui.add(Node::new(Id::new("body"), Style::row().fill().align(Align::Stretch)), |ui| {
            self.sidebar(ui, k);
            // 蒙上的那层是玻璃，页面要浮起来才在它上面
            let mut content = Node::new(Id::new("content"), Style::stack().grow(1.0).min_width(0.0).height(Len::FULL));
            if theme::has_picture() && self.page != Page::Chat {
                content = content.raised();
            }
            ui.add(content, |ui| {
                match self.page {
                    Page::Chat => self.chat_page(ui),
                    Page::Connectors => self.connectors_page(ui),
                    Page::Upcoming => self.upcoming_page(ui),
                    Page::Goals => self.goals_page(ui),
                    Page::Ideas => self.ideas_page(ui),
                    Page::Activity => self.activity_page(ui),
                    Page::Browser => self.browser_page(ui),
                    Page::Memory => self.library_page(ui),
                    Page::Settings => self.settings_page(ui),
                }
                self.header(ui, k);
            });
        });
    }

    fn chat_page(&mut self, ui: &mut Ui) {
        // 没有在打字的地方时，翻页键归对话
        if ui.consume_key(Modifiers::NONE, Key::PageUp) {
            self.chat.page(-1.0);
        }
        if ui.consume_key(Modifiers::NONE, Key::PageDown) {
            self.chat.page(1.0);
        }
        if ui.consume_key(Modifiers::COMMAND, Key::End) {
            self.chat.go_down();
            ui.request_repaint();
        }
        let top = shell::head(self.wide) + 8.0;
        let bottom = self.input.height.max(58.0) + 12.0;
        self.face = self.face(ui);
        let clear = self.face.clear(self.wide);
        self.chat_view(ui, top, bottom, clear);
        self.bottom_button(ui, bottom);
        self.composer(ui);
        self.show_flights(ui);
    }

    // ---------- 消息、通知、托盘 ----------

    fn news(&mut self, ui: &mut Ui) {
        for url in std::mem::take(&mut self.store.open_urls) {
            ui.open_url(url);
        }
        for f in std::mem::take(&mut self.store.open_files) {
            (self.open_file)(&f);
        }
        for f in std::mem::take(&mut self.store.open_made) {
            (self.open_made)(&f);
        }
        let away = {
            let w = ui.window_state();
            w.hidden || !w.focused
        };
        for n in std::mem::take(&mut self.store.notices) {
            self.tell(ui, n, away);
        }
        // 点了系统通知：回到窗口，跳到那一条
        let ids: Vec<String> = self.store.state.items.iter().rev().take(40).map(|i| i.id.clone()).collect();
        for i in ids {
            if ui.notification_clicked(Id::new("notice").with(&i)) {
                ui.show_window();
                self.show_item(&i);
                break;
            }
        }
        if ui.notification_clicked(Id::new("notice")) {
            ui.show_window();
            self.open(Page::Chat);
        }
        self.was_online |= self.store.link == Link::Online;
        // 换了服务器，或者被取消了配对：打开着的抽屉、写到一半的都是那边的，不留到这边
        if self.was_ready && !self.store.ready {
            self.close_all();
        }
        self.was_ready = self.store.ready;
    }

    /// 它停下来等你了：窗口自己到最上面，翻到要你点的那一条。一件事只叫一次，你又切走了就不再抢
    fn your_turn(&mut self, ui: &mut Ui) {
        let w = ui.window_state();
        if let Some((n, before)) = self.rising.filter(|_| !w.hidden) {
            // 显示出来的那一下会拿走键盘，先还回去。还的时候那个窗口又到了上面，所以隔两帧再浮上来，反过来就白浮了
            self.rising = (n > 0).then(|| (n - 1, before));
            if n == 3 {
                system::give_back(before);
            }
            if n == 0 {
                (self.rise)(true);
            }
            ui.request_repaint();
        }
        let run = &self.store.state.run;
        let now = run.yours.then(|| run.waiting_item_id.clone().unwrap_or_default());
        if !self.store.ready {
            self.called = None;
            return;
        }
        let Some(was) = self.called.replace(now.clone()) else { return };
        let Some(id) = now.filter(|x| was.as_ref() != Some(x)) else { return };
        if w.focused && !w.hidden && !system::minimized() {
            return;
        }
        // 正写到一半的（记忆、设置、连接的表单）不翻走
        if !matches!(self.page, Page::Browser | Page::Memory | Page::Settings) && !self.auth.open && !self.editor.open && !self.ask.open {
            if id.is_empty() { self.open(Page::Chat) } else { self.show_item(&id) }
        }
        self.surface(ui, self.store.pc.doing.is_some());
    }
    /// 让你看见这个窗口，不抢键盘。正看着的时候不用叫
    pub(super) fn surface(&mut self, ui: &mut Ui, over: bool) {
        let before = system::in_use();
        if (self.rise)(over) && ui.window_state().hidden {
            ui.show_window();
            self.rising = Some((3, before));
        }
    }

    fn tell(&mut self, ui: &mut Ui, n: Notice, away: bool) {
        let title = if n.title.is_empty() { self.store.display_name().to_string() } else { n.title.clone() };
        if n.system && away {
            let id = n.item_id.as_ref().map_or(Id::new("notice"), |i| Id::new("notice").with(i));
            notices::own(&title, &n.text);
            Notification::new(title).body(n.text).icon(self.logo.clone()).id(id).show(ui);
            return;
        }
        // 正看着对话时，那一条自己就在眼前
        if n.system && self.page == Page::Chat && n.item_id.is_some() {
            return;
        }
        let t = match (n.error, n.title.is_empty()) {
            (true, true) => Toast::danger(n.text),
            (true, false) => Toast::danger(n.title).description(n.text),
            (false, true) => Toast::new(n.text),
            (false, false) => Toast::new(n.title).description(n.text),
        };
        ui.show_toast(t);
    }

    /// 关掉窗口以后它留在时钟旁边，提醒照样到点
    fn tray(&mut self, ui: &mut Ui) {
        let tip = match self.store.link {
            Link::Offline(_) => tr("OpenSync（断线了）", "OpenSync (offline)"),
            _ => "OpenSync",
        };
        let t = Tray::new(tip).icon(self.logo.clone()).show(ui, |m| {
            if m.item(tr("打开", "Open")).bold().clicked() {
                m.ui().show_window();
            }
            if self.store.state.ai.voice {
                m.separator();
                let talking = self.store.talk.is_some();
                if m.item(if talking { tr("挂断", "Hang up") } else { tr("和它说话", "Talk to it") }).clicked() {
                    self.toggle_talk(m.ui());
                }
                if !talking && self.store.state.ai.sees && m.item(tr("给它看屏幕，边看边说", "Share your screen and talk")).clicked() {
                    self.show_and_talk(m.ui());
                }
            }
            m.separator();
            if m.item(tr("退出", "Quit")).clicked() {
                m.ui().window_command(WindowCommand::Close);
            }
        });
        if t.clicked {
            ui.show_window();
        }
        if t.available && ui.close_requested() {
            ui.keep_open();
            ui.hide_window();
            if !self.hidden_before {
                self.hidden_before = true;
                let (title, text) = (tr("我还在", "Still here"), tr("提醒会照常到点。要完全退出，右键点时钟旁边的图标。", "Reminders still arrive on time. To quit, right-click the icon next to the clock."));
                notices::own(title, text);
                Notification::new(title).body(text).icon(self.logo.clone()).id(Id::new("notice")).show(ui);
            }
        }
    }

    // ---------- 共用 ----------

    /// 服务器上的一张图。还没好的时候没有
    pub(crate) fn picture(&mut self, ui: &mut Ui, path: &str) -> Option<Image> {
        if path.is_empty() {
            return None;
        }
        let now = ui.time();
        if let Some((p, seen)) = self.pictures.get_mut(path) {
            *seen = now;
            if let Picture::Loading(rx) = p
                && let Ok(r) = rx.try_recv()
            {
                *p = r.map_or(Picture::Broken, Picture::Ready);
            }
            return if let Picture::Ready(i) = p { Some(i.clone()) } else { None };
        }
        let bytes = self.store.image(path)?.to_vec();
        // 照片的原文件很大，解出来就不用留了；小图留着，翻回来不用再取
        if bytes.len() > 300_000 {
            self.store.drop_image(path);
        }
        let (tx, rx) = channel();
        let w = ui.waker();
        std::thread::spawn(move || {
            _ = tx.send(Image::decode(&bytes).ok().map(|i| links::shrink(i, CLEAR)));
            w.wake();
        });
        self.pictures.insert(path.into(), (Picture::Loading(rx), now));
        None
    }
    /// 开着好几天，看过的图不能一直攒着：太多了就把早就翻走的扔掉
    fn tidy_pictures(&mut self, now: f64) {
        if self.pictures.len() > KEEP {
            let me = self.store.state.persona.avatar.clone().unwrap_or_default();
            self.pictures.retain(|p, (_, seen)| *p == me || now - *seen < 60.0);
        }
    }

    fn hoped_text(&mut self, ui: &mut Ui, key: &str, real: &str) -> String {
        match self.hopes.get(key) {
            Some(h) if h.value != real && ui.time() - h.since < 4.0 => {
                ui.request_repaint_after((4.05 - (ui.time() - h.since)) as f32);
                h.value.clone()
            }
            Some(_) => {
                self.hopes.remove(key);
                real.into()
            }
            None => real.into(),
        }
    }
    fn hope_text(&mut self, ui: &mut Ui, key: &str, value: &str) {
        self.hopes.insert(key.into(), Hope { value: value.into(), since: ui.time() });
        ui.request_repaint();
    }
    fn hoped(&mut self, ui: &mut Ui, key: &str, real: bool) -> bool {
        self.hoped_text(ui, key, if real { "1" } else { "0" }) == "1"
    }
    fn hope(&mut self, ui: &mut Ui, key: String, on: bool) {
        self.hope_text(ui, &key, if on { "1" } else { "0" });
    }
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}
