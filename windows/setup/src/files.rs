//! 解开带着的东西、整个文件夹一起换、换坏了退回去。
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

/// 压缩包里先是一段目录，后面是一个接一个的文件
#[derive(serde::Deserialize, serde::Serialize)]
pub struct Index {
    pub version: String,
    /// 相对的位置和大小
    pub files: Vec<(String, u64)>,
}

fn bad(why: &str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}
/// 只能是里面的位置，不能指到外面去
fn plain(p: &str) -> Result<PathBuf> {
    let path = PathBuf::from(p);
    if path.components().all(|c| matches!(c, Component::Normal(_))) && !p.is_empty() && !p.contains(':') { Ok(path) } else { Err(bad("a path in the package leads outside")) }
}

pub fn open(pack: &[u8]) -> Result<(Index, impl Read + '_)> {
    let mut r = ruzstd::decoding::StreamingDecoder::new(pack).map_err(|_| bad("the package is damaged"))?;
    let mut n = [0; 4];
    r.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > 1 << 24 {
        return Err(bad("the package is damaged"));
    }
    let mut head = vec![0; n];
    r.read_exact(&mut head)?;
    Ok((serde_json::from_slice(&head).map_err(|_| bad("the package is damaged"))?, r))
}

/// 全部解到 `into`，它要是空的。`each` 收到 0 到 1，返回 false 就停
pub fn unpack(pack: &[u8], into: &Path, mut each: impl FnMut(f32) -> bool) -> Result<Index> {
    let (index, mut r) = open(pack)?;
    let all = index.files.iter().map(|f| f.1).sum::<u64>().max(1);
    let mut done = 0;
    let mut buf = vec![0; 1 << 18];
    for (name, size) in &index.files {
        let to = into.join(plain(name)?);
        std::fs::create_dir_all(to.parent().unwrap_or(into))?;
        let mut f = std::fs::File::create(&to)?;
        let mut left = *size;
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            r.read_exact(&mut buf[..n]).map_err(|_| bad("the package is damaged"))?;
            f.write_all(&buf[..n])?;
            left -= n as u64;
            done += n as u64;
            if !each(done as f32 / all as f32) {
                return Err(Error::from(ErrorKind::Interrupted));
            }
        }
    }
    // 读到最后，压缩包自己带的校验才会算
    if r.read(&mut buf)? != 0 {
        return Err(bad("the package is damaged"));
    }
    Ok(index)
}

/// `X:\a\OpenSync` 旁边的 `X:\a\OpenSync.new`
pub fn beside(dir: &Path, end: &str) -> PathBuf {
    let mut s = dir.as_os_str().to_owned();
    s.push(end);
    PathBuf::from(s)
}
/// 杀毒软件会短暂占着刚写好的文件，所以多试一会儿
pub fn patient<T>(secs: u64, mut f: impl FnMut() -> Result<T>) -> Result<T> {
    let start = Instant::now();
    loop {
        match f() {
            Err(e) if start.elapsed() < Duration::from_secs(secs) && e.kind() != ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(200)),
            r => return r,
        }
    }
}
pub fn clear(dir: &Path) -> Result<()> {
    if dir.exists() { patient(10, || std::fs::remove_dir_all(dir)) } else { Ok(()) }
}

/// 换到一半断过电：正式的那个不见了，旧的还在，先放回去
pub fn mend(dir: &Path) -> Result<()> {
    let old = beside(dir, ".old");
    if !dir.exists() && old.exists() { std::fs::rename(old, dir) } else { Ok(()) }
}
/// `.new` 换成正式的，原来的留成 `.old`。换不成就还是原来的样子
pub fn swap(dir: &Path) -> Result<()> {
    let (new, old) = (beside(dir, ".new"), beside(dir, ".old"));
    clear(&old)?;
    if dir.exists() {
        // 自己放进去的设置跟着走
        let own = Path::new("server").join(".env");
        if dir.join(&own).is_file() && !new.join(&own).exists() {
            std::fs::copy(dir.join(&own), new.join(&own))?;
        }
        patient(15, || std::fs::rename(dir, &old))?;
    }
    patient(15, || std::fs::rename(&new, dir)).inspect_err(|_| {
        _ = mend(dir);
    })
}
/// 新的打不开：换回旧的
pub fn undo(dir: &Path) -> Result<()> {
    let (old, broken) = (beside(dir, ".old"), beside(dir, ".broken"));
    if !old.exists() {
        return Err(Error::from(ErrorKind::NotFound));
    }
    clear(&broken)?;
    patient(15, || std::fs::rename(dir, &broken))?;
    patient(15, || std::fs::rename(&old, dir))?;
    _ = clear(&broken);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 和 `scripts/package.mjs` 一样的写法
    fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let index = serde_json::to_vec(&Index { version: "1.2.3".into(), files: files.iter().map(|f| (f.0.into(), f.1.len() as u64)).collect() }).unwrap();
        let mut all = (index.len() as u32).to_le_bytes().to_vec();
        all.extend(index);
        files.iter().for_each(|f| all.extend(f.1));
        ruzstd::encoding::compress_to_vec(&all[..], ruzstd::encoding::CompressionLevel::Fastest)
    }
    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("opensync-setup-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn everything_comes_out_as_it_went_in() {
        let d = temp("unpack");
        let big = vec![7; 700_000];
        let p = pack(&[("OpenSync.exe", b"MZ"), ("server/src/main.ts", &big), ("server/empty", b"")]);
        let mut last = 0.0;
        let i = unpack(&p, &d, |k| {
            assert!(k >= last);
            last = k;
            true
        })
        .unwrap();
        assert_eq!((i.version.as_str(), i.files.len(), last), ("1.2.3", 3, 1.0));
        assert_eq!(std::fs::read(d.join("server/src/main.ts")).unwrap(), big);
        assert_eq!(std::fs::read(d.join("server/empty")).unwrap(), b"");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_damaged_or_sneaky_package_is_refused() {
        let d = temp("damaged");
        let p = pack(&[("a", &[1; 5000])]);
        assert!(unpack(&p[..p.len() / 2], &d, |_| true).is_err());
        assert!(unpack(&[], &d, |_| true).is_err());
        for name in ["../evil", "C:\\evil", "/evil", "a:b", ""] {
            assert!(unpack(&pack(&[(name, b"x")]), &d, |_| true).is_err(), "{name}");
        }
        assert!(unpack(&p, &d, |_| false).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_swap_keeps_the_old_one_and_can_be_undone() {
        let d = temp("swap");
        let app = d.join("OpenSync");
        let put = |dir: &Path, v: &str| {
            std::fs::create_dir_all(dir.join("server")).unwrap();
            std::fs::write(dir.join("v"), v).unwrap();
        };
        let now = || std::fs::read_to_string(app.join("v")).unwrap();
        put(&beside(&app, ".new"), "1");
        swap(&app).unwrap();
        std::fs::write(app.join("server/.env"), "PORT=1").unwrap();
        put(&beside(&app, ".new"), "2");
        swap(&app).unwrap();
        assert_eq!((now().as_str(), std::fs::read_to_string(app.join("server/.env")).unwrap().as_str()), ("2", "PORT=1"));
        undo(&app).unwrap();
        assert_eq!(now(), "1");
        assert!(undo(&app).is_err(), "没有旧的了，现在这个不能动");
        // 换到一半断电
        std::fs::rename(&app, beside(&app, ".old")).unwrap();
        mend(&app).unwrap();
        assert_eq!(now(), "1");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "不留下多余的文件夹");
        std::fs::remove_dir_all(d).unwrap();
    }
}
