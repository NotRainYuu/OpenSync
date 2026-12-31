# OpenSync, for AI agents

You are reading this because someone asked you to set up OpenSync on their computer. This page is everything you need. People should read [README.md](README.md) instead.

OpenSync is a personal AI agent for one person. It has a **server** (the agent itself, Node 24, port 8787) and a **Windows app** (the window). The app starts the server and stops it when it quits.

## Rules

1. **Never ask for an API key or password in the chat, and never type one in for the person.** When the app is open, they add their key themselves in **Settings → AI**.
2. **Never turn off Windows security** (SmartScreen, Defender, Smart App Control) to get this running. If Windows blocks a file, stop and tell the person what it said.
3. **Download only from `github.com/NotRainYuu/OpenSync`** and check the SHA-256 as shown below. If it doesn't match, delete the file and stop.
4. **Don't read, copy, upload or commit the data folder.** It holds private chats, keys and signed-in accounts. The two exceptions are `SOUL.md` and `MEMORY.md`, and only when the person asks.
5. Don't connect accounts, change permission levels, or accept terms for the person.

## Choose one

| They want | Do this |
| --- | --- |
| Normal use on a Windows PC. **Pick this if they didn't say** | [Install](#install-on-windows). Keeps itself up to date |
| Nothing installed, or run from a USB drive | [Portable](#portable). Never updates itself |
| It keeps working while the PC is off | [Ubuntu server](#ubuntu-server), plus the Windows app |
| To change the code | [From source](#from-source) |

Windows needs to be 64-bit (x64), version 2004 (build 19041) or newer. There is no macOS, Linux desktop or Android app.

## Install on Windows

No administrator rights needed. Run this in PowerShell:

```powershell
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$name = 'OpenSync-Setup.exe'
$dir = Join-Path $env:TEMP 'opensync-download'
New-Item -ItemType Directory -Force $dir | Out-Null
$asset = (Invoke-RestMethod 'https://api.github.com/repos/NotRainYuu/OpenSync/releases/latest').assets | Where-Object name -eq $name
Invoke-WebRequest $asset.browser_download_url -OutFile "$dir\$name" -UseBasicParsing
if ("sha256:$((Get-FileHash "$dir\$name" -Algorithm SHA256).Hash)" -ne $asset.digest) { Remove-Item "$dir\$name"; throw 'The checksum does not match' }
$p = Start-Process "$dir\$name" -ArgumentList '/S', '/nostart' -Wait -PassThru
"exit code $($p.ExitCode)"
```

| Exit code | Meaning |
| --- | --- |
| 0 | Installed |
| 1 | Failed. The reason is in `%LOCALAPPDATA%\PersonalAgent\updates\setup.log` |
| 2 | Cancelled |
| 3 | OpenSync is still open. Ask the person to quit it (right-click its icon next to the clock → Quit), then try again |

Installer options: `/S` shows no windows, `/nodesktop` adds no desktop icon, `/nostart` doesn't open the app afterwards. Running it again repairs or replaces the program and keeps the data.

Then open it and check that it works:

```powershell
Start-Process "$env:LOCALAPPDATA\Programs\OpenSync\OpenSync.exe"
Start-Sleep 8
Invoke-RestMethod 'http://127.0.0.1:8787/v1/health'
```

You should get `ok: True` and the version. If another program already uses port 8787, OpenSync takes the next free one up to 8807. The address in use is the `url` in `%LOCALAPPDATA%\PersonalAgent\data\local.json`. That file also holds an access token, so read only the `url` and never print the rest:

```powershell
(Get-Content "$env:LOCALAPPDATA\PersonalAgent\data\local.json" -Raw | ConvertFrom-Json).url
```

Then delete the downloaded file and go to [Hand it over](#hand-it-over).

## Portable

Use the same script with `$name = 'OpenSync-Portable.exe'`, but leave out the last two lines. Move the file to a folder the person can write to and open it. The first start unpacks for a few seconds. Everything stays in `OpenSync-Data` next to it: the program in `app`, the person's data in `user`.

To update it, quit OpenSync and replace `OpenSync-Portable.exe` with a newer one in the same place. The data stays. To remove it, quit and delete both.

## Hand it over

Tell the person, in their language:

1. Open **Settings → AI** and connect an AI. Either way works:
   - **An account, no API key:** ChatGPT or Antigravity. It needs the official Codex or Antigravity program on the PC. If it says it isn't installed, **How to install** opens the official page. Then the person clicks **Sign in**, approves it in the browser and clicks **Use**. Never sign in for them. The plan's own limits and terms apply. Calls still need a DeepSeek key.
   - **An API key:** pick a provider, paste the key, click **Test**. The model has to support tool calling. DeepSeek, Claude, OpenAI, Gemini, Qwen, Kimi, GLM, SiliconFlow, OpenRouter, local Ollama and any OpenAI-compatible address work. The AI provider charges for its use; OpenSync is free.
2. No key yet? Send any message and choose **See the demo**. It needs no key and connects to nothing.
3. Then just ask, for example "What's on tomorrow?". If a service is needed, a card appears in the chat to connect it.

[docs/guide.md](docs/guide.md) explains every feature ([中文](docs/guide.zh-CN.md)).

## Files you may be asked about

| | Installed | Portable | From source |
| --- | --- | --- | --- |
| Program | `%LOCALAPPDATA%\Programs\OpenSync` | `OpenSync-Data\app` | the repository |
| Data | `%LOCALAPPDATA%\PersonalAgent\data` | `OpenSync-Data\user\data` | `server\data` |

In the data folder:

- `SOUL.md`: who the agent is and how it treats the person. Plain Markdown, up to 6,000 characters. An empty file brings back the original.
- `MEMORY.md`: what it always keeps in mind, one line per item, under three headings. Keep the headings and the `- ` at the start of each line.

Edit them with any editor, as UTF-8. Changes count from the next message, with no restart. If the person already has an agent and wants to move it over, put its character into `SOUL.md` and the facts it should remember into `MEMORY.md`. Leave out passwords, keys, ID numbers and card numbers.

## Updates

The installed version checks GitHub every few hours, downloads a new version in the background and installs it when the person quits. It only accepts files signed with the project's key. It can be turned off in **Settings → About**. The portable version, a server, and anything built from source don't update themselves.

## Ubuntu server

For Ubuntu 22.04 or newer with root access, a domain that points to it, ports 80 and 443 open, and at least 2 GB of memory. It installs Node 24, Chrome and Caddy (HTTPS) and **replaces `/etc/caddy/Caddyfile`**, so ask the person before running it on a machine that already does something else.

On a computer with the repository:

```bash
git clone https://github.com/NotRainYuu/OpenSync && cd OpenSync
tar -czf agent.tgz --exclude=server/node_modules --exclude=server/data --exclude=server/.env server shared
scp agent.tgz server/deploy/ubuntu.sh USER@SERVER:
```

On the server:

```bash
sudo bash ubuntu.sh agent.tgz your.domain
curl -fsS https://your.domain/v1/health
```

Data is in `/var/lib/agent/data`, settings in `/etc/agent.env`, and the service is `agent` (`systemctl status agent`). To update, pull the newest code and run the same commands again. The data stays.

To pair the app, show a code on the server and let the person enter it in the app under **Settings → Server**. The code opens the whole agent, so show it only to them:

```bash
cd /opt/agent/server && sudo -u agent env AGENT_DATA=/var/lib/agent/data node src/pair.ts
```

**Never set `HOST=0.0.0.0` on a machine with a public address.** Keep `HOST=127.0.0.1` behind Caddy, with `PUBLIC_URL` set. The script does this.

## From source

Needs Node 24, Rust 1.92 or newer, and the Windows SDK (Visual Studio Build Tools with "Desktop development with C++").

```powershell
git clone https://github.com/NotRainYuu/OpenSync
cd OpenSync\server; npm ci; cd ..\windows
cargo run --release -p opensync
```

Only the server, in demo mode, without a key: `npm run demo` in `server/`.
Tests: `npm test` in `server/`, `cargo test --workspace` in `windows/`.
The interface between the parts is in [shared/PROTOCOL.md](shared/PROTOCOL.md) (in Chinese).

The license is [AGPL-3.0](LICENSE). If you change OpenSync and give it to others, or let others use it over a network, its source code has to be offered to them under the same license, also for commercial use.

## Remove it

```powershell
$p = Start-Process "$env:LOCALAPPDATA\Programs\OpenSync\Uninstall.exe" -PassThru; $p.WaitForExit()
```

This asks the person, and also whether to delete their data. With `/S` it doesn't ask and **keeps** the data. Deleting `%LOCALAPPDATA%\PersonalAgent` can't be undone, so only do it when the person asks for exactly that.

## If something goes wrong

| What you see | What to do |
| --- | --- |
| Nothing at `/v1/health` | Wait 10 seconds and check the port as described above. Then have the person look at the line above the message box: it says why the server didn't start |
| "Windows protected your PC" | The programs aren't code-signed yet. Tell the person, and let them decide |
| The test in Settings → AI fails | The message says why. Usually the key, the balance, or a model without tool calling |
| It can't open websites | It needs Chrome or Edge installed. Edge comes with Windows |
| A phone can't connect | Windows Firewall asked about Node.js. The person has to allow it on private networks |

Bugs: [issues](https://github.com/NotRainYuu/OpenSync/issues). Security problems: [private report](https://github.com/NotRainYuu/OpenSync/security/advisories/new). Leave personal data out of both.
