//! 拍窗口、认字。只拍要看的那个窗口，不拍整个屏幕。
use serde_json::json;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsHungAppWindow, PW_RENDERFULLCONTENT};

use super::uia::Eye;
use super::wins::{self, Win, handle};
use super::{Done, Job, bad};

/// 一张图，BGRA，从上到下。`at` 是它在屏幕上的位置
pub struct Shot {
    pub at: RECT,
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

/// 画布用完要还给系统
struct Canvas {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            _ = DeleteObject(self.bmp.into());
            _ = DeleteDC(self.dc);
        }
    }
}

/// 让窗口自己画一张，被别的窗口挡着也行
pub fn capture(w: &Win) -> Done<Shot> {
    let h = handle(w.hwnd);
    if wins::minimized(w.hwnd) {
        return Err(bad("这个窗口收在任务栏里，看不到。先用 focus 把它放到前面。"));
    }
    unsafe {
        if IsHungAppWindow(h).as_bool() {
            return Err(bad("这个程序没有反应，等一下再看。"));
        }
        let mut all = RECT::default();
        GetWindowRect(h, &mut all).map_err(|_| super::gone("这个窗口已经不在了。"))?;
        let at = wins::frame(h);
        let (fw, fh, sw, sh) = (all.right - all.left, all.bottom - all.top, at.right - at.left, at.bottom - at.top);
        if sw < 1 || sh < 1 || fw > 16_000 || fh > 16_000 {
            return Err(bad("这个窗口没有大小，拍不到。"));
        }
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: fw, biHeight: -fh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let dc = CreateCompatibleDC(None);
        let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(|_| bad("没拍到。"))?;
        let c = Canvas { dc, bmp, old: SelectObject(dc, bmp.into()) };
        if !PrintWindow(h, c.dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool() {
            return Err(bad("这个窗口不让拍。"));
        }
        _ = GdiFlush();
        // 去掉四周看不见的边
        let from = std::slice::from_raw_parts(bits.cast::<u8>(), (fw * fh * 4) as usize);
        let (dx, dy) = ((at.left - all.left).clamp(0, fw - 1), (at.top - all.top).clamp(0, fh - 1));
        let (w, h) = (sw.min(fw - dx), sh.min(fh - dy));
        let mut px: Vec<u8> = (0..h).flat_map(|y| from[(((y + dy) * fw + dx) * 4) as usize..][..(w * 4) as usize].iter().copied()).collect();
        px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        // 有的保护内容拍出来是一整块黑的，别当成真的给 AI 看
        if px.chunks_exact(4).all(|p| p[..3] == px[..3]) {
            return Err(bad("这个窗口拍出来是空的，可能它不让拍。"));
        }
        Ok(Shot { at, w, h, px })
    }
}

/// 把密码框涂掉
fn cover(s: &mut Shot, boxes: &[RECT]) {
    for r in boxes {
        let (x0, x1) = ((r.left - s.at.left).clamp(0, s.w), (r.right - s.at.left).clamp(0, s.w));
        for y in (r.top - s.at.top).clamp(0, s.h)..(r.bottom - s.at.top).clamp(0, s.h) {
            s.px[((y * s.w + x0) * 4) as usize..((y * s.w + x1) * 4) as usize].fill(0x40);
        }
    }
}
fn take(job: &Job, eye: &Eye, w: &Win) -> Done<Shot> {
    let boxes = eye.secrets(job, w)?;
    let mut s = capture(w)?;
    cover(&mut s, &boxes);
    job.go()?;
    Ok(s)
}

/// 换个大小
fn sized(wic: &IWICImagingFactory, s: &Shot, w: i32, h: i32) -> windows::core::Result<IWICBitmapScaler> {
    unsafe {
        let bmp = wic.CreateBitmapFromMemory(s.w as u32, s.h as u32, &GUID_WICPixelFormat32bppBGR, s.w as u32 * 4, &s.px)?;
        let to = wic.CreateBitmapScaler()?;
        to.Initialize(&bmp, w as u32, h as u32, if w > s.w { WICBitmapInterpolationModeCubic } else { WICBitmapInterpolationModeFant })?;
        Ok(to)
    }
}

/// 缩小，压成 JPEG
pub fn jpeg(s: &Shot, wide: i32) -> windows::core::Result<(Vec<u8>, i32, i32)> {
    let w = wide.min(s.w);
    let h = (s.h as i64 * w as i64 / s.w as i64).max(1) as i32;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let small = sized(&wic, s, w, h)?;
        let to = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        enc.Initialize(&to, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::from_thread)?;
        frame.Initialize(None)?;
        frame.SetSize(w as u32, h as u32)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&small, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
        let mut stat = STATSTG::default();
        to.Stat(&mut stat, STATFLAG_NONAME)?;
        to.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0; stat.cbSize as usize];
        let mut n = 0;
        to.Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut n)).ok()?;
        out.truncate(n as usize);
        Ok((out, w, h))
    }
}

pub fn shot(job: &Job, eye: &Eye, w: &Win, wide: u64) -> Done {
    let s = take(job, eye, w)?;
    let (b, w, h) = jpeg(&s, if wide == 0 { 900 } else { wide.clamp(200, 2000) as i32 }).map_err(|_| bad("没拍到。"))?;
    Ok(json!({ "jpeg": super::base64(&b), "w": w, "h": h }))
}

/// 认窗口里的字。每行一个，带着它在屏幕上的位置
pub fn read(job: &Job, eye: &Eye, w: &Win) -> Done<Vec<(String, RECT)>> {
    let s = take(job, eye, w)?;
    ocr(&s).map_err(|_| bad("这个窗口读不出内容，电脑上也没有装认字的语言。"))
}
fn ocr(s: &Shot) -> windows::core::Result<Vec<(String, RECT)>> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    // 小字放大一倍才认得准；太大的又认不了，也太慢
    let most = OcrEngine::MaxImageDimension()? as f64;
    let k = (most / s.w.max(s.h) as f64).min((6e6 / (s.w as f64 * s.h as f64)).sqrt()).min(2.0);
    let (w, h) = (((s.w as f64 * k) as i32).max(1), ((s.h as f64 * k) as i32).max(1));
    let mut px = vec![0; (w * h * 4) as usize];
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        sized(&wic, s, w, h)?.CopyPixels(std::ptr::null(), w as u32 * 4, &mut px)?;
    }
    let d = DataWriter::new()?;
    d.WriteBytes(&px)?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&d.DetachBuffer()?, BitmapPixelFormat::Bgra8, w, h)?;
    let mut out = Vec::new();
    for line in engine.RecognizeAsync(&bmp)?.join()?.Lines()? {
        let mut r = RECT { left: i32::MAX, top: i32::MAX, right: i32::MIN, bottom: i32::MIN };
        for word in line.Words()? {
            let b = word.BoundingRect()?;
            let at = |v: f32| (v as f64 / k) as i32;
            let (x, y) = (at(b.X) + s.at.left, at(b.Y) + s.at.top);
            r = RECT { left: r.left.min(x), top: r.top.min(y), right: r.right.max(x + at(b.Width)), bottom: r.bottom.max(y + at(b.Height)) };
        }
        out.push((join(&line.Text()?.to_string()), r));
    }
    Ok(out)
}
/// 认出来的汉字之间都有空格，去掉
fn join(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let wide = |c: Option<&char>| c.is_some_and(|c| *c >= '\u{2e80}');
    c.iter().enumerate().filter(|(i, x)| **x != ' ' || !(wide(c.get(i + 1)) || *i > 0 && wide(c.get(i - 1)))).map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_without_gaps() {
        assert_eq!(join("开 始 游 戏"), "开始游戏");
        assert_eq!(join("New Game"), "New Game");
        assert_eq!(join("第 3 关 Boss Fight"), "第3关Boss Fight");
    }

    #[test]
    fn a_password_box_is_painted_over() {
        let mut s = Shot { at: RECT { left: -100, top: 50, right: -90, bottom: 60 }, w: 10, h: 10, px: vec![255; 400] };
        cover(&mut s, &[RECT { left: -98, top: 52, right: -80, bottom: 54 }, RECT { left: 500, top: 0, right: 600, bottom: 1000 }]);
        let dark = s.px.chunks_exact(4).filter(|p| p[0] == 0x40).count();
        assert_eq!((dark, s.px[(2 * 10 + 1) * 4], s.px[(2 * 10 + 2) * 4]), (16, 255, 0x40));
    }

    #[test]
    fn small_and_right_side_up() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let s = Shot { at: RECT::default(), w: 40, h: 20, px: (0..800).flat_map(|i| if i < 400 { [255, 0, 0, 0] } else { [0, 0, 255, 0] }).collect() };
        let (b, w, h) = jpeg(&s, 20).unwrap();
        assert_eq!((&b[..2], w, h), (&[0xff, 0xd8][..], 20, 10));
        assert_eq!(jpeg(&s, 900).unwrap().1, 40, "不放大");
    }
}
