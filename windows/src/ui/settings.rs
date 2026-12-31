//! 设置。
use serde_json::json;
use synex_ui::prelude::*;

use super::library::within;
use super::theme::{self, Choice, pal};
use super::widgets::{Kind, Pill, check, column, fold, label, row, section, spring};
use super::{App, Page};
use crate::core::update::{self, Edition, Update};
use crate::core::lang::{Language, tr};
use crate::core::store::{AiForm, Task};
use crate::core::*;
use crate::core::Link;
use crate::tf;

/// 一个随改随存的输入框：别处改了会跟着变，自己正在打字时不变
#[derive(Default)]
struct Edit {
    text: String,
    seen: String,
}

impl Edit {
    fn follow(&mut self, value: &str, focused: bool) {
        if self.seen != value {
            self.seen = value.into();
            if !focused {
                self.text = value.into();
            }
        }
    }
    /// 离开输入框时有没有改
    fn done(&mut self) -> Option<String> {
        let v = self.text.trim().to_string();
        (v != self.seen).then_some(v)
    }
}

#[derive(Default)]
pub struct Settings {
    ai: AiForm,
    /// 正在填的内容是从哪一份设置来的
    from: Option<(String, String, String, String)>,
    /// 点过「保存」或者「测试」，下面才显示结果
    touched: bool,
    name: Edit,
    call_me: Edit,
    tone: Edit,
    bark: Edit,
    clearing: bool,
    /// 正在调的声音，和是照着哪一份设置来的
    voice: Option<(VoiceLook, VoiceLook)>,
    /// 声音的名单是在连着「更多声音」的时候取的吗
    voice_list: Option<bool>,
    /// 问要不要退出所有网站的登录
    signing_out: bool,
    /// 配对页的输入
    pub address: String,
    pub code: String,
    pub manual: bool,
    pub unpairing: bool,
    /// 给手机用的配对码
    pub phone: bool,
    /// 现成头像解好的图
    faces: Option<[Option<Image>; 8]>,
    /// 「AI」那一段展开着
    ai_open: bool,
    /// 这次打开以后看过电脑上的账号了
    looked: bool,
    /// 「自动更新」开着没有。看到时才去读
    pub(super) auto_update: Option<bool>,
}

/// 现成的头像
const FACES: [(&str, &str, &[u8]); 8] = [
    ("小太阳", "Little sun", include_bytes!("../../assets/avatars/sun.jpg")),
    ("小海豹", "Little seal", include_bytes!("../../assets/avatars/seal.jpg")),
    ("嫩芽", "Sprout", include_bytes!("../../assets/avatars/sprout.jpg")),
    ("月亮", "Moon", include_bytes!("../../assets/avatars/moon.jpg")),
    ("桃子", "Peach", include_bytes!("../../assets/avatars/peach.jpg")),
    ("黑猫", "Black cat", include_bytes!("../../assets/avatars/cat.jpg")),
    ("小熊", "Little bear", include_bytes!("../../assets/avatars/bear.jpg")),
    ("小幽灵", "Little ghost", include_bytes!("../../assets/avatars/ghost.jpg")),
];

/// 哪个声音，多快，多高
type VoiceLook = (String, f32, f32);

impl Settings {
    /// 换了服务器：配对页里填的留着，其余重新来
    /// 离开设置页
    pub fn leave(&mut self) {
        (self.faces, self.ai_open, self.looked) = (None, false, false);
    }
    pub fn reset(&mut self) {
        let (address, code, manual) = (std::mem::take(&mut self.address), std::mem::take(&mut self.code), self.manual);
        *self = Settings { address, code, manual, ..Default::default() };
    }
}

/// 地址里的主机和端口，密钥就是跟着它存的
fn host(url: &str) -> String {
    let s = url.trim().to_lowercase();
    let s = s.split_once("://").map_or(s.as_str(), |x| x.1);
    s.split('/').next().unwrap_or("").to_string()
}

/// 存的字、中文、英文
const EFFORTS: [(&str, &str, &str); 4] = [("none", "不想", "Off"), ("low", "少", "Low"), ("high", "多", "High"), ("max", "最多", "Max")];
const PROACTIVE: [(&str, &str, &str); 3] = [("off", "关", "Off"), ("important", "只有重要的", "Important"), ("all", "全部", "All")];

/// 设置里的一组：实色的底，里面留边
fn block<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let c = pal(ui);
    let id = ui.make_id("block");
    let style = Style::column().width(Len::FULL).padding(16.0).gap(14.0);
    ui.add(Node::new(id, style).paint(move |p, r| p.rect(r, 18.0, c.bubble)), |ui| ui.with_scope(id, f))
}

/// 左边说明，右边控件；窄了就分两行
fn setting(ui: &mut Ui, name: &str, note: Option<&str>, f: impl FnOnce(&mut Ui)) {
    let c = pal(ui);
    row().wrap().gap(10.0).justify(Justify::SpaceBetween).show(ui, |ui| {
        column().gap(1.0).grow(1.0).min_width(150.0).shrink(1.0).show(ui, |ui| {
            label(name, theme::TEXT, 400, c.text).show(ui);
            if let Some(n) = note {
                label(n, theme::SMALL, 400, c.text_secondary).show(ui);
            }
        });
        f(ui);
    });
}

/// 和输入框自带的标签一个样子
pub fn field_label(ui: &mut Ui, text: &str) {
    let c = pal(ui);
    label(text, 12.5, 400, c.text_secondary).styled(|s| s.margin(Edges::new(2.0, 0.0, 0.0, 0.0))).show(ui);
}

/// 可以选的几个时间；在别处设过的零散时间也留着
fn with_time(mut all: Vec<String>, now: &str) -> Vec<String> {
    if !all.iter().any(|t| t == now) {
        all.push(now.into());
        all.sort();
    }
    all
}

fn time_of(s: &str) -> TimeOfDay {
    let mut n = s.split(':').map(|v| v.trim().parse().unwrap_or(0));
    TimeOfDay::new(n.next().unwrap_or(0), n.next().unwrap_or(0))
}

impl App {
    pub fn open_ai_settings(&mut self) {
        self.settings.from = None;
        self.to_top = true;
        self.open(Page::Settings);
        self.settings.ai_open = true;
    }

    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        if std::mem::take(&mut self.to_top) {
            ui.focus(Id::new("ai-key"));
        }
        self.page(ui, Page::Settings.name(), None, |app, ui| {
            // 还没接好、出了错，或者就是来改它的，放在最前面；接好了收成一行，放到后面
            let a = &app.store.state.ai;
            // 展开了就一直开着，不在你填到一半时收起来；存好了才收
            app.settings.ai_open |= !a.configured || a.last_error.is_some();
            if matches!(app.store.ai_saved, Task::Done(())) {
                app.store.ai_saved = Task::Idle;
                app.settings.ai.api_key.clear();
                (app.settings.touched, app.settings.ai_open) = (false, false);
                ui.show_toast(Toast::success(tr("存好了，现在就能用", "Saved. You can use it now.")));
            }
            let first = app.settings.ai_open;
            if first {
                section(ui, "AI");
                // 正在用哪种，哪种就在前面：出了错，要改的地方一眼看得到
                let a = &app.store.state.ai;
                let account = a.account.is_some() || !a.keyed();
                if account {
                    app.accounts_settings(ui);
                }
                block(ui, |ui| app.ai_settings(ui));
                if !account {
                    app.accounts_settings(ui);
                }
            }
            section(ui, app.store.display_name().to_string().as_str());
            block(ui, |ui| app.persona_settings(ui));
            section(ui, tr("它的声音", "Its voice"));
            block(ui, |ui| app.voice_settings(ui));
            section(ui, tr("外观", "Appearance"));
            block(ui, |ui| app.look_settings(ui));
            section(ui, tr("权限", "Permissions"));
            block(ui, |ui| app.mode_settings(ui));
            section(ui, tr("主动找你", "Reaching out"));
            block(ui, |ui| app.proactive_settings(ui));
            if !app.store.state.grants.is_empty() {
                section(ui, tr("不用再问你的事", "Always allowed"));
                block(ui, |ui| app.grant_settings(ui));
            }
            if !first {
                section(ui, "AI");
                let (name, model) = app.store.state.ai.using();
                let line = if model.is_empty() { name } else { tf!("{name}，{model}", "{name}, {model}") };
                block(ui, |ui| {
                    let c = pal(ui);
                    row().gap(10.0).show(ui, |ui| {
                        ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| check(p, r, 1.0, 1.9, c.success));
                        label(line, theme::TEXT, 400, c.text).ellipsis().styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
                        if Pill::new(tr("更改", "Change"), Kind::Grey).name(tr("更改 AI", "Change AI")).id(Id::new("ai-change")).show(ui).clicked() {
                            app.open_ai_settings();
                        }
                    });
                });
            }
            section(ui, tr("这台电脑", "This PC"));
            block(ui, |ui| app.pc_settings(ui));
            if !app.store.state.demo {
                let ready = app.store.state.browser.ready;
                section(ui, tr("它的浏览器", "Its browser"));
                block(ui, |ui| {
                    let note = if ready { tr("自己上去看看，或者先登录好常用的网站。", "Look around in it yourself, or sign in to your usual sites first.") } else { tr("开着服务器的电脑上还没有装 Chrome。", "The computer the server runs on has no Chrome yet.") };
                    setting(ui, tr("打开它的浏览器", "Open its browser"), Some(note), |ui| {
                        if Pill::new(tr("打开", "Open"), Kind::Grey).name(tr("打开它的浏览器", "Open its browser")).show(ui).clicked() {
                            app.open(Page::Browser);
                        }
                    });
                    if !ready {
                        return;
                    }
                    setting(ui, tr("退出所有网站的登录", "Sign out of every site"), None, |ui| {
                        if Pill::new(tr("退出", "Sign out"), Kind::Grey).name(tr("全部退出", "Sign out everywhere")).show(ui).clicked() {
                            app.settings.signing_out = true;
                        }
                    });
                });
            }
            section(ui, tr("手机", "Phone"));
            block(ui, |ui| {
                // 配对网页只有服务器那台电脑打得开，在别处就把码写在这里
                let here = is_here(app.store.server_url());
                let note = if here { tr("打开的网页上有地址和配对码，手机扫一下就连上。", "Opens a page with a QR code. Scan it with your phone to connect.") } else { tr("手机扫一下二维码就连上。", "Scan a QR code with your phone to connect.") };
                setting(ui, tr("在手机上用", "Use it on your phone"), Some(note), |ui| {
                    let p = Pill::new(tr("在手机上打开", "Open on phone"), Kind::Grey).id(Id::new("phone"));
                    if (if here { p.icon(icons::EXTERNAL) } else { p }).show(ui).clicked() {
                        if here {
                            ui.open_url(format!("{}/pair", app.store.server_url().trim_end_matches('/')));
                        } else {
                            app.settings.phone = true;
                            app.store.ask_pair_code();
                        }
                    }
                });
                // 手机丢了、换了，在这里取消，那台马上就进不来
                for d in app.store.devices.clone() {
                    let when = within(system::day_label(d.at, app.now()));
                    let note = if d.current { tr("就是这台", "This one").into() } else { tf!("{when}配对", "Paired {when}") };
                    setting(ui, &d.name, Some(note.as_str()), |ui| {
                        if !d.current && Pill::new(tr("取消配对", "Unpair"), Kind::Grey).name(tf!("取消配对 {}", "Unpair {}", d.name)).id(Id::new("device").with(&d.id)).show(ui).clicked() {
                            app.ask_device(&d.id, &d.name);
                        }
                    });
                }
            });
            section(ui, tr("对话和服务器", "Chat and server"));
            block(ui, |ui| app.server_settings(ui));
            section(ui, tr("关于", "About"));
            block(ui, |ui| app.about_settings(ui));
        });
        let clear = Alert::new(tr("清空对话？", "Clear the chat?"))
            .message(tr("聊过的内容会全部删掉，找不回来。记忆、提醒和连接都会留着。", "The whole conversation is deleted for good. Memory, reminders and connectors stay."))
            .buttons(tr(["先不", "清空"], ["Cancel", "Clear"]))
            .danger()
            .id(Id::new("clear-chat"))
            .show(ui, &mut self.settings.clearing);
        if clear == Some(1) {
            self.store.clear_chat();
            self.open(Page::Chat);
        }
        let out = Alert::new(tr("退出所有网站的登录？", "Sign out of every site?"))
            .message(tr("它再去这些网站时，得你重新登录。", "You will have to sign in again before it can use those sites."))
            .buttons(tr(["先不", "退出"], ["Cancel", "Sign out"]))
            .danger()
            .id(Id::new("sign-out"))
            .show(ui, &mut self.settings.signing_out);
        if out == Some(1) {
            self.store.forget_sites();
        }
        self.unpair_alert(ui);
        self.phone_sheet(ui);
    }

    // ---------- AI ----------

    fn load_ai(&mut self) {
        let a = &self.store.state.ai;
        let from = (a.preset.clone(), a.model.clone(), a.base_url.clone(), a.effort.clone());
        if self.settings.from.as_ref() == Some(&from) {
            return;
        }
        let known = a.presets.iter().find(|p| p.id == a.preset).or(a.presets.first());
        let mine = a.keyed() && known.is_some_and(|p| p.id == a.preset);
        self.settings.ai = AiForm {
            preset: known.map(|p| p.id.clone()).unwrap_or_default(),
            model: if mine { a.model.clone() } else { known.and_then(|p| p.models.first().cloned()).unwrap_or_default() },
            base_url: if mine && !a.base_url.is_empty() { a.base_url.clone() } else { known.map(|p| p.base_url.clone()).unwrap_or_default() },
            api_key: String::new(),
            effort: if a.effort.is_empty() { "low".into() } else { a.effort.clone() },
        };
        self.settings.from = Some(from);
    }

    /// 用订阅的账号：装了哪几个、登录了没有、现在用哪个
    fn accounts_settings(&mut self, ui: &mut Ui) {
        if self.store.state.ai.accounts.is_empty() {
            return;
        }
        if !std::mem::replace(&mut self.settings.looked, true) {
            self.store.look_accounts();
        }
        let a = self.store.state.ai.clone();
        let busy = self.store.account.busy();
        block(ui, |ui| {
            let c = pal(ui);
            label(tr("用你订阅的账号聊天，不用填密钥。登录和运行都在官方自己的程序里，OpenSync 看不到你的密码。电脑要开着。", "Chat with a plan you already pay for, no API key needed. You sign in inside the official program and OpenSync never sees your password. The PC has to be on."), theme::SMALL, 400, c.text_secondary).show(ui);
            for x in &a.accounts {
                let on = a.account.as_ref().is_some_and(|n| n.id == x.id);
                let note = match x.state.as_str() {
                    "in" => match &x.plan {
                        Some(p) => tf!("登录好了（{}）", "Signed in ({})", capital(p)),
                        None => tr("登录好了", "Signed in").into(),
                    },
                    "out" => tr("还没登录", "Not signed in").into(),
                    "busy" => tr("正在登录：在弹出来的窗口和浏览器里点同意", "Signing in. Approve it in the window and browser that opened").into(),
                    "missing" => tr("电脑上还没装它的官方程序", "Its official program is not installed on the PC").into(),
                    _ if busy => tr("正在看装了没有", "Checking").into(),
                    _ => tr("还不知道装了没有", "Not checked yet").to_string(),
                };
                setting(ui, &x.name, Some(note.as_str()), |ui| {
                    let id = Id::new("account").with(&x.id);
                    let pill = |text: &str, verb: &str| Pill::new(text.to_string(), Kind::Grey).name(super::connect::with_name(verb, &x.name)).id(id).enabled(!busy);
                    match x.state.as_str() {
                        _ if on => _ = Pill::new(tr("在用", "In use"), Kind::Done).id(id).show(ui),
                        "in" => {
                            if pill(tr("用它", "Use"), tr("改用", "Use")).show(ui).clicked() {
                                self.store.use_account(Some(&x.id), None, None);
                            }
                        }
                        "out" => {
                            if pill(tr("登录", "Sign in"), tr("登录", "Sign in to")).show(ui).clicked() {
                                self.store.login_account(&x.id);
                            }
                        }
                        "missing" => {
                            if pill(tr("怎么装", "How to install"), tr("安装", "Install")).icon(icons::EXTERNAL).show(ui).clicked() {
                                ui.open_url(x.install.as_str());
                            }
                        }
                        _ => {}
                    }
                });
            }
            if let Some(n) = &a.account
                && let Some(x) = a.accounts.iter().find(|x| x.id == n.id)
            {
                let names: Vec<String> = x.models.iter().map(|m| m.name.clone()).collect();
                let mut i = x.models.iter().position(|m| m.id == n.model);
                column().gap(6.0).show(ui, |ui| {
                    field_label(ui, tr("模型", "Model"));
                    if Select::new(&names).hidden_label(tr("账号用的模型", "Account model")).id(Id::new("account-model")).styled(|s| s.width(Len::FULL)).show(ui, &mut i).changed()
                        && let Some(m) = i.and_then(|i| x.models.get(i))
                    {
                        self.store.use_account(Some(&x.id), Some(&m.id), None);
                    }
                });
                // 别家想多深跟着模型走
                if x.id == "chatgpt" {
                    setting(ui, tr("想多深", "Thinking"), Some(tr("想得多，答得慢一些，额度也用得快。", "More thinking is slower and uses up your plan faster.")), |ui| {
                        let mut i = EFFORTS[1..].iter().position(|e| e.0 == n.effort).unwrap_or(0);
                        if Segmented::new([1, 2, 3].map(|i| tr(EFFORTS[i].1, EFFORTS[i].2))).label(tr("账号想多深", "Account thinking")).fit().id(Id::new("account-effort")).show(ui, &mut i).changed() {
                            self.store.use_account(Some(&x.id), None, Some(EFFORTS[i + 1].0));
                        }
                    });
                }
                row().margin(Edges::new(-10.0, -6.0, 0.0, -6.0)).show(ui, |ui| {
                    if Pill::new(tr("不用账号，改回密钥", "Go back to the API key"), Kind::Quiet).height(28.0).enabled(!busy).id(Id::new("account-off")).show(ui).clicked() {
                        self.store.use_account(None, None, None);
                    }
                });
            }
            if let Some(n) = &a.account_note {
                super::connect::point(ui, icons::WARNING, n, c.danger);
            }
            if let Task::Failed(e) = &self.store.account {
                super::connect::point(ui, icons::WARNING, e, c.danger);
            }
        });
    }

    fn ai_settings(&mut self, ui: &mut Ui) {
        self.load_ai();
        let c = pal(ui);
        let a = self.store.state.ai.clone();
        let f = &mut self.settings.ai;
        if a.account.is_some() {
            label(tr("密钥是备用的：账号用不了的时候、通话和后台的小事，用这里填的这家。", "The API key is the backup. It is used when the account is unavailable, for calls, and for small background work."), theme::SMALL, 400, c.text_secondary).show(ui);
        } else if a.keyed() {
            row().gap(8.0).show(ui, |ui| {
                ui.canvas(16.0, 16.0, Sense::NONE, move |p, r| check(p, r, 1.0, 1.9, c.success));
                label(tf!("正在用 {}，{}", "Using {}, {}", a.name, a.model), theme::TEXT, 400, c.text).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
            });
        } else {
            label(tr("选一家，填上密钥，它就能真的帮你做事。密钥只存在你自己的服务器上。", "Pick a provider and add your API key, and it can do real work for you. The key stays on your own server."), theme::SMALL, 400, c.text_secondary).show(ui);
        }
        if let Some(e) = &a.last_error {
            super::connect::point(ui, icons::WARNING, &e.message, c.danger);
        }
        let before = f.clone();
        let names: Vec<String> = a.presets.iter().map(|p| p.name.clone()).collect();
        let mut i = a.presets.iter().position(|p| p.id == f.preset);
        let picked = column().gap(6.0).show(ui, |ui| {
            field_label(ui, tr("服务商", "Provider"));
            Select::new(&names).hidden_label(tr("服务商", "Provider")).id(Id::new("ai-preset")).styled(|s| s.width(Len::FULL)).show(ui, &mut i).changed()
        });
        if picked
            && let Some(p) = i.and_then(|i| a.presets.get(i))
        {
            f.preset = p.id.clone();
            f.base_url = p.base_url.clone();
            f.model = p.models.first().cloned().unwrap_or_default();
            f.api_key.clear();
        }
        let preset = a.presets.iter().find(|p| p.id == f.preset);
        if let Some(n) = preset.and_then(|p| p.note.as_deref()) {
            label(n, theme::SMALL, 400, c.text_secondary).show(ui);
        }
        // 地址不固定的才要自己填
        if preset.is_none_or(|p| p.base_url.is_empty() || p.id == "custom") {
            TextField::new().label(tr("地址", "Address")).placeholder("https://").id(Id::new("ai-url")).styled(|s| s.width(Len::FULL)).show(ui, &mut f.base_url);
        }
        let mut options: Vec<String> = preset.map(|p| p.models.clone()).unwrap_or_default();
        if let Task::Done(more) = &self.store.models {
            options.extend(more.iter().filter(|m| !options.contains(m)).cloned().collect::<Vec<_>>());
        }
        // 密钥跟着地址存：换了地址，原来的不会发过去
        let saved = a.keyed() && a.preset == f.preset && !a.key_hint.is_empty();
        let own_key = saved && host(&f.base_url) == host(&a.base_url);
        row().gap(8.0).align(Align::End).show(ui, |ui| {
            ComboBox::new(&options).free_text().label(tr("模型", "Model")).placeholder(tr("选一个，或者自己填", "Pick one or type a name")).empty_text(tr("列表里没有，会按你填的用", "Not in the list. What you typed is used.")).id(Id::new("ai-model")).styled(|s| s.grow(1.0).min_width(0.0)).show(ui, &mut f.model);
            let busy = self.store.models.busy();
            if Pill::new(if busy { tr("正在取", "Loading") } else { tr("取列表", "Get list") }, Kind::Grey).busy(busy).height(36.0).id(Id::new("ai-models")).show(ui).clicked() {
                self.store.list_models(f);
            }
        });
        if let Task::Failed(e) = &self.store.models {
            super::connect::point(ui, icons::WARNING, e, c.danger);
        }
        let hint = if own_key { tf!("已经存好（{}），不改就空着", "Saved ({}). Leave empty to keep it", a.key_hint) } else if saved { tr("换了地址，密钥要重新填", "New address, so enter the key again").into() } else { tr("粘贴密钥", "Paste your key").into() };
        TextField::new().password().label(tr("密钥", "API key")).placeholder(hint).id(Id::new("ai-key")).styled(|s| s.width(Len::FULL)).show(ui, &mut f.api_key);
        if let Some(u) = preset.and_then(|p| p.key_url.as_ref()) {
            row().margin(Edges::new(-10.0, -8.0, 0.0, -4.0)).show(ui, |ui| {
                if Pill::new(tf!("去 {} 拿密钥", "Get a key from {}", preset.map_or("", |p| &p.name)), Kind::Quiet).icon(icons::EXTERNAL).height(28.0).id(Id::new("ai-key-url")).show(ui).clicked() {
                    ui.open_url(u.as_str());
                }
            });
        }
        setting(ui, tr("想多深", "Thinking"), Some(tr("想得多，答得慢一些，也贵一些。", "More thinking is slower and costs more.")), |ui| {
            let mut i = EFFORTS.iter().position(|e| e.0 == f.effort).unwrap_or(1);
            if Segmented::new(EFFORTS.map(|e| tr(e.1, e.2))).label(tr("想多深", "Thinking")).fit().id(Id::new("ai-effort")).show(ui, &mut i).changed() {
                f.effort = EFFORTS[i].0.into();
            }
        });
        if *f != before {
            self.settings.touched = false;
            self.store.forget_test();
            if f.preset != before.preset || f.base_url != before.base_url || f.api_key != before.api_key {
                self.store.forget_models();
            }
        }

        let needs_key = preset.is_none_or(|p| p.needs_key) && f.api_key.trim().is_empty() && !own_key;
        let ok = !f.model.trim().is_empty() && !f.base_url.trim().is_empty() && !needs_key;
        let form = AiForm { model: f.model.trim().into(), base_url: f.base_url.trim().into(), api_key: f.api_key.trim().into(), ..f.clone() };
        row().gap(8.0).show(ui, |ui| {
            let testing = self.store.ai_test.busy();
            if Pill::new(if testing { tr("正在测试", "Testing") } else { tr("测试一下", "Test") }, Kind::Grey).busy(testing).enabled(ok).grow().height(36.0).id(Id::new("ai-test")).show(ui).clicked() {
                self.settings.touched = true;
                self.store.test_ai(&form);
            }
            let saving = self.store.ai_saved.busy();
            if Pill::new(if saving { tr("正在保存", "Saving") } else { tr("保存", "Save") }, Kind::Brick).busy(saving).enabled(ok).grow().height(36.0).id(Id::new("ai-save")).show(ui).clicked() {
                self.settings.touched = true;
                self.store.save_ai(&form);
            }
        });
        if needs_key {
            label(tr("填上密钥以后就能测试和保存。", "Add a key to test and save."), theme::SMALL, 400, c.text_secondary).show(ui);
        }
        match self.store.ai_saved.clone() {
            Task::Failed(e) => super::connect::point(ui, icons::WARNING, &e, c.danger),
            _ => {}
        }
        match &self.store.ai_test {
            Task::Failed(e) => super::connect::point(ui, icons::WARNING, e, c.danger),
            Task::Done(t) => test_result(ui, t),
            _ => {}
        }
    }

    // ---------- 它 ----------

    /// 现成的几个头像，点一下就换
    fn faces(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        // 只在这一页留着，离开就放掉
        let set = self.settings.faces.get_or_insert_with(|| FACES.map(|f| Image::decode(f.2).ok()));
        let mut picked = None;
        row().gap(10.0).wrap().show(ui, |ui| {
            for (i, ((name, english, _), img)) in FACES.iter().zip(set.iter()).enumerate() {
                let (id, name) = (Id::new("face").with(*name), tr(*name, *english));
                let resp = ui.interact(id, Sense::CLICK);
                ui.describe(id, Semantics::new(Role::Button, tf!("头像：{name}", "Picture: {name}")));
                if resp.hovered {
                    ui.set_cursor(CursorIcon::Pointer);
                }
                let m = PressMotion::new(ui, &resp);
                let (focus, img) = (resp.focus_visible, img.clone());
                ui.leaf(Node::new(id, Style::row().size(46.0, 46.0).shrink(0.0)).scale(m.scale * (1.0 + 0.06 * m.hover)).paint(move |p, r| {
                    if let Some(i) = &img {
                        p.image(i, r, r.w * 0.5, Fit::Cover);
                    }
                    if focus {
                        focus_ring(p, r, r.w * 0.5, c.accent_text);
                    }
                }));
                if resp.tooltip(ui, name).clicked() {
                    picked = Some(i);
                }
            }
        });
        if let Some(i) = picked {
            self.store.use_avatar(FACES[i].2);
        }
    }

    fn persona_settings(&mut self, ui: &mut Ui) {
        let p = self.store.state.persona.clone();
        let c = pal(ui);
        let pick = Id::new("avatar-file");
        row().gap(14.0).show(ui, |ui| {
            self.avatar(ui, Id::new("avatar-settings"), 56.0);
            row().gap(8.0).wrap().grow(1.0).min_width(0.0).show(ui, |ui| {
                if Pill::new(tr("用自己的图", "Use your own"), Kind::Grey).show(ui).clicked() {
                    ui.open_file_dialog(pick, FileDialog::images());
                }
                if p.avatar.is_some() && Pill::new(tr("去掉", "Remove"), Kind::Quiet).name(tr("去掉头像", "Remove picture")).show(ui).clicked() {
                    self.store.set_avatar(None);
                }
            });
        });
        self.faces(ui);
        if let Some(f) = ui.file_dialog_result(pick).and_then(|f| f.into_iter().next()) {
            self.store.set_avatar(Some(f));
        }
        let s = &mut self.settings;
        let mut save = serde_json::Map::new();
        let ids = ["persona-name", "persona-call", "persona-tone"].map(Id::new);
        s.name.follow(&p.name, ui.has_focus(ids[0]));
        s.call_me.follow(&p.call_me, ui.has_focus(ids[1]));
        s.tone.follow(&p.tone, ui.has_focus(ids[2]));
        let full = |s: Style| s.width(Len::FULL);
        let r = TextField::new().label(tr("它的名字", "Its name")).placeholder(tr("给它起个名字", "Give it a name")).max_length(20).id(ids[0]).styled(full).show(ui, &mut s.name.text);
        if (r.submitted || r.lost_focus) && let Some(v) = s.name.done() {
            save.insert("name".into(), json!(v));
        }
        let r = TextField::new().label(tr("怎么称呼你", "What to call you")).placeholder(tr("例如 老王", "For example: Alex")).max_length(20).id(ids[1]).styled(full).show(ui, &mut s.call_me.text);
        if (r.submitted || r.lost_focus) && let Some(v) = s.call_me.done() {
            save.insert("callMe".into(), json!(v));
        }
        let r = TextArea::new().label(tr("性格", "Tone")).placeholder(tr("例如 说话简短，偶尔开玩笑", "For example: keep it short, joke now and then")).rows(2, 6).id(ids[2]).styled(full).show(ui, &mut s.tone.text);
        if r.lost_focus && let Some(v) = s.tone.done() {
            save.insert("tone".into(), json!(v));
        }
        label(tr("改完点到别处就会存好。", "Saved as soon as you click somewhere else."), theme::SMALL, 400, c.text_secondary).show(ui);
        if !save.is_empty() {
            self.store.update_persona(save.into());
        }
    }

    // ---------- 它的声音 ----------

    fn voice_settings(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let p = &self.store.state.prefs;
        let saved = (p.voice.clone(), p.voice_speed, p.voice_pitch);
        // 别处改了就跟着变，不然用正在调的
        if self.settings.voice.as_ref().is_none_or(|v| v.1 != saved) {
            self.settings.voice = Some((saved.clone(), saved.clone()));
        }
        // 刚连上或者断开「更多声音」，名单要重新取
        let more = self.store.connector("elevenlabs").is_some_and(|x| x.status == crate::core::ConnectorStatus::On);
        if self.settings.voice_list != Some(more) && self.store.state.ai.voice {
            self.settings.voice_list = Some(more);
            self.store.ask_voices();
        }
        if !self.store.state.ai.voice {
            label(tr("填上 DeepSeek 的密钥以后，就能和它说话，也能在这里换声音。", "Add a DeepSeek API key to talk with it and to choose its voice here."), theme::SMALL, 400, c.text_secondary).show(ui);
            return;
        }
        let list = if let Task::Done(v) = &self.store.voices { v.clone() } else { Voices::default() };
        let mut now = self.settings.voice.as_ref().unwrap().0.clone();
        let mut done = false;

        let mut all = list.voices.clone();
        if all.is_empty() {
            all = [("stella", tr("女声", "Female")), ("tide", tr("男声", "Male"))].map(|x| VoiceChoice { id: x.0.into(), name: x.1.into(), note: None }).into();
        }
        let mut i = all.iter().position(|x| x.id == now.0);
        if all.len() <= 2 {
            setting(ui, tr("谁的声音", "Voice"), None, |ui| {
                let mut k = i.unwrap_or(0);
                if Segmented::new(all.iter().map(|x| x.name.clone()).collect::<Vec<_>>()).label(tr("谁的声音", "Voice")).fit().id(Id::new("voice")).show(ui, &mut k).changed() {
                    (now.0, done) = (all[k].id.clone(), true);
                }
            });
        } else {
            let names: Vec<String> = all.iter().map(|x| x.note.as_ref().map_or(x.name.clone(), |n| tf!("{}（{n}）", "{} ({n})", x.name))).collect();
            column().gap(6.0).show(ui, |ui| {
                field_label(ui, tr("谁的声音", "Voice"));
                if Select::new(&names).hidden_label(tr("谁的声音", "Voice")).id(Id::new("voice")).styled(|s| s.width(Len::FULL)).show(ui, &mut i).changed()
                    && let Some(x) = i.and_then(|i| all.get(i))
                {
                    (now.0, done) = (x.id.clone(), true);
                }
            });
        }
        if let Some(e) = &list.error {
            super::connect::point(ui, icons::WARNING, e, c.danger);
        }
        if !list.styles.is_empty() {
            row().gap(6.0).wrap().show(ui, |ui| {
                for s in &list.styles {
                    let on = (s.speed - now.1).abs() < 0.01 && (s.pitch - now.2).abs() < 0.05;
                    if Pill::new(s.name.as_str(), if on { Kind::Brick } else { Kind::Grey }).height(30.0).id(Id::new("voice-style").with(&s.name)).show(ui).clicked() {
                        (now.1, now.2, done) = (s.speed, s.pitch, true);
                    }
                }
            });
        }
        let r = Slider::new(0.7..=1.4).label(tr("快慢", "Speed")).step(0.05).default_value(1.0).fill_from(1.0).tint(c.accent).format(|v| tf!("{v:.2} 倍", "{v:.2}×")).show(ui, &mut now.1);
        done |= r.changed() && !r.dragged || r.drag_stopped;
        let tall = |v: f32| if v.abs() < 0.05 { tr("原样", "Unchanged").into() } else { format!("{}{:.1}", if v > 0.0 { tr("高 ", "Higher ") } else { tr("低 ", "Lower ") }, v.abs()) };
        let r = Slider::new(-5.0..=5.0).label(tr("高低", "Pitch")).step(0.5).default_value(0.0).fill_from(0.0).tint(c.accent).format(tall).show(ui, &mut now.2);
        done |= r.changed() && !r.dragged || r.drag_stopped;

        row().gap(8.0).wrap().show(ui, |ui| {
            let busy = self.store.sample.busy();
            let look = json!({ "voice": now.0, "voiceSpeed": now.1, "voicePitch": now.2 });
            if Pill::new(if busy { tr("停下", "Stop") } else { tr("试听", "Listen") }, Kind::Grey).icon(if busy { icons::STOP } else { icons::VOLUME }).height(36.0).id(Id::new("voice-try")).show(ui).clicked() {
                self.store.hear_voice(look);
            }
            if !more && Pill::new(tr("更多声音，或者用我自己的", "More voices, or my own"), Kind::Quiet).height(36.0).id(Id::new("voice-more")).show(ui).clicked() {
                self.authorize("elevenlabs", None);
            }
        });
        if let Task::Failed(e) = &self.store.sample {
            super::connect::point(ui, icons::WARNING, e, c.danger);
        }
        label(tr("也可以直接跟它说「说慢一点」「换个男声」。下一句话就变。\nCtrl+Shift+空格 开始或挂断通话，Ctrl+Shift+S 给它看屏幕、边看边说。", "You can also just tell it “speak slower” or “use a male voice”. It changes from the next sentence.\nCtrl+Shift+Space starts or ends a call. Ctrl+Shift+S shows it your screen while you talk."), theme::SMALL, 400, c.text_secondary).show(ui);
        let edit = self.settings.voice.as_mut().unwrap();
        edit.0 = now.clone();
        // 存好以后服务器会推送新的设置，在那之前按正在调的显示
        if done && now != saved {
            self.store.update_prefs(json!({ "voice": now.0, "voiceSpeed": now.1, "voicePitch": now.2 }));
        }
    }

    // ---------- 外观 ----------

    fn look_settings(&mut self, ui: &mut Ui) {
        setting(ui, tr("深浅色", "Theme"), None, |ui| {
            const ALL: [Choice; 3] = [Choice::System, Choice::Light, Choice::Dark];
            let mut i = ALL.iter().position(|c| *c == self.look.choice).unwrap_or(0);
            if Segmented::new(tr(["跟随系统", "浅色", "深色"], ["System", "Light", "Dark"])).label(tr("深浅色", "Theme")).fit().id(Id::new("theme")).show(ui, &mut i).changed() {
                self.look.choose(ALL[i]);
                ui.request_repaint();
            }
        });
        setting(ui, tr("语言", "Language"), None, |ui| {
            const ALL: [Language; 3] = [Language::System, Language::Chinese, Language::English];
            let mut i = ALL.iter().position(|l| *l == self.look.language).unwrap_or(0);
            // 语言的名字用它自己的写法，选错了也认得回来
            if Segmented::new([tr("自动", "Auto"), "中文", "English"]).label(tr("语言", "Language")).fit().id(Id::new("language")).show(ui, &mut i).changed() {
                self.look.speak(ALL[i]);
                self.store.say_lang();
                ui.request_repaint();
            }
        });
        super::widgets::hairline(ui);
        let before = self.look.background();
        let plain = self.look.plain();
        let note = if self.look.broken {
            tr("原来的背景打不开了，先用纯色。换一张，或者把文件放回原处，再重新打开。", "Your background would not open, so a plain color is shown for now. Pick another one, or put the file back and open OpenSync again.")
        } else if before != plain && before.path().is_none() {
            tr("场景选了先不动，把「速度」调高就会动，多用一点显卡。", "Scenes start still. Turn up Speed to make them move. That uses the graphics card a little more.")
        } else {
            tr("选一个场景，或者用自己的图片、视频，直接拖进窗口也行。", "Pick a scene, or use your own picture or video. You can also drop a file into the window.")
        };
        setting(ui, tr("背景", "Background"), Some(note), |_| {});
        let mut wall = before.clone();
        let mut recent = std::mem::take(&mut self.look.recent);
        let had = recent.clone();
        let r = WallpaperPicker::new()
            .frameless()
            .appearance(false)
            .picture(tr("纯色", "Plain"), plain.clone())
            .default_look(theme::Look::calm(Background::default()))
            .recent(&mut recent)
            .id(Id::new("wall"))
            .show(ui, &mut wall);
        let listed = recent != had;
        self.look.recent = recent;
        if r.changed() || listed {
            // 视频和动图选了就播，场景选了先停着
            let film = wall.path().is_some();
            if wall.path() != before.path() {
                wall = wall.speed(if film { 1.0 } else { 0.0 });
                ui.set_background_with(wall.clone(), Transition::Fade);
            }
            self.look.hang((wall != plain).then_some(wall));
        }
    }

    // ---------- 主动找你 ----------

    fn proactive_settings(&mut self, ui: &mut Ui) {
        let p = self.store.state.prefs.clone();
        let c = pal(ui);
        let kind = self.hoped_text(ui, "proactive", &p.proactive);
        let note = match kind.as_str() {
            "off" => tr("它只在你说话时回你。提醒照常到点告诉你。", "It only answers when you write. Reminders still arrive on time."),
            "all" => tr("有新动静它就告诉你。", "It tells you about anything new."),
            _ => tr("它自己判断，要紧的才来找你。", "It decides what matters and only writes about that."),
        };
        setting(ui, tr("它什么时候可以找你", "When it may write to you"), Some(note), |ui| {
            let mut i = PROACTIVE.iter().position(|x| x.0 == kind).unwrap_or(1);
            if Segmented::new(PROACTIVE.map(|x| tr(x.1, x.2))).label(tr("主动找你", "Reaching out")).fit().id(Id::new("proactive")).show(ui, &mut i).changed() {
                self.hope_text(ui, "proactive", PROACTIVE[i].0);
                self.store.update_prefs(json!({ "proactive": PROACTIVE[i].0 }));
            }
        });
        let mut quiet = self.hoped(ui, "quiet", p.quiet);
        if Switch::new(tr("安静时段", "Quiet hours")).description(tr("这段时间不打扰你，重要的提醒除外", "It leaves you alone, except for important reminders")).id(Id::new("quiet")).show(ui, &mut quiet).changed() {
            self.hope(ui, "quiet".into(), quiet);
            self.store.update_prefs(json!({ "quiet": quiet }));
        }
        fold(ui, Id::new("quiet-hours"), quiet, false, spring(0.4, 0.0), ui.rect_of(Id::new("quiet")).map_or(300.0, |r| r.w), |ui| {
            row().gap(10.0).align(Align::Center).show(ui, |ui| {
                for (key, name, old) in [("quietFrom", tr("从", "From"), &p.quiet_from), ("quietTo", tr("到", "to"), &p.quiet_to)] {
                    label(name, theme::TEXT, 400, c.text_secondary).show(ui);
                    let now = time_of(&self.hoped_text(ui, key, old)).to_string();
                    // 每半小时一格；在别处设过的零散时间也留着
                    let times = with_time((0..48).map(|i| format!("{:02}:{:02}", i / 2, i % 2 * 30)).collect(), &now);
                    let mut i = times.iter().position(|t| *t == now);
                    let hidden = if key == "quietFrom" { tr("安静时段从", "Quiet hours from") } else { tr("安静时段到", "Quiet hours until") };
                    if Select::new(&times).hidden_label(hidden).id(Id::new(key)).styled(|s| s.width(112.0)).show(ui, &mut i).changed()
                        && let Some(v) = i.and_then(|i| times.get(i))
                    {
                        self.hope_text(ui, key, v);
                        self.store.update_prefs(json!({ key: v }));
                    }
                }
            });
        });
        // 老的服务器没有这一项
        if let Some(old) = &p.morning {
            let now = self.hoped_text(ui, "morning", old);
            let mut on = !now.is_empty();
            if Switch::new(tr("早上第一条消息", "First message of the day")).description(tr("看一遍日历、邮件和这几天的事，有值得说的才说", "It checks your calendar, email and recent chats, and writes only if something is worth saying")).id(Id::new("morning")).show(ui, &mut on).changed() {
                self.set_morning(ui, if on { "08:10" } else { "" });
            }
            fold(ui, Id::new("morning-at"), on, false, spring(0.4, 0.0), ui.rect_of(Id::new("morning")).map_or(300.0, |r| r.w), |ui| {
                row().gap(10.0).show(ui, |ui| {
                    label(tr("几点", "At"), theme::TEXT, 400, c.text_secondary).show(ui);
                    let now = if now.is_empty() { "08:10".into() } else { time_of(&now).to_string() };
                    // 早上每 10 分钟一格
                    let times = with_time((30..=72).map(|i| format!("{:02}:{:02}", i / 6, i % 6 * 10)).collect(), &now);
                    let mut i = times.iter().position(|t| *t == now);
                    if Select::new(&times).hidden_label(tr("早上第一条消息几点", "Time of the first message")).id(Id::new("morning-time")).styled(|s| s.width(112.0)).show(ui, &mut i).changed()
                        && let Some(v) = i.and_then(|i| times.get(i))
                    {
                        self.set_morning(ui, v);
                    }
                });
            });
        }
        let reading = self.store.connector("notices").is_some_and(|x| x.status == ConnectorStatus::On);
        if reading || !p.mute.is_empty() {
            super::widgets::hairline(ui);
            let note = if p.mute.is_empty() { tr("跟它说「别看 Discord 的通知」，就会记在这里。", "Tell it “ignore Discord notifications” and it is listed here.") } else { tr("这些程序弹出来的，它一条也看不到。", "It sees nothing these apps show.") };
            setting(ui, tr("不看这些程序的通知", "Ignored app notifications"), Some(note), |_| {});
            if !p.mute.is_empty() {
                row().wrap().gap(8.0).show(ui, |ui| {
                    for app in &p.mute {
                        if Pill::new(app.as_str(), Kind::Grey).icon(icons::CLOSE).height(30.0).name(tf!("重新看 {app} 的通知", "Stop ignoring {app}")).id(Id::new("mute").with(app)).show(ui).clicked() {
                            self.store.unmute(app);
                        }
                    }
                });
            }
        }
        super::widgets::hairline(ui);
        let id = Id::new("bark");
        let s = &mut self.settings;
        s.bark.follow(&p.bark, ui.has_focus(id));
        let r = TextField::new()
            .label(tr("推送到手机（Bark）", "Push to phone (Bark)"))
            .placeholder("https://api.day.app/…")
            .help(tr("在手机上装 Bark，把它给你的地址贴在这里，不开着这个 App 也能收到。", "Install Bark on your phone and paste the address it gives you. Messages arrive even when the app is closed."))
            .clearable()
            .id(id)
            .styled(|s| s.width(Len::FULL))
            .show(ui, &mut s.bark.text);
        if (r.submitted || r.lost_focus) && let Some(v) = s.bark.done() {
            self.store.update_prefs(json!({ "bark": v }));
        }
    }

    fn set_morning(&mut self, ui: &mut Ui, at: &str) {
        self.hope_text(ui, "morning", at);
        self.store.update_prefs(json!({ "morning": at }));
    }

    // ---------- 不用再问 ----------

    fn grant_settings(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        for g in self.store.state.grants.clone() {
            let own = g.connector_id.as_ref().and_then(|i| self.store.connector(i)).map(|s| s.icon.clone());
            // 网站的验证码不归哪个连接器管
            let icon = own.or_else(|| Some(["code", "mail", "site", "fill"].iter().zip(["symbol:key", "symbol:mail", "symbol:globe", "symbol:globe"]).find(|(k, _)| g.key.split(':').next() == Some(**k))?.1.into()));
            row().gap(11.0).show(ui, |ui| {
                if let Some(i) = &icon {
                    super::icons::show(ui, i, 28.0);
                }
                label(g.label.as_str(), theme::TEXT, 400, c.text).styled(|s| s.grow(1.0).min_width(0.0)).show(ui);
                if Pill::new(tr("收回", "Take back"), Kind::Grey).name(tf!("收回：{}", "Take back: {}", g.label)).id(Id::new("grant-back").with(&g.key)).show(ui).clicked() {
                    self.store.revoke_grant(&g.key);
                }
            });
        }
    }

    // ---------- 服务器 ----------

    fn server_settings(&mut self, ui: &mut Ui) {
        let url = self.store.server_url().to_string();
        let (state, version) = match &self.store.link {
            Link::Online => (tr("已连接", "Connected"), self.store.state.version.clone()),
            Link::Offline(_) => (tr("断线了，正在重新连", "Offline, reconnecting"), self.store.state.version.clone()),
            _ => (tr("正在连接", "Connecting"), self.store.state.version.clone()),
        };
        let local = url.is_empty() || is_here(&url);
        let place = if url.is_empty() { tr("这台电脑", "This PC").to_string() } else if local { tf!("这台电脑，{url}", "This PC, {url}") } else { url };
        setting(ui, tr("服务器", "Server"), Some(format!("{place} · {state}").as_str()), |ui| {
            if !local && Pill::new(tr("改回这台电脑", "Use this PC"), Kind::Grey).show(ui).clicked() {
                self.settings.unpairing = true;
            }
            if local && Pill::new(tr("连接别的", "Use another"), Kind::Grey).name(tr("连接别的服务器", "Connect to another server")).id(Id::new("pair-other")).show(ui).clicked() {
                self.pairing = true;
                self.store.pairing = Task::Idle;
            }
        });
        // 一样的就不用写，关于里有
        if !version.is_empty() && version != update::VERSION {
            setting(ui, tr("服务器的版本", "Server version"), Some(tf!("{version}，和这个窗口的 {} 不一样", "{version}. This window is {}", update::VERSION).as_str()), |_| {});
        }
        super::widgets::hairline(ui);
        setting(ui, tr("清空对话", "Clear chat"), Some(tr("记忆、提醒和连接都会留着。", "Memory, reminders and connectors stay.")), |ui| {
            if Pill::new(tr("清空", "Clear"), Kind::Grey).name(tr("清空对话", "Clear chat")).show(ui).clicked() {
                self.settings.clearing = true;
            }
        });
    }
}

impl App {
    /// 版本、更新、源代码
    fn about_settings(&mut self, ui: &mut Ui) {
        let version = format!("OpenSync {}", update::VERSION);
        let state = match &self.store.update {
            Update::Off => match update::edition() {
                Edition::Portable => tr("便携版不会自己更新。要新版就去下载新的，放在原来的位置，数据还在。", "The portable version doesn’t update itself. Download a newer one and put it in the same place. Your data stays.").to_string(),
                _ => tr("这一份不会自己更新。用安装程序装的才会。", "This copy doesn’t update itself. Only one installed with the installer does.").into(),
            },
            Update::Idle => String::new(),
            Update::Checking => tr("正在看有没有新版", "Checking for a new version").into(),
            Update::Latest => tr("已经是最新的了", "You have the latest version").into(),
            Update::Fetching(r, k) => tf!("正在下载 {}，{}%", "Downloading {}, {}%", r.version, (k * 100.0) as u32),
            Update::Ready(r) if !*self.settings.auto_update.get_or_insert_with(update::auto) => tf!("新版 {} 好了", "Version {} is ready", r.version),
            Update::Ready(r) => tf!("新版 {} 好了，下次退出时会自己换上", "Version {} is ready and installs the next time you quit", r.version),
            Update::Failed(e) => e.clone(),
        };
        let (off, ready) = (self.store.update == Update::Off, matches!(self.store.update, Update::Ready(_)));
        let busy = matches!(self.store.update, Update::Checking | Update::Fetching(..));
        setting(ui, &version, (!state.is_empty()).then_some(state.as_str()), |ui| {
            let (text, name) = if off { (tr("看新版", "See releases"), tr("看新版", "See releases")) } else if ready { (tr("现在换上", "Restart now"), tr("现在换上", "Restart now")) } else { (tr("检查更新", "Check"), tr("检查更新", "Check for updates")) };
            if Pill::new(text, Kind::Grey).name(name).id(Id::new("update-now")).busy(busy).show(ui).clicked() && !busy {
                if off {
                    ui.open_url(format!("{}/releases", update::REPO));
                } else if ready {
                    self.renew(ui);
                } else {
                    self.store.check_update();
                }
            }
        });
        if !off {
            let mut on = *self.settings.auto_update.get_or_insert_with(update::auto);
            if Switch::new(tr("自动更新", "Update automatically")).description(tr("有新版就自己下好，等你退出时换上。只会装签过名的官方版本。", "Downloads new versions and installs them when you quit. Only signed official versions are installed.")).id(Id::new("auto-update")).show(ui, &mut on).changed() {
                self.settings.auto_update = Some(on);
                update::set_auto(on);
            }
        }
        setting(ui, tr("源代码", "Source code"), Some(tr("开源，AGPL-3.0 许可。改了再给别人用，也要公开源代码。", "Open source under the AGPL-3.0. If you change it and offer it to others, your source must be open too.")), |ui| {
            if Pill::new("GitHub", Kind::Grey).name(tr("在 GitHub 上看源代码", "See the source code on GitHub")).show(ui).clicked() {
                ui.open_url(update::REPO);
            }
        });
    }
}

pub(super) fn is_here(url: &str) -> bool {
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|h| host(url).starts_with(h))
}

/// 「pro」写成「Pro」
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// 测试的结果，一项一项
fn test_result(ui: &mut Ui, t: &AiTest) {
    let c = pal(ui);
    let id = ui.make_id("test-result");
    let head = match t.ms {
        Some(ms) if t.ok => tf!("{}（{:.1} 秒）", "{} ({:.1} s)", t.message, ms / 1000.0),
        _ => t.message.clone(),
    };
    ui.describe(id, Semantics::new(Role::Alert, head.as_str()));
    let ok = t.ok;
    ui.add(Node::new(id, Style::column().gap(8.0).padding((14.0, 12.0))).paint(move |p, r| p.rect(r, 13.0, c.bubble_control)), |ui| {
        label(head, theme::TEXT, 500, if ok { c.text } else { c.danger }).show(ui);
        for x in &t.checks {
            row().gap(9.0).align(Align::Start).show(ui, |ui| {
                let good = x.ok;
                ui.canvas(16.0, 20.0, Sense::NONE, move |p, r| {
                    let b = r.centered_square(15.0);
                    if good { check(p, b, 1.0, 1.8, c.success) } else { p.icon(icons::CLOSE, b.expand(-1.0), c.danger) }
                });
                column().gap(1.0).grow(1.0).min_width(0.0).show(ui, |ui| {
                    label(x.label.as_str(), 14.0, 400, c.text).show(ui);
                    if let Some(d) = &x.detail {
                        label(d.as_str(), theme::SMALL, 400, c.text_secondary).show(ui);
                    }
                });
            });
        }
    });
}
