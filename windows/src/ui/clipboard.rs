//! 粘贴图片和文件。SynexUI 的剪贴板只有文字，这里直接问 Windows。
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use synex_ui::prelude::Waker;

use crate::tf;

/// 正在后台读的剪贴板
#[derive(Default)]
pub struct Pasted(Option<Receiver<Vec<PathBuf>>>);

impl Pasted {
    /// 读剪贴板、把截图存成文件都在后台做
    pub fn ask(&mut self, w: Waker) {
        let (tx, rx) = channel();
        self.0 = Some(rx);
        std::thread::spawn(move || {
            _ = tx.send(read());
            w.wake();
        });
    }
    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        let v = self.0.as_ref()?.try_recv().ok()?;
        self.0 = None;
        Some(v)
    }
}

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

/// 剪贴板里是图片或文件，而不是文字。只是问一下，不读内容
#[cfg(windows)]
pub fn has_files() -> bool {
    use windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable;
    unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 && (IsClipboardFormatAvailable(CF_HDROP) != 0 || IsClipboardFormatAvailable(CF_DIB) != 0) }
}

#[cfg(windows)]
fn read() -> Vec<PathBuf> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::UI::Shell::DragQueryFileW;
    let mut files = Vec::new();
    let mut dib = Vec::new();
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return files;
        }
        if IsClipboardFormatAvailable(CF_HDROP) != 0 {
            let h = GetClipboardData(CF_HDROP);
            if !h.is_null() {
                for i in 0..DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0) {
                    let mut name = vec![0u16; DragQueryFileW(h, i, std::ptr::null_mut(), 0) as usize + 1];
                    let n = DragQueryFileW(h, i, name.as_mut_ptr(), name.len() as u32) as usize;
                    files.push(PathBuf::from(String::from_utf16_lossy(&name[..n])));
                }
            }
        } else {
            let h = GetClipboardData(CF_DIB);
            if !h.is_null() {
                let p = GlobalLock(h);
                if !p.is_null() {
                    dib = std::slice::from_raw_parts(p.cast::<u8>(), GlobalSize(h)).to_vec();
                    GlobalUnlock(h);
                }
            }
        }
        CloseClipboard();
    }
    if let Some((w, h, rgb)) = pixels(&dib) {
        let f = std::env::temp_dir().join(tf!("截图 {}.png", "Screenshot {}.png", crate::core::system::now_ms() as u64));
        if std::fs::write(&f, png(w, h, &rgb)).is_ok() {
            files.push(f);
        }
    }
    files
}

/// 设备无关位图：24 或 32 位的，变成从上到下的 RGB
fn pixels(d: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let u32_at = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?));
    let (head, w, h) = (u32_at(0)? as usize, u32_at(4)? as i32, u32_at(8)? as i32);
    let bits = u16::from_le_bytes(d.get(14..16)?.try_into().ok()?) as usize;
    let packing = u32_at(16)?;
    let colors = u32_at(32)? as usize;
    if w <= 0 || h == 0 || w > 20_000 || h.abs() > 20_000 || !matches!((bits, packing), (24, 0) | (32, 0 | 3)) {
        return None;
    }
    // 三个掩码跟在 40 字节的头后面，更长的头里已经有了
    let start = head + colors * 4 + if packing == 3 && head == 40 { 12 } else { 0 };
    let (w, rows) = (w as usize, h.unsigned_abs() as usize);
    let step = bits / 8;
    let stride = (w * step).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(w * rows * 3);
    for y in 0..rows {
        let y = if h > 0 { rows - 1 - y } else { y };
        let line = d.get(start + y * stride..start + y * stride + w * step)?;
        out.extend(line.chunks_exact(step).flat_map(|p| [p[2], p[1], p[0]]));
    }
    Some((w as u32, rows as u32, out))
}

/// 不压缩的 PNG，省下一个依赖
fn png(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    fn crc(parts: &[&[u8]]) -> u32 {
        let mut c = !0u32;
        for b in parts.iter().flat_map(|p| p.iter()) {
            c ^= *b as u32;
            for _ in 0..8 {
                c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
            }
        }
        !c
    }
    let mut raw = Vec::with_capacity(rgb.len() + h as usize);
    for line in rgb.chunks_exact(w as usize * 3) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65_535).peekable();
    while let Some(b) = blocks.next() {
        z.push(blocks.peek().is_none() as u8);
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + *x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |name: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc(&[name, data]).to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend_from_slice(&w.to_be_bytes());
    head.extend_from_slice(&h.to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use synex_ui::prelude::Image;

    #[test]
    fn a_screenshot_becomes_a_picture_that_can_be_read() {
        // 2×2、24 位、从下往上：下面一行红绿，上面一行蓝白
        let mut d = vec![0u8; 40];
        d[0] = 40;
        d[4] = 2;
        d[8] = 2;
        d[12] = 1;
        d[14] = 24;
        d.extend_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]);
        d.extend_from_slice(&[255, 0, 0, 255, 255, 255, 0, 0]);
        let (w, h, rgb) = pixels(&d).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgb, [0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 0]);
        let img = Image::decode(&png(w, h, &rgb)).unwrap();
        assert_eq!((img.width(), img.height()), (2, 2));
        assert_eq!(&img.pixels()[..4], [0, 0, 255, 255]);
    }
}
