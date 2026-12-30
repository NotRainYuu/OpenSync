//! 语音和视频通话。约定见 shared/PROTOCOL.md 的「语音和视频通话」。
//!
//! 一次通话有几条线程：读线路、写线路、收声音、每个出声的地方一条，开了画面再加一条。
//! 挂断就都停；没在通话时什么也不开，麦克风也不碰。
pub mod bridge;
mod sight;
pub mod sound;
pub(super) mod ws;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use synex_ui::prelude::Image;

use super::client::{Client, encode};
use super::lang::tr;
use bridge::Bridge;
use crate::tf;
use sound::{Ear, Hearing, MIC, Out, Place, VOICE};

/// 断了以后这么久没接上，就当挂了
const GRACE: Duration = Duration::from_secs(10);
/// 发不出去的声音最多留两秒，再旧的说了也没用
const STALE: usize = 100;
/// 出错的那句话显示这么久
const NOTE: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mood {
    #[default]
    Listening,
    /// 听到你在说
    Hearing,
    /// 在想，或者在办事
    Thinking,
    Speaking,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Dialing,
    On,
    /// 断了，正在重新接
    Lost,
    Over,
}

/// 给它看什么。每次通话开始都是关的
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Eye {
    #[default]
    Off,
    Camera,
    Screen,
}

/// 可以单独共享的一个窗口
#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub hwnd: isize,
    pub title: String,
    pub app: String,
}
/// 开着的窗口，最前面的在前。存密码的、钱包和银行的不在里面
pub fn shares() -> Vec<Share> {
    use super::pc::{fence, wins};
    let ok = |w: &wins::Win| !wins::minimized(w.hwnd) && !fence::private(w);
    wins::list().into_iter().filter(ok).map(|w| Share { hwnd: w.hwnd, title: w.title, app: w.app }).collect()
}

/// 界面上看得到的样子
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub stage: Stage,
    pub mood: Mood,
    /// 在办什么
    pub label: String,
    /// 你刚说的、它正在说的
    pub you: String,
    pub me: String,
    /// 最后开口的是不是它
    pub mine: bool,
    /// 接通了多久从这里算起
    pub since: Option<Instant>,
    pub muted: bool,
    /// 你自己接过来说了
    pub taken: bool,
    pub eye: Eye,
    /// 只共享一个窗口时，它的标题
    pub window: String,
    /// 哪里不对，和什么时候说的。结束了就是结束的原因
    pub note: Option<(String, Instant)>,
    /// 听不到你说话的原因。听到了就空了
    pub deaf: Option<Deaf>,
    /// 什么时候结束的
    pub end: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Deaf {
    /// 没有麦克风，或者不让用
    No(&'static str),
    /// 有，但是一点声音也没有。里面是它的名字，可以换一个
    Silent(String),
}

impl Now {
    /// 告诉服务器现在给它看什么
    fn seen(&self) -> Value {
        let mut v = json!({ "t": "video", "on": self.eye.word() });
        if !self.window.is_empty() {
            v["title"] = json!(self.window);
        }
        v
    }
    /// 要告诉你的一句话：听不见你，或者服务器说的
    pub fn note(&self) -> Option<String> {
        let fresh = |n: &&(String, Instant)| self.stage == Stage::Over || n.1.elapsed() < NOTE;
        match &self.deaf {
            Some(Deaf::No(why)) => Some(why.to_string()),
            Some(Deaf::Silent(name)) => Some(tf!("「{name}」没有声音，看看是不是关着。", "“{name}” is silent. Check that it is on.")),
            None => self.note.as_ref().filter(fresh).map(|n| n.0.clone()),
        }
    }
}

/// 上次换过的麦克风，这次接着用。空的就是用默认的
static PICKED: Mutex<Option<String>> = Mutex::new(None);

/// 告诉界面的事
pub enum News {
    /// 样子变了
    Changed,
    /// 替你打的电话接过来了
    Bridge(Call),
    /// 这张卡片的电话不用管了
    Unbridge(String),
    /// 没有虚拟声卡，要带着装
    NoCable,
}
/// 放一段声音，放完才回来。试听用
pub fn listen(pcm: &[u8], on: impl Fn() -> bool) {
    let out = Out::new(1.0);
    out.push(pcm);
    let from = Instant::now();
    // 设备打不开时也不会一直等
    out.play(&Place::Talk, || on() && !(out.quiet() && out.level() < 0.001) && from.elapsed() < Duration::from_secs(20), || ());
}
pub type Tell = Arc<dyn Fn(News) + Send + Sync>;

/// 服务器发来的
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Said {
    State {
        state: Mood,
        #[serde(default)]
        label: String,
    },
    You { text: String },
    Me {
        text: String,
        #[serde(default)]
        new: bool,
    },
    Duck { on: bool },
    Flush,
    Error { message: String },
    End {
        #[serde(default)]
        reason: String,
    },
}

/// 等着发出去的。声音和画面的第一个字节是种类
enum Mail {
    Text(Value),
    Sound(Vec<u8>),
    Picture(Vec<u8>),
}
#[derive(Default)]
struct Outbox {
    line: Option<Arc<ws::Sender>>,
    list: VecDeque<Mail>,
}

/// 界面拿着的这一头。丢掉就是挂断
pub struct Call(Arc<Line>);
impl std::ops::Deref for Call {
    type Target = Arc<Line>;
    fn deref(&self) -> &Arc<Line> {
        &self.0
    }
}
impl Drop for Call {
    fn drop(&mut self) {
        self.0.stop();
    }
}

pub struct Line {
    /// 替你打电话时才有
    pub bridge: Option<Bridge>,
    /// 真的用麦克风和喇叭。测试里不用
    real: bool,
    off: AtomicBool,
    now: Mutex<Now>,
    outs: Vec<(Out, Place)>,
    mail: Mutex<Outbox>,
    bell: Condvar,
    /// 麦克风的声音有多大
    level: AtomicU32,
    /// 接上过几次、画面换过几次、麦克风换过几次。旧的线程看到变了就停
    joins: AtomicU32,
    looks: AtomicU32,
    /// 只共享哪个窗口，0 是整个屏幕
    aim: AtomicIsize,
    mics: AtomicU32,
    /// 自己的摄像头拍到的，小图
    face: Mutex<Option<Image>>,
    tell: Tell,
}

impl Call {
    /// 开始和它说话
    pub fn talk(client: Client, real: bool, tell: Tell) -> Call {
        Self::start(client, None, real, tell)
    }

    fn start(client: Client, bridge: Option<Bridge>, real: bool, tell: Tell) -> Call {
        let call = Self::make(Now::default(), bridge, real, tell);
        let go = |f: Box<dyn FnOnce(&Line) + Send>| {
            let l = call.0.clone();
            std::thread::spawn(move || f(&l));
        };
        go(Box::new(Line::write));
        go(Box::new(Line::hear));
        for i in 0..call.outs.len() {
            go(Box::new(move |l| l.outs[i].0.play(&l.outs[i].1, || l.on(), || if i == 0 { l.captions() })));
        }
        go(Box::new(|l| l.read(client)));
        call
    }

    /// 只有样子，不连服务器，截图用
    pub fn still(now: Now, bridge: Option<Bridge>) -> Call {
        let c = Self::make(now, bridge, false, Arc::new(|_| {}));
        c.level.store(0.6f32.to_bits(), Relaxed);
        c
    }

    fn make(now: Now, bridge: Option<Bridge>, real: bool, tell: Tell) -> Call {
        let outs = match &bridge {
            // 送进虚拟声卡，自己也小声听着
            Some(b) => vec![(1.0, Place::Device(b.cable.clone())), (bridge::ASIDE, Place::Aside(b.cable.clone()))],
            None => vec![(1.0, Place::Talk)],
        };
        Call(Arc::new(Line {
            bridge,
            real,
            off: AtomicBool::new(false),
            now: Mutex::new(now),
            outs: outs.into_iter().map(|(loud, p)| (Out::new(loud), if real { p } else { Place::Nowhere })).collect(),
            mail: Mutex::default(),
            bell: Condvar::new(),
            level: AtomicU32::new(0),
            joins: AtomicU32::new(0),
            looks: AtomicU32::new(0),
            aim: AtomicIsize::new(0),
            mics: AtomicU32::new(0),
            face: Mutex::default(),
            tell,
        }))
    }
}

impl Line {
    // ---------- 界面用的 ----------

    pub fn now(&self) -> Now {
        self.now.lock().unwrap().clone()
    }
    /// 现在在响的声音有多大：它说话时是它的，不然是你的
    pub fn level(&self) -> f32 {
        self.outs[0].0.level().max(f32::from_bits(self.level.load(Relaxed)))
    }
    /// 自己的样子，拿走一次就没了
    pub fn face(&self) -> Option<Image> {
        self.face.lock().unwrap().take()
    }
    pub fn mute(&self, on: bool) {
        self.set(|n| n.muted = on);
    }
    /// 换一个麦克风试试
    pub fn next_mic(&self) {
        self.mics.fetch_add(1, Relaxed);
    }
    /// 替你打电话时，你自己接过来说，或者交还给它
    pub fn take(self: &Arc<Self>, on: bool) {
        if std::mem::replace(&mut self.now.lock().unwrap().taken, on) == on {
            return;
        }
        self.say(json!({ "t": "take", "on": on }));
        self.outs.iter().for_each(|o| _ = o.0.flush());
        if on {
            let l = self.clone();
            std::thread::spawn(move || l.speak_up());
        }
        (self.tell)(News::Changed);
    }
    /// 换成给它看什么
    pub fn look(self: &Arc<Self>, eye: Eye) {
        self.show(eye, None);
    }
    /// 只给它看这一个窗口
    pub fn share(self: &Arc<Self>, w: &Share) {
        self.show(Eye::Screen, Some(w));
    }
    fn show(self: &Arc<Self>, eye: Eye, w: Option<&Share>) {
        let title = w.map_or(String::new(), |w| w.title.clone());
        {
            let mut n = self.now.lock().unwrap();
            if n.eye == eye && w.is_none() && n.window.is_empty() {
                return;
            }
            (n.eye, n.window) = (eye, title);
        }
        self.aim.store(w.map_or(0, |w| w.hwnd), Relaxed);
        let n = self.looks.fetch_add(1, Relaxed) + 1;
        self.face.lock().unwrap().take();
        self.say(self.now().seen());
        if eye != Eye::Off && self.real {
            let l = self.clone();
            std::thread::spawn(move || sight::run(&l, eye, n));
        }
        (self.tell)(News::Changed);
    }
    /// 打的字，和说的一样
    pub fn text(&self, text: &str) {
        self.say(json!({ "t": "text", "text": text }));
    }
    /// 挂断。马上返回，后面的线程自己收拾
    pub fn stop(&self) {
        if !self.off.swap(true, Relaxed) {
            self.say(json!({ "t": "bye" }));
        }
    }

    // ---------- 几条线程 ----------

    fn on(&self) -> bool {
        !self.off.load(Relaxed)
    }
    fn set(&self, f: impl FnOnce(&mut Now)) {
        let mut n = self.now.lock().unwrap();
        let was = n.clone();
        f(&mut n);
        let same = *n == was;
        drop(n);
        if !same {
            (self.tell)(News::Changed);
        }
    }
    fn note(&self, text: impl Into<String>) {
        let text = text.into();
        self.set(|n| n.note = Some((text, Instant::now())));
    }

    fn post(&self, m: Mail) {
        let mut b = self.mail.lock().unwrap();
        match m {
            Mail::Text(_) => {}
            // 还没接上，声音和画面留着也没用
            _ if b.line.is_none() => return,
            Mail::Sound(_) => {
                let old = |m: &Mail| matches!(m, Mail::Sound(_));
                if b.list.len() >= STALE && b.list.iter().filter(|m| old(m)).count() >= STALE {
                    let i = b.list.iter().position(old).unwrap();
                    b.list.remove(i);
                }
            }
            Mail::Picture(_) => b.list.retain(|m| !matches!(m, Mail::Picture(_))),
        }
        b.list.push_back(m);
        self.bell.notify_all();
    }
    fn say(&self, v: Value) {
        self.post(Mail::Text(v));
    }

    /// 写线路：有就发，一条接一条。别的线程不会被慢的网络卡住
    fn write(&self) {
        loop {
            let (line, m) = {
                let mut b = self.mail.lock().unwrap();
                loop {
                    if let Some(l) = b.line.clone()
                        && let Some(m) = b.list.pop_front()
                    {
                        break (l, m);
                    }
                    if !self.on() {
                        // 该说的都说了就断开，读的那条线程跟着醒
                        return b.line.take().iter().for_each(|l| l.close());
                    }
                    b = self.bell.wait(b).unwrap();
                }
            };
            // 写不出去就是断了，读的那条线程会知道
            let sent = match &m {
                Mail::Text(v) => line.text(v),
                Mail::Sound(b) | Mail::Picture(b) => line.binary(b),
            };
            // 你打的字不能就这么没了，放回去，接上以后再说
            if sent.is_err() && matches!(m, Mail::Text(_)) {
                let mut b = self.mail.lock().unwrap();
                b.line.take_if(|l| Arc::ptr_eq(l, &line));
                b.list.push_front(m);
                line.cut();
            }
        }
    }

    /// 连服务器、读线路，断了接着连
    fn read(&self, client: Client) {
        let path = match &self.bridge {
            Some(b) => format!("/v1/voice?kind=call&item={}", encode(&b.item)),
            None => "/v1/voice?kind=talk".into(),
        };
        let mut lost: Option<Instant> = None;
        let why = loop {
            match ws::connect(&client, &path) {
                Ok((line, mut read)) => {
                    if !self.join(line) {
                        break String::new();
                    }
                    let end = self.listen(&mut read);
                    self.mail.lock().unwrap().line = None;
                    // 它说结束了，就不再接
                    if let Some(reason) = end {
                        break reason;
                    }
                    lost = Some(Instant::now());
                    // 断的时候没播完的不要了，接上以后从新的说起
                    self.outs.iter().for_each(|o| _ = o.0.flush());
                }
                // 一开始就没接上；或者服务器在，但是不肯接
                Err(e) if lost.is_none() || e.code != "offline" => break e.message,
                Err(_) => {}
            }
            if !self.on() {
                break String::new();
            }
            if lost.is_some_and(|t| t.elapsed() > GRACE) {
                break tr("线路断了，没能重新接上。", "The line dropped and could not be connected again.").into();
            }
            self.set(|n| (n.stage, n.label) = (Stage::Lost, String::new()));
            std::thread::sleep(Duration::from_millis(400));
        };
        // 让它把最后一句说完
        let start = Instant::now();
        while self.on() && !self.outs[0].0.quiet() && start.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        self.off.store(true, Relaxed);
        // 拿着锁叫，写的那条线程才不会刚看完就睡过去
        let b = self.mail.lock().unwrap();
        self.bell.notify_all();
        drop(b);
        self.set(|n| {
            (n.stage, n.end, n.eye, n.deaf) = (Stage::Over, Some(Instant::now()), Eye::Off, None);
            n.note = Some((why, Instant::now())).filter(|n| !n.0.is_empty());
        });
    }

    /// 接上了。已经挂断的话回答 `false`
    fn join(&self, line: Arc<ws::Sender>) -> bool {
        let n = self.now();
        let mut b = self.mail.lock().unwrap();
        if !self.on() {
            line.close();
            return false;
        }
        // 断掉的时候换过的，接上以后先说清楚。还排着的就不用再说一遍
        b.list.retain(|m| matches!(m, Mail::Text(v) if v["t"] != "video" && v["t"] != "take"));
        if n.eye != Eye::Off {
            b.list.push_front(Mail::Text(n.seen()));
        }
        if n.taken {
            b.list.push_front(Mail::Text(json!({ "t": "take", "on": true })));
        }
        b.line = Some(line);
        self.bell.notify_all();
        drop(b);
        self.joins.fetch_add(1, Relaxed);
        self.set(|n| {
            n.stage = Stage::On;
            n.since.get_or_insert_with(Instant::now);
        });
        true
    }

    /// 读到断开为止。服务器说结束了，就回答原因
    fn listen(&self, read: &mut ws::Receiver) -> Option<String> {
        loop {
            let m = match read.next() {
                Err(_) => return None,
                Ok(ws::Got::Binary(b)) => {
                    // 你自己在说的时候，它的声音不放出去
                    if b.first() == Some(&0) && !self.now.lock().unwrap().taken {
                        self.outs.iter().for_each(|o| o.0.push(&b[1..]));
                    }
                    continue;
                }
                Ok(ws::Got::Text(t)) => serde_json::from_str(&t),
            };
            match m {
                // 新的服务器可能会说这里听不懂的话
                Err(_) => {}
                Ok(Said::State { state, label }) => self.set(|n| (n.mood, n.label) = (state, label)),
                Ok(Said::You { text }) => self.set(|n| (n.you, n.mine) = (text, false)),
                Ok(Said::Me { text, new }) => self.outs[0].0.queue.lock().unwrap().mark(text, new),
                Ok(Said::Duck { on }) => self.outs.iter().for_each(|o| o.0.queue.lock().unwrap().duck = on),
                Ok(Said::Flush) => {
                    let left: Vec<u64> = self.outs.iter().map(|o| o.0.flush()).collect();
                    self.say(json!({ "t": "left", "ms": left[0] }));
                }
                Ok(Said::Error { message }) => self.note(message),
                Ok(Said::End { reason }) => return Some(reason),
            }
        }
    }

    /// 播到哪里，字幕就到哪里
    fn captions(&self) {
        let mut q = self.outs[0].0.queue.lock().unwrap();
        let due: Vec<_> = std::iter::from_fn(|| q.due()).collect();
        drop(q);
        if !due.is_empty() {
            self.set(|n| {
                for (text, fresh) in due {
                    if fresh {
                        n.me.clear();
                    }
                    n.me += &text;
                }
                n.mine = true;
            });
        }
    }

    /// 收声音，一直发，静音时发的是零
    fn hear(&self) {
        let _com = sound::ready();
        if let Some(b) = self.bridge.as_ref().filter(|_| self.real) {
            return b.hear(self);
        }
        let mut h = Hearing::beside(MIC, &self.outs[0].0);
        // 真的麦克风多少有一点底噪。这么久全是零，就看看是不是该换
        let first = Duration::from_secs(2);
        let mut limit = first;
        while self.on() {
            let (pick, n) = (PICKED.lock().unwrap().clone(), self.mics.load(Relaxed));
            let ear = if self.real { Ear::Mic(pick.as_deref()) } else { Ear::Nothing };
            let (start, mut heard, mut silent) = (Instant::now(), !self.real, false);
            let r = h.run(&ear, |b| {
                if !heard && b.iter().any(|s| *s != 0) {
                    heard = true;
                    self.set(|n| n.deaf = None);
                }
                silent = !heard && start.elapsed() > limit;
                self.heard(b) && !silent && self.mics.load(Relaxed) == n
            });
            let asked = self.mics.load(Relaxed) != n;
            if let Err(e) = r {
                *PICKED.lock().unwrap() = None;
                self.set(|n| n.deaf = Some(Deaf::No(sound::no_mic(&e))));
                h.rest(Duration::from_millis(500), |b| self.heard(b));
            } else if asked || silent && sound::fake(&h.mic.1) {
                limit = first;
                // 没接上的虚拟麦克风，自己换成真的，说一声
                if let Some((id, name)) = sound::next_mic(&h.mic.0) {
                    *PICKED.lock().unwrap() = Some(id);
                    self.set(|n| n.deaf = None);
                    self.note(tf!("换成了「{name}」。", "Switched to “{name}”."));
                }
            } else if silent && limit == first {
                // 会去噪音的麦克风，没人说话时也可能全是零，再等等
                limit *= 5;
            } else if silent {
                limit = Duration::MAX;
                // 也许是你自己关的，所以不自己换
                self.set(|n| n.deaf = Some(Deaf::Silent(h.mic.1.clone())));
            }
        }
    }
    /// 发出去一段。还在通话就回答 `true`
    fn heard(&self, pcm: &[i16]) -> bool {
        let muted = self.now.lock().unwrap().muted;
        self.level.store(if muted { 0.0 } else { sound::level(pcm) }.to_bits(), Relaxed);
        let mut b = vec![0; 1 + pcm.len() * 2];
        if !muted {
            b[1..].chunks_exact_mut(2).zip(pcm).for_each(|(b, s)| b.copy_from_slice(&s.to_le_bytes()));
        }
        self.post(Mail::Sound(b));
        self.on()
    }

    /// 「我来说」：把你真的麦克风接进虚拟声卡
    fn speak_up(&self) {
        let _com = sound::ready();
        let mut h = Hearing::new(VOICE);
        let go = || self.on() && self.now.lock().unwrap().taken;
        while go() {
            let pick = PICKED.lock().unwrap().clone();
            let r = h.run(&if self.real { Ear::Mic(pick.as_deref()) } else { Ear::Nothing }, |b| {
                self.outs[0].0.live(b);
                go()
            });
            if let Err(e) = r {
                self.note(sound::no_mic(&e));
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

impl Eye {
    fn word(self) -> &'static str {
        match self {
            Eye::Off => "off",
            Eye::Camera => "camera",
            Eye::Screen => "screen",
        }
    }
}
