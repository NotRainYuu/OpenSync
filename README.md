<p align="center"><img src="shared/brand/icon.png" width="112" alt=""></p>
<h1 align="center">OpenSync</h1>
<p align="center">An open-source personal AI agent. It runs on your own PC or server, with the AI model you choose.</p>
<p align="center"><a href="https://github.com/NotRainYuu/OpenSync/releases/latest"><b>Download for Windows</b></a> · <a href="README.zh-CN.md">中文</a> · <a href="docs/guide.md">Guide</a> · <a href="AGENTREADME.md">For AI agents</a></p>

![OpenSync on Windows](docs/media/chat.jpg)

Ask for something in the chat, and it uses real tools to do it. When it needs a service that isn't connected yet, a card appears in the conversation, you connect it, and it carries on.

## What it does

- **Connects your services.** Google Calendar, Gmail and other mail, Google Drive, Notion, GitHub, Linear, Todoist, Spotify, Home Assistant, Telegram and more, plus any service with an MCP address.
- **Has its own browser.** It opens pages, fills in forms and clicks. If a site asks for a sign-in or a code, it stops and tells you what it needs, then goes on by itself. You can watch and take over at any time.
- **Works on your PC**, if you allow it: opens apps, types, clicks, tidies files, runs commands.
- **Plans and follows up.** Longer jobs become a plan with steps. Reminders, price watches and a morning message come to you.
- **Remembers.** What you mention is kept and used later. You can read, change and delete all of it.
- **Has a SOUL.md and a MEMORY.md.** One says what it is like, the other what it always keeps in mind. They are ordinary files: edit them in the app or in any editor. It can adjust them too, and tells you when it does.
- **Asks first.** Four levels, from asking about everything to hardly asking. By default, sending, paying and deleting wait for your OK.
- **Looks how you like.** Any picture, color, living scene or your own video as the background.
- **Speaks English and Chinese.**

## Get started on Windows

1. Download one of these. Windows 10 (2004) or newer, 64-bit.
   - **[OpenSync-Setup.exe](https://github.com/NotRainYuu/OpenSync/releases/latest/download/OpenSync-Setup.exe)** installs it for you alone, without administrator rights, and keeps it up to date.
   - **[OpenSync-Portable.exe](https://github.com/NotRainYuu/OpenSync/releases/latest/download/OpenSync-Portable.exe)** is one file with nothing to install. It never updates itself and keeps its data next to it.
2. Open it. The programs aren't signed yet, so Windows may show "Windows protected your PC": choose **More info**, then **Run anyway**. The release page lists the SHA-256 of each file.
3. Go to **Settings → AI** and connect an AI, one of two ways:
   - **Sign in, no API key.** Use the ChatGPT or Antigravity account you already have. This needs the official [Codex](https://learn.chatgpt.com/docs/codex/cli) or [Antigravity](https://antigravity.google/docs/getting-started/) program on the PC. Click **Sign in**, approve it in the browser, then click **Use**.
   - **Add an API key.** DeepSeek, Claude, OpenAI, Gemini, Qwen, Kimi, GLM, SiliconFlow, OpenRouter, a local model through Ollama, or any address that speaks the OpenAI format. The model has to support tool calling.

Just want to look around? Send any message and choose **See the demo**. It needs no key and no accounts.

**Or let your AI agent set it up.** Paste this into Claude Code, Codex or a similar agent on your PC:

```text
Read https://raw.githubusercontent.com/NotRainYuu/OpenSync/main/AGENTREADME.md and set up OpenSync on this computer.
```

Everything is stored on your PC in `%LOCALAPPDATA%\PersonalAgent`, or next to the portable version. The key is encrypted there. With an account you sign in inside the official program, and OpenSync never sees your password. What you write goes to the AI provider you chose, and to the services you connect.

**Updates.** The installed version asks GitHub every few hours whether there is a new one. It sends nothing about you. A new version installs when you quit, and only if it carries this project's signature. You can turn this off in Settings → About. Version 1.0.0 (the zip) can't update itself: install the new one once and your data is still there.

## How it compares with Muse

| | Muse | OpenSync |
| --- | --- | --- |
| Code | Proprietary | Open source, AGPL-3.0 |
| Runs on | Meta's cloud | Your PC or your own server |
| AI model | Muse Spark | Any model you like |
| Price | Free tier, plans from $20 a month | Free app, you pay your AI provider |

Muse does things OpenSync doesn't: a hosted computer with nothing to set up, apps for iPhone, Android and Mac, and a company behind it. As of December 2026, from [Meta](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) and [TechCrunch](https://techcrunch.com/2026/11/12/muse-can-now-place-calls-to-u-s-businesses-if-you-pay/). OpenSync is not affiliated with Meta.

## Build it yourself

| Folder | What is in it |
| --- | --- |
| `server/` | The agent: Node 24, TypeScript run directly, SQLite. Tools, connectors, browser, safety rules, voice |
| `windows/` | The Windows app, in Rust |
| `synexui/` | [SynexUI](https://github.com/NotRainYuu/SynexUi), the liquid glass interface library the app is drawn with |
| `ios/` | The iPhone app, in Swift. Unfinished, and Chinese only for now |
| `shared/` | The protocol between them, colors, icons, sample data |

You need Node 24, Rust 1.92 or newer and the Windows SDK.

```powershell
cd server; npm ci; cd ..
cd windows; cargo run --release -p opensync
```

The app starts the server by itself. Tests: `npm test` in `server/`, `cargo test --workspace` in `windows/`. `npm run demo` starts the server with a scripted AI and made-up accounts. `node scripts/package.mjs` makes the installer and the portable version. Copies you build yourself don't update themselves.

**On a server:** `server/deploy/ubuntu.sh` sets up an Ubuntu machine with HTTPS. Then pair the app with it in Settings.

## Good to know

- Young software, made by one person with an AI. Expect rough edges, and read what it asks before you approve.
- Not tested with real accounts yet: Twilio, Spotify, calls through your own number.
- Found a security problem? Please open a [private report](https://github.com/NotRainYuu/OpenSync/security/advisories/new) instead of an issue.

## License

[AGPL-3.0](LICENSE). You can use, change and sell it, also commercially. If you give a changed version to others, or let them use it over a network, you have to offer them its complete source code under the same license.

`synexui/` is under the [MIT License](synexui/LICENSE), and so is version 1.0.0 of OpenSync. Names and logos of other services belong to their owners and are only used to show what you can connect.
