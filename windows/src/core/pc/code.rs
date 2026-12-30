//! 把写代码的整件事交给这台电脑上装的 OpenCode：它在后台读代码、改代码，改完了说一声。
//!
//! 它只能碰你点头的那一个文件夹。文件夹里存密钥的文件不给看；命令只有你在卡片上看过的那一条能跑；
//! 项目里夹带的插件和设置不认。AI 走我们自己的服务器，拿到的是一次一换的口令，不是你的密钥。
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::super::lang::tr;
use super::super::system;
use super::fence::{self, How};
use super::{Args, Done, Hub, Job, bad, blocked, run, wins};

fn find() -> Option<PathBuf> {
    let at = |var: &str, rest: &str| Some(PathBuf::from(std::env::var_os(var)?).join(rest));
    [at("LOCALAPPDATA", r"Programs\@opencode-aidesktop\resources\opencode-cli.exe"), at("USERPROFILE", r".opencode\bin\opencode.exe")]
        .into_iter()
        .flatten()
        .chain(std::env::var_os("PATH").iter().flat_map(|p| std::env::split_paths(p).map(|d| d.join("opencode.exe")).collect::<Vec<_>>()))
        .find(|p| p.is_file())
}
/// 老的版本不认这里的规则，等于没有围栏
fn recent(exe: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    let out = Command::new(exe).arg("--version").creation_flags(CREATE_NO_WINDOW.0).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let first = out.trim().trim_start_matches(|c: char| !c.is_ascii_digit()).split('.').next().and_then(|n| n.parse::<u32>().ok());
    first.is_some_and(|n| n >= 2)
}

/// 开工前先走一遍：有没有通到外面的链接，有没有存密钥的文件
fn survey(dir: &Path) -> Done<bool> {
    let root = std::fs::canonicalize(dir).map_err(|_| bad(tr("没有这个文件夹。", "This folder does not exist.")))?;
    let (mut todo, mut secrets, mut seen, start) = (vec![dir.to_path_buf()], false, 0u32, Instant::now());
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 400_000 || start.elapsed() > Duration::from_secs(12) {
                return Err(bad(tr("这个文件夹太大了，选里面具体的那个项目。", "This folder is too big. Pick the project inside it.")));
            }
            let Ok(kind) = e.file_type() else { continue };
            secrets |= fence::secret_file(&e.file_name().to_string_lossy()).is_some();
            // 链接和「联接」：指着里面的没事，指着外面的，规则管不到
            if kind.is_symlink() || std::fs::read_link(e.path()).is_ok() {
                if std::fs::canonicalize(e.path()).is_ok_and(|to| !to.starts_with(&root)) {
                    let at = e.path();
                    fence::deny(&format!("「{}」是一个通到文件夹外面的链接，不把这个文件夹交给它。", at.display())).map_err(|t| t.en(|| format!("“{}” is a link that leads out of the folder, so the folder is not handed over.", at.display())))?;
                }
            } else if kind.is_dir() {
                todo.push(e.path());
            }
        }
    }
    Ok(secrets)
}

/// 它能做什么。后面的压过前面的
fn rules(check: &str, secrets: bool) -> Value {
    let mut r = vec![("*", "*", "deny"), ("read", "*", "allow"), ("glob", "*", "allow"), ("edit", "*", "allow"), ("external_directory", "*", "deny")];
    // 搜索会把密钥文件的内容也翻出来，而且拦不住。有这种文件就不给它搜
    if !secrets {
        r.push(("grep", "*", "allow"));
    }
    for p in fence::SECRETS {
        r.extend([("read", *p, "deny"), ("edit", *p, "deny")]);
    }
    // 改了这些，下次别的程序打开这个文件夹就会替它跑东西
    for p in [".git/*", "*/.git/*", ".opencode/*", "*/.opencode/*", "*opencode.json*", ".vscode/*", "*/.vscode/*", ".claude/*", "*/.claude/*", ".github/workflows/*", ".husky/*", "*/.husky/*"] {
        r.push(("edit", p, "deny"));
    }
    if !check.is_empty() {
        r.push(("shell", check, "allow"));
    }
    r.iter().map(|(action, resource, effect)| json!({ "action": action, "resource": resource, "effect": effect })).collect()
}

pub fn start(hub: &Arc<Hub>, job: &Job, a: &Args) -> Done {
    if wins::elevated() {
        fence::deny("这个程序现在是用管理员身份开着的，它会跟着有管理员权限，所以不开。正常打开一次就行。")?;
    }
    run::room(hub)?;
    let exe = find().ok_or_else(|| bad(tr("这台电脑上没有装 OpenCode。自己用 pc_files 和 pc_change 改，或者请用户去 opencode.ai 装一个。", "OpenCode is not installed on this PC. Make the changes with pc_files and pc_change, or get it from opencode.ai.")))?;
    // 里面连着不能碰的地方、整个桌面和文档都不行，要一个具体的项目
    let dir = fence::path(&a.text("folder"), How::Take)?;
    if !dir.is_dir() {
        return Err(bad(tr("没有这个文件夹。", "This folder does not exist.")));
    }
    let check = a.text("check").trim().to_string();
    if !check.is_empty() {
        // 这几个字在规则里是「随便什么」
        if check.contains(['*', '?', '\n']) {
            return Err(bad(tr("验证用的命令只能是一行，不能有 * 和 ?。", "The check command has to be one line without * or ?.")));
        }
        if let Some(why) = fence::command(&check, job.server(), &dir) {
            return Err(blocked(why));
        }
    }
    if !recent(&exe) {
        return Err(bad(tr("这台电脑上的 OpenCode 版本太旧，请用户更新到 2.0 以上。", "OpenCode on this PC is too old. Update it to 2.0 or later.")));
    }
    let secrets = survey(&dir)?;
    let home = system::config("opencode").ok_or_else(|| bad(tr("没能运行。", "It did not run.")))?;
    let config = json!({
        "share": "disabled",
        "autoupdate": false,
        "model": "agent/main",
        "small_model": "agent/main",
        "enabled_providers": ["agent"],
        "provider": { "agent": {
            "npm": "@ai-sdk/openai-compatible",
            "name": "agent",
            "options": { "baseURL": format!("{}/v1/ai/lent", job.server().trim_end_matches('/')), "apiKey": a.text("pass") },
            "models": { "main": { "name": "main", "tool_call": true, "reasoning": true, "interleaved": { "field": "reasoning_content" }, "limit": { "context": 100_000, "output": 16_000 } } },
        } },
        "permissions": rules(&check, secrets),
    });
    let more = if check.is_empty() { "你不能运行命令，改完就结束。".into() } else { format!("改完用 shell 运行 `{check}` 验证，要一字不差，别的命令都跑不了；没过就接着改，直到通过。") };
    let task = format!("{}\n\n{more}{}\n只改和这件事有关的，跟着项目原来的写法。最后用几句话说清：改了哪些文件、为什么、验证的结果。", a.text("task"), if secrets { "搜索工具用不了，用 glob 找文件，再 read。" } else { "" });
    let mut go = Command::new(exe);
    go.args(["run", "--standalone", "--model", "agent/main", "--title", "agent", &task]).current_dir(dir.to_string_lossy().trim_start_matches(r"\\?\"));
    for (k, d) in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_STATE_HOME", "state"), ("XDG_CACHE_HOME", "cache")] {
        go.env(k, home.join(d));
    }
    go.env("OPENCODE_CONFIG_CONTENT", config.to_string()).env("OPENCODE_DISABLE_PROJECT_CONFIG", "1").env("OPENCODE_DISABLE_CLAUDE_CODE", "1").env("NO_COLOR", "1").env_remove("OPENCODE_CONFIG").env_remove("OPENCODE_CONFIG_DIR").env_remove("OPENCODE_PERMISSION");
    let what = a.get("why").unwrap_or_else(|| tr("写代码", "Write code").into());
    run::follow(hub, job, run::launch(job, what, go)?, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_that_lead_out_are_found_before_starting() {
        let dir = std::env::temp_dir().join(format!("agent-code-{}", std::process::id()));
        let (p, out) = (dir.join("proj"), dir.join("out"));
        _ = std::fs::create_dir_all(p.join("src"));
        _ = std::fs::create_dir_all(&out);
        std::fs::write(p.join("src/a.js"), "1").unwrap();
        let link = |at: &Path, to: &Path| assert!(Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap().status.success());
        assert_eq!(survey(&p), Ok(false));
        link(&p.join("inner"), &p.join("src"));
        assert_eq!(survey(&p), Ok(false), "指着里面的没事");
        std::fs::write(p.join("src/.env"), "K=1").unwrap();
        assert_eq!(survey(&p), Ok(true));
        link(&p.join("src").join("deps"), &out);
        assert_eq!(survey(&p).unwrap_err().code, "blocked");
        std::fs::remove_dir_all(&dir).unwrap();
        let has = |r: &Value, act: &str, what: &str, eff: &str| r.as_array().unwrap().iter().any(|x| x["action"] == act && x["resource"] == what && x["effect"] == eff);
        assert!(has(&rules("", false), "grep", "*", "allow") && !has(&rules("", true), "grep", "*", "allow"));
        assert!(has(&rules("npm test", false), "shell", "npm test", "allow") && !rules("", false).to_string().contains("shell"));
        assert_eq!(rules("", false)[0], json!({ "action": "*", "resource": "*", "effect": "deny" }));
    }
}
