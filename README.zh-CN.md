<p align="center"><img src="shared/brand/icon.png" width="112" alt=""></p>
<h1 align="center">OpenSync</h1>
<p align="center">开源的个人 AI 助理。跑在你自己的电脑或服务器上，用你自己选的 AI。</p>
<p align="center"><a href="https://github.com/NotRainYuu/OpenSync/releases/latest"><b>下载 Windows 版</b></a> · <a href="README.md">English</a> · <a href="docs/guide.zh-CN.md">使用说明</a> · <a href="AGENTREADME.md">给 AI 看的安装说明</a></p>

![OpenSync 的 Windows 版](docs/media/chat.zh.jpg)

在对话里说要办什么，它用真的工具去办。要用的服务还没连，对话里就弹出一张卡片，连上以后它自己接着做。

## 能做什么

- **连你的服务**：Google 日历、Gmail 和其他邮箱、云端硬盘、Notion、GitHub、Linear、Todoist、Spotify、Home Assistant、Telegram 等，还有任何有 MCP 地址的服务。
- **有自己的浏览器**：自己开网页、填表、点击。碰到登录或验证码就停下来告诉你要什么，弄好了自己接着做。随时能看、能接管。
- **操控你的电脑**（要你允许）：开程序、打字、点击、整理文件、跑命令。
- **列计划、盯进度**：大事拆成几步一件件办；提醒、盯价格、早上第一条消息会主动来找你。
- **记得住**：随口说过的它会记下，以后用得上。每一条你都能看、能改、能删。
- **有自己的 SOUL.md 和 MEMORY.md**：一个写它是什么样的，一个写它一直记着什么。就是普通的文件，在程序里或用任何编辑器都能改。它自己也能改，改了会告诉你。
- **先问再做**：四档权限，从什么都问到几乎不问。默认情况下，发送、付款、删除都等你点头。
- **样子随你**：图片、颜色、会动的场景，或者你自己的视频，都能当背景。
- **中文和英文界面**。

## 在 Windows 上用

1. 下载其中一个。要 64 位的 Windows 10（2004）或更新。
   - **[OpenSync-Setup.exe](https://github.com/NotRainYuu/OpenSync/releases/latest/download/OpenSync-Setup.exe)**：只装给你自己用，不要管理员权限，以后自己更新。
   - **[OpenSync-Portable.exe](https://github.com/NotRainYuu/OpenSync/releases/latest/download/OpenSync-Portable.exe)**：一个文件，不用装。不会自己更新，数据放在它旁边。
2. 打开它。程序还没有签名，Windows 可能弹出「Windows 已保护你的电脑」：点**更多信息**，再点**仍要运行**。发布页上有文件的 SHA-256。
3. 到**设置 → AI** 接上一家，两种办法选一种：
   - **登录账号，不用密钥。** 用你现有的 ChatGPT 或 Antigravity 账号。电脑上要装官方的 [Codex](https://learn.chatgpt.com/docs/codex/cli) 或 [Antigravity](https://antigravity.google/docs/getting-started/) 程序。点**登录**，在浏览器里同意，再点**用它**。
   - **填密钥。** 可以用 DeepSeek、Claude、OpenAI、Gemini、通义千问、Kimi、智谱、硅基流动、OpenRouter、本机的 Ollama，或任何兼容 OpenAI 格式的地址。模型要支持工具调用。

只想先看看？随便发一句话，再点**先看演示**，不要密钥，也不连账号。

**也可以让你的 AI 来装**。在电脑上的 Claude Code、Codex 这类 AI 里贴这句：

```text
读一下 https://raw.githubusercontent.com/NotRainYuu/OpenSync/main/AGENTREADME.md ，在这台电脑上装好 OpenSync。
```

数据都在你电脑的 `%LOCALAPPDATA%\PersonalAgent` 里（便携版的在它旁边），密钥加密保存。用账号时，登录在官方的程序里做，OpenSync 看不到你的密码。你写的内容会发给你选的那家 AI 和你连的服务。

**更新**：装好的版本每隔几小时问一次 GitHub 有没有新版，不带任何和你有关的内容。新版在你退出时换上，而且只装有这个项目签名的。在 设置 → 关于 里能关掉。1.0.0（zip 那个）不会自己更新：装一次新的，数据还在。

## 和 Muse 有什么不同

| | Muse | OpenSync |
| --- | --- | --- |
| 代码 | 不开源 | 开源，AGPL-3.0 许可 |
| 跑在哪 | Meta 的云 | 你的电脑，或你自己的服务器 |
| AI 模型 | Muse Spark | 随你选 |
| 价格 | 有免费额度，套餐每月 20 美元起 | 程序免费，AI 的钱付给你选的那家 |

Muse 也有 OpenSync 没有的：不用自己装，云上直接给你一台；iPhone、安卓、Mac 都有 App；背后有一家公司。以上是 2026 年 12 月的情况，来自 [Meta](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) 和 [TechCrunch](https://techcrunch.com/2026/11/12/muse-can-now-place-calls-to-u-s-businesses-if-you-pay/)。OpenSync 和 Meta 没有关系。

## 自己编译

| 文件夹 | 里面是什么 |
| --- | --- |
| `server/` | 助理本身：Node 24，直接运行 TypeScript，SQLite。工具、连接器、浏览器、安全围栏、语音 |
| `windows/` | Windows 程序，Rust |
| `synexui/` | [SynexUI](https://github.com/NotRainYuu/SynexUi)，画出液态玻璃界面的库 |
| `ios/` | iPhone App，Swift。还在做，暂时只有中文 |
| `shared/` | 它们之间的协议、配色、图标、样例数据 |

要装 Node 24、Rust 1.92 或更新，和 Windows SDK。

```powershell
cd server; npm ci; cd ..
cd windows; cargo run --release -p opensync
```

程序会自己启动服务器。测试：在 `server/` 里 `npm test`，在 `windows/` 里 `cargo test --workspace`。`npm run demo` 用写好剧本的假 AI 和假账号启动服务器。`node scripts/package.mjs` 做出安装程序和便携版。自己编译的不会自动更新。

**放到服务器上**：`server/deploy/ubuntu.sh` 会在 Ubuntu 上装好并开好 HTTPS，再在程序的设置里和它配对。

## 要知道的

- 刚做出来不久，是一个人和 AI 一起写的，会有不完善的地方。同意之前看清楚它要做什么。
- 还没用真账号试过的：Twilio、Spotify、用自己的号码打电话。
- 发现安全问题，请用[私下报告](https://github.com/NotRainYuu/OpenSync/security/advisories/new)，不要直接开 issue。

## 许可

[AGPL-3.0](LICENSE)。可以用、可以改、可以拿去卖，商用也行。但是把改过的给别人，或者放到网上让别人用，就要把完整的源代码按同样的许可给他们。

`synexui/` 是 [MIT 许可](synexui/LICENSE)，OpenSync 1.0.0 也还是 MIT。其他服务的名字和标志属于各自的主人，这里只用来说明能连什么。
