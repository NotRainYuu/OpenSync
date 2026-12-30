//! 声音的进出：排队播放、麦克风、别的程序在播什么。设备只在通话时打开，挂断就关。
use std::collections::VecDeque;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{Error, GUID, HSTRING, Interface, PWSTR, Ref, Result, implement, w};

use super::super::lang::tr;

/// 送上去的声音
pub const MIC: u32 = 16_000;
/// 它说话的声音
pub const VOICE: u32 = 24_000;

/// 它的声音，这么多毫秒是几个采样
const fn ms(n: usize) -> usize {
    n * VOICE as usize / 1000
}
/// 开头攒这么多再播，网络抖一下也不断
const AHEAD: usize = ms(60);
/// 开始和断开时淡一下，才没有「啪」的一声
const FADE: usize = ms(4);
/// 压低、恢复用这么久
const SLIDE: f32 = ms(40) as f32;
/// 交给喇叭、还没响的最多这么多。越少，打断得越快
const DEEP: usize = ms(40);
/// 有人开口时压到两成
const LOW: f32 = 0.2;

/// 还没播的声音，和跟着它走的字幕
pub struct Queue {
    list: VecDeque<i16>,
    /// 一共排进来多少、播掉多少
    total: u64,
    done: u64,
    marks: VecDeque<(u64, (String, bool))>,
    on: bool,
    waited: usize,
    /// 0～1。快没声音的时候跟着剩下的往下走，有了再慢慢上来
    edge: f32,
    gain: f32,
    loud: f32,
    pub duck: bool,
}

impl Queue {
    pub fn new(loud: f32) -> Self {
        Queue { list: VecDeque::new(), total: 0, done: 0, marks: VecDeque::new(), on: false, waited: 0, edge: 0.0, gain: loud, loud, duck: false }
    }
    pub fn push(&mut self, pcm: impl ExactSizeIterator<Item = i16>) {
        self.total += pcm.len() as u64;
        self.list.extend(pcm);
    }
    /// 播到现在排着的这里，才显示这句字幕
    pub fn mark(&mut self, text: String, fresh: bool) {
        self.marks.push_back((self.total, (text, fresh)));
    }
    pub fn due(&mut self) -> Option<(String, bool)> {
        self.marks.pop_front_if(|m| m.0 <= self.done).map(|m| m.1)
    }
    pub fn left(&self) -> usize {
        self.list.len()
    }

    /// 填满一段。没有的地方是静音
    pub fn fill(&mut self, out: &mut [i16]) {
        out.fill(0);
        if !self.on {
            if self.list.is_empty() {
                return;
            }
            // 不够长又一直没有新的，那就是一句很短的话，照样播
            if self.list.len() < AHEAD && self.waited < AHEAD {
                self.waited += out.len();
                return;
            }
            (self.on, self.waited) = (true, 0);
        }
        let to = if self.duck { self.loud * LOW } else { self.loud };
        for o in out {
            let left = self.list.len() as f32 / FADE as f32;
            let Some(s) = self.list.pop_front() else {
                (self.on, self.edge) = (false, 0.0);
                break;
            };
            self.done += 1;
            self.edge = (self.edge + 1.0 / FADE as f32).min(left).min(1.0);
            self.gain += (to - self.gain).clamp(-1.0 / SLIDE, 1.0 / SLIDE);
            *o = (s as f32 * self.edge * self.gain) as i16;
        }
    }

    /// 马上停。留一点点用来淡出，其余都丢掉，回答丢了多少个采样
    pub fn flush(&mut self) -> usize {
        let left = self.list.len();
        self.list.truncate(if self.on { FADE } else { 0 });
        self.marks.clear();
        self.total = self.done + self.list.len() as u64;
        self.duck = false;
        left
    }
}

/// 平均有多强
fn power(pcm: &[i16]) -> f32 {
    let sum: f32 = pcm.iter().map(|s| (*s as f32 / 32768.0).powi(2)).sum();
    (sum / pcm.len().max(1) as f32).sqrt()
}
/// 换成耳朵的感觉，0～1：−50 dB 以下当作没有，−14 dB 就算很大声
fn ear(power: f32) -> f32 {
    ((20.0 * power.max(1e-6).log10() + 50.0) / 36.0).clamp(0.0, 1.0)
}
pub fn level(pcm: &[i16]) -> f32 {
    ear(power(pcm))
}

/// 给自己不会消回声的麦克风用：它说话时，麦克风里跟着响的那一点不算你说的。
/// 你说得比回声响，照样听得见
#[derive(Default)]
struct Echo {
    /// 刚才 300 毫秒里喇叭有多响
    past: VecDeque<f32>,
    /// 这一小会儿麦克风最多是喇叭的几成，和前面几小会儿的
    most: f32,
    n: u8,
    runs: VecDeque<f32>,
}
impl Echo {
    /// 这一段（20 毫秒）是不是只有回声
    fn is(&mut self, heard: f32, played: f32) -> bool {
        self.past.push_front(played);
        self.past.truncate(15);
        let out = self.past.iter().copied().fold(0.0, f32::max);
        if out < 0.002 {
            return false;
        }
        let k = heard / out;
        (self.most, self.n) = (self.most.max(k), self.n + 1);
        if self.n == 20 {
            self.runs.push_front(std::mem::take(&mut self.most));
            self.runs.truncate(8);
            self.n = 0;
        }
        // 有几小会儿你也在说，所以要最小的。刚开始不知道，先当作全是回声
        k < 2.0 * self.runs.iter().copied().reduce(f32::min).unwrap_or(1.0)
    }
}

/// 一个能播的地方：一条队，一个设备
pub struct Out {
    pub queue: Mutex<Queue>,
    /// 交给设备、还没响的
    deep: AtomicU32,
    power: AtomicU32,
}

impl Out {
    pub fn new(loud: f32) -> Self {
        Out { queue: Mutex::new(Queue::new(loud)), deep: AtomicU32::new(0), power: AtomicU32::new(0) }
    }
    pub fn push(&self, pcm: &[u8]) {
        self.queue.lock().unwrap().push(pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
    }
    /// 现场的声音，来一点播一点。两边的钟不一样快，攒多了就丢掉一段安静的
    pub fn live(&self, pcm: &[i16]) {
        let mut q = self.queue.lock().unwrap();
        if q.left() < ms(100) || q.left() < ms(250) && level(pcm) > 0.1 {
            q.push(pcm.iter().copied());
        }
    }
    /// 丢掉还没播的，回答是多少毫秒
    pub fn flush(&self) -> u64 {
        let n = self.queue.lock().unwrap().flush() + self.deep.load(Relaxed) as usize;
        (n * 1000 / VOICE as usize) as u64
    }
    fn power(&self) -> f32 {
        f32::from_bits(self.power.load(Relaxed))
    }
    pub fn level(&self) -> f32 {
        ear(self.power())
    }
    /// 换成多大声播，慢慢过去
    pub fn loud(&self, to: f32) {
        self.queue.lock().unwrap().loud = to;
    }
    /// 都播完了
    pub fn quiet(&self) -> bool {
        self.queue.lock().unwrap().left() == 0
    }
    fn fill(&self, out: &mut [i16], deep: usize) {
        self.queue.lock().unwrap().fill(out);
        self.deep.store((deep + out.len()) as u32, Relaxed);
        self.power.store(power(out).to_bits(), Relaxed);
    }

    /// 一直播到 `on` 说停。设备拔了、换了，马上接着用新的；一个都没有就按时间往下走，对话不会卡住。
    /// `beat` 每播一小段叫一次
    pub fn play(&self, place: &Place, on: impl Fn() -> bool, beat: impl Fn()) {
        let _com = Com::new();
        while on() {
            if *place == Place::Nowhere || self.render(place, &on, &beat).is_err() {
                self.pretend(&on, &beat);
            }
        }
    }

    fn render(&self, place: &Place, on: &impl Fn() -> bool, beat: &impl Fn()) -> Result<()> {
        let dev = place.find()?;
        let me = id(&dev)?;
        let s = Stream::open(&dev, VOICE, place.talk(), 400_000)?;
        unsafe {
            let r: IAudioRenderClient = s.client.GetService()?;
            let size = s.client.GetBufferSize()?.min(DEEP as u32);
            s.client.Start()?;
            let mut seen = Instant::now();
            while on() {
                s.wait(200);
                let deep = s.client.GetCurrentPadding()?;
                let n = size.saturating_sub(deep);
                if n > 0 {
                    let b = r.GetBuffer(n)?;
                    self.fill(std::slice::from_raw_parts_mut(b.cast(), n as usize), deep as usize);
                    r.ReleaseBuffer(n, 0)?;
                    beat();
                }
                // 插上耳机，默认的设备就换了
                if seen.elapsed() > Duration::from_secs(1) {
                    seen = Instant::now();
                    if place.find().and_then(|d| id(&d))? != me {
                        break;
                    }
                }
            }
        }
        self.deep.store(0, Relaxed);
        Ok(())
    }

    fn pretend(&self, on: &impl Fn() -> bool, beat: &impl Fn()) {
        let (start, mut at) = (Instant::now(), 0);
        let mut b = [0; ms(20)];
        while on() && start.elapsed() < Duration::from_secs(1) {
            self.fill(&mut b, 0);
            beat();
            at += 20;
            std::thread::sleep(Duration::from_millis(at).saturating_sub(start.elapsed()));
        }
        self.power.store(0, Relaxed);
    }
}

/// 从哪里出声
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// 和你说话：默认的喇叭或者耳机
    Talk,
    /// 旁听：也是默认的，但是不能又送回这个虚拟声卡
    Aside(String),
    /// 指定的设备
    Device(String),
    /// 不出声，测试用
    Nowhere,
}

impl Place {
    fn talk(&self) -> bool {
        *self == Place::Talk
    }
    fn find(&self) -> Result<IMMDevice> {
        match self {
            Place::Device(id) => unsafe { devices()?.GetDevice(&HSTRING::from(id)) },
            Place::Aside(not) => usual(eRender, |i, _| i != not),
            _ => usual(eRender, |_, _| true),
        }
    }
}

/// 收什么声音
pub enum Ear<'a> {
    /// 麦克风。没说是哪个就用默认的
    Mic(Option<&'a str>),
    /// 这个程序（和它带出来的）播的
    App(u32),
    /// 这个喇叭里在响的所有
    Speaker(&'a str),
    Nothing,
}

/// 收声音。每 20 毫秒叫一次 `each`，没有声音也叫，给的是零。它说不要了就停，设备出错或者换了也停
pub struct Hearing<'a> {
    rate: u32,
    part: Vec<i16>,
    /// 到什么时候为止的已经给了
    till: Instant,
    /// 旁边正在响的，麦克风自己不会消回声时用
    beside: Option<(&'a Out, Echo)>,
    /// 现在这个麦克风：编号和名字
    pub mic: (String, String),
}

impl<'a> Hearing<'a> {
    pub fn new(rate: u32) -> Self {
        Hearing { rate, part: Vec::new(), till: Instant::now(), beside: None, mic: Default::default() }
    }
    pub fn beside(rate: u32, out: &'a Out) -> Self {
        Hearing { beside: Some((out, Echo::default())), ..Self::new(rate) }
    }
    fn give(&mut self, pcm: &[i16], clean: bool, each: &mut impl FnMut(&[i16]) -> bool) -> bool {
        self.part.extend(pcm);
        let one = self.rate as usize / 50;
        let mut go = true;
        while go && self.part.len() >= one {
            let b = &mut self.part[..one];
            if let Some((out, echo)) = &mut self.beside
                && !clean
                && echo.is(power(b), out.power())
            {
                b.fill(0);
            }
            go = each(b);
            self.part.drain(..one);
        }
        go
    }
    /// 很久没给，补上零。有的设备没人出声就什么都不给，服务器那边要一直有
    fn pad(&mut self, each: &mut impl FnMut(&[i16]) -> bool) -> bool {
        let gap = self.till.elapsed();
        if gap < Duration::from_millis(80) {
            return true;
        }
        let gap = gap - Duration::from_millis(40);
        self.till += gap;
        let zeros = vec![0; (gap.as_secs_f64() * self.rate as f64) as usize];
        self.give(&zeros, true, each)
    }

    /// `Ok` 是不要了，或者默认的麦克风换了；`Err` 是设备出了问题
    pub fn run(&mut self, ear: &Ear, mut each: impl FnMut(&[i16]) -> bool) -> Result<()> {
        let mut usual = false;
        let s = match ear {
            Ear::Mic(which) => {
                let dev = which.map_or_else(mic, |id| unsafe { devices()?.GetDevice(&HSTRING::from(id)) })?;
                (self.mic, usual) = ((id(&dev)?, name(&dev)), which.is_none());
                Stream::open(&dev, self.rate, true, 1_000_000)?
            }
            Ear::App(pid) => Stream::around(*pid, self.rate)?,
            Ear::Speaker(id) => {
                let dev = unsafe { devices()?.GetDevice(&HSTRING::from(*id)) }?;
                Stream::begin(unsafe { dev.Activate(CLSCTX_ALL, None) }?, self.rate, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000)?
            }
            Ear::Nothing => {
                self.rest(Duration::from_secs(1), each);
                return Ok(());
            }
        };
        let clean = s.cancels();
        unsafe {
            let c: IAudioCaptureClient = s.client.GetService()?;
            s.client.Start()?;
            let mut seen = Instant::now();
            loop {
                s.wait(20);
                while c.GetNextPacketSize()? > 0 {
                    let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0, 0);
                    c.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                    let quiet = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let b = if quiet { vec![0; n as usize] } else { std::slice::from_raw_parts(p.cast::<i16>(), n as usize).to_vec() };
                    c.ReleaseBuffer(n)?;
                    self.till = Instant::now();
                    if !self.give(&b, clean, &mut each) {
                        return Ok(());
                    }
                }
                if !self.pad(&mut each) {
                    return Ok(());
                }
                if usual && seen.elapsed() > Duration::from_secs(1) {
                    seen = Instant::now();
                    if mic().and_then(|d| id(&d))? != self.mic.0 {
                        return Ok(());
                    }
                }
            }
        }
    }

    /// 没有设备的时候照样按时间给零
    pub fn rest(&mut self, long: Duration, mut each: impl FnMut(&[i16]) -> bool) -> bool {
        let end = Instant::now() + long;
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
            if !self.pad(&mut each) {
                return false;
            }
        }
        true
    }
}

/// 为什么没有麦克风，给用户看的
pub fn no_mic(e: &Error) -> &'static str {
    if e.code() == E_ACCESSDENIED { tr("Windows 不让它用麦克风。在系统设置的「隐私和安全性」里打开麦克风。", "Windows is blocking the microphone. Turn it on in Settings, under Privacy & security.") } else { tr("没有找到麦克风，插上一个就能接着说。", "No microphone found. Plug one in to go on talking.") }
}

/// 这条线程要用声音设备
struct Com(HANDLE);
impl Com {
    fn new() -> Com {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            // 电脑很忙的时候也先轮到声音
            Com(AvSetMmThreadCharacteristicsW(w!("Audio"), &mut 0).unwrap_or_default())
        }
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() {
                _ = AvRevertMmThreadCharacteristics(self.0);
            }
            CoUninitialize();
        }
    }
}
/// 在要收声音的线程里先叫它，返回的东西留到收完
pub fn ready() -> impl Drop {
    Com::new()
}

/// 消回声的编号，`AUDIO_EFFECT_TYPE_ACOUSTIC_ECHO_CANCELLATION`
const AEC: GUID = GUID::from_u128(0x6f64adbe_8211_11e2_8c70_2c27d7f001fa);

/// 打开着的一个设备
struct Stream {
    client: IAudioClient,
    bell: HANDLE,
}
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            _ = self.client.Stop();
            _ = CloseHandle(self.bell);
        }
    }
}

impl Stream {
    fn wait(&self, ms: u32) {
        unsafe { WaitForSingleObject(self.bell, ms) };
    }

    /// `talk` 是两个人说话用的：Windows 会消回声、压低别的声音
    fn open(dev: &IMMDevice, rate: u32, talk: bool, long: i64) -> Result<Stream> {
        unsafe {
            let c: IAudioClient2 = dev.Activate(CLSCTX_ALL, None)?;
            let what = AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: if talk { AudioCategory_Communications } else { AudioCategory_Other }, ..Default::default() };
            c.SetClientProperties(&what)?;
            let s = Self::begin(c.cast()?, rate, 0, long)?;
            if talk
                && let Ok(echo) = s.client.GetService::<IAcousticEchoCancellationControl>()
                && let Ok(to) = usual(eRender, |_, _| true).and_then(|d| id(&d))
            {
                // 要消的是现在这个喇叭里的声音
                _ = echo.SetEchoCancellationRenderEndpoint(&HSTRING::from(to));
            }
            Ok(s)
        }
    }

    fn begin(client: IAudioClient, rate: u32, more: u32, long: i64) -> Result<Stream> {
        unsafe {
            let f = WAVEFORMATEX { wFormatTag: 1, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | more;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, long, 0, &f, None)?;
            let s = Stream { client, bell: CreateEventW(None, false, false, None)? };
            s.client.SetEventHandle(s.bell)?;
            Ok(s)
        }
    }

    /// 这个麦克风的声音里，喇叭的回声已经去掉了
    fn cancels(&self) -> bool {
        unsafe {
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            if self.client.GetService::<IAudioEffectsManager>().and_then(|m| m.GetAudioEffects(&mut p, &mut n)).is_err() || p.is_null() {
                return false;
            }
            let on = std::slice::from_raw_parts(p, n as usize).iter().any(|e| e.id == AEC && e.state == AUDIO_EFFECT_STATE_ON);
            CoTaskMemFree(Some(p.cast()));
            on
        }
    }

    /// 只录这个程序（和它带出来的）在播的
    fn around(pid: u32, rate: u32) -> Result<Stream> {
        #[implement(IActivateAudioInterfaceCompletionHandler)]
        struct Ready(mpsc::Sender<()>);
        impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
            fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
                _ = self.0.send(());
                Ok(())
            }
        }
        unsafe {
            let mut ask = AUDIOCLIENT_ACTIVATION_PARAMS { ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, ..Default::default() };
            ask.Anonymous.ProcessLoopbackParams = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE };
            // 里面指着自己的变量，不能让它去释放
            let mut v = ManuallyDrop::new(windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default());
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob = BLOB { cbSize: size_of_val(&ask) as u32, pBlobData: (&raw mut ask).cast() };
            let (tx, rx) = mpsc::channel();
            let done: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
            let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*v), &done)?;
            _ = rx.recv_timeout(Duration::from_secs(5));
            let (mut code, mut got) = (Default::default(), None);
            op.GetActivateResult(&mut code, &mut got)?;
            code.ok()?;
            Self::begin(got.ok_or_else(Error::empty)?.cast()?, rate, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000)
        }
    }
}

fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn text(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast::<c_void>()));
        s
    }
}
fn id(d: &IMMDevice) -> Result<String> {
    unsafe { d.GetId() }.map(text)
}
fn name(d: &IMMDevice) -> String {
    unsafe { d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)) }.map(|v| v.to_string()).unwrap_or_default()
}
/// 插着能用的
fn active(flow: EDataFlow) -> Result<Vec<IMMDevice>> {
    unsafe {
        let all = devices()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..all.GetCount()?).map(|i| all.Item(i)).collect()
    }
}
/// 打电话默认用的那个。它不合适就找第一个合适的
fn usual(flow: EDataFlow, fit: impl Fn(&str, &str) -> bool) -> Result<IMMDevice> {
    let fits = |d: &IMMDevice| id(d).is_ok_and(|i| fit(&i, &name(d)));
    let d = unsafe { devices()?.GetDefaultAudioEndpoint(flow, eCommunications) }?;
    if fits(&d) {
        return Ok(d);
    }
    active(flow)?.into_iter().find(|d| fits(d) && !fake(&name(d))).ok_or_else(Error::empty)
}
/// 你真的麦克风。装虚拟声卡时，它有时会把自己设成默认的
fn mic() -> Result<IMMDevice> {
    usual(eCapture, |_, name| !name.to_lowercase().contains("cable"))
}
/// 不是真的喇叭、麦克风
pub fn fake(name: &str) -> bool {
    let n = name.to_lowercase();
    ["cable", "voicemeeter", "virtual", "ivcam", "droidcam"].iter().any(|k| n.contains(k))
}
/// 现在这个麦克风不行，换哪一个：真的里面排在它后面的，先要会消回声的。回答编号和名字
pub fn next_mic(now: &str) -> Option<(String, String)> {
    let all: Vec<_> = active(eCapture).ok()?.into_iter().filter(|d| !fake(&name(d))).collect();
    let ids: Vec<_> = all.iter().filter_map(|d| Some((id(d).ok()?, name(d)))).collect();
    let i = match ids.iter().position(|i| i.0 == now) {
        Some(i) => (i + 1) % ids.len(),
        None => all.iter().position(|d| Stream::open(d, MIC, true, 1_000_000).is_ok_and(|s| s.cancels())).unwrap_or(0),
    };
    ids.get(i).filter(|i| i.0 != now).cloned()
}

/// 能把声音送进别的程序里的虚拟声卡：编号和名字。`mixer` 是 VoiceMeeter 开着没有，没开的话它哪里也不通
pub fn cable(mixer: bool) -> Option<(String, String)> {
    let _com = Com::new();
    let all: Vec<_> = active(eRender).ok()?.iter().filter_map(|d| Some((id(d).ok()?, name(d)))).collect();
    let names: Vec<&str> = all.iter().map(|d| d.1.as_str()).collect();
    pick(&names, mixer).map(|i| all[i].clone())
}
fn pick(names: &[&str], mixer: bool) -> Option<usize> {
    let find = |word: &str| names.iter().position(|n| n.to_lowercase().contains(word));
    find("cable input").or_else(|| find("cable-a input")).or_else(|| find("cable-b input")).or_else(|| find("virtual audio cable")).or_else(|| mixer.then(|| find("voicemeeter input"))?)
}

/// 哪个喇叭里正在响：先找这几个程序的，再找随便谁的（不算自己）。回答编号，和是不是那几个程序的
pub fn sounding(who: &[u32]) -> Option<(String, bool)> {
    let look = || -> Result<Vec<(String, u32)>> {
        let mut out = Vec::new();
        for d in active(eRender)? {
            unsafe {
                let all = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
                for i in 0..all.GetCount()? {
                    let s = all.GetSession(i)?;
                    if s.cast::<IAudioMeterInformation>()?.GetPeakValue()? > 0.001 {
                        out.push((id(&d)?, s.cast::<IAudioSessionControl2>()?.GetProcessId().unwrap_or(0)));
                    }
                }
            }
        }
        Ok(out)
    };
    let all = look().ok()?;
    let theirs = all.iter().find(|s| who.contains(&s.1));
    theirs.map(|s| (s.0.clone(), true)).or_else(|| all.iter().find(|s| s.1 != std::process::id()).map(|s| (s.0.clone(), false)))
}
/// 默认的喇叭，编号
pub fn speaker() -> Option<String> {
    usual(eRender, |_, _| true).and_then(|d| id(&d)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize) -> impl ExactSizeIterator<Item = i16> {
        (0..n).map(|i| ((i as f32 * 0.115).sin() * 20_000.0) as i16)
    }
    /// 按 10 毫秒一段取出来
    fn drain(q: &mut Queue, parts: usize) -> Vec<i16> {
        let mut all = vec![0; ms(10) * parts];
        all.chunks_mut(ms(10)).for_each(|b| q.fill(b));
        all
    }
    /// 相邻两个采样最多差多少，差得多就是「啪」的一声
    fn jump(s: &[i16]) -> i32 {
        s.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap_or(0)
    }
    /// 上面那个音自己最多差这么多
    const SMOOTH: i32 = 2400;

    #[test]
    fn it_waits_for_a_little_and_then_plays_without_a_gap() {
        let mut q = Queue::new(1.0);
        q.push(tone(ms(30)));
        assert!(drain(&mut q, 1).iter().all(|s| *s == 0), "还不够，先等");
        q.push(tone(ms(60)).skip(ms(30)).collect::<Vec<_>>().into_iter());
        let s = drain(&mut q, 8);
        assert!(jump(&s) < SMOOTH, "{}", jump(&s));
        assert!(s[ms(5)..ms(50)].chunks(ms(2)).all(|c| c.iter().any(|x| x.abs() > 5000)), "中间不能断");
        assert_eq!(s[ms(60)..], vec![0; ms(20)]);
    }

    #[test]
    fn a_short_word_is_played_too() {
        let mut q = Queue::new(1.0);
        q.push(tone(ms(20)));
        assert!(drain(&mut q, 10).iter().any(|s| s.abs() > 5000));
        assert_eq!(q.left(), 0);
    }

    #[test]
    fn running_dry_and_going_on_never_clicks() {
        let mut q = Queue::new(1.0);
        let (mut s, mut at) = (Vec::new(), 0);
        for i in 0..12 {
            let n = ms(60 + i * 7);
            q.push(tone(at + n).skip(at).collect::<Vec<_>>().into_iter());
            at += n;
            s.extend(drain(&mut q, 4 + i * 3 % 13));
        }
        assert!(jump(&s) < SMOOTH, "{}", jump(&s));
    }

    #[test]
    fn duck_goes_down_to_a_fifth_and_back() {
        let peak = |s: &[i16]| s.iter().map(|x| x.unsigned_abs()).max().unwrap() as f32;
        let mut q = Queue::new(1.0);
        q.push(tone(ms(1000)));
        let full = peak(&drain(&mut q, 10));
        q.duck = true;
        let s = drain(&mut q, 10);
        assert!(jump(&s) < SMOOTH);
        assert!((peak(&s[ms(50)..]) / full - 0.2).abs() < 0.02, "{}", peak(&s[ms(50)..]) / full);
        q.duck = false;
        assert!((peak(&drain(&mut q, 10)[ms(50)..]) / full - 1.0).abs() < 0.02);
    }

    #[test]
    fn flush_stops_within_a_blink_and_says_what_was_left() {
        let mut q = Queue::new(1.0);
        q.push(tone(ms(500)));
        drain(&mut q, 10);
        q.mark("还没说的".into(), true);
        assert_eq!(q.flush(), ms(400));
        let s = drain(&mut q, 3);
        assert!(jump(&s) < SMOOTH, "{}", jump(&s));
        assert!(s[FADE..].iter().all(|x| *x == 0));
        assert!(q.due().is_none() && q.left() == 0);
        // 还没开始播就打断：什么也不响
        q.push(tone(ms(20)));
        assert_eq!(q.flush(), ms(20));
        assert!(drain(&mut q, 20).iter().all(|x| *x == 0));
    }

    #[test]
    fn captions_wait_for_their_turn() {
        let mut q = Queue::new(1.0);
        q.mark("你好，".into(), true);
        q.push(tone(ms(300)));
        q.mark("在的。".into(), false);
        q.push(tone(ms(300)));
        assert_eq!(q.due(), Some(("你好，".into(), true)));
        drain(&mut q, 20);
        assert_eq!(q.due(), None);
        drain(&mut q, 11);
        assert_eq!(q.due(), Some(("在的。".into(), false)));
    }

    #[test]
    fn silence_is_filled_in_by_the_clock() {
        let (mut h, mut n) = (Hearing::new(MIC), 0);
        let start = Instant::now();
        h.rest(Duration::from_millis(500), |b| {
            assert!(b.len() == 320 && b.iter().all(|s| *s == 0));
            n += 20;
            true
        });
        let real = start.elapsed().as_millis() as i64;
        // 本来就会落后一点：不到 80 毫秒不补，再加睡的 20 毫秒
        assert!((-5..130).contains(&(real - n)), "{n} 毫秒的声音，过了 {real} 毫秒");
    }

    #[test]
    fn the_cable_is_found_by_name() {
        let on = ["扬声器 (Realtek(R) Audio)", "VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)", "CABLE Input (VB-Audio Virtual Cable)"];
        assert_eq!(pick(&on, false), Some(2));
        assert_eq!(pick(&on[..2], false), None, "没开着的 VoiceMeeter 哪里也不通");
        assert_eq!(pick(&on[..2], true), Some(1));
        assert_eq!(pick(&["扬声器 (ToDesk Virtual Audio)"], true), None);
        assert!(fake("CABLE Output (VB-Audio Virtual Cable)") && fake("麦克风 (e2eSoft iVCam)") && !fake("麦克风 (Realtek(R) Audio)"));
    }

    #[test]
    fn its_own_voice_is_not_taken_for_yours() {
        let mut e = Echo::default();
        // 喇叭里一阵一阵的，麦克风里晚 120 毫秒、小一半地跟着，加一点底噪
        let out: Vec<f32> = (0..400).map(|i| 0.15 * (i as f32 * 0.3).sin().abs()).collect();
        let back = |i: usize| out.get(i.wrapping_sub(6)).map_or(0.0, |p| p * 0.5) + 0.002;
        let mut mine = 0;
        let mut yours = 0;
        for i in 0..400 {
            // 第 300～340 段你也开口了
            let talking = (300..340).contains(&i);
            let echo = e.is(back(i) + if talking { 0.2 } else { 0.0 }, out[i]);
            mine += (!echo && !talking) as u32;
            yours += (!echo && talking) as u32;
        }
        assert!(mine <= 4, "漏过去 {mine} 段");
        assert!(yours >= 36, "只听到你 {yours} 段");
        // 它没在说的时候，再小声也听得见
        (0..20).for_each(|_| _ = e.is(0.0, 0.0));
        assert!(!e.is(0.004, 0.0));
        // 戴着耳机：麦克风里没有回声，你说的都要听见
        let mut e = Echo::default();
        (0..60).for_each(|i| _ = e.is(0.0005, out[i]));
        assert!(!e.is(0.05, 0.15));
    }

    #[test]
    fn loudness_follows_the_ear() {
        assert_eq!(level(&[0; 320]), 0.0);
        let quiet = level(&tone(960).map(|s| s / 100).collect::<Vec<_>>());
        let loud = level(&tone(960).collect::<Vec<_>>());
        assert!(quiet > 0.05 && quiet < 0.4 && loud == 1.0, "{quiet} {loud}");
    }

    // ---------- 真的设备。不出声，也不留下录到的东西 ----------

    /// 只看有多大声、多久来一段，内容当场就丢
    #[test]
    #[ignore = "用真的麦克风"]
    fn the_real_microphone_comes_steadily() {
        let _com = ready();
        let (mut at, mut loud) = (Vec::new(), 0f32);
        let (start, mut on) = (Instant::now(), 0);
        let mut h = Hearing::new(MIC);
        let pick = next_mic("");
        h.run(&Ear::Mic(pick.as_ref().map(|p| p.0.as_str())), |b| {
            if b.iter().any(|s| *s != 0) && on == 0 {
                on = start.elapsed().as_millis();
            }
            at.push(Instant::now());
            loud = loud.max(level(b));
            start.elapsed() < Duration::from_secs(3)
        })
        .unwrap();
        let gaps: Vec<_> = at.windows(2).skip(20).map(|w| (w[1] - w[0]).as_millis()).collect();
        println!("{}：{} 段，第一段有声音的在 {on} 毫秒，最响 {loud:.2}，两段之间最多 {:?} 毫秒", h.mic.1, at.len(), gaps.iter().max());
        assert!((at.len() as i32 - 150).abs() < 8 && *gaps.iter().max().unwrap() <= 45);
    }

    /// 说出口到程序拿到，晚多少
    #[test]
    #[ignore = "用真的麦克风"]
    fn the_real_microphone_is_quick() {
        use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
        let _com = ready();
        let pick = next_mic("").unwrap();
        unsafe {
            let s = Stream::open(&devices().unwrap().GetDevice(&HSTRING::from(&pick.0)).unwrap(), MIC, true, 1_000_000).unwrap();
            let c: IAudioCaptureClient = s.client.GetService().unwrap();
            let (mut tick, mut late) = (0, Vec::new());
            QueryPerformanceFrequency(&mut tick).unwrap();
            s.client.Start().unwrap();
            while late.len() < 200 {
                s.wait(200);
                while c.GetNextPacketSize().unwrap() > 0 {
                    let (mut p, mut n, mut flags, mut at, mut now) = (std::ptr::null_mut(), 0, 0, 0, 0);
                    c.GetBuffer(&mut p, &mut n, &mut flags, None, Some(&mut at)).unwrap();
                    QueryPerformanceCounter(&mut now).unwrap();
                    late.push((now as f64 / tick as f64 * 1000.0) - at as f64 / 10_000.0);
                    c.ReleaseBuffer(n).unwrap();
                }
            }
            late.drain(..50);
            late.sort_by(f64::total_cmp);
            println!("{}：一段的开头到拿到，中间值 {:.1} 毫秒，最慢 {:.1} 毫秒", pick.1, late[late.len() / 2], late.last().unwrap());
            assert!(late[late.len() / 2] < 30.0);
        }
    }

    #[test]
    #[ignore = "用真的麦克风"]
    fn which_microphones_cancel_echo() {
        let _com = ready();
        println!("默认的是 {}", mic().map(|d| name(&d)).unwrap());
        for d in active(eCapture).unwrap() {
            let s = Stream::open(&d, MIC, true, 1_000_000).unwrap();
            println!("{}：消回声 {}，能指定消哪个喇叭的 {}", name(&d), s.cancels(), unsafe { s.client.GetService::<IAcousticEchoCancellationControl>() }.is_ok());
        }
        println!("会换成 {:?}", next_mic("").map(|m| m.1));
    }

    /// 播零，看走得准不准、断没断
    #[test]
    #[ignore = "用真的喇叭，播的是静音"]
    fn the_real_speaker_keeps_time() {
        let o = Out::new(1.0);
        o.push(&vec![0; ms(2000) * 2]);
        let (start, dry) = (Instant::now(), std::cell::Cell::new(None));
        o.play(&Place::Talk, || start.elapsed() < Duration::from_millis(2600), || if o.quiet() && dry.get().is_none() { dry.set(Some(start.elapsed())) });
        println!("2 秒的声音，{:?} 播完；还没响的最多 {} 毫秒", dry.get(), DEEP * 1000 / VOICE as usize);
        assert!((dry.get().unwrap().as_millis() as i64 - 2060).abs() < 250);
    }

    /// 自己播一个听不见的小声音（−60 dB 上下），录回来看中间断没断。
    /// 通话用的声音，只录一个程序是录不到的，要录整个喇叭
    #[test]
    #[ignore = "用真的喇叭，声音小到听不见"]
    fn what_a_program_plays_can_be_heard() {
        let _com = ready();
        let me = std::process::id();
        for (place, whole, hears) in [(Place::Aside(String::new()), false, true), (Place::Talk, false, false), (Place::Talk, true, true)] {
            let o = std::sync::Arc::new(Out::new(0.0032));
            let start = Instant::now();
            let on = move || start.elapsed() < Duration::from_secs(3);
            o.queue.lock().unwrap().push(tone(ms(2000)));
            let (p, to) = (o.clone(), place.clone());
            let t = std::thread::spawn(move || p.play(&to, on, || {}));
            let (mut got, at) = (Vec::new(), speaker().unwrap());
            let ear = if whole { Ear::Speaker(&at) } else { Ear::App(me) };
            Hearing::new(MIC).run(&ear, |b| {
                got.extend(b);
                on()
            }).unwrap();
            t.join().unwrap();
            // 每 10 毫秒里这个音有多大。别的程序也可能在响，所以只看这个音
            let part = |c: &[i16]| {
                let (x, y) = c.iter().enumerate().fold((0f32, 0f32), |(x, y), (i, s)| (x + *s as f32 * (i as f32 * 0.1725).cos(), y + *s as f32 * (i as f32 * 0.1725).sin()));
                x.hypot(y) * 2.0 / c.len() as f32
            };
            let loud: Vec<bool> = got.chunks_exact(160).map(|c| part(c) > 12.0).collect();
            let long = loud.iter().rposition(|x| *x).unwrap_or(0) - loud.iter().position(|x| *x).unwrap_or(0);
            println!("{place:?}，{}：听到 {} 毫秒，其中空着 {} 处", if whole { "整个喇叭" } else { "只听这个程序" }, long * 10, loud.iter().skip_while(|x| !**x).take(long).filter(|x| !**x).count());
            assert_eq!((long as i32 - 200).abs() < 12, hears);
        }
    }
}
