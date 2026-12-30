//! 看文件、找文件、整理文件。每个路径都先过围栏；删除只有放进回收站这一种。
use std::fs;
use std::io::{Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde_json::{Value, json};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, GetDriveTypeW, MoveFileExW, MOVEFILE_COPY_ALLOWED, MOVEFILE_WRITE_THROUGH};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IBindCtx};
use windows::Win32::UI::Shell::{FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE};
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, implement};

use super::super::lang::tr;
use super::fence::{self, How};
use super::{Args, Done, Job, Trouble, bad, blocked};
use crate::tf;

const LISTED: usize = 300;
const FOUND: usize = 60;
const BIG: u64 = 15 * 1024 * 1024;
const TEXT: usize = 5 * 1024 * 1024;

fn io(e: std::io::Error) -> Trouble {
    bad(match e.kind() {
        std::io::ErrorKind::NotFound => tr("没有这个文件或文件夹。", "This file or folder does not exist.").into(),
        std::io::ErrorKind::PermissionDenied => tr("系统不让碰它，可能正被别的程序开着。", "Windows does not allow it. Another app may have it open.").into(),
        std::io::ErrorKind::StorageFull => tr("硬盘满了。", "The disk is full.").into(),
        // 别的程序正开着
        _ if matches!(e.raw_os_error(), Some(32 | 33)) => tr("它正被别的程序开着，先关掉再来。", "Another app has it open. Close it there first.").into(),
        _ => tf!("没做成：{e}", "It did not work: {e}"),
    })
}
fn millis(m: &fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}
/// 软链接这类东西，不跟着走
fn link(m: &fs::Metadata) -> bool {
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && m.is_symlink()
}
fn hidden(m: &fs::Metadata) -> bool {
    m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0
}
fn show(p: &Path) -> String {
    p.to_string_lossy().into()
}
fn name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into()
}

pub fn stat(a: &Args) -> Done {
    let p = fence::path(&a.text("path"), How::Read)?;
    let Ok(m) = fs::metadata(&p) else { return Ok(json!({ "exists": false, "dir": false, "size": 0, "modified": 0, "path": show(&p) })) };
    let mut v = json!({ "exists": true, "dir": m.is_dir(), "size": if m.is_dir() { 0 } else { m.len() }, "modified": millis(&m), "path": show(&p) });
    if m.is_dir() {
        v["items"] = json!(fs::read_dir(&p).map_err(io)?.count());
    }
    Ok(v)
}

pub fn list(job: &Job, a: &Args) -> Done {
    let p = fence::path(&a.text("path"), How::Read)?;
    let mut all = Vec::new();
    for e in fs::read_dir(&p).map_err(io)?.flatten() {
        job.go()?;
        let Ok(m) = e.metadata() else { continue };
        if !hidden(&m) && fence::may_read(&e.path()) {
            all.push((!m.is_dir(), e.file_name().to_string_lossy().to_string(), m));
        }
    }
    all.sort_by_key(|x| (x.0, x.1.to_lowercase()));
    let more = all.len() > LISTED;
    let items: Vec<Value> = all.iter().take(LISTED).map(|(file, n, m)| json!({ "name": n, "dir": !file, "size": if *file { m.len() } else { 0 }, "modified": millis(m) })).collect();
    Ok(json!({ "path": show(&p), "items": items, "more": more }))
}

/// 按名字找，最多 15 秒。没装完的软件包、代码仓库的内部文件夹不进去
pub fn find(job: &Job, a: &Args) -> Done {
    let words: Vec<String> = a.text("query").to_lowercase().split_whitespace().map(|w| w.trim_matches('*').to_string()).filter(|w| !w.is_empty()).collect();
    let since = match a.num("days") {
        0 => 0,
        d => (std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64).saturating_sub(d * 86_400_000),
    };
    if words.is_empty() && since == 0 {
        return Err(bad("要说找什么，填 query，或者用 days 找最近改过的。"));
    }
    let roots = match a.get("in") {
        Some(p) => vec![fence::path(&p, How::Read)?],
        None => {
            // 云盘的文件夹放在用户文件夹下面，桌面和文档可能也在里面
            let mut all = fence::folders();
            all.extend(fs::read_dir(fence::home()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()));
            let mut seen = std::collections::HashSet::new();
            all.into_iter().filter_map(|p| fence::path(&show(&p), How::Read).ok()).filter(|p| seen.insert(show(p).to_lowercase())).collect()
        }
    };
    let end = Instant::now() + Duration::from_secs(15);
    let (mut out, mut more) = (Vec::new(), false);
    // 一层一层往里找，浅的先出来
    let mut todo: std::collections::VecDeque<PathBuf> = roots.iter().cloned().collect();
    let mut first = true;
    while let Some(dir) = todo.pop_front() {
        job.go()?;
        if Instant::now() > end || out.len() >= FOUND * 5 {
            more = true;
            break;
        }
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            let p = e.path();
            if hidden(&m) || link(&m) || !fence::may_read(&p) {
                continue;
            }
            let n = e.file_name().to_string_lossy().to_lowercase();
            if words.iter().all(|w| n.contains(w)) && millis(&m) >= since && (!m.is_dir() || !words.is_empty()) {
                out.push((millis(&m), json!({ "path": show(&p), "dir": m.is_dir(), "size": if m.is_dir() { 0 } else { m.len() }, "modified": millis(&m) })));
            }
            if m.is_dir() && !n.starts_with('.') && !matches!(n.as_str(), "node_modules" | "target" | "__pycache__" | "site-packages") && !(first && roots.contains(&p)) {
                todo.push_back(p);
            }
        }
        first = false;
    }
    // 最近改过的在前
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut seen = std::collections::HashSet::new();
    let items: Vec<Value> = out.into_iter().map(|x| x.1).filter(|v| seen.insert(v["path"].as_str().unwrap_or_default().to_lowercase())).collect();
    more |= items.len() > FOUND;
    Ok(json!({ "items": items.into_iter().take(FOUND).collect::<Vec<_>>(), "more": more }))
}

/// 在文件里面找字，最多 15 秒。存密钥的文件、太大的和不是文字的跳过
pub fn grep(job: &Job, a: &Args) -> Done {
    const HITS: usize = 80;
    const SMALL: u64 = 2 * 1024 * 1024;
    let want = a.text("query").to_lowercase();
    if want.trim().is_empty() {
        return Err(bad("要说找什么字，填 query。"));
    }
    let root = fence::path(&a.text("path"), How::Read)?;
    let ends: Vec<String> = a.text("types").to_lowercase().split([',', ' ', '，']).map(|x| x.trim_start_matches(['*', '.']).to_string()).filter(|x| !x.is_empty()).collect();
    let end = Instant::now() + Duration::from_secs(15);
    let (mut out, mut more, mut looked) = (Vec::new(), false, 0);
    let mut todo = std::collections::VecDeque::from([root]);
    while let Some(p) = todo.pop_front() {
        job.go()?;
        if Instant::now() > end || out.len() >= HITS {
            more = true;
            break;
        }
        let Ok(m) = fs::metadata(&p) else { continue };
        if m.is_dir() {
            let mut all: Vec<_> = fs::read_dir(&p).into_iter().flatten().flatten().collect();
            all.sort_by_key(|e| e.file_name());
            for e in all {
                let (Ok(m), n) = (e.metadata(), e.file_name().to_string_lossy().to_lowercase()) else { continue };
                let skip = m.is_dir() && (n.starts_with('.') || matches!(n.as_str(), "node_modules" | "target" | "__pycache__" | "site-packages" | "dist" | "build"));
                if !hidden(&m) && !link(&m) && !skip && fence::may_read(&e.path()) && (m.is_dir() || ends.is_empty() || ends.iter().any(|x| n.ends_with(&format!(".{x}")))) {
                    todo.push_back(e.path());
                }
            }
            continue;
        }
        // 只在云端的不下载
        if m.len() > SMALL || m.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 != 0 {
            continue;
        }
        let Ok(mut f) = fs::File::open(&p) else { continue };
        let mut b = Vec::new();
        if fence::opened(&f, How::Read).is_err() || f.read_to_end(&mut b).is_err() || b.iter().take(4096).any(|c| *c == 0) {
            continue;
        }
        looked += 1;
        let text = String::from_utf8_lossy(&b);
        for (i, l) in text.lines().enumerate().filter(|x| x.1.to_lowercase().contains(&want)).take(10) {
            out.push(json!({ "path": show(&p), "line": i + 1, "text": l.trim().chars().take(240).collect::<String>() }));
        }
    }
    Ok(json!({ "hits": out.into_iter().take(HITS).collect::<Vec<_>>(), "more": more, "looked": looked }))
}

pub fn read(a: &Args) -> Done {
    let p = fence::path(&a.text("path"), How::Read)?;
    let mut f = fs::File::open(&p).map_err(|e| if p.is_dir() { bad("这是文件夹，用 list 看里面有什么。") } else { io(e) })?;
    fence::opened(&f, How::Read)?;
    let m = f.metadata().map_err(io)?;
    if m.len() > BIG {
        return Err(bad(format!("这个文件有 {} MB，太大了，最多 15 MB。", m.len() / 1024 / 1024)));
    }
    let mut data = Vec::with_capacity(m.len() as usize);
    (&mut f).take(BIG + 1).read_to_end(&mut data).map_err(|e| if m.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 != 0 { bad("这个文件只在云端，没能下载下来。") } else { io(e) })?;
    Ok(json!({ "name": name(&p), "size": data.len(), "data": super::base64(&data) }))
}

// ---------- 改 ----------

pub fn change(job: &Job, a: &Args) -> Done {
    let (what, text) = (a.text("do"), a.text("text"));
    let how = match what.as_str() {
        "write" | "append" | "edit" | "mkdir" => How::Write,
        "copy" => How::Copy,
        "move" | "trash" => How::Take,
        _ => return Err(bad(format!("不会「{what}」。"))),
    };
    let p = fence::path(&a.text("path"), how)?;
    if text.len() > TEXT {
        return Err(bad(tr("要写的字太多了，最多 5 MB。", "There is too much text to write. The limit is 5 MB.")));
    }
    let at = match what.as_str() {
        "write" => write(job, &p, &text)?,
        "append" => append(&p, &text)?,
        "edit" => edit(job, &p, &a.text("find"), &text)?,
        "mkdir" => {
            if p.is_file() {
                return Err(bad(tr("已经有一个同名的文件。", "A file with this name already exists.")));
            }
            fs::create_dir_all(&p).map_err(io)?;
            p
        }
        "trash" => {
            if !p.exists() {
                return Err(bad(tr("没有这个文件或文件夹。", "This file or folder does not exist.")));
            }
            trash(job, &p)?;
            p
        }
        _ => {
            if !p.exists() {
                return Err(bad(tr("没有这个文件或文件夹。", "This file or folder does not exist.")));
            }
            let to = target(&p, &a.text("to"))?;
            if what == "move" { shift(job, &p, &to)? } else { copy(job, &p, &to)? }
            to
        }
    };
    Ok(json!({ "path": show(&at) }))
}

/// 目的地。给的是一个已经有的文件夹，就放进它里面
fn target(from: &Path, to: &str) -> Done<PathBuf> {
    if to.trim().is_empty() {
        return Err(bad("要说放到哪里，填 to。"));
    }
    let mut p = fence::path(to, How::Write).or_else(|e| fence::path(to, How::Read).ok().filter(|p| p.is_dir()).ok_or(e))?;
    if show(&p).to_lowercase() != show(from).to_lowercase() && p.is_dir() {
        p = fence::path(&show(&p.join(name(from))), How::Write)?;
    }
    if from.is_file() {
        fence::birth(&p, Some(from))?;
    }
    // 只改大小写的，是同一个文件
    if p.exists() && show(&p).to_lowercase() != show(from).to_lowercase() || p == from {
        return Err(bad(tf!("「{}」已经有了，没有覆盖它。", "“{}” already exists and was not replaced.", name(&p))));
    }
    if from.is_dir() && p.starts_with(from) && p != from {
        return Err(bad(tr("不能放进它自己里面。", "It cannot go inside itself.")));
    }
    parent(&p)?;
    Ok(p)
}
fn parent(p: &Path) -> Done<()> {
    fs::create_dir_all(p.parent().unwrap_or(p)).map_err(io)
}

/// 原来有内容的，先放一份进回收站，写错了能找回来
fn write(job: &Job, p: &Path, text: &str) -> Done<PathBuf> {
    fence::birth(p, None)?;
    if p.is_dir() {
        return Err(bad(tr("这是一个文件夹。", "This is a folder.")));
    }
    parent(p)?;
    // 先写到旁边，写完整了再换过去，中间断电也不会剩半个文件
    let side = p.with_file_name(format!("{}.{}.tmp", name(p), std::process::id()));
    let made = (|| {
        let mut f = fs::File::options().write(true).create_new(true).open(&side).map_err(io)?;
        fence::opened(&f, How::Write)?;
        // 记事本和 Excel 靠开头这几个字节认出是 UTF-8，表格没有它就是乱码
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) && !text.starts_with('\u{feff}') {
            f.write_all("\u{feff}".as_bytes()).map_err(io)?;
        }
        f.write_all(text.as_bytes()).and_then(|_| f.sync_all()).map_err(io)?;
        drop(f);
        if p.exists() && fs::metadata(p).is_ok_and(|m| m.len() > 0) {
            trash(job, p)?;
        }
        rename(&side, p)
    })();
    if made.is_err() {
        _ = fs::remove_file(&side);
    }
    made.map(|_| p.to_path_buf())
}

/// 只改其中一段：原来的字要一模一样，而且只有一处
fn edit(job: &Job, p: &Path, find: &str, text: &str) -> Done<PathBuf> {
    if find.is_empty() {
        return Err(bad("要说改哪一段，填 find。"));
    }
    let old = fs::read(p).map_err(io)?;
    let Ok(old) = String::from_utf8(old) else { return Err(bad(tr("这不是 UTF-8 的文字文件，只能请用户自己改。", "This is not a UTF-8 text file. It has to be changed by hand."))) };
    let lines = |s: &str| if old.contains("\r\n") { s.replace("\r\n", "\n").replace('\n', "\r\n") } else { s.to_string() };
    let (find, text) = (lines(find), lines(text));
    match old.matches(&find).count() {
        1 => write(job, p, &old.replacen(&find, &text, 1)),
        0 => Err(bad(tr("文件里没有这一段。先读一遍，照原样抄要改的那几行。", "This passage is not in the file. Read it first, then copy the lines to change exactly."))),
        n => Err(bad(tf!("这一段有 {n} 处一样的，多抄几行，让它只有一处。", "This passage appears {n} times. Include more lines so it matches only once."))),
    }
}

/// 接着写，跟原来的编码和换行一样
fn append(p: &Path, text: &str) -> Done<PathBuf> {
    fence::birth(p, None)?;
    let old = match fs::metadata(p) {
        Ok(m) if m.is_dir() => return Err(bad(tr("这是一个文件夹。", "This is a folder."))),
        Ok(m) if m.len() > BIG => return Err(bad(tr("这个文件太大了。", "This file is too big."))),
        Ok(_) => fs::read(p).map_err(io)?,
        Err(_) => {
            parent(p)?;
            Vec::new()
        }
    };
    let text = if old.windows(2).any(|w| w == b"\r\n") { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text.into() };
    let bytes: Vec<u8> = if old.starts_with(&[0xff, 0xfe]) {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else if old.starts_with(&[0xfe, 0xff]) {
        text.encode_utf16().flat_map(u16::to_be_bytes).collect()
    } else if old.contains(&0) {
        return Err(bad(tr("这不是文字文件，不能接着写。", "This is not a text file, so nothing can be added to it.")));
    } else if std::str::from_utf8(&old).is_ok() {
        text.into_bytes()
    } else {
        return Err(bad(tr("这个文件的编码认不出来，接着写会变成乱码。", "The encoding of this file is unknown. Adding text would garble it.")));
    };
    let mut f = fs::File::options().append(true).create(true).open(p).map_err(io)?;
    fence::opened(&f, How::Write)?;
    f.write_all(&bytes).map_err(io)?;
    Ok(p.to_path_buf())
}

/// 改名。已经有同名的就不做
fn rename(from: &Path, to: &Path) -> Done<()> {
    let (a, b) = (HSTRING::from(from), HSTRING::from(to));
    unsafe { MoveFileExW(&a, &b, MOVEFILE_WRITE_THROUGH) }.map_err(|_| io(std::io::Error::last_os_error()))
}

fn shift(job: &Job, from: &Path, to: &Path) -> Done<()> {
    let same = from.components().next() == to.components().next();
    if same {
        return rename(from, to);
    }
    if from.is_file() {
        let (a, b) = (HSTRING::from(from), HSTRING::from(to));
        return unsafe { MoveFileExW(&a, &b, MOVEFILE_COPY_ALLOWED | MOVEFILE_WRITE_THROUGH) }.map_err(|_| io(std::io::Error::last_os_error()));
    }
    // 整个文件夹搬到别的盘：先复制好，再把原来的放进回收站
    copy(job, from, to)?;
    trash(job, from)
}

/// 复制。中途停下就把做了一半的收拾掉
fn copy(job: &Job, from: &Path, to: &Path) -> Done<()> {
    let mut made = Vec::new();
    let r = tree(job, from, to, &mut made);
    if r.is_err() {
        // 只删自己刚建的，从里往外
        for (p, dir) in made.iter().rev() {
            _ = if *dir { fs::remove_dir(p) } else { fs::remove_file(p) };
        }
    }
    r
}
fn tree(job: &Job, from: &Path, to: &Path, made: &mut Vec<(PathBuf, bool)>) -> Done<()> {
    job.go()?;
    let m = fs::symlink_metadata(from).map_err(io)?;
    if link(&m) {
        return Ok(());
    }
    if !fence::may_read(from) {
        return Err(blocked(format!("里面的「{}」不能碰，没有复制。", name(from))).en(|| format!("“{}” in there is off limits, so nothing was copied.", name(from))));
    }
    if m.is_dir() {
        fs::create_dir(to).map_err(io)?;
        made.push((to.into(), true));
        for e in fs::read_dir(from).map_err(io)?.flatten() {
            tree(job, &e.path(), &to.join(e.file_name()), made)?;
        }
        return Ok(());
    }
    // 一段一段抄，大文件中间也能停
    let mut a = fs::File::open(from).map_err(io)?;
    fence::opened(&a, How::Read)?;
    let mut b = fs::File::options().write(true).create_new(true).open(to).map_err(io)?;
    made.push((to.into(), false));
    let mut part = vec![0; 1 << 20];
    loop {
        job.go()?;
        let n = a.read(&mut part).map_err(io)?;
        if n == 0 {
            break;
        }
        b.write_all(&part[..n]).map_err(io)?;
    }
    _ = m.modified().map(|t| b.set_modified(t));
    Ok(())
}

/// 看着系统删东西：不是放进回收站就叫停
#[implement(IFileOperationProgressSink)]
struct OnlyBin;
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for OnlyBin_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        // 太大、U 盘、回收站关着的时候，系统会直接删掉
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 { Err(ABORT.into()) } else { Ok(()) }
    }
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Err(ABORT.into())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Err(ABORT.into())
    }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Err(ABORT.into())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Err(ABORT.into())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}
const ABORT: HRESULT = HRESULT(0x80004004_u32 as i32);

/// 放进回收站。放不进去就不删
fn trash(job: &Job, p: &Path) -> Done<()> {
    // U 盘和网络上的没有回收站
    let root = HSTRING::from(show(p).chars().take(3).collect::<String>());
    if unsafe { GetDriveTypeW(&root) } != 3 {
        return Err(bad(tr("这个盘没有回收站，删了就找不回来，所以没有删。", "This drive has no Recycle Bin, so a deleted file could not be brought back. Nothing was deleted.")));
    }
    let path = HSTRING::from(p);
    let (tx, rx) = channel();
    // 外壳的文件操作要在自己的线程上做
    let t = std::thread::spawn(move || unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok();
        let r = (|| {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE)?;
            let item: IShellItem = SHCreateItemFromParsingName(&path, None::<&IBindCtx>)?;
            op.DeleteItem(&item, &IFileOperationProgressSink::from(OnlyBin))?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() { Err(ABORT.into()) } else { Ok(()) }
        })();
        _ = tx.send(r.map_err(|e: windows::core::Error| e.code()));
        CoUninitialize();
    });
    let r = rx.recv().map_err(|_| bad(tr("没能放进回收站。", "It could not be moved to the Recycle Bin.")))?;
    _ = t.join();
    job.go()?;
    match r {
        Ok(()) if p.exists() => Err(bad(tr("没能放进回收站，可能正被别的程序开着。", "It could not be moved to the Recycle Bin. Another app may have it open."))),
        Ok(()) => Ok(()),
        Err(ABORT) => Err(bad(tr("放不进回收站：太大了，或者回收站关着。没有删。", "It does not fit in the Recycle Bin, or the Recycle Bin is off. Nothing was deleted."))),
        Err(e) => Err(bad(tf!("没能放进回收站：{}", "It could not be moved to the Recycle Bin: {}", e.message().trim()))),
    }
}
