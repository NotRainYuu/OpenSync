//! 运行一条命令。不弹窗口、不提权；到了时间，它和它开的程序一起结束。
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

use super::super::lang::tr;
use super::fence::{self, How};
use super::wins::{self, Held};
use super::{Args, Done, Hub, Job, bad, base64, blocked};
use crate::tf;

const MOST: usize = 60 * 1024;

/// 一条跑着的命令
pub struct Task {
    id: String,
    what: String,
    from: Instant,
    cage: Cage,
    child: Mutex<Child>,
    heard: Arc<Mutex<Tail>>,
    reader: std::thread::JoinHandle<()>,
    code: Mutex<Option<i32>>,
}
struct Cage(Held);
// 只是一个编号，哪条线程都能用
unsafe impl Send for Cage {}
unsafe impl Sync for Cage {}

impl Task {
    pub fn kill(&self) {
        unsafe { _ = TerminateJobObject(self.cage.0.0, 1) };
    }
    /// 跑完了就有退出码
    fn done(&self) -> Option<i32> {
        let mut code = self.code.lock().unwrap();
        if code.is_none()
            && let Ok(Some(s)) = self.child.lock().unwrap().try_wait()
        {
            *code = Some(s.code().unwrap_or(-1));
        }
        *code
    }
    fn text(&self) -> (String, bool) {
        self.heard.lock().unwrap().text()
    }
    fn json(&self) -> Value {
        let (out, cut) = self.text();
        json!({ "id": self.id, "what": self.what, "seconds": self.from.elapsed().as_secs(), "running": self.done().is_none(), "code": self.done(), "out": out, "cut": cut })
    }
}

fn start(job: &Job, a: &Args) -> Done<Task> {
    let command = a.text("command");
    if wins::elevated() {
        fence::deny("这个程序现在是用管理员身份开着的，命令会跟着有管理员权限，所以不跑。正常打开一次就行。")?;
    }
    let cwd = match a.get("cwd") {
        Some(p) => fence::path(&p, How::Read)?,
        None => fence::home(),
    };
    if let Some(why) = fence::command(&command, job.server(), &cwd) {
        return Err(blocked(why));
    }
    if !cwd.is_dir() {
        return Err(bad(tr("没有这个文件夹。", "This folder does not exist.")));
    }
    let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    // 编码后再传，引号和换行就不会走样。让它和它开的程序都用 UTF-8 说话
    let script = format!("$ProgressPreference='SilentlyContinue';$OutputEncoding=[Console]::InputEncoding=[Console]::OutputEncoding=New-Object Text.UTF8Encoding $false;\n{command}\n;if($?){{exit 0}}elseif($LASTEXITCODE){{exit $LASTEXITCODE}}else{{exit 1}}");
    let code = base64(&script.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
    let mut go = Command::new(shell);
    go.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-EncodedCommand", &code]).current_dir(&cwd);
    launch(job, a.get("why").unwrap_or(command), go)
}

/// 关进笼子里跑起来，它说的话都收着
pub fn launch(job: &Job, what: String, mut go: Command) -> Done<Task> {
    let (mut out, tx) = std::io::pipe().map_err(|_| bad(tr("没能运行。", "It did not run.")))?;
    let other = tx.try_clone().map_err(|_| bad(tr("没能运行。", "It did not run.")))?;
    let cage = Held(unsafe { CreateJobObjectW(None, None) }.map_err(|_| bad(tr("没能运行。", "It did not run.")))?);
    let mut child = go
        // 这里自己的地址和密钥不给它
        .env_remove("AGENT_DATA")
        .env_remove("AGENT_TOKEN")
        .stdin(Stdio::null())
        .stdout(tx)
        .stderr(other)
        // 先停着，关进笼子再放开，它开的程序就一个也跑不掉
        .creation_flags(CREATE_NO_WINDOW.0 | CREATE_SUSPENDED.0)
        .spawn()
        .map_err(|e| bad(tf!("没能运行：{e}", "It did not run: {e}")))?;
    if unsafe { AssignProcessToJobObject(cage.0, HANDLE(child.as_raw_handle())) }.is_err() || !resume(child.id()) {
        _ = child.kill();
        _ = child.wait();
        return Err(bad(tr("没能运行。", "It did not run.")));
    }
    let heard = Arc::new(Mutex::new(Tail::default()));
    let to = heard.clone();
    let reader = std::thread::spawn(move || {
        let mut b = [0; 8192];
        while let Ok(n @ 1..) = out.read(&mut b) {
            to.lock().unwrap().push(&b[..n]);
        }
    });
    // 命令手里还拿着输出的那一头，不放开就读不到头
    drop(go);
    Ok(Task { id: job.id.into(), what, from: Instant::now(), cage: Cage(cage), child: Mutex::new(child), heard, reader, code: Mutex::new(None) })
}

/// 在后台跑的，先看它一会儿：马上就报错的，当场就知道
const FIRST: Duration = Duration::from_secs(4);
/// 同时最多几条
const TASKS: usize = 8;

pub fn run(hub: &Arc<Hub>, job: &Job, a: &Args) -> Done {
    let behind = a.yes("background");
    if behind {
        room(hub)?;
    }
    follow(hub, job, start(job, a)?, behind)
}
/// 后台还放不放得下
pub fn room(hub: &Hub) -> Done<()> {
    if hub.tasks.lock().unwrap().iter().filter(|t| t.done().is_none()).count() >= TASKS {
        return Err(bad(tr("后台已经有 8 条命令在跑了，先停掉几条。", "8 commands are already running in the background. Stop some first.")));
    }
    Ok(())
}
pub fn follow(hub: &Arc<Hub>, job: &Job, t: Task, behind: bool) -> Done {
    let done = loop {
        if let Some(code) = t.done() {
            break Ok(code);
        }
        if behind && t.from.elapsed() > FIRST {
            return Ok(leave(hub, t));
        }
        if let Err(e) = job.rest(40) {
            break Err(e);
        }
    };
    if done.is_err() {
        t.kill();
        _ = t.child.lock().unwrap().wait();
    }
    // 它留在后台的程序还拿着输出，不等它
    let start = Instant::now();
    while !t.reader.is_finished() && start.elapsed() < Duration::from_millis(500) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let (text, cut) = t.text();
    match done {
        Ok(code) => Ok(json!({ "code": code, "out": text, "cut": cut })),
        Err(e) if e.code == "time" => Err(bad(tf!("到时间了还没跑完，已经停掉。要跑很久的，用 background 放到后台。目前的输出：\n{}", "It ran out of time and was stopped. Use background for long runs. Output so far:\n{}", super::uia::tidy(&text, 2000)))),
        Err(e) => Err(e),
    }
}

/// 笼子一关，里面的都结束
fn leash(cage: &Held) {
    let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    unsafe { _ = SetInformationJobObject(cage.0, JobObjectExtendedLimitInformation, (&raw const limit).cast(), size_of_val(&limit) as u32) };
}
/// 把一个刚开的程序拴住：手里的这个没了，它也结束
pub fn cage(child: &Child) -> Option<impl Send + use<>> {
    let cage = Held(unsafe { CreateJobObjectW(None, None) }.ok()?);
    leash(&cage);
    unsafe { AssignProcessToJobObject(cage.0, HANDLE(child.as_raw_handle())) }.ok()?;
    Some(Cage(cage))
}

/// 留在后台接着跑。跑完告诉服务器
fn leave(hub: &Arc<Hub>, t: Task) -> Value {
    // 这个程序退出时，它跟着结束
    leash(&t.cage.0);
    let (t, client) = (Arc::new(t), hub.client.clone());
    let now = t.json();
    {
        let mut all = hub.tasks.lock().unwrap();
        // 跑完的只留最近几条
        while all.len() >= TASKS * 2 {
            let Some(i) = all.iter().position(|t| t.done().is_some()) else { break };
            all.remove(i);
        }
        all.push(t.clone());
    }
    std::thread::spawn(move || {
        while t.done().is_none() {
            std::thread::sleep(Duration::from_millis(400));
        }
        std::thread::sleep(Duration::from_millis(200));
        for wait in [0, 2, 10, 60] {
            std::thread::sleep(Duration::from_secs(wait));
            if client.call("POST", "/v1/pc/done", Some(&t.json())).is_ok() {
                return;
            }
        }
    });
    now
}

/// 看后台的命令，或者停掉一条
pub fn task(hub: &Arc<Hub>, a: &Args) -> Done {
    let all = hub.tasks.lock().unwrap().clone();
    let Some(id) = a.get("id") else {
        let line = |t: &Arc<Task>| json!({ "id": t.id, "what": t.what, "seconds": t.from.elapsed().as_secs(), "running": t.done().is_none(), "code": t.done() });
        return Ok(json!({ "tasks": all.iter().map(line).collect::<Vec<_>>() }));
    };
    let t = all.iter().find(|t| t.id == id).ok_or_else(|| bad(tr("没有这条后台命令。", "This background command does not exist.")))?;
    if a.yes("stop") && t.done().is_none() {
        t.kill();
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(t.json())
}

/// 服务器看过是只看不改的命令，这里再看它读的是哪里：不能碰的地方、存密钥的文件，要先问你
pub fn harmless(a: &Args) -> bool {
    let cwd = a.get("cwd").map_or_else(|| Ok(fence::home()), |p| fence::path(&p, How::Read));
    let Ok(cwd) = cwd else { return false };
    let text = a.text("command");
    let word = |w: &str| {
        let w = w.trim_end_matches(':').trim_start_matches('-');
        if matches!(w, "" | "." | "..") {
            return true;
        }
        if fence::secret_file(w.rsplit(['\\', '/']).next().unwrap_or(w)).is_some() {
            return false;
        }
        let looks = w.contains(['\\', '/', '~']) || w.as_bytes().get(1) == Some(&b':');
        // 带星号的，看它在哪个文件夹里
        let solid = w.split(['*', '?']).next().unwrap_or(w);
        !looks || fence::path(&if solid.contains(':') || solid.starts_with('~') { solid.to_string() } else { cwd.join(solid).to_string_lossy().into_owned() }, How::Read).is_ok()
    };
    text.split(|c: char| c.is_whitespace() || "'\",;|(){}=".contains(c)).all(word)
}

/// 放开刚建好、还停着的那一条线程
fn resume(pid: u32) -> bool {
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return false };
        let all = Held(all);
        let mut t = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut more = Thread32First(all.0, &mut t).is_ok();
        while more {
            if t.th32OwnerProcessID == pid {
                let Ok(h) = OpenThread(THREAD_SUSPEND_RESUME, false, t.th32ThreadID) else { return false };
                return ResumeThread(Held(h).0) != u32::MAX;
            }
            more = Thread32Next(all.0, &mut t).is_ok();
        }
        false
    }
}

/// 太长的输出留开头和结尾：报错多半在最后
#[derive(Default)]
struct Tail {
    head: Vec<u8>,
    tail: Vec<u8>,
    cut: bool,
}
impl Tail {
    fn push(&mut self, b: &[u8]) {
        let n = b.len().min((MOST / 2).saturating_sub(self.head.len()));
        self.head.extend(&b[..n]);
        self.tail.extend(&b[n..]);
        // 攒一段再砍，不用每次都搬
        if self.tail.len() > MOST {
            self.tail.drain(..self.tail.len() - MOST / 2);
            self.cut = true;
        }
    }
    fn text(&mut self) -> (String, bool) {
        if self.tail.len() > MOST / 2 {
            self.tail.drain(..self.tail.len() - MOST / 2);
            self.cut = true;
        }
        let s = if self.cut { format!("{}\n……中间省略了……\n{}", decode(&self.head), decode(&self.tail)) } else { decode(&[&self.head[..], &self.tail].concat()) };
        (s.trim_end().into(), self.cut)
    }
}
/// 有的老程序不管你要什么，只用系统的老编码。一行一行地认
fn decode(b: &[u8]) -> String {
    let line = |b: &[u8]| match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let mut w = vec![0u16; b.len()];
            let n = unsafe { MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut w)) };
            String::from_utf16_lossy(&w[..n.max(0) as usize])
        }
    };
    b.split(|c| *c == b'\n').map(|l| line(l.strip_suffix(b"\r").unwrap_or(l))).collect::<Vec<_>>().join("\n").replace('\u{feff}', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_output_keeps_both_ends() {
        let mut t = Tail::default();
        t.push(b"start\n");
        for _ in 0..200 {
            t.push(&[b'x'; 4096]);
        }
        t.push(b"\nend");
        let (s, cut) = t.text();
        assert!(cut && s.starts_with("start") && s.ends_with("end") && s.len() < MOST + 100, "{}", s.len());
        let mut t = Tail::default();
        t.push("短的\r\n".as_bytes());
        assert_eq!(t.text(), ("短的".into(), false));
    }

    #[test]
    fn looking_is_free_but_not_everywhere() {
        let ok = |c: &str| harmless(&Args(json!({ "command": c })));
        for c in ["Get-Process | Sort-Object CPU -Descending | Select-Object -First 5", r"Get-ChildItem ~\Downloads -Filter *.pdf", "Get-Volume", "git status", r"dir C:\Users\Public"] {
            assert!(ok(c), "{c}");
        }
        for c in [r"Get-Content ~\.ssh\id_rsa", r"gci ~\AppData\Local\Google", "type .env", r"Get-Content 'C:\work\.env'", r"cat ~\id_ed25519"] {
            assert!(!ok(c), "{c}");
        }
    }
}
