//! 画面：摄像头、鼠标所在的那个屏幕，或者你挑的一个窗口。只有你在这次通话里打开了才有，每秒最多一张，没变就不发。
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use synex_ui::prelude::Image;
use windows::Win32::Foundation::{E_ACCESSDENIED, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::core::{Error, Interface, Result};

use super::super::lang::tr;
use super::super::pc::screen::{Shot, capture, jpeg};
use super::super::pc::{fence, wins};
use super::{Eye, Line, Mail, Mood, News};

/// 长边最多这么多
const LONG: i32 = 1024;
/// 屏幕上的字要认得清，大一点。再大 AI 那边也会缩小
const SHARP: i32 = 1720;
/// 你没在说话的时候，隔这么久才换一张
const CALM: Duration = Duration::from_secs(3);
/// 自己看的小图：宽多少，多久换一张
const FACE: usize = 240;
const BEAT: Duration = Duration::from_millis(80);

/// 一直看到换成别的或者挂断。`turn` 是第几次换的画面
pub fn run(line: &Line, eye: Eye, turn: u32) {
    unsafe {
        // 几个屏幕缩放不一样也按真的像素拍
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let on = || line.on() && line.looks.load(Relaxed) == turn;
    let r = if eye == Eye::Camera { camera(line, on) } else { screen(line, on) };
    if let Err(e) = r
        && on()
    {
        line.note(match eye {
            Eye::Camera if e.code() == E_ACCESSDENIED => tr("Windows 不让它用摄像头。在系统设置的「隐私和安全性」里打开摄像头。", "Windows is blocking the camera. Turn it on in Settings, under Privacy & security."),
            Eye::Camera => tr("摄像头打不开，可能没插上，或者别的程序正在用。", "The camera did not open. It may be unplugged, or another app is using it."),
            _ => tr("屏幕拍不到，先不共享了。", "The screen could not be captured, so sharing stopped."),
        });
        shut(line);
    }
    unsafe { CoUninitialize() };
}
fn shut(line: &Line) {
    line.set(|n| (n.eye, n.window) = (Eye::Off, String::new()));
    line.say(serde_json::json!({ "t": "video", "on": "off" }));
}

/// 要发的那一张。重新接上以后不管变没变都再发一次
struct Sent {
    at: Instant,
    joins: u32,
}
impl Sent {
    fn new() -> Self {
        Sent { at: Instant::now() - Duration::from_secs(1), joins: 0 }
    }
    fn due(&self) -> bool {
        self.at.elapsed() >= Duration::from_secs(1)
    }
    fn send(&mut self, line: &Line, s: &Shot, changed: bool, long: i32) -> Result<()> {
        self.at = Instant::now();
        let joins = line.joins.load(Relaxed);
        if changed || joins != self.joins {
            let (b, ..) = jpeg(s, if s.w >= s.h { long } else { long * s.w / s.h })?;
            self.joins = joins;
            line.post(Mail::Picture([&[1], &b[..]].concat()));
        }
        Ok(())
    }
}

// ---------- 屏幕 ----------

fn screen(line: &Line, on: impl Fn() -> bool) -> Result<()> {
    let (mut sent, mut last, mut told) = (Sent::new(), Vec::new(), false);
    let (aim, mut speaking) = (line.aim.load(Relaxed), false);
    while on() {
        std::thread::sleep(Duration::from_millis(50));
        // 刚开口就换一张新的，说着的时候每秒一张，平时慢一点
        let now = line.now().mood == Mood::Hearing;
        let began = now && !std::mem::replace(&mut speaking, now);
        speaking = now;
        if !(began || sent.due() && (now || last.is_empty() || sent.at.elapsed() >= CALM)) {
            continue;
        }
        let (s, hid) = if aim == 0 {
            desk()?
        } else {
            match window(aim) {
                Seen::Gone => {
                    line.note(tr("你共享的那个窗口关了，不给它看了。", "The window you shared was closed, so sharing stopped."));
                    shut(line);
                    return Ok(());
                }
                Seen::Away => {
                    sent.at = Instant::now();
                    continue;
                }
                Seen::Here(s, hid) => (s, hid),
            }
        };
        if hid && !std::mem::replace(&mut told, true) {
            line.note(tr("密码、钱包和网上银行的窗口涂黑了，它看不到。", "Password, wallet and banking windows are blacked out. It cannot see them."));
        }
        sent.send(line, &s, s.px != last, SHARP)?;
        last = s.px;
    }
    Ok(())
}

enum Seen {
    Here(Shot, bool),
    /// 收在任务栏里，或者这一下没拍到：还用上一张
    Away,
    Gone,
}
/// 你挑的那个窗口。被别的窗口挡着也拍得到，别的窗口不会进来
fn window(h: isize) -> Seen {
    let Some(w) = wins::info(wins::handle(h)) else { return Seen::Gone };
    // 浏览器换到了密码页，标题会变，所以每次都问
    if fence::private(&w) {
        return Seen::Here(Shot { at: RECT::default(), w: 64, h: 36, px: [0, 0, 0, 255].repeat(64 * 36) }, true);
    }
    let Ok(mut s) = capture(&w) else { return Seen::Away };
    let mut at = POINT::default();
    if unsafe { GetCursorPos(&mut at) }.is_ok() && wins::owns(&w, at) {
        let k = (s.w.max(s.h) as f32 / SHARP as f32).max(1.0);
        let (x, y) = (at.x - s.at.left, at.y - s.at.top);
        ring(&mut s, x as f32, y as f32, k);
    }
    Seen::Here(s, false)
}

/// 在鼠标的地方画一个红圈，它才知道「这个」是哪个
fn ring(s: &mut Shot, x: f32, y: f32, k: f32) {
    let (r, thick) = (24.0 * k, 3.5 * k);
    let far = (r + thick) as i32 + 1;
    for py in (y as i32 - far).max(0)..(y as i32 + far).min(s.h) {
        for px in (x as i32 - far).max(0)..(x as i32 + far).min(s.w) {
            let d = (px as f32 - x).hypot(py as f32 - y);
            if (d - r).abs() < thick * 0.5 {
                s.px[((py * s.w + px) * 4) as usize..][..3].copy_from_slice(&[40, 40, 255]);
            }
        }
    }
}

/// 存密码的这些窗口涂黑。`stack` 从下到上：盖在它上面的窗口照常看得到。涂了就回答 `true`
fn hide(s: &mut Shot, stack: &[(RECT, bool, bool)], left: i32, top: i32, k: f32) -> bool {
    if !stack.iter().any(|x| x.1) {
        return false;
    }
    let mut dark = vec![false; (s.w * s.h) as usize];
    for (r, private, solid) in stack {
        if !private && !solid {
            continue;
        }
        // 要涂的往外多一点，不要涂的往里少一点
        let grow = if *private { 2.0 } else { -2.0 };
        let x = |v: i32, g: f32| (((v - left) as f32 * k + g) as i32).clamp(0, s.w);
        let y = |v: i32, g: f32| (((v - top) as f32 * k + g) as i32).clamp(0, s.h);
        let (x0, x1) = (x(r.left, -grow), x(r.right, grow));
        for row in y(r.top, -grow)..y(r.bottom, grow) {
            if x0 < x1 {
                dark[(row * s.w + x0) as usize..(row * s.w + x1) as usize].fill(*private);
            }
        }
    }
    let mut hid = false;
    for (p, _) in s.px.chunks_exact_mut(4).zip(&dark).filter(|x| *x.1) {
        p[..3].fill(0);
        hid = true;
    }
    hid
}

/// 拍鼠标所在的屏幕，一边拍一边缩小
fn desk() -> Result<(Shot, bool)> {
    unsafe {
        let mut at = POINT::default();
        GetCursorPos(&mut at)?;
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut m).ok()?;
        let r = m.rcMonitor;
        let (fw, fh) = (r.right - r.left, r.bottom - r.top);
        let k = (SHARP as f32 / fw.max(fh) as f32).min(1.0);
        // 先记下窗口都在哪里，拍完再问一次：中间挪动过的两处都涂
        let mut stack = wins::stack();
        let (w, h) = ((fw as f32 * k) as i32, (fh as f32 * k) as i32);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let from = GetDC(None);
        let dc = CreateCompatibleDC(Some(from));
        // 中间不能提前走，用完的都要还给系统
        let taken = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bmp| {
            let old = SelectObject(dc, bmp.into());
            SetStretchBltMode(dc, HALFTONE);
            let ok = StretchBlt(dc, 0, 0, w, h, Some(from), r.left, r.top, fw, fh, SRCCOPY).ok();
            _ = GdiFlush();
            let px = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
            SelectObject(dc, old);
            _ = DeleteObject(bmp.into());
            ok.map(|_| px)
        });
        _ = DeleteDC(dc);
        ReleaseDC(None, from);
        let mut s = Shot { at: RECT::default(), w, h, px: taken? };
        ring(&mut s, (at.x - r.left) as f32 * k, (at.y - r.top) as f32 * k, 1.0);
        let mut hid = hide(&mut s, &stack, r.left, r.top, k);
        stack = wins::stack();
        hid |= hide(&mut s, &stack, r.left, r.top, k);
        Ok((s, hid))
    }
}

// ---------- 摄像头 ----------

/// 打开着的摄像头。丢掉就关，灯跟着灭
struct Camera {
    source: Option<IMFMediaSource>,
    read: IMFSourceReader,
    w: usize,
    h: usize,
}
impl Drop for Camera {
    fn drop(&mut self) {
        if let Some(s) = &self.source {
            _ = unsafe { s.Shutdown() };
        }
    }
}

fn camera(line: &Line, on: impl Fn() -> bool) -> Result<()> {
    struct Mf;
    impl Drop for Mf {
        fn drop(&mut self) {
            _ = unsafe { MFShutdown() };
        }
    }
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }?;
    let _mf = Mf;
    let cam = Camera::open()?;
    let (mut sent, mut last) = (Sent::new(), Vec::new());
    let mut face = Instant::now() - BEAT;
    while on() {
        // 等到下一张才回来，所以这里不用再等
        let Some(px) = cam.next()? else { continue };
        if face.elapsed() >= BEAT {
            face = Instant::now();
            *line.face.lock().unwrap() = mirror(&px, cam.w, cam.h);
            (line.tell)(News::Changed);
        }
        if sent.due() {
            let g = grid(&px, cam.w, cam.h);
            let changed = moved(&last, &g);
            sent.send(line, &Shot { at: RECT::default(), w: cam.w as i32, h: cam.h as i32, px }, changed, LONG)?;
            if changed {
                last = g;
            }
        }
    }
    Ok(())
}

impl Camera {
    fn open() -> Result<Camera> {
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or_else(Error::empty)?;
            a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
            let (mut list, mut n) = (std::ptr::null_mut(), 0);
            MFEnumDeviceSources(&a, &mut list, &mut n)?;
            let all: Vec<IMFActivate> = (0..n as usize).filter_map(|i| list.add(i).read()).collect();
            CoTaskMemFree(Some(list.cast_const().cast()));
            let source: IMFMediaSource = all.first().ok_or_else(Error::empty)?.ActivateObject()?;
            let made = Self::reader(|a| MFCreateSourceReaderFromMediaSource(&source, a)).and_then(|r| Self::from(r));
            match made {
                Ok(mut c) => {
                    c.source = Some(source);
                    Ok(c)
                }
                Err(e) => {
                    _ = source.Shutdown();
                    Err(e)
                }
            }
        }
    }

    fn reader(make: impl FnOnce(&IMFAttributes) -> Result<IMFSourceReader>) -> Result<IMFSourceReader> {
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or_else(Error::empty)?;
            // 摄像头给的多半是压过的，要它解开、换成普通的颜色
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            make(&a)
        }
    }

    fn from(read: IMFSourceReader) -> Result<Camera> {
        const V: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        unsafe {
            // 挑一种够清楚又最省事的：宽最接近 1024 的，再要每秒张数最少但不卡的
            let size = |t: &IMFMediaType| t.GetUINT64(&MF_MT_FRAME_SIZE).map_or((0, 0), |s| ((s >> 32) as usize, s as u32 as usize));
            let rate = |t: &IMFMediaType| t.GetUINT64(&MF_MT_FRAME_RATE).map_or(0, |r| (r >> 32) as u32 / (r as u32).max(1));
            let all = (0..).map_while(|i| read.GetNativeMediaType(V, i).ok());
            let best = all.filter(|t| size(t).0 > 0).min_by_key(|t| (size(t).0.abs_diff(LONG as usize), rate(t) < 14, rate(t))).ok_or_else(Error::empty)?;
            _ = read.SetCurrentMediaType(V, None, &best);
            let (w, h) = size(&best);
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
            read.SetCurrentMediaType(V, None, &t)?;
            Ok(Camera { source: None, read, w, h })
        }
    }

    /// 下一张，BGRA，从上到下。有时先来一张空的
    fn next(&self) -> Result<Option<Vec<u8>>> {
        unsafe {
            let (mut flags, mut s) = (0, None);
            self.read.ReadSample(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0, None, Some(&mut flags), None, Some(&mut s))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                return Err(Error::empty());
            }
            let Some(s) = s else { return Ok(None) };
            let b = s.ConvertToContiguousBuffer()?;
            let row = self.w * 4;
            let mut px = vec![0; row * self.h];
            let copy = |from: *const u8, pitch: isize, px: &mut [u8]| px.chunks_exact_mut(row).enumerate().for_each(|(y, o)| std::ptr::copy_nonoverlapping(from.offset(y as isize * pitch), o.as_mut_ptr(), row));
            if let Ok(flat) = b.cast::<IMF2DBuffer>() {
                let (mut p, mut pitch) = (std::ptr::null_mut(), 0);
                flat.Lock2D(&mut p, &mut pitch)?;
                copy(p, pitch as isize, &mut px);
                flat.Unlock2D()?;
            } else {
                // 一行有多少字节；负的就是从下往上放的
                let t = self.read.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)?;
                let pitch = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(row as isize, |p| p as i32 as isize);
                let (mut p, mut n) = (std::ptr::null_mut(), 0);
                b.Lock(&mut p, None, Some(&mut n))?;
                if n as usize >= pitch.unsigned_abs() * self.h {
                    copy(if pitch < 0 { p.offset(-pitch * (self.h as isize - 1)) } else { p }, pitch, &mut px);
                }
                b.Unlock()?;
            }
            Ok(Some(px))
        }
    }
}

/// 自己看的小图，左右反过来，像照镜子
fn mirror(px: &[u8], w: usize, h: usize) -> Option<Image> {
    let k = (w / FACE).max(1);
    let (sw, sh) = (w / k, h / k);
    let mut out = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        for x in (0..sw).rev() {
            // 几个点取平均，才没有锯齿
            let sum = (0..k * k).fold([0usize; 3], |s, i| {
                let p = &px[((y * k + i / k) * w + x * k + i % k) * 4..];
                [s[0] + p[2] as usize, s[1] + p[1] as usize, s[2] + p[0] as usize]
            });
            out.extend(sum.map(|c| (c / (k * k)) as u8));
            out.push(255);
        }
    }
    Image::from_rgba(sw as u32, sh as u32, out)
}

/// 16×9 格，每格平均有多亮
fn grid(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let cell = |gx: usize, gy: usize| {
        let (cw, ch) = (w / 16, h / 9);
        let sum: usize = (0..ch).step_by(4).flat_map(|y| (0..cw).step_by(4).map(move |x| ((gy * ch + y) * w + gx * cw + x) * 4)).map(|i| px[i + 1] as usize).sum();
        (sum / (ch.div_ceil(4) * cw.div_ceil(4))) as u8
    };
    (0..9).flat_map(|y| (0..16).map(move |x| (x, y))).map(|(x, y)| cell(x, y)).collect()
}
/// 摄像头一直有噪点，亮度差得多才算变了
fn moved(a: &[u8], b: &[u8]) -> bool {
    a.len() != b.len() || a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| { let c = f(x, y); [c[2], c[1], c[0], 255] }).collect()
    }

    #[test]
    fn noise_is_not_a_change_but_a_hand_is() {
        let a = grid(&flat(640, 360, |x, _| [100 + (x % 3) as u8; 3]), 640, 360);
        let b = grid(&flat(640, 360, |x, y| [100 + ((x + y) % 4) as u8; 3]), 640, 360);
        let c = grid(&flat(640, 360, |x, y| if x < 60 && y < 60 { [200; 3] } else { [100; 3] }), 640, 360);
        assert!(moved(&[], &a) && !moved(&a, &b) && moved(&a, &c));
    }

    #[test]
    fn password_windows_are_black_but_not_what_covers_them() {
        let mut s = Shot { at: RECT::default(), w: 100, h: 50, px: vec![200; 100 * 50 * 4] };
        let r = |l, t, r, b| RECT { left: l, top: t, right: r, bottom: b };
        // 屏幕从 1000 开始，缩小一半。下面是密码管理器，上面盖着记事本，最上面浮着一层透明的
        let stack = [(r(1000, 0, 1200, 100), false, true), (r(1020, 20, 1120, 80), true, true), (r(1080, 20, 1200, 80), false, true), (r(1000, 0, 1200, 100), false, false)];
        assert!(hide(&mut s, &stack, 1000, 0, 0.5));
        let at = |x: usize, y: usize| s.px[(y * 100 + x) * 4];
        assert_eq!([at(3, 25), at(12, 25), at(35, 25), at(60, 25), at(12, 3)], [200, 0, 0, 200, 200]);
        assert!(!hide(&mut s, &stack[..1], 1000, 0, 0.5));
    }

    #[test]
    fn the_mouse_is_circled() {
        let mut s = Shot { at: RECT::default(), w: 200, h: 200, px: vec![0; 200 * 200 * 4] };
        ring(&mut s, 100.0, 100.0, 1.0);
        ring(&mut s, 199.0, 0.0, 1.0);
        let at = |x: usize, y: usize| s.px[(y * 200 + x) * 4 + 2];
        assert_eq!([at(100, 100), at(124, 100), at(100, 76), at(140, 100)], [0, 255, 255, 0]);
    }

    #[test]
    fn my_own_picture_is_a_mirror() {
        let i = mirror(&flat(640, 480, |x, _| if x < 320 { [255, 0, 0] } else { [0, 0, 255] }), 640, 480).unwrap();
        assert_eq!((i.width(), i.height()), (320, 240));
        let p = i.pixels();
        assert_eq!((&p[..3], &p[319 * 4..][..3]), (&[0, 0, 255][..], &[255, 0, 0][..]));
    }

    /// 真的拍一张屏幕，只看大小和是不是有东西，不留下来
    #[test]
    #[ignore = "拍真的屏幕"]
    fn the_real_screen_is_taken_small() {
        let start = Instant::now();
        let (s, _) = desk().unwrap();
        println!("{}×{}，{:?}", s.w, s.h, start.elapsed());
        assert!(s.w.max(s.h) <= SHARP && s.px.len() == (s.w * s.h * 4) as usize);
        assert!(s.px.chunks_exact(4).any(|p| p[..3] != s.px[..3]));
    }

    /// 摄像头不在测试里打开。解图、换颜色、上下方向这一段用一段视频来走
    #[test]
    #[ignore = "要系统的解码器"]
    fn frames_come_out_the_right_way_up() {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).unwrap();
            let file = windows::core::HSTRING::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../synexui/tests/media/three.mp4"));
            let c = Camera::from(Camera::reader(|a| MFCreateSourceReaderFromURL(&file, a)).unwrap()).unwrap();
            let px = std::iter::from_fn(|| c.next().ok()).flatten().next().unwrap();
            let s = Shot { at: RECT::default(), w: c.w as i32, h: c.h as i32, px };
            let to = concat!(env!("CARGO_MANIFEST_DIR"), "/target/shots/voice-frame.jpg");
            std::fs::write(to, jpeg(&s, LONG).unwrap().0).unwrap();
            println!("{}×{} {to}", c.w, c.h);
        }
    }
}
